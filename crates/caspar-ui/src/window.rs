//! The main window's size and title rules (`MainWindow`).

use eframe::egui::{Context, Vec2, ViewportCommand};

/// MainWindow.ui's geometry: the window opens at 1460x950.
pub const DEFAULT_SIZE: Vec2 = Vec2::new(1460.0, 950.0);

/// `Rundown::DEFAULT_NAME` (Global.h): the unsaved rundown's name.
pub const DEFAULT_RUNDOWN_NAME: &str = "New Rundown";

/// `QFileInfo::baseName()`: the file name up to its first dot. Qt splits on
/// `/` everywhere and also on `\` on Windows.
fn base_name(path: &str) -> &str {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    let name = path.rsplit(separators).next().unwrap_or(path);
    name.split('.').next().unwrap_or(name)
}

/// `MainWindow::activeRundownChanged`: "`<title> - <path>`", or the bare title
/// while the active rundown is the default one.
pub fn title_with_rundown(application_title: &str, rundown_path: &str) -> String {
    if base_name(rundown_path) == DEFAULT_RUNDOWN_NAME {
        application_title.to_string()
    } else {
        format!("{application_title} - {rundown_path}")
    }
}

/// What `MainWindow::constrainToScreen` does to a window of `inner` size on a
/// screen whose usable area is `available`: the maximum size becomes the
/// screen's, and a window larger than the screen shrinks to fit. Returns the
/// new size when it has to change.
pub fn constrained_size(inner: Vec2, available: Vec2) -> Option<Vec2> {
    let fitted = inner.min(available);
    (fitted != inner).then_some(fitted)
}

/// Keeps the window on its screen, as `constrainToScreen` does after the
/// window opens and after every layout rebuild. egui reports the monitor's
/// size, not Qt's available geometry (which leaves out the task bar), so the
/// cap is the monitor size. Moving the window back onto the screen is left
/// to the window manager: winit cannot tell where the screen starts.
#[derive(Default)]
pub struct ScreenClamp {
    applied_for: Option<Vec2>,
}

impl ScreenClamp {
    /// Call once per frame. Sends the commands only when the monitor changed
    /// or the window grew past it.
    pub fn apply(&mut self, ctx: &Context) {
        let (monitor, inner) = ctx.input(|i| {
            let v = i.viewport();
            (v.monitor_size, v.inner_rect.map(|r| r.size()))
        });
        let Some(available) = monitor.filter(|m| m.x > 0.0 && m.y > 0.0) else {
            return;
        };
        if self.applied_for != Some(available) {
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(available));
            self.applied_for = Some(available);
        }
        if let Some(size) = inner.and_then(|inner| constrained_size(inner, available)) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rundown_shows_the_bare_title() {
        assert_eq!(
            title_with_rundown("CasparCG Client", "New Rundown"),
            "CasparCG Client"
        );
        // baseName stops at the first dot, so a saved "New Rundown.xml" too.
        assert_eq!(
            title_with_rundown("CasparCG Client", "/shows/New Rundown.xml"),
            "CasparCG Client"
        );
    }

    #[test]
    fn a_saved_rundown_shows_its_path() {
        assert_eq!(
            title_with_rundown("CasparCG Client", "/shows/news.xml"),
            "CasparCG Client - /shows/news.xml"
        );
        // "New Rundown 2" is not the default name.
        assert_eq!(
            title_with_rundown("T", "/shows/New Rundown 2.xml"),
            "T - /shows/New Rundown 2.xml"
        );
    }

    #[test]
    fn a_window_larger_than_the_screen_shrinks() {
        let screen = Vec2::new(1366.0, 768.0);
        assert_eq!(
            constrained_size(DEFAULT_SIZE, screen),
            Some(Vec2::new(1366.0, 768.0))
        );
        assert_eq!(
            constrained_size(Vec2::new(1000.0, 900.0), screen),
            Some(Vec2::new(1000.0, 768.0))
        );
        assert_eq!(constrained_size(Vec2::new(800.0, 600.0), screen), None);
    }
}
