use super::*;
use crate::media::mock::MockMedia;
use crate::media::AudioDecodeEvent;
use crate::services::mock::Mocks;
use crate::services::{OgrafManifest, TemplateData};
use std::sync::Mutex;

struct Rig {
    mocks: Mocks,
    media: MockMedia,
    dir: tempfile::TempDir,
    panel: PreviewPanel,
}

/// A panel with one server whose media and template paths are a temp folder.
fn rig(settings: &[(&str, &str)]) -> Rig {
    let mocks = Mocks::default();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    mocks.devices.add("Main", 2, true);
    mocks.devices.update("Main", |d| {
        d.model.media_path = root.clone();
        d.model.template_path = root.clone();
        d.model.channel_formats = "1080i5000, 720p5000".to_string();
    });
    mocks
        .library
        .formats
        .lock()
        .unwrap()
        .insert("720p5000".to_string(), (1280, 720));
    for (key, value) in settings {
        mocks.settings.set(key, value);
    }
    let media = MockMedia::new();
    let panel = PreviewPanel::new(mocks.services(), Arc::new(media.clone()));
    Rig {
        mocks,
        media,
        dir,
        panel,
    }
}

fn item(kind: &str, name: &str) -> Option<LibraryItem> {
    Some(LibraryItem {
        name: name.to_string(),
        kind: kind.to_string(),
        device_name: "Main".to_string(),
    })
}

fn png_base64() -> String {
    use base64::Engine;
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([1, 2, 3, 255]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn add_thumbnail(rig: &Rig, name: &str) {
    rig.mocks
        .library
        .thumbnails
        .lock()
        .unwrap()
        .insert((name.to_string(), "Main".to_string()), png_base64());
}

fn write(rig: &Rig, name: &str, bytes: &[u8]) -> PathBuf {
    let path = rig.dir.path().join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

#[derive(Default)]
struct ViewLog {
    loaded: Vec<PathBuf>,
    cleared: usize,
    scripts: Vec<String>,
    visible: bool,
    finished: Vec<bool>,
}

struct MockView(Arc<Mutex<ViewLog>>);

impl TemplateView for MockView {
    fn load_file(&mut self, path: &Path) {
        self.0.lock().unwrap().loaded.push(path.to_path_buf());
    }
    fn clear(&mut self) {
        self.0.lock().unwrap().cleared += 1;
    }
    fn run_script(&mut self, script: &str) {
        self.0.lock().unwrap().scripts.push(script.to_string());
    }
    fn set_visible(&mut self, visible: bool) {
        self.0.lock().unwrap().visible = visible;
    }
    fn set_bounds(&mut self, _rect: egui::Rect) {}
    fn poll_load_finished(&mut self) -> Vec<bool> {
        std::mem::take(&mut self.0.lock().unwrap().finished)
    }
}

fn with_view(rig: &mut Rig) -> Arc<Mutex<ViewLog>> {
    let log = Arc::new(Mutex::new(ViewLog::default()));
    rig.panel.set_template_view(Box::new(MockView(log.clone())));
    log
}

struct Command {
    channel: i32,
    template: Option<TemplateData>,
}

impl SelectedCommand for Command {
    fn channel(&self) -> i32 {
        self.channel
    }
    fn template(&self) -> Option<TemplateData> {
        self.template.clone()
    }
}

fn template_command(name: &str, fields: &[(&str, &str)]) -> Arc<dyn SelectedCommand> {
    Arc::new(Command {
        channel: 2,
        template: Some(TemplateData {
            template_name: name.to_string(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            send_as_json: true,
            ..TemplateData::default()
        }),
    })
}

const MODERN: &[(&str, &str)] = &[("PreviewLegacyMode", "false")];

// ---- settings ---------------------------------------------------------------

#[test]
fn legacy_mode_is_the_default_and_a_safe_start_forces_it() {
    let rig = rig(&[]);
    let mut services = rig.mocks.services();
    assert!(legacy_mode(&services));
    assert!(!show_stills_from_file(&services));
    assert!(!show_movies(&services));
    assert!(!auto_play_video(&services));
    assert!(!show_audio_meters(&services));
    assert!(!show_templates(&services));
    assert!(!ograf_enabled(&services));

    rig.mocks.settings.set("PreviewLegacyMode", "false");
    assert!(!legacy_mode(&services));
    rig.mocks.settings.set("PreviewLegacyMode", "TRUE");
    assert!(!legacy_mode(&services), "only the exact word counts");
    rig.mocks.settings.set("PreviewLegacyMode", "false");
    services.safe_start = true;
    assert!(legacy_mode(&services));
}

// ---- legacy -------------------------------------------------------------------

#[test]
fn legacy_shows_the_thumbnail_and_opens_nothing() {
    let mut rig = rig(&[("PreviewShowMovies", "true"), ("PreviewTemplates", "true")]);
    add_thumbnail(&rig, "AMB");
    write(&rig, "AMB.mp4", b"x");

    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    assert!(
        rig.panel.selection_pending(),
        "nothing is opened until the panel is drawn"
    );
    assert!(rig.panel.content().image().is_none());
    rig.panel.show();
    let image = rig.panel.content().image().unwrap();
    assert_eq!((image.width, image.height), (4, 2));
    assert!(!rig.panel.transport_visible());
    assert!(!rig.media.file.lock().unwrap().open);

    // Anything but a still or a movie clears the box.
    rig.panel.library_item_selected(item("TEMPLATE", "lower"));
    rig.panel.show();
    assert!(rig.panel.content().image().is_none());
    assert_eq!(rig.panel.content().placeholder(), "");

    // No thumbnail: an empty box.
    rig.panel.library_item_selected(item("STILL", "none"));
    rig.panel.show();
    assert!(rig.panel.content().image().is_none());
}

// difference: preview/selection-opened-when-panel-next-drawn
#[test]
fn a_selection_opens_when_the_panel_is_next_drawn() {
    let mut rig = rig(&[]);
    add_thumbnail(&rig, "AMB");
    rig.panel.library_item_selected(item("STILL", "AMB"));
    assert!(rig.panel.selection_pending());
    assert!(rig.panel.content().image().is_none(), "nothing opened yet");
    rig.panel.show();
    assert!(!rig.panel.selection_pending());
    assert!(rig.panel.content().image().is_some());
}

#[test]
fn no_selection_clears_nothing_and_opens_nothing() {
    let mut rig = rig(&[]);
    add_thumbnail(&rig, "AMB");
    rig.panel.library_item_selected(item("STILL", "AMB"));
    rig.panel.show();
    rig.panel.library_item_selected(None);
    assert!(!rig.panel.selection_pending());
    rig.panel.show();
    // As the original: the last picture stays when the selection goes away.
    assert!(rig.panel.content().image().is_some());
    // And a target change with nothing selected does nothing.
    rig.panel.target_changed("other");
    assert!(!rig.panel.selection_pending());
}

// ---- stills -------------------------------------------------------------------

#[test]
fn a_still_is_read_from_its_file_only_when_that_is_switched_on() {
    let mut rig = rig(MODERN);
    add_thumbnail(&rig, "logo");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 255]))
        .save(rig.dir.path().join("logo.png"))
        .unwrap();

    rig.panel.library_item_selected(item("STILL", "logo"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().image().unwrap().width,
        4,
        "the thumbnail"
    );

    rig.mocks.settings.set("PreviewShowStills", "true");
    rig.panel.library_item_selected(item("STILL", "logo"));
    rig.panel.show();
    assert_eq!(rig.panel.content().image().unwrap().width, 8, "the file");

    // A file that is not there falls back to the thumbnail.
    add_thumbnail(&rig, "other");
    rig.panel.target_changed("other");
    rig.panel.show();
    assert_eq!(rig.panel.content().image().unwrap().width, 4);
}

// ---- movies -------------------------------------------------------------------

#[test]
fn a_movie_opens_paused_with_its_transport_bar() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
    ]);
    let path = write(&rig, "AMB.mp4", b"x");
    *rig.media.next_file_duration.lock().unwrap() = 125_000;

    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    assert!(rig.panel.transport_visible());
    assert!(!rig.panel.showing_pause());
    {
        let file = rig.media.file.lock().unwrap();
        assert!(file.open);
        assert_eq!(file.path, std::path::absolute(&path).unwrap());
        assert_eq!(file.state, PlaybackState::Paused);
    }
    assert_eq!(rig.panel.time_label(), "0:00 / 0:00");

    rig.media.file_event(PlayerEvent::Duration(125_000));
    rig.media.file_event(PlayerEvent::Position(61_500));
    rig.media.file_event(PlayerEvent::Frame(Arc::new(Frame {
        width: 16,
        height: 9,
        rgba: vec![0; 16 * 9 * 4],
    })));
    assert!(rig.panel.tick(0));
    assert_eq!(rig.panel.seek(), (125_000, 61_500));
    assert_eq!(rig.panel.time_label(), "1:01 / 2:05");
    assert_eq!(rig.panel.content().image().unwrap().width, 16);

    rig.panel.play_pause();
    assert!(rig.panel.showing_pause());
    assert_eq!(rig.media.file.lock().unwrap().state, PlaybackState::Playing);
    rig.panel.play_pause();
    assert!(!rig.panel.showing_pause());
    assert_eq!(rig.media.file.lock().unwrap().state, PlaybackState::Paused);

    rig.panel.play_pause();
    rig.panel.stop_playback();
    assert!(!rig.panel.showing_pause());
    assert_eq!(rig.media.file.lock().unwrap().state, PlaybackState::Stopped);
    assert_eq!(rig.media.file.lock().unwrap().position, 0);

    // Selecting something else closes the clip at once, drawn or not.
    rig.panel.library_item_selected(item("STILL", "x"));
    assert!(!rig.media.file.lock().unwrap().open);
    assert!(!rig.panel.transport_visible());
    assert_eq!(rig.panel.seek(), (0, 0));
    assert_eq!(rig.panel.time_label(), "0:00 / 0:00");
}

#[test]
fn auto_play_starts_the_clip() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
        ("PreviewAutoPlayVideo", "true"),
    ]);
    write(&rig, "AMB.mov", b"x");
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    assert!(rig.panel.showing_pause());
    assert_eq!(rig.media.file.lock().unwrap().state, PlaybackState::Playing);
}

#[test]
fn a_movie_that_is_not_on_this_machine_says_so_unless_a_thumbnail_shows() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
    ]);
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "\"AMB\" was not found on this machine.\n\nSet this server's Media path in Settings \u{2192} Servers to a \
         folder this computer can reach."
    );
    assert!(!rig.panel.transport_visible());

    add_thumbnail(&rig, "AMB");
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    assert_eq!(rig.panel.content().placeholder(), "");
    assert!(rig.panel.content().image().is_some());

    // Movies switched off: the thumbnail only, and no message.
    rig.mocks.settings.set("PreviewShowMovies", "false");
    rig.panel.library_item_selected(item("MOVIE", "missing"));
    rig.panel.show();
    assert_eq!(rig.panel.content().placeholder(), "");
}

#[test]
fn a_clip_the_backend_cannot_open_is_named_in_its_own_words() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
        ("PreviewAudioMeters", "true"),
    ]);
    write(&rig, "bad.mp4", b"x");
    rig.panel.library_item_selected(item("MOVIE", "bad"));
    rig.panel.show();
    rig.media
        .file_event(PlayerEvent::Error("moov atom not found".into()));
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::InvalidMedia));
    rig.panel.tick(0);
    assert_eq!(
        rig.panel.content().placeholder(),
        "This clip could not be opened for preview.\n\nmoov atom not found"
    );
    assert_eq!(rig.media.audio.lock().unwrap().started, 0);
}

// ---- meters -------------------------------------------------------------------

fn buffer(start_ms: i64, level: f32) -> AudioDecodeEvent {
    AudioDecodeEvent::Buffer {
        start_ms,
        sample_rate: 48000,
        channels: 2,
        samples: vec![level; 2 * 960],
    }
}

#[test]
fn meters_wait_for_the_player_to_say_the_file_has_audio() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
        ("PreviewAudioMeters", "true"),
    ]);
    write(&rig, "AMB.mp4", b"x");

    // A video-only file: the decoder is never started.
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    assert_eq!(
        rig.media.audio.lock().unwrap().started,
        0,
        "not before the player has loaded it"
    );
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::LoadingMedia));
    rig.panel.tick(0);
    assert_eq!(rig.media.audio.lock().unwrap().started, 0);
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::LoadedMedia));
    rig.panel.tick(0);
    assert_eq!(
        rig.media.audio.lock().unwrap().started,
        0,
        "the file has no audio track"
    );

    // With audio: analysed once loaded, and the meters follow the position.
    *rig.media.next_file_has_audio.lock().unwrap() = true;
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::LoadedMedia));
    rig.panel.tick(0);
    assert_eq!(rig.media.audio.lock().unwrap().started, 1);
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::BufferedMedia));
    rig.panel.tick(1);
    assert_eq!(rig.media.audio.lock().unwrap().started, 1, "once per load");

    rig.media.audio_event(buffer(0, 1.0));
    rig.media.audio_event(buffer(20, 0.1));
    rig.panel.tick(100);
    assert_eq!(rig.panel.content().audio_levels().len(), 2);
    assert!(
        rig.panel.content().audio_levels()[0].abs() < 1e-9,
        "paused: the level at that frame"
    );

    // Paused holds the level at the position.
    rig.media.file_event(PlayerEvent::Position(20));
    rig.panel.tick(200);
    assert!((rig.panel.content().audio_levels()[0] + 20.0).abs() < 0.01);

    // Playing: peaks at once, falls 1.6 dB a redraw.
    rig.panel.play_pause();
    rig.media.file_event(PlayerEvent::Position(0));
    rig.panel.tick(300);
    assert!(rig.panel.content().audio_levels()[0].abs() < 1e-9);
    rig.media.file_event(PlayerEvent::Position(20));
    rig.panel.tick(340);
    assert!((rig.panel.content().audio_levels()[0] + 1.6).abs() < 1e-9);
    rig.panel.tick(350);
    assert!(
        (rig.panel.content().audio_levels()[0] + 1.6).abs() < 1e-9,
        "not before 40 ms have passed"
    );

    // Scrubbing moves the meters too.
    rig.panel.slider_pressed();
    rig.panel.slider_moved(0);
    assert!(rig.panel.content().audio_levels()[0].abs() < 1e-9);
    assert_eq!(rig.panel.time_label(), "0:00 / 0:00");
    rig.media.file_event(PlayerEvent::Position(20));
    rig.panel.tick(351);
    assert_eq!(
        rig.panel.seek().1,
        0,
        "the slider is not moved while it is held"
    );
    rig.panel.slider_released();
    assert_eq!(rig.media.file.lock().unwrap().position, 0);

    // A position not decoded yet shows no meters rather than silence.
    rig.media.file_event(PlayerEvent::Position(5_000));
    rig.panel.tick(400);
    assert!(rig.panel.content().audio_levels().is_empty());

    // Stop takes them away.
    rig.media.file_event(PlayerEvent::Position(0));
    rig.panel.tick(440);
    assert!(!rig.panel.content().audio_levels().is_empty());
    rig.panel.stop_playback();
    assert!(rig.panel.content().audio_levels().is_empty());
}

#[test]
fn a_decode_that_finds_no_audio_takes_the_meters_away() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
        ("PreviewAudioMeters", "true"),
    ]);
    write(&rig, "AMB.mp4", b"x");
    *rig.media.next_file_has_audio.lock().unwrap() = true;
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::LoadedMedia));
    rig.panel.tick(0);
    rig.media.audio_event(AudioDecodeEvent::Finished);
    rig.panel.tick(40);
    assert!(rig.panel.content().audio_levels().is_empty());
    assert!(rig.panel.meter_levels().is_empty());
}

#[test]
fn meters_switched_off_never_start_the_decoder() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewShowMovies", "true"),
    ]);
    write(&rig, "AMB.mp4", b"x");
    *rig.media.next_file_has_audio.lock().unwrap() = true;
    rig.panel.library_item_selected(item("MOVIE", "AMB"));
    rig.panel.show();
    rig.media
        .file_event(PlayerEvent::Status(MediaStatus::LoadedMedia));
    rig.panel.tick(0);
    assert_eq!(rig.media.audio.lock().unwrap().started, 0);
}

// ---- templates ----------------------------------------------------------------

const TEMPLATES: &[(&str, &str)] = &[("PreviewLegacyMode", "false"), ("PreviewTemplates", "true")];

#[test]
fn templates_switched_off_show_nothing() {
    let mut rig = rig(MODERN);
    let view = with_view(&mut rig);
    write(&rig, "lower.html", b"<html></html>");
    rig.panel.library_item_selected(item("TEMPLATE", "lower"));
    rig.panel.show();
    assert!(view.lock().unwrap().loaded.is_empty());
    assert_eq!(rig.panel.content().placeholder(), "");
}

// difference: preview/web-view-system-s-wry-not
#[test]
fn without_a_web_view_the_panel_says_so_plainly() {
    let mut rig = rig(TEMPLATES);
    assert!(!rig.panel.template_rendering_available());
    write(&rig, "lower.html", b"<html></html>");
    rig.panel.library_item_selected(item("TEMPLATE", "lower"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "Template preview needs the web view, and this client was built without it.\n\nEverything else in this \
         panel works as normal."
    );
    assert!(!rig.panel.template_bar_visible());
}

#[test]
fn without_the_webview2_runtime_the_panel_says_what_to_install() {
    // A build with the web view on a Windows machine without WebView2: the
    // shell reports it, and template and OGraf previews say what is missing.
    let mut rig = rig(TEMPLATES);
    rig.panel
        .set_template_view_unavailable(crate::preview::NO_WEBVIEW2_RUNTIME);
    assert!(!rig.panel.template_rendering_available());
    write(&rig, "lower.html", b"<html></html>");
    rig.panel.library_item_selected(item("TEMPLATE", "lower"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "Template preview needs the web view, and this computer has no Microsoft Edge WebView2 Runtime (install \
         it from Microsoft, then restart the client).\n\nEverything else in this panel works as normal."
    );
    assert!(!rig.panel.template_bar_visible());
}

#[test]
fn a_template_that_is_not_found_says_which_and_where_to_set_the_path() {
    let mut rig = rig(TEMPLATES);
    with_view(&mut rig);
    rig.panel.library_item_selected(item("TEMPLATE", "missing"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "Template \"missing\" was not found.\n\nSet this server's Template path in Settings \u{2192} Servers to the \
         folder holding the .html files."
    );
    rig.panel.library_item_selected(item("TEMPLATE", ""));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "This item has no template name yet."
    );
}

#[test]
fn buttons_pressed_before_the_page_has_loaded_run_in_order_once_it_has() {
    let mut rig = rig(TEMPLATES);
    let view = with_view(&mut rig);
    let path = write(
        &rig,
        "lower.html",
        b"<script>window.debugData = {'f0': 'Name', 'f1': 'Title'}</script>",
    );

    rig.panel.library_item_selected(item("TEMPLATE", "lower"));
    rig.panel.show();
    assert_eq!(view.lock().unwrap().loaded, vec![path]);
    assert!(view.lock().unwrap().visible);
    assert!(rig.panel.template_view_visible());
    assert!(rig.panel.template_bar_visible());

    rig.panel.template_view_resized(Vec2::new(320.0, 180.0));
    rig.panel.template_play();
    rig.panel.template_next();
    assert!(
        view.lock().unwrap().scripts.is_empty(),
        "the page has no functions yet"
    );

    view.lock().unwrap().finished.push(true);
    rig.panel.tick(0);
    let scripts = view.lock().unwrap().scripts.clone();
    assert_eq!(scripts.len(), 4);
    // First the fit: 1920x1080 into 320x180, as a library selection has no channel.
    assert!(
        scripts[0].contains("width: 1920px; height: 1080px;"),
        "{}",
        scripts[0]
    );
    assert!(
        scripts[0].contains("translate(0.00px, 0.00px) scale(0.16667)"),
        "{}",
        scripts[0]
    );
    // Then the data, as a string, then play, then next.
    assert_eq!(
        scripts[1],
        "try { if (window.update) window.update(\"{\\\"f0\\\":\\\"Name\\\",\\\"f1\\\":\\\"Title\\\"}\"); } catch (e) {}"
    );
    assert_eq!(
        scripts[2],
        "try { if (window.play) window.play(); } catch (e) {}"
    );
    assert_eq!(
        scripts[3],
        "try { if (window.next) window.next(); } catch (e) {}"
    );

    // Loaded now: straight through.
    rig.panel.template_stop();
    assert_eq!(
        view.lock().unwrap().scripts.last().unwrap(),
        "try { if (window.stop) window.stop(); } catch (e) {}"
    );
    rig.panel.template_update();
    assert!(view
        .lock()
        .unwrap()
        .scripts
        .last()
        .unwrap()
        .starts_with("try { if (window.update) window.update("));

    // A resize fits the page again.
    let before = view.lock().unwrap().scripts.len();
    rig.panel.template_view_resized(Vec2::new(640.0, 360.0));
    assert_eq!(view.lock().unwrap().scripts.len(), before + 1);
    rig.panel.template_view_resized(Vec2::new(640.0, 360.0));
    assert_eq!(view.lock().unwrap().scripts.len(), before + 1);

    // Selecting something else blanks the page and hides the view.
    let cleared = view.lock().unwrap().cleared;
    rig.panel.library_item_selected(item("STILL", "x"));
    assert_eq!(view.lock().unwrap().cleared, cleared + 1);
    assert!(!view.lock().unwrap().visible);
    assert!(!rig.panel.template_bar_visible());
    rig.panel.template_play();
    assert_eq!(
        view.lock().unwrap().scripts.len(),
        before + 1,
        "nothing runs against a hidden view"
    );
}

#[test]
fn a_rundown_item_previews_the_name_and_fields_on_its_command() {
    let mut rig = rig(TEMPLATES);
    let view = with_view(&mut rig);
    write(&rig, "dragged.html", b"x");
    let typed = write(&rig, "typed.html", b"window.debugData = {\"a\": 1}");

    let command = template_command("  typed ", &[("f0", "Anna"), ("f1", "Line\nTwo")]);
    rig.panel
        .rundown_item_selected(item("TEMPLATE", "dragged"), Some(&command));
    rig.panel.show();
    assert_eq!(view.lock().unwrap().loaded, vec![typed]);

    // The channel's format decides the design size: channel 2 is 720p.
    assert_eq!(rig.panel.template_design_size(), (1280, 720));
    assert_eq!(
        rig.panel.template_data_string(),
        crate::services::template_preview_data::data_string(
            &[
                ("f0".to_string(), "Anna".to_string()),
                ("f1".to_string(), "Line\nTwo".to_string())
            ],
            true,
            false,
            0
        )
    );

    // Stored data is sent as it is.
    let stored: Arc<dyn SelectedCommand> = Arc::new(Command {
        channel: 9,
        template: Some(TemplateData {
            template_name: "typed".into(),
            fields: vec![("f0".into(), "MyStoredSet".into())],
            use_stored_data: true,
            ..TemplateData::default()
        }),
    });
    rig.panel
        .rundown_item_selected(item("TEMPLATE", "dragged"), Some(&stored));
    assert_eq!(rig.panel.template_data_string(), "MyStoredSet");
    assert_eq!(
        rig.panel.template_design_size(),
        (1920, 1080),
        "a channel the server does not have"
    );

    // No fields: the template's own sample values.
    let bare = template_command("typed", &[]);
    rig.panel
        .rundown_item_selected(item("TEMPLATE", "dragged"), Some(&bare));
    assert_eq!(rig.panel.template_data_string(), "{\"a\":1}");

    // The item is deleted while it is still the one previewed.
    drop(bare);
    assert_eq!(rig.panel.template_design_size(), (1920, 1080));
    assert_eq!(rig.panel.template_data_string(), "{\"a\":1}");

    // A command that is not a template command falls back to the model's name.
    let other: Arc<dyn SelectedCommand> = Arc::new(Command {
        channel: 1,
        template: None,
    });
    rig.panel
        .rundown_item_selected(item("TEMPLATE", "dragged"), Some(&other));
    rig.panel.show();
    assert!(view
        .lock()
        .unwrap()
        .loaded
        .last()
        .unwrap()
        .ends_with("dragged.html"));
}

#[test]
fn a_template_with_no_debug_data_sends_no_update() {
    let mut rig = rig(TEMPLATES);
    let view = with_view(&mut rig);
    write(&rig, "plain.html", b"<html></html>");
    rig.panel.library_item_selected(item("TEMPLATE", "plain"));
    rig.panel.show();
    view.lock().unwrap().finished.push(true);
    rig.panel.tick(0);
    let before = view.lock().unwrap().scripts.len();
    rig.panel.template_update();
    // "{}" is an object, so the update still goes, with nothing in it.
    assert_eq!(
        view.lock().unwrap().scripts[before..],
        ["try { if (window.update) window.update(\"{}\"); } catch (e) {}".to_string()]
    );
}

// ---- OGraf --------------------------------------------------------------------

#[test]
fn an_ograf_graphic_wins_over_a_template_and_gets_its_own_calls() {
    let mut rig = rig(&[
        ("PreviewLegacyMode", "false"),
        ("PreviewTemplates", "true"),
        ("OgrafEnabled", "true"),
    ]);
    let view = with_view(&mut rig);
    let root = rig.dir.path().to_string_lossy().into_owned();
    write(&rig, "bug.html", b"x");
    let manifest_path = write(&rig, "bug/bug.ograf.json", b"{}");
    let manifest_text = manifest_path.to_string_lossy().into_owned();
    rig.mocks
        .ograf
        .manifests
        .lock()
        .unwrap()
        .insert((root.clone(), "bug".to_string()), manifest_text.clone());
    rig.mocks.ograf.parsed.lock().unwrap().insert(
        manifest_text.clone(),
        OgrafManifest {
            valid: true,
            error: String::new(),
            main: "graphic.mjs".to_string(),
            step_count: 3,
            default_data_json: "{\"name\":\"\"}".to_string(),
        },
    );

    rig.panel.library_item_selected(item("TEMPLATE", "bug"));
    rig.panel.show();
    let host = rig.dir.path().join("bug").join(OGRAF_HOST_FILE);
    assert_eq!(view.lock().unwrap().loaded, vec![host.clone()]);
    assert!(rig.panel.showing_ograf());
    assert_eq!(rig.panel.ograf_step_count(), 3);
    let page = std::fs::read_to_string(&host).unwrap();
    assert!(page.starts_with("<!doctype html><html><head><meta charset=\"utf-8\">"));
    assert!(page.contains("const DEFAULT_DATA = {\"name\":\"\"};\n"));
    assert!(page.contains("  const module = await import('./graphic.mjs');\n"));
    assert!(page.ends_with("</script></body></html>\n"));

    view.lock().unwrap().finished.push(true);
    rig.panel.tick(0);
    assert!(
        view.lock().unwrap().scripts.is_empty(),
        "an OGraf page is not fitted"
    );
    rig.panel.template_play();
    rig.panel.template_next();
    rig.panel.template_update();
    rig.panel.template_stop();
    assert_eq!(
        view.lock().unwrap().scripts,
        [
            "if (window.ografPlay) window.ografPlay(0);",
            "if (window.ografNext) window.ografNext();",
            "if (window.ografUpdate) window.ografUpdate();",
            "if (window.ografStop) window.ografStop();",
        ]
    );

    // A manifest that does not parse says why.
    rig.mocks.ograf.parsed.lock().unwrap().insert(
        manifest_text.clone(),
        OgrafManifest {
            valid: false,
            error: "\"main\" is missing".to_string(),
            ..OgrafManifest::default()
        },
    );
    rig.panel.library_item_selected(item("TEMPLATE", "bug"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "This OGraf graphic could not be loaded:\n\n\"main\" is missing"
    );
    assert!(!rig.panel.showing_ograf());

    // One that cannot be read at all.
    rig.mocks.ograf.parsed.lock().unwrap().clear();
    rig.panel.library_item_selected(item("TEMPLATE", "bug"));
    rig.panel.show();
    assert_eq!(
        rig.panel.content().placeholder(),
        "This OGraf graphic could not be loaded:\n\nthe manifest could not be read"
    );

    // OGraf switched off: no manifest is looked for, the template loads.
    rig.mocks.settings.set("OgrafEnabled", "false");
    rig.panel.library_item_selected(item("TEMPLATE", "bug"));
    rig.panel.show();
    assert!(view
        .lock()
        .unwrap()
        .loaded
        .last()
        .unwrap()
        .ends_with("bug.html"));
}

#[test]
fn collapsing_is_remembered() {
    let mut rig = rig(&[]);
    assert_eq!(rig.panel.height(), 188.0);
    rig.panel.toggle_expand_collapse();
    assert_eq!(rig.mocks.settings.get("PanelCollapsed_Preview"), "true");
    assert_eq!(rig.panel.height(), 25.0);
    assert!(PreviewPanel::new(rig.mocks.services(), Arc::new(rig.media.clone())).is_collapsed());
}
