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
//! rfd, as before. See `docs/visual/linux-desktops.md`.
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
        #[cfg(all(target_os = "linux", feature = "gtk-dialogs"))]
        if qt_uses_gtk3(&Env::from_process()) {
            if let Some(answer) = gtk3::show(&self, mode) {
                return answer;
            }
        }
        self.show_rfd(mode)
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
                .map(|e| format!("*.{e}"))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            // The callers split Qt's "Rundown (*.xml)" at " (", dropping the
            // space Qt keeps.
            format!("{name} ")
        }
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
    /// Inside a Flatpak or Snap (Qt then prefers the portal).
    pub sandboxed: bool,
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
            sandboxed: Path::new("/.flatpak-info").exists() || var("SNAP").is_some(),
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
    if let Some(theme) = &env.platform_theme {
        return theme == "gtk3";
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

#[cfg(all(target_os = "linux", feature = "gtk-dialogs"))]
mod gtk3 {
    use super::{FileDialog, Mode};
    use gtk::prelude::*;
    use std::path::PathBuf;

    /// Shows the dialog as `QGtk3FileDialogHelper` does; None when GTK
    /// cannot start (no display), so the caller falls back to rfd.
    pub(super) fn show(settings: &FileDialog, mode: Mode) -> Option<Option<PathBuf>> {
        // On this (the window's) thread, as the template preview's GTK.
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
            let picture = chooser
                .preview_filename()
                .and_then(|file| gtk::gdk_pixbuf::Pixbuf::from_file_at_size(file, 220, 220).ok());
            preview.set_from_pixbuf(picture.as_ref());
            chooser.set_preview_widget_active(picture.is_some());
        });
        for (name, extensions) in &settings.filters {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(&FileDialog::gtk_filter_name(name, extensions)));
            for extension in extensions {
                filter.add_pattern(&format!("*.{extension}"));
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
        // QGtk3Dialog::show: modal hint, then show and focus.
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

    // difference: ui/file-dialogs-desktops-without-qt-6
    #[test]
    fn plasma_gets_the_portal_not_a_qt_widget_dialog() {
        // Qt 6 on Plasma 5 finds no "kde" theme and shows its own widget
        // dialog; here the portal's (rfd) is shown.
        assert!(!qt_uses_gtk3(&env("KDE")));
        let session = Env {
            kde_full_session: true,
            ..Env::default()
        };
        assert_eq!(desktop_environment(&session), "KDE");
        assert!(!qt_uses_gtk3(&session));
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
