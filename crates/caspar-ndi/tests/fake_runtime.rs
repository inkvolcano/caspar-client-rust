//! NdiManager and NdiReceiver against a fake NDI runtime: a function table of
//! Rust functions that plays back a script of frames and records every call,
//! so the behaviour of NdiManager.cpp and NdiReceiver.cpp can be checked
//! without the NDI SDK or a network. (The C++ client has no tests for src/Ndi;
//! these cover the behaviour its comments promise.)

use std::collections::VecDeque;
use std::ffi::{c_char, CStr};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use caspar_ndi::sdk::*;
use caspar_ndi::{
    AudioOutput, LoadError, LoudnessMeter, NdiApi, NdiManager, NdiReceiver, NdiSourceInfo,
    ReceiverControls, ReceiverEvent, VideoFrame,
};

// ---------------------------------------------------------------------------
// The fake runtime
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum Step {
    Video {
        width: i32,
        height: i32,
        stride: i32,
        data: Vec<u8>,
    },
    Audio {
        rate: i32,
        channels: i32,
        samples: i32,
        ints: Vec<i32>,
    },
    Metadata,
    Error,
    Nothing,
    Sleep(u64),
}

/// Sources pointing at static names, so safe to move between threads.
#[derive(Default)]
struct Sources(Vec<Source>);
// SAFETY: the only pointers in a `Source` here are to `&'static CStr`s, which
// any thread may read.
unsafe impl Send for Sources {}

#[derive(Default)]
struct Fake {
    initialize_result: bool,
    initialized: usize,
    destroyed: usize,

    finder_fails: bool,
    discovery_lists: VecDeque<Vec<&'static CStr>>,
    discovery_current: Sources,
    finds_created: usize,
    finds_destroyed: usize,
    find_settings: Option<(bool, bool, bool)>,

    recv_fails: bool,
    recv_settings: Option<(String, i32, i32, bool, String, bool)>,
    recvs_destroyed: usize,
    script: VecDeque<Step>,
    stop_when_done: Option<Arc<ReceiverControls>>,
    video_buffer: Vec<u8>,
    audio_ints: Vec<i32>,
    videos_freed: usize,
    audios_freed: usize,
    metadata_freed: usize,
    reference_levels_16s: Vec<i32>,
    /// The frame the client holds: captured and not yet freed. The SDK's
    /// rule the client's unsafe blocks rely on is one capture, one free.
    held: Option<i32>,
}

fn fake() -> MutexGuard<'static, Fake> {
    static FAKE: OnceLock<Mutex<Fake>> = OnceLock::new();
    FAKE.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The tests share the fake, so they take turns.
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    *fake() = Fake {
        initialize_result: true,
        ..Fake::default()
    };
    guard
}

const FINDER: usize = 0xF1;
const RECV: usize = 0xE1;

unsafe extern "C" fn initialize() -> bool {
    let mut f = fake();
    f.initialized += 1;
    f.initialize_result
}
unsafe extern "C" fn destroy() {
    fake().destroyed += 1;
}
unsafe extern "C" fn version() -> *const c_char {
    c"6.3.0-fake".as_ptr()
}
unsafe extern "C" fn find_create_v2(settings: *const FindCreate) -> FindInstance {
    let mut f = fake();
    let s = &*settings;
    f.find_settings = Some((
        s.show_local_sources,
        s.p_groups.is_null(),
        s.p_extra_ips.is_null(),
    ));
    if f.finder_fails {
        return std::ptr::null_mut();
    }
    f.finds_created += 1;
    std::ptr::without_provenance_mut(FINDER)
}
unsafe extern "C" fn find_destroy(finder: FindInstance) {
    assert_eq!(finder as usize, FINDER);
    fake().finds_destroyed += 1;
}
unsafe extern "C" fn find_wait_for_sources(finder: FindInstance, timeout: u32) -> bool {
    assert_eq!(finder as usize, FINDER);
    assert_eq!(timeout, 1000);
    let next = fake().discovery_lists.pop_front();
    match next {
        Some(names) => {
            fake().discovery_current = Sources(
                names
                    .iter()
                    .map(|n| Source {
                        p_ndi_name: n.as_ptr(),
                        p_url_address: std::ptr::null(),
                    })
                    .collect(),
            );
            true
        }
        None => {
            std::thread::sleep(Duration::from_millis(5));
            false
        }
    }
}
unsafe extern "C" fn find_get_current_sources(
    finder: FindInstance,
    count: *mut u32,
) -> *const Source {
    assert_eq!(finder as usize, FINDER);
    let f = fake();
    *count = f.discovery_current.0.len() as u32;
    // The vector lives in the static fake until the next wait.
    f.discovery_current.0.as_ptr()
}
unsafe extern "C" fn recv_create_v3(settings: *const RecvCreateV3) -> RecvInstance {
    let s = &*settings;
    let mut f = fake();
    f.recv_settings = Some((
        CStr::from_ptr(s.source_to_connect_to.p_ndi_name)
            .to_string_lossy()
            .into_owned(),
        s.color_format,
        s.bandwidth as i32,
        s.allow_video_fields,
        CStr::from_ptr(s.p_ndi_recv_name)
            .to_string_lossy()
            .into_owned(),
        s.source_to_connect_to.p_url_address.is_null(),
    ));
    if f.recv_fails {
        std::ptr::null_mut()
    } else {
        std::ptr::without_provenance_mut(RECV)
    }
}
unsafe extern "C" fn recv_destroy(recv: RecvInstance) {
    assert_eq!(recv as usize, RECV);
    assert_eq!(fake().held, None, "receiver destroyed holding a frame");
    fake().recvs_destroyed += 1;
}
unsafe extern "C" fn recv_capture_v3(
    recv: RecvInstance,
    video: *mut VideoFrameV2,
    audio: *mut AudioFrameV3,
    _metadata: *mut MetadataFrame,
    timeout: u32,
) -> i32 {
    assert_eq!(recv as usize, RECV);
    assert_eq!(timeout, 100);
    if let Some(kind) = fake().held {
        panic!("captured again before frame type {kind} was freed");
    }
    let step = fake().script.pop_front();
    let Some(step) = step else {
        if let Some(controls) = fake().stop_when_done.take() {
            controls.request_stop();
        }
        // Nothing came within the timeout.
        std::thread::sleep(Duration::from_millis(1));
        return frame_type::NONE;
    };
    match step {
        Step::Video {
            width,
            height,
            stride,
            data,
        } => {
            let mut f = fake();
            f.held = Some(frame_type::VIDEO);
            f.video_buffer = data;
            let v = &mut *video;
            v.xres = width;
            v.yres = height;
            v.line_stride_in_bytes = stride;
            v.four_cc = FOURCC_VIDEO_BGRA;
            v.p_data = if f.video_buffer.is_empty() {
                std::ptr::null_mut()
            } else {
                f.video_buffer.as_mut_ptr()
            };
            frame_type::VIDEO
        }
        Step::Audio {
            rate,
            channels,
            samples,
            ints,
        } => {
            let mut f = fake();
            f.held = Some(frame_type::AUDIO);
            f.audio_ints = ints;
            drop(f);
            let a = &mut *audio;
            a.sample_rate = rate;
            a.no_channels = channels;
            a.no_samples = samples;
            frame_type::AUDIO
        }
        Step::Metadata => {
            fake().held = Some(frame_type::METADATA);
            frame_type::METADATA
        }
        Step::Error => frame_type::ERROR,
        Step::Nothing => frame_type::NONE,
        Step::Sleep(ms) => {
            std::thread::sleep(Duration::from_millis(ms));
            frame_type::NONE
        }
    }
}
/// Gives a frame back: it must be the one held.
fn give_back(kind: i32) {
    let held = fake().held.take();
    assert_eq!(held, Some(kind), "freed a frame that was not held");
}
unsafe extern "C" fn recv_free_video_v2(recv: RecvInstance, video: *const VideoFrameV2) {
    assert_eq!(recv as usize, RECV);
    assert!(!video.is_null());
    give_back(frame_type::VIDEO);
    let mut f = fake();
    f.videos_freed += 1;
    // Really free the pixels, as NDI does, so a read after the free is a
    // use-after-free that Miri reports.
    f.video_buffer = Vec::new();
}
unsafe extern "C" fn recv_free_audio_v3(recv: RecvInstance, _audio: *const AudioFrameV3) {
    assert_eq!(recv as usize, RECV);
    give_back(frame_type::AUDIO);
    fake().audios_freed += 1;
}
unsafe extern "C" fn recv_free_metadata(recv: RecvInstance, _m: *const MetadataFrame) {
    assert_eq!(recv as usize, RECV);
    give_back(frame_type::METADATA);
    fake().metadata_freed += 1;
}
/// Fills sample s, channel c with s * 100 + c.
unsafe extern "C" fn to_16s(src: *const AudioFrameV3, dst: *mut AudioFrameInterleaved16s) -> bool {
    let (src, dst) = (&*src, &mut *dst);
    fake().reference_levels_16s.push(dst.reference_level);
    let n = (src.no_samples * src.no_channels) as usize;
    let out = std::slice::from_raw_parts_mut(dst.p_data, n);
    for s in 0..src.no_samples as usize {
        for c in 0..src.no_channels as usize {
            out[s * src.no_channels as usize + c] = (s * 100 + c) as i16;
        }
    }
    true
}
unsafe extern "C" fn to_32s(src: *const AudioFrameV3, dst: *mut AudioFrameInterleaved32s) -> bool {
    let (src, dst) = (&*src, &mut *dst);
    assert_eq!(dst.reference_level, 0);
    let n = (src.no_samples * src.no_channels) as usize;
    let out = std::slice::from_raw_parts_mut(dst.p_data, n);
    out.copy_from_slice(&fake().audio_ints[..n]);
    true
}

fn table() -> &'static NdiLibV5 {
    static TABLE: OnceLock<NdiLibV5> = OnceLock::new();
    TABLE.get_or_init(|| NdiLibV5 {
        initialize: Some(initialize),
        destroy: Some(destroy),
        version: Some(version),
        find_create_v2: Some(find_create_v2),
        find_destroy: Some(find_destroy),
        find_wait_for_sources: Some(find_wait_for_sources),
        find_get_current_sources: Some(find_get_current_sources),
        recv_create_v3: Some(recv_create_v3),
        recv_destroy: Some(recv_destroy),
        recv_capture_v3: Some(recv_capture_v3),
        recv_free_video_v2: Some(recv_free_video_v2),
        recv_free_audio_v3: Some(recv_free_audio_v3),
        recv_free_metadata: Some(recv_free_metadata),
        util_audio_to_interleaved_16s_v3: Some(to_16s),
        util_audio_to_interleaved_32s_v3: Some(to_32s),
        ..NdiLibV5::default()
    })
}

fn api() -> Arc<NdiApi> {
    // SAFETY: every slot set above has the SDK's signature.
    Arc::new(unsafe { NdiApi::from_static(table()) }.unwrap())
}

/// Run a receiver over `script` until the script is used up, calling
/// `on_event` with each event, and return the events.
fn run_receiver(
    mut receiver: NdiReceiver,
    script: Vec<Step>,
    mut on_event: impl FnMut(&ReceiverControls, &ReceiverEvent),
) -> Vec<ReceiverEvent> {
    let controls = receiver.controls();
    {
        let mut f = fake();
        f.script = script.into();
        f.stop_when_done = Some(controls.clone());
    }
    receiver.set_audio_output_factory(receiver_factory_or_none());
    let mut events = Vec::new();
    receiver.run(|event| {
        on_event(&controls, &event);
        events.push(event);
    });
    events
}

thread_local! {
    static OUTPUT: std::cell::RefCell<Option<caspar_ndi::AudioOutputFactory>> = const { std::cell::RefCell::new(None) };
}

fn receiver_factory_or_none() -> Option<caspar_ndi::AudioOutputFactory> {
    OUTPUT.with(|o| o.borrow_mut().take())
}

fn receiver(source: &str) -> NdiReceiver {
    let mut r = NdiReceiver::new(Some(api()));
    r.set_source(NdiSourceInfo::new(source));
    r
}

fn bgra(width: usize, height: usize, stride: usize) -> Vec<u8> {
    let mut data = vec![0xEEu8; stride * height];
    for y in 0..height {
        for x in 0..width {
            data[y * stride + x * 4..][..4].copy_from_slice(&[x as u8, y as u8, 7, 255]);
        }
    }
    data
}

fn video(width: i32, height: i32) -> Step {
    Step::Video {
        width,
        height,
        stride: width * 4,
        data: bgra(width as usize, height as usize, width as usize * 4),
    }
}

fn frames(events: &[ReceiverEvent]) -> Vec<&VideoFrame> {
    events
        .iter()
        .filter_map(|e| match e {
            ReceiverEvent::VideoFrame(f) => Some(f),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// NdiManager
// ---------------------------------------------------------------------------

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn manager_initialises_once_and_discovers_sources() {
    let _s = serial();
    fake().discovery_lists = vec![
        vec![c"MACHINE (Channel 1)", c"OTHER (Cam)"],
        vec![c"OTHER (Cam)"],
    ]
    .into();

    let manager = NdiManager::new();
    assert!(!manager.is_available());
    assert!(manager.api().is_none());
    let changed = manager.subscribe();

    manager.initialize_with(api()).unwrap();
    assert!(manager.is_available());
    assert!(manager.api().is_some());
    // A second call returns the cached result without initialising again.
    manager.initialize_with(api()).unwrap();
    assert!(manager.initialize());
    assert_eq!(fake().initialized, 1);

    changed.recv_timeout(Duration::from_secs(5)).unwrap();
    changed.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(manager.sources(), vec![NdiSourceInfo::new("OTHER (Cam)")]);

    // The finder is made with the SDK's default settings.
    assert_eq!(fake().find_settings, Some((true, true, true)));

    manager.uninitialize();
    assert!(!manager.is_available());
    assert!(manager.api().is_none());
    let f = fake();
    assert_eq!((f.finds_created, f.finds_destroyed, f.destroyed), (1, 1, 1));
}

#[test]
fn manager_reports_each_list_in_order() {
    let _s = serial();
    fake().discovery_lists = vec![vec![c"A (1)"], vec![c"A (1)", c"B (2)"]].into();
    let manager = NdiManager::new();
    let changed = manager.subscribe();
    manager.initialize_with(api()).unwrap();
    changed.recv_timeout(Duration::from_secs(5)).unwrap();
    changed.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        manager.sources(),
        vec![NdiSourceInfo::new("A (1)"), NdiSourceInfo::new("B (2)")]
    );
    drop(manager);
    // Dropping the manager shuts NDI down.
    assert_eq!(fake().destroyed, 1);
}

#[test]
fn manager_is_unavailable_when_ndi_will_not_initialise() {
    let _s = serial();
    fake().initialize_result = false;
    let manager = NdiManager::new();
    assert_eq!(
        manager.initialize_with(api()),
        Err(LoadError::InitializeFailed)
    );
    assert!(!manager.is_available());
    assert!(manager.api().is_none());
    manager.uninitialize();
    // destroy() is only for an NDI that started.
    assert_eq!(fake().destroyed, 0);
    assert_eq!(fake().finds_created, 0);
}

#[test]
fn manager_without_a_finder_is_available_with_no_sources() {
    let _s = serial();
    fake().finder_fails = true;
    let manager = NdiManager::new();
    manager.initialize_with(api()).unwrap();
    wait_until("the finder attempt", || fake().find_settings.is_some());
    assert!(manager.is_available());
    assert!(manager.sources().is_empty());
    manager.uninitialize();
    assert_eq!(fake().finds_destroyed, 0);
}

#[test]
fn a_table_without_a_required_function_is_refused() {
    let _s = serial();
    static PARTIAL: OnceLock<NdiLibV5> = OnceLock::new();
    let partial = PARTIAL.get_or_init(|| NdiLibV5 {
        initialize: Some(initialize),
        destroy: Some(destroy),
        ..NdiLibV5::default()
    });
    // SAFETY: the two slots set have the SDK's signatures.
    let err = unsafe { NdiApi::from_static(partial) }.unwrap_err();
    assert_eq!(err, LoadError::MissingFunction("find_create_v2"));
    assert_eq!(api().version(), "6.3.0-fake");
}

// ---------------------------------------------------------------------------
// NdiReceiver
// ---------------------------------------------------------------------------

#[test]
fn receiver_without_ndi_just_finishes() {
    let _s = serial();
    let events = run_receiver(NdiReceiver::new(None), vec![], |_, _| {});
    assert_eq!(events, vec![ReceiverEvent::Finished]);
    assert!(fake().recv_settings.is_none());
}

#[test]
fn receiver_connects_by_name_with_the_clients_settings() {
    let _s = serial();
    let mut r = receiver("MACHINE (Channel 1)");
    r.set_bandwidth(RecvBandwidth::Lowest);
    let events = run_receiver(r, vec![], |_, _| {});
    assert_eq!(
        fake().recv_settings,
        Some((
            "MACHINE (Channel 1)".to_string(),
            RECV_COLOR_FORMAT_BGRX_BGRA,
            RecvBandwidth::Lowest as i32,
            true,
            "CasparCG Client".to_string(),
            true,
        ))
    );
    assert_eq!(
        events,
        vec![
            ReceiverEvent::ConnectionStateChanged(true),
            ReceiverEvent::ConnectionStateChanged(false),
            ReceiverEvent::Finished,
        ]
    );
    assert_eq!(fake().recvs_destroyed, 1);
}

#[test]
fn receiver_that_cannot_be_created_finishes_without_connecting() {
    let _s = serial();
    fake().recv_fails = true;
    let events = run_receiver(receiver("GONE (X)"), vec![], |_, _| {});
    assert_eq!(events, vec![ReceiverEvent::Finished]);
    assert_eq!(fake().recvs_destroyed, 0);
}

#[test]
fn full_size_frames_are_copied_without_row_padding() {
    let _s = serial();
    let step = Step::Video {
        width: 3,
        height: 2,
        stride: 16,
        data: bgra(3, 2, 16),
    };
    let events = run_receiver(receiver("A (1)"), vec![step], |_, _| {});
    let got = frames(&events);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].width, got[0].height), (3, 2));
    assert_eq!(got[0].data, bgra(3, 2, 12));
    assert_eq!(fake().videos_freed, 1);
}

#[test]
fn a_stride_shorter_than_a_row_is_padded_not_overread() {
    let _s = serial();
    // Three pixels a row but rows 8 bytes apart: the buffer is all NDI gives
    // (yres * stride), so reading a full row from the last line would run past
    // it, which Miri reports.
    let step = Step::Video {
        width: 3,
        height: 2,
        stride: 8,
        data: (1..=16).collect(),
    };
    let events = run_receiver(receiver("A (1)"), vec![step], |_, _| {});
    let got = frames(&events);
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].data,
        [1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0]
    );
    assert_eq!(fake().videos_freed, 1);
}

#[test]
fn every_captured_frame_is_freed_once_before_the_next_capture() {
    let _s = serial();
    // The fake panics on a second capture while a frame is held, on a free of
    // a frame that is not held, and on destroying the receiver holding one.
    let script = vec![
        video(2, 2),
        Step::Metadata,
        Step::Audio {
            rate: 48000,
            channels: 2,
            samples: 2,
            ints: vec![1, 2, 3, 4],
        },
        Step::Error,
        video(2, 2),
        Step::Nothing,
        Step::Metadata,
    ];
    run_receiver(receiver("A (1)"), script, |c, e| {
        if matches!(e, ReceiverEvent::VideoFrame(_)) {
            c.frame_shown();
        }
    });
    let f = fake();
    assert_eq!(
        (f.videos_freed, f.audios_freed, f.metadata_freed),
        (2, 1, 2)
    );
    assert_eq!(f.held, None);
    assert_eq!(f.recvs_destroyed, 1);
}

#[test]
fn a_frame_waiting_to_be_drawn_drops_newer_ones() {
    let _s = serial();
    // Nobody calls frame_shown: only the first of three frames is sent.
    let events = run_receiver(
        receiver("A (1)"),
        vec![video(4, 4), video(4, 4), video(4, 4)],
        |_, _| {},
    );
    assert_eq!(frames(&events).len(), 1);
    assert_eq!(fake().videos_freed, 3);
}

#[test]
fn each_frame_shown_lets_the_next_through() {
    let _s = serial();
    let events = run_receiver(
        receiver("A (1)"),
        vec![video(4, 4), video(4, 4), video(4, 4)],
        |controls, event| {
            if let ReceiverEvent::VideoFrame(_) = event {
                controls.frame_shown();
            }
        },
    );
    assert_eq!(frames(&events).len(), 3);
    assert_eq!(fake().videos_freed, 3);
}

#[test]
fn invalid_frames_are_skipped_and_freed() {
    let _s = serial();
    let script = vec![
        Step::Video {
            width: 4,
            height: 4,
            stride: 16,
            data: vec![],
        },
        Step::Video {
            width: 0,
            height: 4,
            stride: 16,
            data: bgra(4, 4, 16),
        },
        Step::Video {
            width: 4,
            height: 4,
            stride: 0,
            data: bgra(4, 4, 16),
        },
    ];
    let events = run_receiver(receiver("A (1)"), script, |_, _| {});
    assert!(frames(&events).is_empty());
    assert_eq!(fake().videos_freed, 3);
}

#[test]
fn frames_are_scaled_to_the_viewer_keeping_aspect_ratio() {
    let _s = serial();
    let r = receiver("A (1)");
    r.controls().set_target_size(8, 8);
    r.controls().set_scaling_mode(0);
    let events = run_receiver(r, vec![video(16, 9)], |_, _| {});
    let got = frames(&events);
    assert_eq!((got[0].width, got[0].height), (8, 4));
    assert_eq!(got[0].data.len(), 8 * 4 * 4);
}

#[test]
fn the_fps_limit_drops_frames_that_come_too_soon() {
    let _s = serial();
    let r = receiver("A (1)");
    r.controls().set_fps_limit(10); // one frame per 100 ms
    let script = vec![
        Step::Sleep(110),
        video(2, 2),
        video(2, 2), // too soon
        Step::Sleep(110),
        video(2, 2),
    ];
    let events = run_receiver(r, script, |controls, event| {
        if let ReceiverEvent::VideoFrame(_) = event {
            controls.frame_shown();
        }
    });
    assert_eq!(frames(&events).len(), 2);
    assert_eq!(fake().videos_freed, 3);
}

#[test]
fn a_lost_connection_is_reported_and_the_loop_goes_on() {
    let _s = serial();
    let events = run_receiver(
        receiver("A (1)"),
        vec![Step::Error, Step::Metadata, Step::Nothing, video(2, 2)],
        |_, _| {},
    );
    assert_eq!(events[0], ReceiverEvent::ConnectionStateChanged(true));
    assert_eq!(events[1], ReceiverEvent::ConnectionStateChanged(false));
    assert!(matches!(events[2], ReceiverEvent::VideoFrame(_)));
    assert_eq!(fake().metadata_freed, 1);
}

/// The outputs opened, as (rate, channels), and every write.
type Played = (Vec<(i32, i32)>, Vec<Vec<i16>>);

#[derive(Clone, Default)]
struct Output(Arc<Mutex<Played>>);

impl Output {
    fn install(&self, supported: bool) {
        let shared = self.clone();
        OUTPUT.with(|o| {
            *o.borrow_mut() = Some(Box::new(move |rate, channels| {
                shared.0.lock().unwrap().0.push((rate, channels));
                supported.then(|| Box::new(shared.clone()) as Box<dyn AudioOutput>)
            }))
        });
    }
}

impl AudioOutput for Output {
    fn write(&mut self, interleaved: &[i16]) {
        self.0.lock().unwrap().1.push(interleaved.to_vec());
    }
}

fn audio(channels: i32, samples: i32) -> Step {
    Step::Audio {
        rate: 48000,
        channels,
        samples,
        ints: vec![0; (channels * samples) as usize],
    }
}

#[test]
fn audio_opens_one_stereo_output_and_plays_the_first_two_channels() {
    let _s = serial();
    let output = Output::default();
    output.install(true);
    run_receiver(receiver("A (1)"), vec![audio(4, 3), audio(4, 2)], |_, _| {});
    let (opened, written) = output.0.lock().unwrap().clone();
    assert_eq!(opened, vec![(48000, 2)]);
    assert_eq!(
        written,
        vec![vec![0, 1, 100, 101, 200, 201], vec![0, 1, 100, 101]]
    );
    assert_eq!(fake().reference_levels_16s, vec![20, 20]);
    assert_eq!(fake().audios_freed, 2);
}

#[test]
fn mono_audio_plays_as_it_comes() {
    let _s = serial();
    let output = Output::default();
    output.install(true);
    run_receiver(receiver("A (1)"), vec![audio(1, 3)], |_, _| {});
    let (opened, written) = output.0.lock().unwrap().clone();
    assert_eq!(opened, vec![(48000, 1)]);
    assert_eq!(written, vec![vec![0, 100, 200]]);
}

#[test]
fn an_unsupported_output_is_tried_again_on_the_next_frame() {
    let _s = serial();
    let output = Output::default();
    output.install(false);
    run_receiver(receiver("A (1)"), vec![audio(2, 2), audio(2, 2)], |_, _| {});
    let (opened, written) = output.0.lock().unwrap().clone();
    assert_eq!(opened.len(), 2);
    assert!(written.is_empty());
    assert_eq!(fake().audios_freed, 2);
}

#[test]
fn muted_audio_is_not_played_but_is_freed() {
    let _s = serial();
    let output = Output::default();
    output.install(true);
    let r = receiver("A (1)");
    r.controls().set_muted(true);
    run_receiver(r, vec![audio(2, 2), audio(0, 2)], |_, _| {});
    let (opened, written) = output.0.lock().unwrap().clone();
    assert!(opened.is_empty() && written.is_empty());
    assert_eq!(fake().audios_freed, 2);
}

#[derive(Clone, Default)]
struct Meter(Arc<Mutex<Vec<String>>>);

impl LoudnessMeter for Meter {
    fn configure(&mut self, sample_rate: i32, channels: i32) {
        self.0
            .lock()
            .unwrap()
            .push(format!("configure {sample_rate} {channels}"));
    }
    fn reset(&mut self) {
        self.0.lock().unwrap().push("reset".into());
    }
    fn add_interleaved(&mut self, data: &[f32], samples: usize) {
        self.0
            .lock()
            .unwrap()
            .push(format!("add {samples} {data:?}"));
    }
    fn momentary(&self) -> f64 {
        -23.0
    }
    fn short_term(&self) -> f64 {
        -24.0
    }
    fn integrated(&self) -> f64 {
        -25.0
    }
}

#[test]
fn loudness_measures_the_servers_integers_and_reports_ten_times_a_second() {
    let _s = serial();
    let meter = Meter::default();
    let mut r = receiver("A (1)");
    r.set_loudness_meter(Box::new(meter.clone()));
    r.controls().set_muted(true);
    r.controls().set_loudness(true);
    r.controls().reset_loudness();
    let ints = vec![i32::MIN, 1 << 30, 0, -(1 << 29)];
    let step = Step::Audio {
        rate: 48000,
        channels: 2,
        samples: 2,
        ints,
    };
    let script = vec![step.clone(), Step::Sleep(120), step.clone(), step];
    let events = run_receiver(r, script, |_, _| {});

    let calls = meter.0.lock().unwrap().clone();
    assert_eq!(calls[0], "reset");
    assert_eq!(calls[1], "configure 48000 2");
    assert_eq!(calls[2], "add 2 [-1.0, 0.5, 0.0, -0.25]");
    assert_eq!(calls.iter().filter(|c| *c == "reset").count(), 1);
    assert_eq!(calls.iter().filter(|c| c.starts_with("add")).count(), 3);

    // The first frame is within 100 ms of the start; the second, after the
    // pause, reports; the third is too soon again.
    let reports: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, ReceiverEvent::Loudness { .. }))
        .collect();
    assert_eq!(
        reports,
        vec![&ReceiverEvent::Loudness {
            momentary: -23.0,
            short_term: -24.0,
            integrated: -25.0
        }]
    );
}

#[test]
fn spawned_receivers_stop_when_asked() {
    let _s = serial();
    let r = receiver("A (1)");
    let handle = r.spawn().unwrap();
    // The fake returns no frames; the loop idles until stopped.
    std::thread::sleep(Duration::from_millis(20));
    handle.controls().request_stop();
    let start = Instant::now();
    let events: Vec<_> = handle.events().iter().collect();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(events.last(), Some(&ReceiverEvent::Finished));
    handle.stop();
    assert_eq!(fake().recvs_destroyed, 1);
}
