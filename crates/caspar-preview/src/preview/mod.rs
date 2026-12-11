//! `Widgets/PreviewWidget`: the Preview panel.
//!
//! By default ("legacy mode") it shows the thumbnail the server made for
//! stills and movies and opens nothing. Each part of the newer preview is its
//! own setting, off until chosen: the real still, the clip in a player with a
//! transport bar and meters over the picture, and templates (CasparCG or
//! OGraf) rendered in a web view with Play / Next / Update / Stop.
//!
//! The Qt signals are calls here: the shell passes on the selection events
//! ([`library_item_selected`](PreviewPanel::library_item_selected),
//! [`rundown_item_selected`](PreviewPanel::rundown_item_selected),
//! [`target_changed`](PreviewPanel::target_changed)) and draws the panel with
//! [`ui`](PreviewPanel::ui), which also polls the player and the decoder.

pub mod audio_analyser;
pub mod content;
pub mod files;
pub mod template_view;

/// The end of the no-web-view message in a build without the `webview`
/// feature, as the original says without `CASPARCG_HAS_WEBENGINE`.
const BUILT_WITHOUT_WEB_VIEW: &str = "this client was built without it";

/// The end of the no-web-view message when Windows has no WebView2 Runtime.
pub const NO_WEBVIEW2_RUNTIME: &str =
    "this computer has no Microsoft Edge WebView2 Runtime (install it from Microsoft, then restart the client)";

/// The end of the no-web-view message when the system web view would not start.
pub const WEB_VIEW_FAILED: &str = "the system web view could not be started on this computer";

use self::audio_analyser::{AnalyserEvent, PreviewAudioAnalyser};
use self::content::PreviewContent;
use self::template_view::TemplateView;
use crate::media::{FilePlayer, Frame, MediaBackend, MediaStatus, PlaybackState, PlayerEvent};
use crate::services::audio_level_track::AudioLevelTrack;
use crate::services::template_preview_data as preview_data;
use crate::services::{
    global, is_panel_collapsed, now_ms, set_panel_collapsed, LibraryItem, SelectedCommand,
    Services, Settings,
};
use crate::widgets;
use caspar_common::panel_tabs::{self, TabBar};
use caspar_common::tool_tip::QtToolTip;
use egui::{Sense, Ui, Vec2};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

/// The panel's name for `PanelHelper`.
pub const PANEL_ID: &str = "Preview";

/// Meters redrawn 25 times a second.
pub const METER_INTERVAL_MS: i64 = 40;
/// How fast a meter is allowed to fall, per redraw. Peaks are taken instantly.
pub const METER_FALL_DB: f64 = 1.6;

const BAR_HEIGHT: f32 = 22.0;

fn config_is_true(settings: &dyn Settings, key: &str, value_when_unset: bool) -> bool {
    let value = settings.get(key);
    if value.is_empty() {
        value_when_unset
    } else {
        value == "true"
    }
}

/// The default. When this is on the panel shows the database thumbnail for
/// stills and movies and opens nothing. A safe start forces it.
pub fn legacy_mode(services: &Services) -> bool {
    services.safe_start || config_is_true(services.settings.as_ref(), "PreviewLegacyMode", true)
}

/// Whether stills are read from the media folder (`PreviewShowStills`).
pub fn show_stills_from_file(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "PreviewShowStills", false)
}

/// Whether movies are previewed (`PreviewShowMovies`).
pub fn show_movies(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "PreviewShowMovies", false)
}

/// Whether movies play when selected (`PreviewAutoPlayVideo`).
pub fn auto_play_video(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "PreviewAutoPlayVideo", false)
}

/// Whether audio meters are shown (`PreviewAudioMeters`).
pub fn show_audio_meters(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "PreviewAudioMeters", false)
}

/// Whether templates are previewed (`PreviewTemplates`).
pub fn show_templates(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "PreviewTemplates", false)
}

/// Whether OGraf is on (`OgrafEnabled`).
pub fn ograf_enabled(services: &Services) -> bool {
    config_is_true(services.settings.as_ref(), "OgrafEnabled", false)
}

/// The page that hosts an OGraf graphic (`ogrenderHostPage`): import the
/// module the manifest names, define it as a custom element, put it in the
/// page, and expose the actions for the panel to call.
pub fn ograf_host_page(main: &str, default_data_json: &str) -> String {
    let mut html = String::new();
    html += "<!doctype html><html><head><meta charset=\"utf-8\">";
    html += "<style>html,body{margin:0;padding:0;height:100%;background:#000;overflow:hidden}";
    html += "#err{color:#e88;font:12px sans-serif;padding:10px;white-space:pre-wrap}</style>";
    html += "</head><body><div id=\"err\" hidden></div><script type=\"module\">\n";

    html += &format!("const DEFAULT_DATA = {default_data_json};\n");
    html += "let element = null;\n";
    html += "let currentStep = undefined;\n";
    html += "function fail(e){const d=document.getElementById('err');d.hidden=false;";
    html += "d.textContent='This graphic did not load.\\n\\n'+(e && e.stack ? e.stack : e);}\n";

    html += "try {\n";
    html += &format!("  const module = await import('./{main}');\n");
    html += "  const Graphic = module.default;\n";
    html += "  if (!Graphic) throw new Error('The module has no default export.');\n";
    html += "  const tag = 'ograf-preview-graphic';\n";
    html += "  if (!customElements.get(tag)) customElements.define(tag, Graphic);\n";
    html += "  element = document.createElement(tag);\n";
    html += "  element.style.position='absolute'; element.style.inset='0';\n";
    html += "  document.body.appendChild(element);\n";
    html += "  await element.load({ data: DEFAULT_DATA, renderType: 'realtime',\n";
    html += "    renderCharacteristics: { resolution: { width: window.innerWidth, height: window.innerHeight },\n";
    html += "      frameRate: 50 } });\n";
    html += "} catch (e) { fail(e); }\n";

    html += "window.ografPlay = async (goto) => { try { const r = await element.playAction(\n";
    html += "  goto === undefined ? { delta: 1 } : { goto: goto });\n";
    html += "  currentStep = r && r.currentStep; } catch (e) { fail(e); } };\n";
    html += "window.ografNext = async () => { try { const r = await element.playAction({ delta: 1 });\n";
    html += "  currentStep = r && r.currentStep; } catch (e) { fail(e); } };\n";
    html += "window.ografUpdate = async (data) => { try { await element.updateAction(\n";
    html += "  { data: data || DEFAULT_DATA }); } catch (e) { fail(e); } };\n";
    html += "window.ografStop = async () => { try { await element.stopAction({});\n";
    html += "  currentStep = undefined; } catch (e) { fail(e); } };\n";
    html += "window.ografCustom = async (id) => { try { await element.customAction(\n";
    html += "  { id: id, payload: {} }); } catch (e) { fail(e); } };\n";

    html += "</script></body></html>\n";
    html
}

/// The name of the host page written beside an OGraf manifest. Fixed, so
/// previewing a hundred graphics leaves one file per folder.
pub const OGRAF_HOST_FILE: &str = ".casparcg-ograf-preview.html";

/// The time label with nothing loaded.
pub const TIME_LABEL_EMPTY: &str = "0:00 / 0:00";

/// The Preview panel: thumbnails, stills, movies and templates of the selected item (`PreviewWidget`).
pub struct PreviewPanel {
    services: Services,
    media: Arc<dyn MediaBackend>,
    collapsed: bool,

    image: Option<Arc<Frame>>,
    model: Option<LibraryItem>,
    selected_template_name: String,
    selected_template_command: Option<Weak<dyn SelectedCommand>>,

    content: PreviewContent,
    content_visible: bool,

    template_view: Option<Box<dyn TemplateView>>,
    /// Why there is no web view, in the words that end "needs the web view,
    /// and ...". The build has none unless the shell says otherwise.
    template_view_missing: String,
    template_view_visible: bool,
    template_view_size: Vec2,
    template_page_loaded: bool,
    pending_template_scripts: Vec<String>,
    showing_ograf: bool,
    ograf_step_count: i32,
    template_bar_visible: bool,

    player: Option<Box<dyn FilePlayer>>,
    transport_visible: bool,
    showing_pause: bool,
    seek_max: i64,
    seek_value: i64,
    time_label: String,
    slider_dragging: bool,

    analyser: PreviewAudioAnalyser,
    meter_timer_running: bool,
    last_meter_ms: i64,
    meter_levels: Vec<f64>,
    pending_analysis: Option<PathBuf>,

    selection_pending: bool,
}

impl PreviewPanel {
    /// A panel over `services`, playing files through `media`.
    pub fn new(services: Services, media: Arc<dyn MediaBackend>) -> Self {
        let collapsed = is_panel_collapsed(services.settings.as_ref(), PANEL_ID);
        Self {
            services,
            media,
            collapsed,
            image: None,
            model: None,
            selected_template_name: String::new(),
            selected_template_command: None,
            content: PreviewContent::new(),
            content_visible: true,
            template_view: None,
            template_view_missing: BUILT_WITHOUT_WEB_VIEW.to_string(),
            template_view_visible: false,
            template_view_size: Vec2::ZERO,
            template_page_loaded: false,
            pending_template_scripts: Vec::new(),
            showing_ograf: false,
            ograf_step_count: 1,
            template_bar_visible: false,
            player: None,
            transport_visible: false,
            showing_pause: false,
            seek_max: 0,
            seek_value: 0,
            time_label: TIME_LABEL_EMPTY.to_string(),
            slider_dragging: false,
            analyser: PreviewAudioAnalyser::new(),
            meter_timer_running: false,
            last_meter_ms: 0,
            meter_levels: Vec::new(),
            pending_analysis: None,
            selection_pending: false,
        }
    }

    /// Give the panel the web view templates render in. Without one,
    /// [`template_rendering_available`](Self::template_rendering_available)
    /// is false and a template selection says so.
    pub fn set_template_view(&mut self, mut view: Box<dyn TemplateView>) {
        view.set_visible(false);
        self.template_view = Some(view);
    }

    /// The build has a web view but this computer could not start it (on
    /// Windows: no WebView2 Runtime). Templates and OGraf graphics then say
    /// `why` where a build without the view says it was built without it;
    /// everything else works as normal, as in the original without WebEngine.
    pub fn set_template_view_unavailable(&mut self, why: &str) {
        self.template_view = None;
        self.template_view_missing = why.to_string();
    }

    /// True when this build can render a template at all.
    pub fn template_rendering_available(&self) -> bool {
        self.template_view.is_some()
    }

    // ---- what the panel is showing, for the shell and the tests ------------

    /// What is shown.
    pub fn content(&self) -> &PreviewContent {
        &self.content
    }
    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }
    /// Whether the play bar is shown.
    pub fn transport_visible(&self) -> bool {
        self.transport_visible
    }
    /// Whether the template buttons are shown.
    pub fn template_bar_visible(&self) -> bool {
        self.template_bar_visible
    }
    /// Whether the template view is shown.
    pub fn template_view_visible(&self) -> bool {
        self.template_view_visible
    }
    /// Whether an OGraf graphic is shown.
    pub fn showing_ograf(&self) -> bool {
        self.showing_ograf
    }
    /// The OGraf graphic's steps.
    pub fn ograf_step_count(&self) -> i32 {
        self.ograf_step_count
    }
    /// The time label.
    pub fn time_label(&self) -> &str {
        &self.time_label
    }
    /// The seek slider's range end and value, in milliseconds.
    pub fn seek(&self) -> (i64, i64) {
        (self.seek_max, self.seek_value)
    }
    /// True when the play button shows "pause".
    pub fn showing_pause(&self) -> bool {
        self.showing_pause
    }
    /// Whether a selection waits to be shown.
    pub fn selection_pending(&self) -> bool {
        self.selection_pending
    }
    /// The meters' levels in dBFS.
    pub fn meter_levels(&self) -> &[f64] {
        &self.meter_levels
    }

    /// The height the panel asks for: 25 collapsed, 188 otherwise.
    pub fn height(&self) -> f32 {
        if self.collapsed {
            global::COMPACT_PREVIEW_HEIGHT
        } else {
            global::DEFAULT_PREVIEW_HEIGHT
        }
    }

    // ---- events -------------------------------------------------------------

    /// `targetChanged`: the Inspector retyped the selected item's target.
    pub fn target_changed(&mut self, target: &str) {
        let Some(model) = &mut self.model else { return };
        model.name = target.to_string();
        self.set_thumbnail();
    }

    /// `libraryItemSelected`.
    pub fn library_item_selected(&mut self, model: Option<LibraryItem>) {
        self.model = model;
        self.selected_template_name.clear();
        self.selected_template_command = None;
        self.set_thumbnail();
    }

    /// `rundownItemSelected`. The command's template name is preferred over
    /// the model's, so previewing follows the name the operator actually typed.
    pub fn rundown_item_selected(
        &mut self,
        model: Option<LibraryItem>,
        command: Option<&Arc<dyn SelectedCommand>>,
    ) {
        self.model = model;
        let template = command.and_then(|c| c.template());
        self.selected_template_command = match (&template, command) {
            (Some(_), Some(command)) => Some(Arc::downgrade(command)),
            _ => None,
        };
        self.selected_template_name = template.map(|t| t.template_name).unwrap_or_default();
        self.set_thumbnail();
    }

    fn command(&self) -> Option<Arc<dyn SelectedCommand>> {
        self.selected_template_command
            .as_ref()
            .and_then(Weak::upgrade)
    }

    fn template_name_for_selection(&self) -> String {
        let typed = self.selected_template_name.trim();
        if !typed.is_empty() {
            return typed.to_string();
        }
        self.model
            .as_ref()
            .map(|m| m.name.clone())
            .unwrap_or_default()
    }

    /// The first half of `setThumbnail`: whatever was showing stops at once,
    /// so selecting a still never leaves the previous clip's audio running.
    /// Nothing is opened until the panel is next drawn: this panel hears every
    /// selection whether or not the layout places it, and nothing is opened
    /// for a panel nobody can see.
    fn set_thumbnail(&mut self) {
        self.stop_video();
        self.clear_template();
        self.content.set_placeholder("");
        self.selection_pending = self.model.is_some();
    }

    /// `showEvent`, and the second half of `setThumbnail`: called by `ui`
    /// when the panel is drawn.
    pub fn show(&mut self) {
        if self.selection_pending {
            self.selection_pending = false;
            self.open_selection();
        }
    }

    fn clear_picture(&mut self) {
        self.image = None;
        self.content.clear_content();
    }

    fn open_selection(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        let kind = model.kind.as_str();
        let name = model.name.as_str();
        let device_name = model.device_name.as_str();
        let device = self.services.devices.model(device_name).unwrap_or_default();

        // Legacy, the default: the thumbnail the server made, for stills and
        // movies, and nothing opened - no file, no player, no page.
        if legacy_mode(&self.services) {
            if kind != global::RUNDOWN_STILL && kind != global::RUNDOWN_MOVIE {
                self.clear_picture();
                return;
            }
            self.show_database_thumbnail(name, device_name);
            return;
        }

        if kind == global::RUNDOWN_TEMPLATE {
            if !show_templates(&self.services) {
                self.clear_picture();
                return;
            }
            let template_name = self.template_name_for_selection();

            // OGraf first: a graphic that declares itself with a manifest is
            // the more specific answer. Nothing is looked up unless OGraf is
            // switched on.
            let manifest_path = if ograf_enabled(&self.services) {
                self.services
                    .ograf
                    .find_manifest(&device.template_path, &template_name)
            } else {
                String::new()
            };
            if !manifest_path.is_empty() {
                self.load_ograf(&manifest_path);
                return;
            }

            match files::resolve_template_file(&device.template_path, &template_name) {
                Some(file_path) => self.load_template(&file_path),
                None => {
                    self.clear_picture();
                    self.content.set_placeholder(&if template_name.is_empty() {
                        "This item has no template name yet.".to_string()
                    } else {
                        format!(
                            "Template \"{template_name}\" was not found.\n\nSet this server's Template path in \
                             Settings \u{2192} Servers to the folder holding the .html files."
                        )
                    });
                }
            }
            return;
        }

        if kind != global::RUNDOWN_STILL && kind != global::RUNDOWN_MOVIE {
            self.clear_picture();
            return;
        }

        // Stills: the real file when that is switched on, the thumbnail otherwise.
        let mut shown = false;
        if kind == global::RUNDOWN_STILL && show_stills_from_file(&self.services) {
            shown = files::resolve_image_file(&device.media_path, name)
                .is_some_and(|path| self.load_image(&path));
        }
        if !shown {
            shown = self.show_database_thumbnail(name, device_name);
        }

        // Movies: the clip itself, when that is switched on.
        if kind == global::RUNDOWN_MOVIE && show_movies(&self.services) {
            match files::resolve_media_file(&device.media_path, name) {
                Some(file_path) => self.load_video(&file_path),
                None if !shown => self.content.set_placeholder(&format!(
                    "\"{name}\" was not found on this machine.\n\nSet this server's Media path in Settings \
                     \u{2192} Servers to a folder this computer can reach."
                )),
                None => {}
            }
        }
    }

    /// The thumbnail the server made, from the database. True when there was
    /// one.
    fn show_database_thumbnail(&mut self, name: &str, device_name: &str) -> bool {
        let data = self.services.library.thumbnail_data(name, device_name);
        if data.is_empty() {
            self.clear_picture();
            return false;
        }
        // As the original: a thumbnail that does not decode leaves the box as
        // it was and still counts as shown.
        self.image = files::decode_thumbnail(&data).map(Arc::new);
        self.update_thumbnail_display();
        true
    }

    fn update_thumbnail_display(&mut self) {
        if let Some(image) = &self.image {
            self.content.set_image(image.clone());
        }
    }

    fn load_image(&mut self, file_path: &Path) -> bool {
        let Some(loaded) = files::load_image(file_path) else {
            return false;
        };
        self.image = Some(Arc::new(loaded));
        self.update_thumbnail_display();
        true
    }

    fn load_video(&mut self, file_path: &Path) {
        // Not analysed yet. The decoder starts once the player has opened the
        // file and can say whether there is audio to decode.
        let legacy = legacy_mode(&self.services);
        self.pending_analysis =
            (!legacy && show_audio_meters(&self.services)).then(|| file_path.to_path_buf());

        let mut player = self.media.open_file(file_path);
        self.transport_visible = true;
        if !legacy && auto_play_video(&self.services) {
            player.play();
            self.showing_pause = true;
        } else {
            player.pause();
            self.showing_pause = false;
        }
        self.player = Some(player);
    }

    fn player_status_changed(&mut self, status: MediaStatus) {
        if self.pending_analysis.is_none() {
            return;
        }
        match status {
            MediaStatus::InvalidMedia | MediaStatus::NoMedia => {
                self.pending_analysis = None;
                return;
            }
            MediaStatus::LoadedMedia | MediaStatus::BufferedMedia => {}
            _ => return,
        }
        let Some(file_path) = self.pending_analysis.take() else {
            return;
        };

        if !self.player.as_ref().is_some_and(|p| p.has_audio()) {
            // Silent by construction, so the meters have nothing to show.
            self.meter_levels.clear();
            self.content.clear_audio_levels();
            return;
        }
        self.analyser.analyse(self.media.as_ref(), &file_path);
        self.meter_timer_running = true;
    }

    fn stop_video(&mut self) {
        self.pending_analysis = None;
        self.player = None;
        self.transport_visible = false;
        self.seek_max = 0;
        self.seek_value = 0;
        self.time_label = TIME_LABEL_EMPTY.to_string();

        self.meter_timer_running = false;
        self.analyser.stop();
        self.meter_levels.clear();
        self.content.clear_audio_levels();
    }

    fn load_template(&mut self, file_path: &Path) {
        let Some(view) = self.template_view.as_mut() else {
            self.clear_picture();
            let text = format!(
                "Template preview needs the web view, and {}.\n\nEverything else in this panel works as normal.",
                self.template_view_missing
            );
            self.content.set_placeholder(&text);
            return;
        };
        self.content_visible = false;
        self.template_view_visible = true;
        self.template_bar_visible = true;
        self.template_page_loaded = false;
        self.pending_template_scripts.clear();
        view.set_visible(true);
        view.load_file(file_path);
    }

    /// Write the OGraf host page beside the manifest. `None` when the manifest
    /// cannot be read, is not valid, or the page cannot be written.
    fn ograf_host_page(&mut self, manifest_path: &str) -> Option<PathBuf> {
        let manifest = self.services.ograf.load(manifest_path)?;
        if !manifest.valid {
            return None;
        }
        let html = ograf_host_page(&manifest.main, &manifest.default_data_json);
        let host_path = Path::new(manifest_path).parent()?.join(OGRAF_HOST_FILE);
        std::fs::write(&host_path, html.as_bytes()).ok()?;
        self.ograf_step_count = manifest.step_count;
        Some(host_path)
    }

    fn load_ograf(&mut self, manifest_path: &str) {
        if self.template_view.is_none() {
            self.clear_picture();
            let text = format!(
                "Previewing an OGraf graphic needs the web view, and {}.\n\nEverything else in this panel works \
                 as normal.",
                self.template_view_missing
            );
            self.content.set_placeholder(&text);
            return;
        }
        let Some(host_path) = self.ograf_host_page(manifest_path) else {
            self.clear_picture();
            let why = self
                .services
                .ograf
                .load(manifest_path)
                .map(|m| m.error)
                .filter(|error| !error.is_empty())
                .unwrap_or_else(|| "the manifest could not be read".to_string());
            self.content
                .set_placeholder(&format!("This OGraf graphic could not be loaded:\n\n{why}"));
            return;
        };
        self.showing_ograf = true;
        self.load_template(&host_path);
    }

    fn clear_template(&mut self) {
        self.template_bar_visible = false;
        self.showing_ograf = false;
        let Some(view) = self.template_view.as_mut() else {
            self.content_visible = true;
            return;
        };
        // A blank page rather than only hiding the view: a template left
        // loaded keeps running its timers and animations behind the panel.
        self.template_page_loaded = false;
        self.pending_template_scripts.clear();
        view.clear();
        view.set_visible(false);
        self.template_view_visible = false;
        self.content_visible = true;
    }

    fn run_template_script(&mut self, script: &str) {
        if !self.template_view_visible {
            return;
        }
        let Some(view) = self.template_view.as_mut() else {
            return;
        };
        // Pressed before the page has loaded: kept, and run in order when it has.
        if !self.template_page_loaded {
            self.pending_template_scripts.push(script.to_string());
            return;
        }
        view.run_script(script);
    }

    fn template_page_finished(&mut self, ok: bool) {
        if !ok {
            return;
        }
        self.template_page_loaded = true;
        if !self.showing_ograf {
            self.fit_template_page();
        }
        for script in std::mem::take(&mut self.pending_template_scripts) {
            self.run_template_script(&script);
        }
    }

    /// A template's own sample values: the body of its `window.debugData`
    /// block, as written (`templateDataJson`).
    fn template_data_json(&self) -> String {
        let empty = || "{}".to_string();
        let Some(model) = &self.model else {
            return empty();
        };
        let template_path = self
            .services
            .devices
            .model(&model.device_name)
            .unwrap_or_default()
            .template_path;
        let Some(file_path) =
            files::resolve_template_file(&template_path, &self.template_name_for_selection())
        else {
            return empty();
        };
        let Some(content) = files::read_text(&file_path) else {
            return empty();
        };
        match debug_data_regex().captures(&content) {
            Some(captures) => format!("{{{}}}", &captures[1]),
            None => empty(),
        }
    }

    /// The data the item would send on air, as the template's `update()`
    /// reads it.
    pub fn template_data_string(&self) -> String {
        if let Some(data) = self.command().and_then(|c| c.template()) {
            if !data.fields.is_empty() {
                // Stored data is a ready string the operator typed, sent as it is.
                if data.use_stored_data {
                    return data.fields[0].1.clone();
                }
                return preview_data::data_string(
                    &data.fields,
                    data.send_as_json,
                    data.use_uppercase_data,
                    data.newline_behavior,
                );
            }
        }
        // No fields on the item, or a library selection: the template's own
        // sample values.
        preview_data::debug_data_as_json(&self.template_data_json())
    }

    /// The size the template is laid out for: the item's channel format, or
    /// 1920x1080 when it cannot be told.
    pub fn template_design_size(&self) -> (i32, i32) {
        let fallback = (1920, 1080);
        let (Some(command), Some(model)) = (self.command(), &self.model) else {
            return fallback;
        };
        let device = self
            .services
            .devices
            .model(&model.device_name)
            .unwrap_or_default();
        let formats: Vec<&str> = device
            .channel_formats
            .split(',')
            .filter(|f| !f.is_empty())
            .collect();
        let channel = command.channel();
        if channel <= 0 || channel as usize > formats.len() {
            return fallback;
        }
        match self
            .services
            .library
            .format_size(formats[channel as usize - 1].trim())
        {
            Some((width, height)) if width > 0 && height > 0 => (width, height),
            _ => fallback,
        }
    }

    fn fit_template_page(&mut self) {
        if !self.template_page_loaded || self.showing_ograf {
            return;
        }
        let (design_w, design_h) = self.template_design_size();
        let fit = preview_data::fit(
            self.template_view_size.x as i32,
            self.template_view_size.y as i32,
            design_w,
            design_h,
        );
        let script = preview_data::fit_script(&fit, design_w, design_h);
        if let Some(view) = self.template_view.as_mut() {
            view.run_script(&script);
        }
    }

    /// The web view's size changed (`resizeEvent`): fit the page again.
    pub fn template_view_resized(&mut self, size: Vec2) {
        if size == self.template_view_size {
            return;
        }
        self.template_view_size = size;
        if self.template_view_visible {
            self.fit_template_page();
        }
    }

    // ---- transport ----------------------------------------------------------

    /// `playPause`.
    pub fn play_pause(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        if player.state() == PlaybackState::Playing {
            player.pause();
            self.showing_pause = false;
        } else {
            player.play();
            self.showing_pause = true;
        }
    }

    /// `stopPlayback`: stop and rewind.
    pub fn stop_playback(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        player.stop();
        player.set_position(0);
        self.showing_pause = false;
        self.meter_levels.clear();
        self.content.clear_audio_levels();
    }

    fn duration(&self) -> i64 {
        self.player.as_ref().map(|p| p.duration()).unwrap_or(0)
    }

    fn position_changed(&mut self, position: i64) {
        if !self.slider_dragging {
            self.seek_value = position;
        }
        self.time_label = format!(
            "{} / {}",
            files::format_time(position),
            files::format_time(self.duration())
        );
    }

    /// The seek slider was pressed.
    pub fn slider_pressed(&mut self) {
        self.slider_dragging = true;
    }

    /// The seek slider was released: seek there.
    pub fn slider_released(&mut self) {
        self.slider_dragging = false;
        let value = self.seek_value;
        if let Some(player) = self.player.as_mut() {
            player.set_position(value);
        }
    }

    /// `sliderMoved`. Scrubbing moves the meters too, because the levels are
    /// addressed by position rather than by what is coming out of the player.
    pub fn slider_moved(&mut self, value: i64) {
        self.seek_value = value;
        self.time_label = format!(
            "{} / {}",
            files::format_time(value),
            files::format_time(self.duration())
        );
        if !legacy_mode(&self.services)
            && show_audio_meters(&self.services)
            && self.analyser.has_levels()
        {
            self.meter_levels = self.analyser.dbfs_at(value);
            self.content.set_audio_levels(&self.meter_levels);
        }
    }

    /// `updateMeters`, every 40 ms while a clip with audio is loaded.
    fn update_meters(&mut self) {
        if legacy_mode(&self.services)
            || !show_audio_meters(&self.services)
            || !self.analyser.has_levels()
        {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let target = self.analyser.dbfs_at(player.position());
        if target.is_empty() {
            self.content.clear_audio_levels();
            return;
        }
        if self.meter_levels.len() != target.len() {
            self.meter_levels = target.clone();
        }
        // A stopped or paused clip shows the level at that frame and holds it.
        let playing = player.state() == PlaybackState::Playing;
        for (level, target) in self.meter_levels.iter_mut().zip(&target) {
            *level = if playing {
                AudioLevelTrack::apply_ballistics(*level, *target, METER_FALL_DB)
            } else {
                *target
            };
        }
        self.content.set_audio_levels(&self.meter_levels);
    }

    // ---- template transport -------------------------------------------------

    fn update_script(&self) -> Option<String> {
        let data = self.template_data_string();
        (!data.is_empty()).then(|| {
            format!(
                "try {{ if (window.update) window.update({}); }} catch (e) {{}}",
                preview_data::js_string(&data)
            )
        })
    }

    /// Play. A CasparCG template gets its data first, then play; an OGraf
    /// graphic was given its data by `load()` and plays from step 0.
    pub fn template_play(&mut self) {
        if self.showing_ograf {
            self.run_template_script("if (window.ografPlay) window.ografPlay(0);");
            return;
        }
        if let Some(script) = self.update_script() {
            self.run_template_script(&script);
        }
        self.run_template_script("try { if (window.play) window.play(); } catch (e) {}");
    }

    /// Next on the template.
    pub fn template_next(&mut self) {
        if self.showing_ograf {
            self.run_template_script("if (window.ografNext) window.ografNext();");
            return;
        }
        self.run_template_script("try { if (window.next) window.next(); } catch (e) {}");
    }

    /// Update on the template.
    pub fn template_update(&mut self) {
        if self.showing_ograf {
            self.run_template_script("if (window.ografUpdate) window.ografUpdate();");
            return;
        }
        if let Some(script) = self.update_script() {
            self.run_template_script(&script);
        }
    }

    /// Stop on the template.
    pub fn template_stop(&mut self) {
        if self.showing_ograf {
            self.run_template_script("if (window.ografStop) window.ografStop();");
            return;
        }
        self.run_template_script("try { if (window.stop) window.stop(); } catch (e) {}");
    }

    /// `toggleExpandCollapse`.
    pub fn toggle_expand_collapse(&mut self) {
        self.collapsed = !self.collapsed;
        set_panel_collapsed(self.services.settings.as_ref(), PANEL_ID, self.collapsed);
    }

    // ---- the clock ----------------------------------------------------------

    /// Take in what the player, the decoder and the web view did since the
    /// last call. True when something on screen changed.
    pub fn tick(&mut self, now: i64) -> bool {
        let mut changed = false;

        let events = self.player.as_mut().map(|p| p.poll()).unwrap_or_default();
        for event in events {
            changed = true;
            match event {
                PlayerEvent::Status(status) => self.player_status_changed(status),
                // A backend that cannot open a file says why, in its own words.
                PlayerEvent::Error(text) => {
                    self.pending_analysis = None;
                    self.meter_timer_running = false;
                    self.content.set_placeholder(&format!(
                        "This clip could not be opened for preview.\n\n{text}"
                    ));
                }
                PlayerEvent::Frame(frame) => self.content.set_image(frame),
                PlayerEvent::Position(position) => self.position_changed(position),
                PlayerEvent::Duration(duration) => self.seek_max = duration,
            }
        }

        for event in self.analyser.poll() {
            if event == AnalyserEvent::NoAudio {
                self.meter_levels.clear();
                self.content.clear_audio_levels();
                changed = true;
            }
        }

        if self.meter_timer_running && now - self.last_meter_ms >= METER_INTERVAL_MS {
            self.last_meter_ms = now;
            let before = self.content.audio_levels().to_vec();
            self.update_meters();
            changed |= before != self.content.audio_levels();
        }

        let finished = self
            .template_view
            .as_mut()
            .map(|v| v.poll_load_finished())
            .unwrap_or_default();
        for ok in finished {
            self.template_page_finished(ok);
            changed = true;
        }
        changed
    }

    /// True while something is running that needs the panel drawn again soon.
    fn is_live(&self) -> bool {
        self.player.is_some()
            || self.meter_timer_running
            || (self.template_view_visible && !self.template_page_loaded)
    }

    // ---- drawing ------------------------------------------------------------

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.show();
        self.tick(now_ms());

        let mut toggle = false;
        let collapsed = self.collapsed;
        // `#tabWidgetPreview QTabBar::tab` is transparent, selected or not.
        TabBar::new(&["Preview".to_string()], 0)
            .plain_selected()
            .show(ui, |ui| {
                caspar_common::panel_layout_menu::ui::entries(ui, "Preview");
                toggle = widgets::expand_collapse_entry(ui, collapsed);
            });
        if toggle {
            self.toggle_expand_collapse();
        }
        if self.collapsed {
            if let Some(view) = self.template_view.as_mut() {
                view.set_visible(false);
            }
            return;
        }

        let bars = if self.transport_visible {
            BAR_HEIGHT
        } else {
            0.0
        } + if self.template_bar_visible {
            BAR_HEIGHT
        } else {
            0.0
        };
        // The tab page (`#tabWidgetPreview::pane`) holds the content and the
        // bars inside its 1 px borders.
        let page = panel_tabs::pane(ui);
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(page));
        // `verticalLayout` has no spacing: the bars sit right under the
        // content.
        ui.spacing_mut().item_spacing.y = 0.0;
        let content_size = Vec2::new(
            ui.available_width(),
            (ui.available_height() - bars).max(1.0),
        );

        if self.template_view_visible {
            // The web view is a native child window laid over this rectangle.
            let (rect, _) = ui.allocate_exact_size(content_size, Sense::hover());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
            if let Some(view) = self.template_view.as_mut() {
                view.set_bounds(rect);
                view.set_visible(true);
            }
            self.template_view_resized(rect.size());
        } else if self.content_visible {
            ui.allocate_ui(content_size, |ui| {
                self.content.ui(ui);
            });
        }

        if self.transport_visible {
            self.transport_bar(ui);
        }
        if self.template_bar_visible {
            self.template_bar(ui);
        }
        if self.is_live() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(METER_INTERVAL_MS as u64));
        }
    }

    /// The video transport (`setupTransportBars`): a 22 px row with 2 px
    /// margins and 4 px spacing holding two 22 x 22 `QToolButton`s (▶ or ⏸,
    /// and ■), the seek `QSlider` (15 px high, stretched) and the 90 px
    /// right-aligned time label, all drawn as the theme's style sheet draws
    /// them.
    fn transport_bar(&mut self, ui: &mut Ui) {
        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR_HEIGHT), Sense::hover());
        let colors = panel_tabs::colors(ui.ctx());
        ui.painter().rect_filled(bar, 0.0, colors.window);
        let button = |x: f32| {
            egui::Rect::from_min_size(
                egui::pos2(bar.left() + x, bar.top()),
                Vec2::splat(BAR_HEIGHT),
            )
        };

        let rect = button(2.0);
        let play = ui.interact(rect, ui.scope_id().with("preview-play"), Sense::click());
        panel_tabs::tool_button_face(ui, rect, play.hovered());
        transport_glyph(
            ui,
            rect,
            if self.showing_pause {
                Icon::Pause
            } else {
                Icon::Play
            },
            colors.button_glyph,
        );
        if play
            .accessible_name(if self.showing_pause { "Pause" } else { "Play" })
            .qt_tooltip("Play / pause")
            .clicked()
        {
            self.play_pause();
        }

        let rect = button(2.0 + BAR_HEIGHT + 4.0);
        let stop = ui.interact(rect, ui.scope_id().with("preview-stop"), Sense::click());
        panel_tabs::tool_button_face(ui, rect, stop.hovered());
        transport_glyph(ui, rect, Icon::Stop, colors.button_glyph);
        if stop
            .accessible_name("Stop")
            .qt_tooltip("Stop and rewind")
            .clicked()
        {
            self.stop_playback();
        }

        let left = 2.0 + 2.0 * (BAR_HEIGHT + 4.0);
        let right = 2.0 + 90.0 + 4.0;
        let slider_rect = egui::Rect::from_min_max(
            egui::pos2(bar.left() + left, bar.top() + 3.0),
            egui::pos2(
                (bar.right() - right).max(bar.left() + left + 20.0),
                bar.top() + 18.0,
            ),
        );
        let mut value = self.seek_value;
        let slider = panel_tabs::slider(
            ui,
            slider_rect,
            &mut value,
            self.seek_max,
            ui.scope_id().with("preview-seek"),
        )
        .accessible_name("Seek");
        if slider.drag_started() || (slider.changed() && !self.slider_dragging) {
            self.slider_pressed();
        }
        if slider.changed() {
            self.slider_moved(value);
        }
        if self.slider_dragging && !slider.dragged() {
            self.slider_released();
        }

        // The label asks for 10 px, but the style sheet's `QWidget {
        // font-size }` wins, so it is the panel's own size.
        let label = egui::Rect::from_min_max(
            egui::pos2(bar.right() - 2.0 - 90.0, bar.top()),
            egui::pos2(bar.right() - 2.0, bar.bottom()),
        );
        ui.painter().text(
            egui::pos2(label.right(), label.center().y),
            egui::Align2::RIGHT_CENTER,
            &self.time_label,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        );
    }

    fn template_bar(&mut self, ui: &mut Ui) {
        ui.allocate_ui(Vec2::new(ui.available_width(), BAR_HEIGHT), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(2.0);
                if ui
                    .button("Play")
                    .qt_tooltip("Call play() on the template")
                    .clicked()
                {
                    self.template_play();
                }
                if ui
                    .button("Next")
                    .qt_tooltip("Call next() on the template")
                    .clicked()
                {
                    self.template_next();
                }
                if ui
                    .button("Update")
                    .qt_tooltip("Call update() with the template's own debugData")
                    .clicked()
                {
                    self.template_update();
                }
                if ui
                    .button("Stop")
                    .qt_tooltip("Call stop() on the template")
                    .clicked()
                {
                    self.template_stop();
                }
            });
        });
    }
}

fn debug_data_regex() -> &'static regex::Regex {
    static REGEX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    REGEX.get_or_init(|| {
        regex::Regex::new(r"window\.debugData\s*=\s*\{([^}]*)\}").expect("a fixed pattern")
    })
}

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
    Stop,
}

/// The transport glyphs (U+25B6, U+23F8, U+25A0) where Qt draws them in a
/// 22 x 22 button (measured from the C++ client): painted, as egui's fonts
/// do not have all three.
fn transport_glyph(ui: &Ui, rect: egui::Rect, icon: Icon, colour: egui::Color32) {
    let o = rect.min;
    let p = |x: f32, y: f32| egui::pos2(o.x + x, o.y + y);
    let painter = ui.painter();
    match icon {
        Icon::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(6.3, 5.0), p(15.2, 11.0), p(6.3, 17.0)],
                colour,
                egui::Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [6.0, 12.0] {
                painter.rect_filled(
                    egui::Rect::from_min_max(p(x, 6.0), p(x + 4.0, 16.0)),
                    0.0,
                    colour,
                );
            }
        }
        Icon::Stop => {
            painter.rect_filled(
                egui::Rect::from_min_max(p(5.3, 7.0), p(14.7, 16.0)),
                0.0,
                colour,
            );
        }
    }
}

#[cfg(test)]
mod tests;
