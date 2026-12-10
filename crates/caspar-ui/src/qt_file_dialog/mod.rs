//! Qt's own widget file dialog, for the Linux desktops where the C++ client
//! shows it (work item 390).
//!
//! Qt 6.4 shows a native file dialog only through a platform theme that
//! has one: gtk3 on GNOME and the other GTK desktops (`file_dialog` opens
//! the same GTK 3 chooser there), and the KDE theme from Plasma 6's
//! integration. Everywhere else on Linux, Plasma 5 above all (Qt 6 finds
//! only its built-in `QKdeTheme` there, which has no dialogs), the C++
//! client shows `QFileDialog`'s own widgets in its stylesheet. This module
//! is that dialog: [`model`] is what it does, [`view`] how it looks, both
//! measured against Qt with `oracle/file_dialog`.
//!
//! Like Qt's, it is a separate top-level window, transient for the main
//! window and centred on it. It runs in a second process of the client
//! (the executable started again with `CASPAR_QT_FILE_DIALOG` set), which
//! answers on standard output: the callers ask for a path and wait, as
//! they do for the native dialogs, and the child has its own event loop as
//! a `QDialog::exec` does. The dialog keeps Qt's settings in
//! `~/.config/QtProject.conf` (`[FileDialog]`: history, view mode, sidebar
//! width), the file the C++ client's dialogs read and write too.

pub mod icons;
pub mod locale;
pub mod mime;
pub mod model;
pub mod view;

use std::path::{Path, PathBuf};

use eframe::egui;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

pub use model::Mode;

/// The environment variable that makes the executable run one dialog.
pub const CHILD_ENV: &str = "CASPAR_QT_FILE_DIALOG";

/// What the child process is asked to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// Window title.
    pub title: String,
    /// Open, Save or Folder.
    pub mode: Mode,
    /// The static function's `dir`: a folder, or a file in one.
    pub directory: Option<PathBuf>,
    /// A file name to start with.
    pub file_name: Option<String>,
    /// Qt name filters (`Rundown (*.xml)`).
    pub filters: Vec<String>,
    /// The client's theme name (`Flat`, `Curve`, `Light`).
    pub theme: String,
    /// The client's font size in pixels.
    pub font_px: f32,
    /// The main window (X11), to be transient for and centred on.
    pub parent: Option<u32>,
    /// GTK 3's chooser (Qt's gtk3 platform theme) instead of Qt's widget
    /// dialog.
    pub gtk3: bool,
}

impl Request {
    /// The request as JSON, for the child's environment.
    pub fn to_json(&self) -> String {
        let mode = match self.mode {
            Mode::Open => "open",
            Mode::Save => "save",
            Mode::Folder => "folder",
        };
        serde_json::json!({
            "title": self.title,
            "mode": mode,
            "directory": self.directory.as_ref().map(|d| d.to_string_lossy().into_owned()),
            "fileName": self.file_name,
            "filters": self.filters,
            "theme": self.theme,
            "fontPx": self.font_px,
            "parent": self.parent,
            "engine": if self.gtk3 { "gtk3" } else { "qt" },
        })
        .to_string()
    }

    /// Reads [`Request::to_json`].
    pub fn from_json(text: &str) -> Option<Request> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let string = |key: &str| v.get(key).and_then(|s| s.as_str()).map(String::from);
        Some(Request {
            title: string("title")?,
            mode: match v.get("mode")?.as_str()? {
                "save" => Mode::Save,
                "folder" => Mode::Folder,
                _ => Mode::Open,
            },
            directory: string("directory").map(PathBuf::from),
            file_name: string("fileName"),
            filters: v
                .get("filters")?
                .as_array()?
                .iter()
                .filter_map(|f| f.as_str().map(String::from))
                .collect(),
            theme: string("theme").unwrap_or_default(),
            font_px: v.get("fontPx").and_then(|f| f.as_f64()).unwrap_or(12.0) as f32,
            parent: v.get("parent").and_then(|p| p.as_u64()).map(|p| p as u32),
            gtk3: v.get("engine").and_then(|e| e.as_str()) == Some("gtk3"),
        })
    }
}

/// The child's answer line: `{"path": "..."}`, `{"path": null}` for Cancel.
fn answer_json(path: Option<&Path>) -> String {
    serde_json::json!({ "path": path.map(|p| p.to_string_lossy().into_owned()) }).to_string()
}

fn read_answer(text: &str) -> Option<Option<PathBuf>> {
    text.lines().rev().find_map(|line| {
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let path = v.get("path")?;
        Some(path.as_str().map(PathBuf::from))
    })
}

static PARENT: AtomicU32 = AtomicU32::new(0);
static LOOK: Mutex<(String, f32)> = Mutex::new((String::new(), 12.0));

/// Remembers the main window's X11 id (`native_cursor` has it).
pub fn set_parent_window(id: u32) {
    PARENT.store(id, Ordering::Relaxed);
}

/// Remembers the theme and font size the dialog is drawn in.
pub fn set_look(theme: &str, font_px: f32) {
    if let Ok(mut look) = LOOK.lock() {
        *look = (theme.to_string(), font_px);
    }
}

/// Whether Qt 6 would show its own widget dialog on this desktop: Linux,
/// not a desktop where Qt loads its gtk3 theme, and not Plasma 6 (whose
/// Qt 6 KDE theme brings KDE's dialog, which the portal shows too).
pub fn wanted(env: &crate::file_dialog::Env) -> bool {
    if !cfg!(target_os = "linux") || crate::file_dialog::qt_uses_gtk3(env) {
        return false;
    }
    let desktop = crate::file_dialog::desktop_environment(env);
    // Plasma 6's own theme (plasma-integration) has KDE's dialog, which the
    // portal shows; without it Qt's built-in KDE theme has none.
    let plasma6 = env.has_theme_plugin("kde")
        && desktop.split(':').any(|d| d == "KDE")
        && env
            .kde_session_version
            .as_deref()
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v >= 6);
    !plasma6
}

/// Qt 6's plugin folders: `QT_PLUGIN_PATH`, then the distribution's.
pub fn qt_plugin_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var("QT_PLUGIN_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    let multiarch = match std::env::consts::ARCH {
        "x86_64" => "x86_64-linux-gnu",
        "aarch64" => "aarch64-linux-gnu",
        "arm" => "arm-linux-gnueabihf",
        other => other,
    };
    dirs.push(PathBuf::from(format!("/usr/lib/{multiarch}/qt6/plugins")));
    dirs.push(PathBuf::from("/usr/lib/qt6/plugins"));
    dirs.push(PathBuf::from("/usr/lib64/qt6/plugins"));
    dirs
}

/// Set by [`child_main`] in a program that answers [`CHILD_ENV`].
static SPAWNS_DIALOGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A request with the window's look and parent filled in.
pub fn request(
    title: &str,
    mode: Mode,
    directory: Option<&Path>,
    file_name: Option<&str>,
    filters: &[String],
    gtk3: bool,
) -> Request {
    let (theme, font_px) = LOOK.lock().map(|l| l.clone()).unwrap_or_default();
    let parent = PARENT.load(Ordering::Relaxed);
    Request {
        title: title.to_string(),
        mode,
        directory: directory.map(Path::to_path_buf),
        file_name: file_name.map(String::from),
        filters: filters.to_vec(),
        theme: if theme.is_empty() {
            "Flat".into()
        } else {
            theme
        },
        font_px,
        parent: (parent != 0).then_some(parent),
        gtk3,
    }
}

/// Starts the dialog in a child process without waiting for it: the
/// answer (None for Cancel, or a child that died) arrives on the receiver,
/// and the window is woken then. None when no child can be started, so the
/// caller shows the portal's dialog.
pub fn spawn(request: &Request) -> Option<std::sync::mpsc::Receiver<Option<PathBuf>>> {
    // Only a program whose main asks child_main first can show the dialog:
    // any other (a test binary, caspar-push) would start itself over.
    if !SPAWNS_DIALOGS.load(Ordering::Relaxed) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let child = std::process::Command::new(exe)
        .env(CHILD_ENV, request.to_json())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .ok()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("file-dialog".into())
        .spawn(move || {
            let answer = wait(child);
            let _ = send.send(answer);
            caspar_core::wake::wake();
        })
        .ok()?;
    Some(receive)
}

#[allow(
    clippy::disallowed_methods,
    reason = "waits for the dialog's process on the dialog's own thread, never the window's"
)]
fn wait(child: std::process::Child) -> Option<PathBuf> {
    let output = child.wait_with_output().ok()?;
    read_answer(&String::from_utf8_lossy(&output.stdout)).flatten()
}

/// Shows the dialog and waits for it: `Some(None)` is Cancel, None means
/// no child could be started.
#[allow(
    clippy::disallowed_methods,
    reason = "the blocking callers' form; the window's dialogs go through crate::picker, which uses spawn"
)]
pub fn run(request: &Request) -> Option<Option<PathBuf>> {
    let receiver = spawn(request)?;
    Some(receiver.recv().ok().flatten())
}

/// In the child process: shows the requested dialog, prints the answer and
/// returns true. False when this process was not started for a dialog.
pub fn child_main() -> bool {
    let Some(json) = std::env::var_os(CHILD_ENV) else {
        SPAWNS_DIALOGS.store(true, Ordering::Relaxed);
        return false;
    };
    // The dialog's own children must not open dialogs.
    std::env::remove_var(CHILD_ENV);
    let request = json.to_str().and_then(Request::from_json);
    let path = match request {
        Some(request) if request.gtk3 => crate::file_dialog::show_gtk3_child(&request),
        Some(request) => child::show(request).flatten(),
        None => None,
    };
    println!("{}", answer_json(path.as_deref()));
    true
}

mod child {
    use super::*;
    use crate::theme::Theme;

    struct DialogApp {
        view: view::DialogView,
        answer: std::sync::Arc<Mutex<Option<Option<PathBuf>>>>,
        own_window: Option<u32>,
        parent: Option<u32>,
        placed: bool,
    }

    impl eframe::App for DialogApp {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            if !self.placed {
                self.placed = true;
                #[cfg(target_os = "linux")]
                if let (Some(own), Some(parent)) = (self.own_window, self.parent) {
                    x11::make_transient(own, parent);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
            self.view.show(ui);
            if ctx.input(|i| i.viewport().close_requested()) && self.view.result.is_none() {
                self.view.result = Some(None);
            }
            if let Some(result) = self.view.result.take() {
                settings::save(&self.view);
                if let Ok(mut answer) = self.answer.lock() {
                    *answer = Some(result);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(super) fn show(request: Request) -> Option<Option<PathBuf>> {
        let theme = Theme::from_config(&request.theme);
        let env = crate::file_dialog::Env::from_process();
        let desktop = crate::file_dialog::desktop_environment(&env);
        let mut model = model::Model::new(
            request.mode,
            &request.filters,
            request.directory.as_deref(),
            request.file_name.as_deref(),
            mime::MimeDb::system(),
            locale::Locale::system(),
        );
        let stored = settings::load();
        model.set_recent(stored.history.clone());
        if let Some(view_mode) = stored.view_mode {
            model.view = view_mode;
        }
        let mut dialog = view::DialogView::new(
            model,
            request.title.clone(),
            theme,
            icons::icon_theme(&desktop),
        );
        if let Some(width) = stored.sidebar_width {
            dialog.set_sidebar_width(width);
        }
        if let Some(places) = stored.shortcuts.clone() {
            dialog.set_places(places);
        }
        let size = view::initial_size(theme);
        let mut viewport = egui::ViewportBuilder::default()
            .with_title(&request.title)
            .with_app_id(
                crate::window_chrome::app_id(&std::env::current_exe().ok()?).unwrap_or_default(),
            )
            .with_inner_size(size)
            .with_visible(false)
            .with_icon(crate::window_chrome::window_icon());
        #[cfg(target_os = "linux")]
        if let Some(pos) = request.parent.and_then(|p| x11::centred_on(p, size)) {
            viewport = viewport.with_position(pos);
        }
        let answer = std::sync::Arc::new(Mutex::new(None));
        let sink = answer.clone();
        let parent = request.parent;
        let font_px = request.font_px;
        let native = eframe::NativeOptions {
            viewport,
            ..Default::default()
        };
        eframe::run_native(
            &request.title,
            native,
            Box::new(move |cc| {
                cc.egui_ctx.set_fonts(crate::theme::fonts());
                crate::theme::apply(&cc.egui_ctx, theme, font_px);
                Ok(Box::new(DialogApp {
                    view: dialog,
                    answer: sink,
                    own_window: own_x11_window(cc),
                    parent,
                    placed: false,
                }))
            }),
        )
        .ok()?;
        let result = answer.lock().ok()?.take();
        Some(result.unwrap_or(None))
    }

    fn own_x11_window(cc: &eframe::CreationContext<'_>) -> Option<u32> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match cc.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => Some(h.window as u32),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            _ => None,
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod x11 {
    //! Transient-for and placement over the main window, as Qt does for a
    //! dialog with a parent (`QXcbWindow::setTransientParent`,
    //! `QDialog::adjustPosition`).
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    /// The dialog's top-left so it is centred on the parent window.
    pub fn centred_on(parent: u32, size: eframe::egui::Vec2) -> Option<eframe::egui::Pos2> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let geometry = conn.get_geometry(parent).ok()?.reply().ok()?;
        let at = conn
            .translate_coordinates(parent, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let x = f32::from(at.dst_x) + (f32::from(geometry.width) - size.x) / 2.0;
        let y = f32::from(at.dst_y) + (f32::from(geometry.height) - size.y) / 2.0;
        Some(eframe::egui::Pos2::new(x.max(0.0), y.max(0.0)))
    }

    #[cfg(feature = "gtk-dialogs")]
    /// This process's mapped top-level window (by `_NET_WM_PID`), for a
    /// toolkit that does not hand out its X11 id.
    pub fn window_of_this_process() -> Option<u32> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let pid_atom = conn
            .intern_atom(false, b"_NET_WM_PID")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let pid = std::process::id();
        // Clients sit under the root or one level down in a manager's frame.
        let mut queue = vec![(root, 0)];
        while let Some((window, depth)) = queue.pop() {
            let Ok(Ok(tree)) = conn.query_tree(window).map(|c| c.reply()) else {
                continue;
            };
            for child in tree.children {
                let owner = conn
                    .get_property(false, child, pid_atom, AtomEnum::CARDINAL, 0, 1)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .and_then(|r| r.value32().and_then(|mut v| v.next()));
                let mapped = conn
                    .get_window_attributes(child)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.map_state == x11rb::protocol::xproto::MapState::VIEWABLE);
                if owner == Some(pid) && mapped {
                    return Some(child);
                }
                if depth < 2 {
                    queue.push((child, depth + 1));
                }
            }
        }
        None
    }

    #[cfg(feature = "gtk-dialogs")]
    /// `XSetTransientForHint` alone, as `QGtk3Dialog::show` does.
    pub fn set_transient_for(own: u32, parent: u32) {
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        let _ = conn.change_property32(
            PropMode::REPLACE,
            own,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[parent],
        );
        let _ = conn.flush();
    }

    /// `WM_TRANSIENT_FOR`, a dialog window type and the modal state.
    pub fn make_transient(own: u32, parent: u32) {
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        let atom = |name: &str| {
            conn.intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        let _ = conn.change_property32(
            PropMode::REPLACE,
            own,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[parent],
        );
        if let (Some(kind), Some(dialog)) = (
            atom("_NET_WM_WINDOW_TYPE"),
            atom("_NET_WM_WINDOW_TYPE_DIALOG"),
        ) {
            let _ = conn.change_property32(PropMode::REPLACE, own, kind, AtomEnum::ATOM, &[dialog]);
        }
        if let (Some(state), Some(modal)) = (atom("_NET_WM_STATE"), atom("_NET_WM_STATE_MODAL")) {
            let _ = conn.change_property32(PropMode::REPLACE, own, state, AtomEnum::ATOM, &[modal]);
        }
        let _ = conn.flush();
    }
}

mod settings {
    //! `QFileDialogPrivate::saveSettings` / `restoreFromSettings`:
    //! `[FileDialog]` in `~/.config/QtProject.conf`.
    use super::*;
    use caspar_settings::Settings;

    #[derive(Default)]
    pub(super) struct Stored {
        pub history: Vec<PathBuf>,
        pub view_mode: Option<model::ViewMode>,
        pub sidebar_width: Option<f32>,
        /// `shortcuts`: the sidebar, which replaces Computer and home
        /// whenever `[FileDialog]` exists (an empty list when the key is
        /// missing, as Qt reads it).
        pub shortcuts: Option<Vec<model::Root>>,
    }

    fn open() -> Option<Settings> {
        Settings::native("QtProject", "").ok()
    }

    pub(super) fn load() -> Stored {
        let Some(settings) = open() else {
            return Stored::default();
        };
        if !settings.child_groups().iter().any(|g| g == "FileDialog") {
            return Stored::default();
        }
        let history = settings
            .value("FileDialog/history")
            .map(|v| v.to_string_list())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|url| {
                url.strip_prefix("file://")
                    .map(|p| PathBuf::from(percent_decode(p)))
            })
            .collect();
        // An unknown view mode reads as List, as Qt reads it.
        let view_mode =
            settings
                .value("FileDialog/viewMode")
                .map(|v| match v.to_qstring().as_str() {
                    "Detail" => model::ViewMode::Detail,
                    _ => model::ViewMode::List,
                });
        let sidebar_width = settings
            .value("FileDialog/sidebarWidth")
            .and_then(|v| v.to_qstring().parse::<f32>().ok())
            .filter(|w| *w >= 0.0);
        let shortcuts = settings
            .value("FileDialog/shortcuts")
            .map(|v| v.to_string_list())
            .unwrap_or_default()
            .iter()
            .filter_map(|url| place_from_url(url))
            .collect();
        Stored {
            history,
            view_mode,
            sidebar_width,
            shortcuts: Some(shortcuts),
        }
    }

    pub(super) fn save(view: &view::DialogView) {
        let Some(mut settings) = open() else { return };
        let model = &view.model;
        settings.set_value(
            "FileDialog/sidebarWidth",
            caspar_settings::value::Value::Int(view.sidebar_width().round() as i32),
        );
        let urls: Vec<String> = model
            .recent()
            .iter()
            .map(|p| format!("file://{}", percent_encode(&p.to_string_lossy())))
            .collect();
        settings.set_value(
            "FileDialog/history",
            caspar_settings::value::Value::StringList(urls),
        );
        let shortcuts = view.places().iter().map(place_url).collect();
        settings.set_value(
            "FileDialog/shortcuts",
            caspar_settings::value::Value::StringList(shortcuts),
        );
        if let Some(dir) = model.root().path() {
            settings.set_value(
                "FileDialog/lastVisited",
                caspar_settings::value::Value::String(format!(
                    "file://{}",
                    percent_encode(&dir.to_string_lossy())
                )),
            );
        }
        let mode = match model.view {
            model::ViewMode::Detail => "Detail",
            model::ViewMode::List => "List",
        };
        settings.set_value(
            "FileDialog/viewMode",
            caspar_settings::value::Value::String(mode.into()),
        );
        settings.set_value(
            "FileDialog/qtVersion",
            caspar_settings::value::Value::String("6.4.2".into()),
        );
        let _ = settings.sync();
    }

    /// A sidebar URL as Qt stores it: `file:` for Computer.
    pub(super) fn place_url(place: &model::Root) -> String {
        match place.path() {
            None => "file:".into(),
            Some(p) => format!("file://{}", percent_encode(&p.to_string_lossy())),
        }
    }

    /// The place a stored sidebar URL names; None for one that is not a
    /// local file (Qt keeps those, but this dialog only reads folders).
    pub(super) fn place_from_url(url: &str) -> Option<model::Root> {
        let rest = url.strip_prefix("file:")?;
        let path = rest.strip_prefix("//").unwrap_or(rest);
        if path.is_empty() {
            Some(model::Root::Computer)
        } else {
            Some(model::Root::Dir(PathBuf::from(percent_decode(path))))
        }
    }

    /// `QUrl::fromLocalFile(path).toString()`: spaces and other characters
    /// outside a path's set are percent-encoded.
    fn percent_encode(path: &str) -> String {
        let mut out = String::new();
        for b in path.bytes() {
            match b {
                b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'.'
                | b'_'
                | b'~'
                | b'/'
                | b'!'
                | b'$'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b';'
                | b'='
                | b':'
                | b'@' => out.push(b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    fn percent_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let Ok(b) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn urls_round_trip() {
            let p = "/tmp/Big Show/ä.xml";
            let url = percent_encode(p);
            assert_eq!(url, "/tmp/Big%20Show/%C3%A4.xml");
            assert_eq!(percent_decode(&url), p);
        }

        #[test]
        fn sidebar_urls_as_qt_stores_them() {
            let home = model::Root::Dir(PathBuf::from("/home/nick/My Shows"));
            assert_eq!(place_url(&model::Root::Computer), "file:");
            assert_eq!(place_url(&home), "file:///home/nick/My%20Shows");
            assert_eq!(place_from_url("file:"), Some(model::Root::Computer));
            assert_eq!(place_from_url("file:///home/nick/My%20Shows"), Some(home));
            assert_eq!(place_from_url("smb://server/share"), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_dialog::Env;

    fn env(desktop: &str, kde: Option<&str>) -> Env {
        Env {
            current_desktop: Some(desktop.into()),
            kde_session_version: kde.map(String::from),
            ..Env::default()
        }
    }

    #[test]
    fn widget_dialog_where_qt_has_no_native_one() {
        if !cfg!(target_os = "linux") {
            return;
        }
        assert!(wanted(&env("KDE", Some("5"))));
        assert!(!wanted(&env("KDE", Some("6"))));
        assert!(!wanted(&env("ubuntu:GNOME", None)));
        assert!(wanted(&env("sway", None)));
    }

    #[test]
    fn request_round_trips() {
        let r = Request {
            title: "Open Rundown".into(),
            mode: Mode::Open,
            directory: Some("/tmp".into()),
            file_name: None,
            filters: vec!["Rundown (*.xml)".into()],
            theme: "Flat".into(),
            font_px: 12.0,
            parent: Some(42),
            gtk3: true,
        };
        assert_eq!(Request::from_json(&r.to_json()), Some(r));
        assert_eq!(
            read_answer(&answer_json(Some(Path::new("/a b.xml")))),
            Some(Some(PathBuf::from("/a b.xml")))
        );
        assert_eq!(read_answer("noise\n{\"path\":null}\n"), Some(None));
    }

    #[test]
    fn no_dialog_from_a_program_that_cannot_show_one() {
        // A test binary never ran child_main: starting it again would run
        // the tests again instead of a dialog.
        assert_eq!(
            run(&request("Open", Mode::Open, None, None, &[], false)),
            None
        );
    }
}
