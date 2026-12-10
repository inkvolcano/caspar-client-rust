//! The file dialogs, chosen as Qt chooses them on Linux (work item 390).
//!
//! `QFileDialog::getOpenFileName` and friends show the platform theme's
//! native dialog. On GNOME (and the other GTK desktops) Qt 6.4 loads its
//! `gtk3` platform theme, which Ubuntu installs with Qt
//! (`qt6-gtk-platformtheme` is recommended by `libqt6gui6`), and that opens
//! GTK 3's own `GtkFileChooserDialog` inside the application
//! (`qgtk3dialoghelpers.cpp`), not the desktop portal's dialog. rfd's
//! portal backend asked xdg-desktop-portal-gnome instead, which draws a
//! GTK 4 chooser with different buttons and layout. So on those desktops
//! this opens the same GTK 3 dialog with Qt's settings; elsewhere it is
//! Qt's own widget dialog where Qt 6 has no native one (Plasma 5, sway,
//! ...: `crate::qt_file_dialog`), and rfd's portal dialog on Plasma 6, Windows
//! and macOS. See `docs/visual/linux-desktops.md`.
//!
//! Both the GTK 3 chooser and Qt's widget dialog run in a child process of
//! the client (`crate::qt_file_dialog::spawn`), waited for on a thread of
//! their own, so the window keeps playing behind them as the original's
//! nested event loop did ([`FileDialog::launch`]).
//!
//! The builder has rfd's names so the callers only swap the type. The GTK
//! dialogs are in builds with the `gtk-dialogs` feature (releases); others
//! keep the portal.

use std::path::{Path, PathBuf};

/// One dialog's settings: rfd's builder, kept as data so either backend
/// can show it.
#[derive(Clone, Debug, Default)]
pub struct FileDialog {
    title: String,
    directory: Option<PathBuf>,
    file_name: Option<String>,
    filters: Vec<(String, Vec<String>)>,
}

/// What a dialog asks for (`QFileDialogOptions::FileMode`/`AcceptMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `getOpenFileName`.
    Open,
    /// `getSaveFileName`.
    Save,
    /// `getExistingDirectory`.
    Folder,
}

impl FileDialog {
    /// `rfd::FileDialog::new`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The window title.
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The folder it starts in.
    pub fn set_directory(mut self, path: impl AsRef<Path>) -> Self {
        self.directory = Some(path.as_ref().to_path_buf());
        self
    }

    /// The name a save dialog starts with.
    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// A name filter: `name` and its extensions without `*.`.
    pub fn add_filter(mut self, name: impl Into<String>, extensions: &[impl ToString]) -> Self {
        self.filters.push((
            name.into(),
            extensions.iter().map(ToString::to_string).collect(),
        ));
        self
    }

    /// `getOpenFileName`: the chosen file, None on Cancel.
    pub fn pick_file(self) -> Option<PathBuf> {
        self.show(Mode::Open)
    }

    /// `getSaveFileName`.
    pub fn save_file(self) -> Option<PathBuf> {
        self.show(Mode::Save)
    }

    /// `getExistingDirectory`.
    pub fn pick_folder(self) -> Option<PathBuf> {
        self.show(Mode::Folder)
    }

    fn show(self, mode: Mode) -> Option<PathBuf> {
        if let Some(request) = self.child_request(mode) {
            if let Some(answer) = crate::qt_file_dialog::run(&request) {
                return answer;
            }
        }
        self.show_rfd(mode)
    }

    /// Starts the dialog without waiting when it is Qt's widget dialog or
    /// GTK 3's chooser (both shown by a child process, so the window keeps
    /// playing): the answer arrives on the receiver. None for the
    /// portal's dialog (or no child could start), which the caller opens.
    pub fn launch(&self, mode: Mode) -> Option<std::sync::mpsc::Receiver<Option<PathBuf>>> {
        crate::qt_file_dialog::spawn(&self.child_request(mode)?)
    }

    /// The child's request: Qt's widget dialog where Qt 6 has no native
    /// one, GTK 3's chooser where Qt loads its gtk3 theme (releases).
    fn child_request(&self, mode: Mode) -> Option<crate::qt_file_dialog::Request> {
        let env = Env::from_process();
        let gtk3 = cfg!(all(target_os = "linux", feature = "gtk-dialogs")) && qt_uses_gtk3(&env);
        if !gtk3 && !crate::qt_file_dialog::wanted(&env) {
            return None;
        }
        let filters: Vec<String> = self
            .filters
            .iter()
            .map(|(name, extensions)| qt_filter(name, extensions))
            .collect();
        let mode = match mode {
            Mode::Open => crate::qt_file_dialog::Mode::Open,
            Mode::Save => crate::qt_file_dialog::Mode::Save,
            Mode::Folder => crate::qt_file_dialog::Mode::Folder,
        };
        Some(crate::qt_file_dialog::request(
            &self.title,
            mode,
            self.directory.as_deref(),
            self.file_name.as_deref(),
            &filters,
            gtk3,
        ))
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "a native file dialog; PR #291 (Keep playout running behind file dialogs) moves it off the frame"
    )]
    fn show_rfd(self, mode: Mode) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(&self.title);
        for (name, extensions) in &self.filters {
            dialog = dialog.add_filter(name, extensions);
        }
        if let Some(directory) = &self.directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = &self.file_name {
            dialog = dialog.set_file_name(name);
        }
        match mode {
            Mode::Open => dialog.pick_file(),
            Mode::Save => dialog.save_file(),
            Mode::Folder => dialog.pick_folder(),
        }
    }

    /// The GTK filter name Qt gives a filter: the name filter's text up to
    /// its `(`, so `"Rundown (*.xml)"` is shown as `"Rundown "`
    /// (`QGtk3FileDialogHelper::setNameFilters`); the extensions joined
    /// when there is no name.
    pub fn gtk_filter_name(name: &str, extensions: &[String]) -> String {
        if name.is_empty() {
            extensions
                .iter()
                .map(|e| pattern(e))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            // The callers split Qt's "Rundown (*.xml)" at " (", dropping the
            // space Qt keeps.
            format!("{name} ")
        }
    }
}

/// The pattern for one of the callers' extensions: `*` (from Qt's
/// `All Files (*)`) is every file, not `*.*`, which would leave out files
/// without a dot.
pub fn pattern(extension: &str) -> String {
    if extension == "*" {
        "*".into()
    } else {
        format!("*.{extension}")
    }
}

/// The Qt name filter the callers split: `Rundown (*.xml)`.
pub fn qt_filter(name: &str, extensions: &[String]) -> String {
    let patterns: Vec<String> = extensions.iter().map(|e| pattern(e)).collect();
    if name.is_empty() {
        patterns.join(" ")
    } else {
        format!("{name} ({})", patterns.join(" "))
    }
}

/// What decides Qt's platform theme.
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// `QT_QPA_PLATFORMTHEME`.
    pub platform_theme: Option<String>,
    /// `XDG_CURRENT_DESKTOP`.
    pub current_desktop: Option<String>,
    /// `KDE_FULL_SESSION`.
    pub kde_full_session: bool,
    /// `DESKTOP_SESSION`.
    pub desktop_session: Option<String>,
    /// `KDE_SESSION_VERSION` (5 on Plasma 5, 6 on Plasma 6).
    pub kde_session_version: Option<String>,
    /// Inside a Flatpak or Snap (Qt then prefers the portal).
    pub sandboxed: bool,
    /// The Qt 6 platform theme plugins installed, by key (`gtk3`, `kde`,
    /// `xdgdesktopportal`, ...); None when not looked up (taken as all).
    pub theme_plugins: Option<Vec<String>>,
}

impl Env {
    /// Whether Qt would find the platform theme plugin `key`.
    pub fn has_theme_plugin(&self, key: &str) -> bool {
        self.theme_plugins
            .as_ref()
            .is_none_or(|keys| keys.iter().any(|k| k.eq_ignore_ascii_case(key)))
    }
}

/// The keys of the Qt 6 platform theme plugins in Qt's plugin folders
/// (`QT_PLUGIN_PATH`, then the distribution's), from their file names:
/// `libqgtk3.so` is `gtk3`, `libqxdgdesktopportal.so` also answers
/// `flatpak` and `snap`, plasma-integration's `KDEPlasmaPlatformTheme6.so`
/// is `kde`.
pub fn qt_theme_plugins() -> Vec<String> {
    let mut keys = Vec::new();
    for dir in crate::qt_file_dialog::qt_plugin_dirs() {
        let Ok(entries) = std::fs::read_dir(dir.join("platformthemes")) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".so") else {
                continue;
            };
            if stem.starts_with("KDEPlasmaPlatformTheme") {
                keys.push("kde".to_string());
                continue;
            }
            let stem = stem.strip_prefix("lib").unwrap_or(stem);
            keys.push(stem.to_string());
            if let Some(short) = stem.strip_prefix('q') {
                keys.push(short.to_string());
            }
            if stem == "qxdgdesktopportal" {
                keys.extend(["flatpak".to_string(), "snap".to_string()]);
            }
        }
    }
    keys
}

impl Env {
    /// The process's environment.
    pub fn from_process() -> Self {
        let var = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
        Self {
            platform_theme: var("QT_QPA_PLATFORMTHEME"),
            current_desktop: var("XDG_CURRENT_DESKTOP"),
            kde_full_session: var("KDE_FULL_SESSION").is_some(),
            desktop_session: var("DESKTOP_SESSION"),
            kde_session_version: var("KDE_SESSION_VERSION"),
            sandboxed: Path::new("/.flatpak-info").exists() || var("SNAP").is_some(),
            theme_plugins: Some(qt_theme_plugins()),
        }
    }
}

/// `QGenericUnixServices::desktopEnvironment` (Qt 6.4).
pub fn desktop_environment(env: &Env) -> String {
    if let Some(desktop) = &env.current_desktop {
        return desktop.to_uppercase();
    }
    if env.kde_full_session {
        return "KDE".into();
    }
    match env.desktop_session.as_deref() {
        Some("gnome") => "GNOME".into(),
        Some("xfce") => "XFCE".into(),
        _ => "UNKNOWN".into(),
    }
}

/// Whether the C++ client's file dialogs are GTK 3's: the first platform
/// theme Qt 6.4 tries is `gtk3` (`QGenericUnixTheme::themeNames`, with
/// `QT_QPA_PLATFORMTHEME` and the sandbox portal theme in front).
pub fn qt_uses_gtk3(env: &Env) -> bool {
    // QT_QPA_PLATFORMTHEME goes in front, but a name with no Qt 6 plugin
    // (qt5ct, set for Qt 5 apps) is passed over for the desktop's themes.
    if let Some(theme) = env
        .platform_theme
        .as_ref()
        .filter(|t| env.has_theme_plugin(t))
    {
        return theme == "gtk3";
    }
    if !env.has_theme_plugin("gtk3") {
        return false;
    }
    if env.sandboxed {
        return false;
    }
    let desktop = desktop_environment(env);
    let gtk_based = ["GNOME", "X-CINNAMON", "UNITY", "MATE", "XFCE", "LXDE"];
    // themeNames() lists one theme per desktop name and Qt loads the first
    // that exists: "KDE" alone (not inside a list) is the KDE theme; other
    // names ("UBUNTU" in "ubuntu:GNOME") name no theme and are passed over.
    desktop != "KDE" && desktop.split(':').any(|name| gtk_based.contains(&name))
}

/// In the dialog's child process: GTK 3's chooser for `request`.
pub(crate) fn show_gtk3_child(request: &crate::qt_file_dialog::Request) -> Option<PathBuf> {
    #[cfg(all(target_os = "linux", feature = "gtk-dialogs"))]
    {
        let mut dialog = FileDialog::new().set_title(request.title.clone());
        if let Some(directory) = &request.directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = &request.file_name {
            dialog = dialog.set_file_name(name.clone());
        }
        for filter in &request.filters {
            for (name, extensions) in crate::settings_host::qt_filters(filter) {
                dialog = dialog.add_filter(name, &extensions);
            }
        }
        let mode = match request.mode {
            crate::qt_file_dialog::Mode::Open => Mode::Open,
            crate::qt_file_dialog::Mode::Save => Mode::Save,
            crate::qt_file_dialog::Mode::Folder => Mode::Folder,
        };
        gtk3::show(&dialog, mode, request.parent).flatten()
    }
    #[cfg(not(all(target_os = "linux", feature = "gtk-dialogs")))]
    {
        let _ = request;
        None
    }
}

#[cfg(all(target_os = "linux", feature = "gtk-dialogs"))]
mod gtk3 {
    use super::{pattern, FileDialog, Mode};
    use gtk::prelude::*;
    use std::path::PathBuf;

    /// Shows the dialog as `QGtk3FileDialogHelper` does; None when GTK
    /// cannot start (no display), so the caller falls back to rfd.
    pub(super) fn show(
        settings: &FileDialog,
        mode: Mode,
        parent: Option<u32>,
    ) -> Option<Option<PathBuf>> {
        // In the dialog's own process (crate::qt_file_dialog::spawn): the
        // window's thread keeps running, and its GTK (template preview) is
        // another process's.
        gtk::init().ok()?;
        let action = match mode {
            Mode::Open => gtk::FileChooserAction::Open,
            Mode::Save => gtk::FileChooserAction::Save,
            Mode::Folder => gtk::FileChooserAction::SelectFolder,
        };
        // gtk_file_chooser_dialog_new("", nullptr, OPEN, Cancel, OK) and
        // then applyOptions().
        let dialog = gtk::FileChooserDialog::with_buttons(
            Some(""),
            None::<&gtk::Window>,
            gtk::FileChooserAction::Open,
            &[
                ("_Cancel", gtk::ResponseType::Cancel),
                ("_OK", gtk::ResponseType::Ok),
            ],
        );
        dialog.set_title(&settings.title);
        dialog.set_local_only(true);
        dialog.set_action(action);
        dialog.set_select_multiple(false);
        dialog.set_do_overwrite_confirmation(true);
        dialog.set_create_folders(true);
        // The preview Qt adds is hidden until a picture is selected.
        let preview = gtk::Image::new();
        dialog.set_preview_widget(&preview);
        dialog.set_preview_widget_active(false);
        dialog.connect_update_preview(move |chooser| {
            // QGtk3FileDialogHelper::onUpdatePreview: only a regular file
            // ("If a named pipe, this may hang").
            let picture = chooser
                .preview_filename()
                .filter(|file| std::fs::metadata(file).is_ok_and(|m| m.is_file()))
                .and_then(|file| gtk::gdk_pixbuf::Pixbuf::from_file_at_size(file, 220, 220).ok());
            preview.set_from_pixbuf(picture.as_ref());
            chooser.set_preview_widget_active(picture.is_some());
        });
        for (name, extensions) in &settings.filters {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(&FileDialog::gtk_filter_name(name, extensions)));
            for extension in extensions {
                filter.add_pattern(&pattern(extension));
            }
            dialog.add_filter(filter);
        }
        if let Some(directory) = &settings.directory {
            dialog.set_current_folder(directory);
        }
        if let Some(name) = &settings.file_name {
            if mode == Mode::Save {
                dialog.set_current_name(name);
            } else {
                dialog.set_filename(name);
            }
        }
        if let Some(button) = dialog.widget_for_response(gtk::ResponseType::Ok) {
            if let Ok(button) = button.downcast::<gtk::Button>() {
                button.set_label(if mode == Mode::Save { "_Save" } else { "_Open" });
            }
        }
        if let Some(button) = dialog.widget_for_response(gtk::ResponseType::Cancel) {
            if let Ok(button) = button.downcast::<gtk::Button>() {
                button.set_label("_Cancel");
            }
        }
        // QGtk3Dialog::show: on X11 transient for the Qt window
        // (XSetTransientForHint), then the modal hint, then show and focus.
        // GTK gives no X11 id without gdkx11, so the mapped window is found
        // by this process's id.
        let on_x11 =
            gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkX11Display");
        if let (Some(parent), true) = (parent, on_x11) {
            dialog.connect_map_event(move |_, _| {
                if let Some(own) = crate::qt_file_dialog::x11::window_of_this_process() {
                    crate::qt_file_dialog::x11::set_transient_for(own, parent);
                }
                gtk::glib::Propagation::Proceed
            });
        }
        dialog.set_modal(true);
        let answer = match dialog.run() {
            gtk::ResponseType::Ok => dialog.filename(),
            _ => None,
        };
        dialog.close();
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(desktop: &str) -> Env {
        Env {
            current_desktop: Some(desktop.into()),
            ..Env::default()
        }
    }

    #[test]
    fn gtk3_where_qt_loads_its_gtk3_theme() {
        // Ubuntu's session: "ubuntu" is no theme, so Qt loads gtk3 (seen in
        // the C++ client on GNOME 46).
        assert!(qt_uses_gtk3(&env("ubuntu:GNOME")));
        assert!(qt_uses_gtk3(&env("GNOME")));
        assert!(qt_uses_gtk3(&env("X-Cinnamon")));
        assert!(qt_uses_gtk3(&env("XFCE")));
        assert!(!qt_uses_gtk3(&env("KDE")));
        assert!(!qt_uses_gtk3(&env("sway")));
        let forced = Env {
            platform_theme: Some("gtk3".into()),
            ..env("KDE")
        };
        assert!(qt_uses_gtk3(&forced));
        let portal = Env {
            platform_theme: Some("xdgdesktopportal".into()),
            ..env("GNOME")
        };
        assert!(!qt_uses_gtk3(&portal));
        let gnome_session = Env {
            desktop_session: Some("gnome".into()),
            ..Env::default()
        };
        assert!(qt_uses_gtk3(&gnome_session));
    }

    #[test]
    fn plasma_5_gets_qts_own_widget_dialog() {
        // Qt 6 on Plasma 5 finds no "kde" theme with dialogs and shows its
        // own widget dialog (crate::qt_file_dialog); Plasma 6's Qt 6 KDE
        // theme shows KDE's, as the portal does.
        assert!(!qt_uses_gtk3(&env("KDE")));
        let session = Env {
            kde_full_session: true,
            kde_session_version: Some("5".into()),
            ..Env::default()
        };
        assert_eq!(desktop_environment(&session), "KDE");
        assert!(!qt_uses_gtk3(&session));
        if cfg!(target_os = "linux") {
            assert!(crate::qt_file_dialog::wanted(&session));
            let plasma6 = Env {
                kde_session_version: Some("6".into()),
                ..session
            };
            assert!(!crate::qt_file_dialog::wanted(&plasma6));
        }
        assert_eq!(qt_filter("Rundown", &["xml".into()]), "Rundown (*.xml)");
        // Qt's "All Files (*)" matches every file, dot or not.
        assert_eq!(qt_filter("All Files", &["*".into()]), "All Files (*)");
        assert_eq!(pattern("*"), "*");
    }

    #[test]
    fn platform_themes_only_count_when_qt_has_the_plugin() {
        let installed = |keys: &[&str]| Some(keys.iter().map(|k| k.to_string()).collect());
        // qt5ct for Qt 5 apps: Qt 6 passes over it and GNOME's gtk3 wins.
        let qt5ct = Env {
            platform_theme: Some("qt5ct".into()),
            theme_plugins: installed(&["gtk3", "qgtk3", "xdgdesktopportal"]),
            ..env("ubuntu:GNOME")
        };
        assert!(qt_uses_gtk3(&qt5ct));
        // Without qt6-gtk-platformtheme Qt's GNOME theme has no dialog of
        // its own: Qt's widget dialog.
        let no_gtk3 = Env {
            theme_plugins: installed(&["xdgdesktopportal"]),
            ..env("ubuntu:GNOME")
        };
        assert!(!qt_uses_gtk3(&no_gtk3));
        if cfg!(target_os = "linux") {
            assert!(crate::qt_file_dialog::wanted(&no_gtk3));
            // Plasma 6 without plasma-integration's Qt 6 theme.
            let bare_plasma6 = Env {
                kde_session_version: Some("6".into()),
                theme_plugins: installed(&[]),
                ..env("KDE")
            };
            assert!(crate::qt_file_dialog::wanted(&bare_plasma6));
        }
    }

    #[test]
    fn filter_names_keep_qts_trailing_space() {
        assert_eq!(
            FileDialog::gtk_filter_name("Rundown", &["xml".into()]),
            "Rundown "
        );
        assert_eq!(
            FileDialog::gtk_filter_name("", &["png".into(), "jpg".into()]),
            "*.png, *.jpg"
        );
    }
}
