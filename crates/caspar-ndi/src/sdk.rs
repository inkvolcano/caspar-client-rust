//! The parts of the NDI SDK the client uses, declared for Rust.
//!
//! The C++ client includes the SDK headers it vendors in `src/lib/ndi/include`
//! (NDI 6.3) and loads the runtime with `NDIlib_v5_load`, which hands back one
//! table of function pointers. These declarations follow those headers; their
//! sizes, field offsets, slot offsets, enum values and default values are
//! checked against the headers themselves by `oracle/ndi_layout_oracle.cpp`
//! (see `tests/layout.rs`).
//!
//! Only the slots the client calls are given their real signatures. Every
//! other slot is declared so that the ones after it sit where the runtime puts
//! them, and must not be called.

#![allow(missing_docs)]

use std::ffi::{c_char, c_void};
use std::ptr;

/// `NDIlib_send_timecode_synthesize`: the default timecode of every frame.
pub const TIMECODE_SYNTHESIZE: i64 = i64::MAX;

/// `NDILIB_REDIST_FOLDER`: the environment variable the NDI Runtime installer
/// sets to the folder it installed into.
pub const REDIST_FOLDER: &str = "NDI_RUNTIME_DIR_V6";

/// `NDILIB_LIBRARY_NAME` for this platform.
#[cfg(all(windows, target_pointer_width = "64"))]
pub const LIBRARY_NAME: &str = "Processing.NDI.Lib.x64.dll";
#[cfg(all(windows, not(target_pointer_width = "64")))]
pub const LIBRARY_NAME: &str = "Processing.NDI.Lib.x86.dll";
#[cfg(target_vendor = "apple")]
pub const LIBRARY_NAME: &str = "libndi.dylib";
#[cfg(not(any(windows, target_vendor = "apple")))]
pub const LIBRARY_NAME: &str = "libndi.so.6";

/// `NDIlib_frame_type_e`, as the plain integer the runtime returns. It is
/// kept an integer rather than a Rust enum because the runtime may return
/// values this list does not name (and does: status and source changes).
pub mod frame_type {
    pub const NONE: i32 = 0;
    pub const VIDEO: i32 = 1;
    pub const AUDIO: i32 = 2;
    pub const METADATA: i32 = 3;
    pub const ERROR: i32 = 4;
    pub const STATUS_CHANGE: i32 = 100;
    pub const SOURCE_CHANGE: i32 = 101;
}

/// `NDIlib_recv_bandwidth_e`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RecvBandwidth {
    MetadataOnly = -10,
    AudioOnly = 10,
    Lowest = 0,
    #[default]
    Highest = 100,
}

/// `NDIlib_recv_color_format_BGRX_BGRA`, the only colour format the client asks for.
pub const RECV_COLOR_FORMAT_BGRX_BGRA: i32 = 0;

const fn fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

pub const FOURCC_VIDEO_UYVY: u32 = fourcc(b'U', b'Y', b'V', b'Y');
pub const FOURCC_VIDEO_BGRA: u32 = fourcc(b'B', b'G', b'R', b'A');
pub const FOURCC_VIDEO_BGRX: u32 = fourcc(b'B', b'G', b'R', b'X');
pub const FOURCC_AUDIO_FLTP: u32 = fourcc(b'F', b'L', b'T', b'p');

/// `NDIlib_frame_format_type_progressive`.
pub const FRAME_FORMAT_PROGRESSIVE: i32 = 1;

pub type FindInstance = *mut c_void;
pub type RecvInstance = *mut c_void;

/// `NDIlib_source_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub p_ndi_name: *const c_char,
    pub p_url_address: *const c_char,
}

/// `NDIlib_find_create_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FindCreate {
    pub show_local_sources: bool,
    pub p_groups: *const c_char,
    pub p_extra_ips: *const c_char,
}

impl Default for FindCreate {
    /// What the SDK's C++ default constructor gives `NdiManager.cpp`'s
    /// `NDIlib_find_create_t findSettings;`.
    fn default() -> Self {
        Self {
            show_local_sources: true,
            p_groups: ptr::null(),
            p_extra_ips: ptr::null(),
        }
    }
}

/// `NDIlib_recv_create_v3_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RecvCreateV3 {
    pub source_to_connect_to: Source,
    pub color_format: i32,
    pub bandwidth: RecvBandwidth,
    pub allow_video_fields: bool,
    pub p_ndi_recv_name: *const c_char,
}

/// `NDIlib_video_frame_v2_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VideoFrameV2 {
    pub xres: i32,
    pub yres: i32,
    pub four_cc: u32,
    pub frame_rate_n: i32,
    pub frame_rate_d: i32,
    pub picture_aspect_ratio: f32,
    pub frame_format_type: i32,
    pub timecode: i64,
    pub p_data: *mut u8,
    /// `line_stride_in_bytes`, or `data_size_in_bytes` for compressed types.
    pub line_stride_in_bytes: i32,
    pub p_metadata: *const c_char,
    pub timestamp: i64,
}

impl Default for VideoFrameV2 {
    fn default() -> Self {
        Self {
            xres: 0,
            yres: 0,
            four_cc: FOURCC_VIDEO_UYVY,
            frame_rate_n: 30000,
            frame_rate_d: 1001,
            picture_aspect_ratio: 0.0,
            frame_format_type: FRAME_FORMAT_PROGRESSIVE,
            timecode: TIMECODE_SYNTHESIZE,
            p_data: ptr::null_mut(),
            line_stride_in_bytes: 0,
            p_metadata: ptr::null(),
            timestamp: 0,
        }
    }
}

/// `NDIlib_audio_frame_v3_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AudioFrameV3 {
    pub sample_rate: i32,
    pub no_channels: i32,
    pub no_samples: i32,
    pub timecode: i64,
    pub four_cc: u32,
    pub p_data: *mut u8,
    /// `channel_stride_in_bytes`, or `data_size_in_bytes` for compressed types.
    pub channel_stride_in_bytes: i32,
    pub p_metadata: *const c_char,
    pub timestamp: i64,
}

impl Default for AudioFrameV3 {
    fn default() -> Self {
        Self {
            sample_rate: 48000,
            no_channels: 2,
            no_samples: 0,
            timecode: TIMECODE_SYNTHESIZE,
            four_cc: FOURCC_AUDIO_FLTP,
            p_data: ptr::null_mut(),
            channel_stride_in_bytes: 0,
            p_metadata: ptr::null(),
            timestamp: 0,
        }
    }
}

/// `NDIlib_metadata_frame_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MetadataFrame {
    pub length: i32,
    pub timecode: i64,
    pub p_data: *mut c_char,
}

impl Default for MetadataFrame {
    fn default() -> Self {
        Self {
            length: 0,
            timecode: TIMECODE_SYNTHESIZE,
            p_data: ptr::null_mut(),
        }
    }
}

/// `NDIlib_audio_frame_interleaved_16s_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AudioFrameInterleaved16s {
    pub sample_rate: i32,
    pub no_channels: i32,
    pub no_samples: i32,
    pub timecode: i64,
    pub reference_level: i32,
    pub p_data: *mut i16,
}

/// `NDIlib_audio_frame_interleaved_32s_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AudioFrameInterleaved32s {
    pub sample_rate: i32,
    pub no_channels: i32,
    pub no_samples: i32,
    pub timecode: i64,
    pub reference_level: i32,
    pub p_data: *mut i32,
}

/// `NDIlib_v5` (the SDK's `NDIlib_v6_3`): the function table `NDIlib_v5_load`
/// returns. Each `union` in the header is one pointer-sized slot; the slot is
/// named after the union's first member, spelled as in the header.
///
/// `Default` is a table with every slot empty, for building fakes.
#[repr(C)]
#[derive(Default)]
#[allow(non_snake_case)]
pub struct NdiLibV5 {
    pub initialize: Option<unsafe extern "C" fn() -> bool>,
    pub destroy: Option<unsafe extern "C" fn()>,
    pub version: Option<unsafe extern "C" fn() -> *const c_char>,
    pub is_supported_CPU: Option<unsafe extern "C" fn()>,
    pub find_create: Option<unsafe extern "C" fn()>,
    pub find_create_v2: Option<unsafe extern "C" fn(*const FindCreate) -> FindInstance>,
    pub find_destroy: Option<unsafe extern "C" fn(FindInstance)>,
    pub find_get_sources: Option<unsafe extern "C" fn()>,
    pub send_create: Option<unsafe extern "C" fn()>,
    pub send_destroy: Option<unsafe extern "C" fn()>,
    pub send_send_video: Option<unsafe extern "C" fn()>,
    pub send_send_video_async: Option<unsafe extern "C" fn()>,
    pub send_send_audio: Option<unsafe extern "C" fn()>,
    pub send_send_metadata: Option<unsafe extern "C" fn()>,
    pub send_capture: Option<unsafe extern "C" fn()>,
    pub send_free_metadata: Option<unsafe extern "C" fn()>,
    pub send_get_tally: Option<unsafe extern "C" fn()>,
    pub send_get_no_connections: Option<unsafe extern "C" fn()>,
    pub send_clear_connection_metadata: Option<unsafe extern "C" fn()>,
    pub send_add_connection_metadata: Option<unsafe extern "C" fn()>,
    pub send_set_failover: Option<unsafe extern "C" fn()>,
    pub recv_create_v2: Option<unsafe extern "C" fn()>,
    pub recv_create: Option<unsafe extern "C" fn()>,
    pub recv_destroy: Option<unsafe extern "C" fn(RecvInstance)>,
    pub recv_capture: Option<unsafe extern "C" fn()>,
    pub recv_free_video: Option<unsafe extern "C" fn()>,
    pub recv_free_audio: Option<unsafe extern "C" fn()>,
    pub recv_free_metadata: Option<unsafe extern "C" fn(RecvInstance, *const MetadataFrame)>,
    pub recv_send_metadata: Option<unsafe extern "C" fn()>,
    pub recv_set_tally: Option<unsafe extern "C" fn()>,
    pub recv_get_performance: Option<unsafe extern "C" fn()>,
    pub recv_get_queue: Option<unsafe extern "C" fn()>,
    pub recv_clear_connection_metadata: Option<unsafe extern "C" fn()>,
    pub recv_add_connection_metadata: Option<unsafe extern "C" fn()>,
    pub recv_get_no_connections: Option<unsafe extern "C" fn()>,
    pub routing_create: Option<unsafe extern "C" fn()>,
    pub routing_destroy: Option<unsafe extern "C" fn()>,
    pub routing_change: Option<unsafe extern "C" fn()>,
    pub routing_clear: Option<unsafe extern "C" fn()>,
    pub util_send_send_audio_interleaved_16s: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_16s: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_16s: Option<unsafe extern "C" fn()>,
    pub find_wait_for_sources: Option<unsafe extern "C" fn(FindInstance, u32) -> bool>,
    pub find_get_current_sources:
        Option<unsafe extern "C" fn(FindInstance, *mut u32) -> *const Source>,
    pub util_audio_to_interleaved_32f: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_32f: Option<unsafe extern "C" fn()>,
    pub util_send_send_audio_interleaved_32f: Option<unsafe extern "C" fn()>,
    pub recv_free_video_v2: Option<unsafe extern "C" fn(RecvInstance, *const VideoFrameV2)>,
    pub recv_free_audio_v2: Option<unsafe extern "C" fn()>,
    pub recv_capture_v2: Option<unsafe extern "C" fn()>,
    pub send_send_video_v2: Option<unsafe extern "C" fn()>,
    pub send_send_video_async_v2: Option<unsafe extern "C" fn()>,
    pub send_send_audio_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_16s_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_16s_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_32f_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_32f_v2: Option<unsafe extern "C" fn()>,
    pub recv_free_string: Option<unsafe extern "C" fn()>,
    pub recv_ptz_is_supported: Option<unsafe extern "C" fn()>,
    pub recv_recording_is_supported: Option<unsafe extern "C" fn()>,
    pub recv_get_web_control: Option<unsafe extern "C" fn()>,
    pub recv_ptz_zoom: Option<unsafe extern "C" fn()>,
    pub recv_ptz_zoom_speed: Option<unsafe extern "C" fn()>,
    pub recv_ptz_pan_tilt: Option<unsafe extern "C" fn()>,
    pub recv_ptz_pan_tilt_speed: Option<unsafe extern "C" fn()>,
    pub recv_ptz_store_preset: Option<unsafe extern "C" fn()>,
    pub recv_ptz_recall_preset: Option<unsafe extern "C" fn()>,
    pub recv_ptz_auto_focus: Option<unsafe extern "C" fn()>,
    pub recv_ptz_focus: Option<unsafe extern "C" fn()>,
    pub recv_ptz_focus_speed: Option<unsafe extern "C" fn()>,
    pub recv_ptz_white_balance_auto: Option<unsafe extern "C" fn()>,
    pub recv_ptz_white_balance_indoor: Option<unsafe extern "C" fn()>,
    pub recv_ptz_white_balance_outdoor: Option<unsafe extern "C" fn()>,
    pub recv_ptz_white_balance_oneshot: Option<unsafe extern "C" fn()>,
    pub recv_ptz_white_balance_manual: Option<unsafe extern "C" fn()>,
    pub recv_ptz_exposure_auto: Option<unsafe extern "C" fn()>,
    pub recv_ptz_exposure_manual: Option<unsafe extern "C" fn()>,
    pub recv_recording_start: Option<unsafe extern "C" fn()>,
    pub recv_recording_stop: Option<unsafe extern "C" fn()>,
    pub recv_recording_set_audio_level: Option<unsafe extern "C" fn()>,
    pub recv_recording_is_recording: Option<unsafe extern "C" fn()>,
    pub recv_recording_get_filename: Option<unsafe extern "C" fn()>,
    pub recv_recording_get_error: Option<unsafe extern "C" fn()>,
    pub recv_recording_get_times: Option<unsafe extern "C" fn()>,
    pub recv_create_v3: Option<unsafe extern "C" fn(*const RecvCreateV3) -> RecvInstance>,
    pub recv_connect: Option<unsafe extern "C" fn()>,
    pub framesync_create: Option<unsafe extern "C" fn()>,
    pub framesync_destroy: Option<unsafe extern "C" fn()>,
    pub framesync_capture_audio: Option<unsafe extern "C" fn()>,
    pub framesync_free_audio: Option<unsafe extern "C" fn()>,
    pub framesync_capture_video: Option<unsafe extern "C" fn()>,
    pub framesync_free_video: Option<unsafe extern "C" fn()>,
    pub util_send_send_audio_interleaved_32s: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_32s_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_32s_v2: Option<unsafe extern "C" fn()>,
    pub send_get_source_name: Option<unsafe extern "C" fn()>,
    pub send_send_audio_v3: Option<unsafe extern "C" fn()>,
    pub util_V210_to_P216: Option<unsafe extern "C" fn()>,
    pub util_P216_to_V210: Option<unsafe extern "C" fn()>,
    pub routing_get_no_connections: Option<unsafe extern "C" fn()>,
    pub routing_get_source_name: Option<unsafe extern "C" fn()>,
    pub recv_capture_v3: Option<
        unsafe extern "C" fn(
            RecvInstance,
            *mut VideoFrameV2,
            *mut AudioFrameV3,
            *mut MetadataFrame,
            u32,
        ) -> i32,
    >,
    pub recv_free_audio_v3: Option<unsafe extern "C" fn(RecvInstance, *const AudioFrameV3)>,
    pub framesync_capture_audio_v2: Option<unsafe extern "C" fn()>,
    pub framesync_free_audio_v2: Option<unsafe extern "C" fn()>,
    pub framesync_audio_queue_depth: Option<unsafe extern "C" fn()>,
    pub recv_ptz_exposure_manual_v2: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_16s_v3:
        Option<unsafe extern "C" fn(*const AudioFrameV3, *mut AudioFrameInterleaved16s) -> bool>,
    pub util_audio_from_interleaved_16s_v3: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_32s_v3:
        Option<unsafe extern "C" fn(*const AudioFrameV3, *mut AudioFrameInterleaved32s) -> bool>,
    pub util_audio_from_interleaved_32s_v3: Option<unsafe extern "C" fn()>,
    pub util_audio_to_interleaved_32f_v3: Option<unsafe extern "C" fn()>,
    pub util_audio_from_interleaved_32f_v3: Option<unsafe extern "C" fn()>,
    pub recv_get_source_name: Option<unsafe extern "C" fn()>,
    pub recv_advertiser_create: Option<unsafe extern "C" fn()>,
    pub recv_advertiser_destroy: Option<unsafe extern "C" fn()>,
    pub recv_advertiser_add_receiver: Option<unsafe extern "C" fn()>,
    pub recv_advertiser_del_receiver: Option<unsafe extern "C" fn()>,
    pub recv_listener_create: Option<unsafe extern "C" fn()>,
    pub recv_listener_destroy: Option<unsafe extern "C" fn()>,
    pub recv_listener_is_connected: Option<unsafe extern "C" fn()>,
    pub recv_listener_get_server_url: Option<unsafe extern "C" fn()>,
    pub recv_listener_get_receivers: Option<unsafe extern "C" fn()>,
    pub recv_listener_wait_for_receivers: Option<unsafe extern "C" fn()>,
    pub send_advertiser_create: Option<unsafe extern "C" fn()>,
    pub send_advertiser_destroy: Option<unsafe extern "C" fn()>,
    pub send_advertiser_add_sender: Option<unsafe extern "C" fn()>,
    pub send_advertiser_del_sender: Option<unsafe extern "C" fn()>,
    pub send_listener_create: Option<unsafe extern "C" fn()>,
    pub send_listener_destroy: Option<unsafe extern "C" fn()>,
    pub send_listener_is_connected: Option<unsafe extern "C" fn()>,
    pub send_listener_get_server_url: Option<unsafe extern "C" fn()>,
    pub send_listener_get_senders: Option<unsafe extern "C" fn()>,
    pub send_listener_wait_for_senders: Option<unsafe extern "C" fn()>,
}
