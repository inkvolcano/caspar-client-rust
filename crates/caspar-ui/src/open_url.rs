//! Links clicked anywhere in the window (About, What's New, release notes,
//! the NDI line): egui leaves them as `OutputCommand::OpenUrl` in each
//! viewport's output. The C++ QLabel/QTextBrowser hands its anchors to
//! `QDesktopServices::openUrl`, which starts the desktop's opener detached
//! and returns at once; this does the same from every viewport's output
//! (dialogs in their own windows included), so the window thread never
//! waits for a browser.

use std::sync::Arc;

use eframe::egui;

/// Opens one URL.
pub type Opener = Arc<dyn Fn(&str) + Send + Sync>;

/// The egui plugin that takes the `OpenUrl` commands out of every pass's
/// output and gives them to its opener.
pub struct OpenUrls {
    opener: Opener,
}

impl OpenUrls {
    /// With the system's opener ([`caspar_updater::platform::open_url`]).
    pub fn system() -> Self {
        Self::with_opener(Arc::new(|url: &str| {
            if !caspar_updater::platform::open_url(url) {
                log::warn!("Could not open {url}");
            }
        }))
    }

    /// With `opener` (tests).
    pub fn with_opener(opener: Opener) -> Self {
        Self { opener }
    }
}

impl egui::Plugin for OpenUrls {
    fn debug_name(&self) -> &'static str {
        "caspar_ui::open_url::OpenUrls"
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        output
            .platform_output
            .commands
            .retain(|command| match command {
                egui::OutputCommand::OpenUrl(open) => {
                    (self.opener)(&open.url);
                    false
                }
                egui::OutputCommand::CopyText(_)
                | egui::OutputCommand::TextSelectionSettled(_)
                | egui::OutputCommand::CopyImage(_) => true,
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn a_clicked_link_goes_to_the_opener_and_not_to_egui() {
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = opened.clone();
        let ctx = egui::Context::default();
        ctx.add_plugin(OpenUrls::with_opener(Arc::new(move |url: &str| {
            seen.lock().unwrap().push(url.to_string());
        })));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab("http://casparcg.com/"));
            ui.ctx().copy_text("kept".into());
        });
        out.textures_delta.clear();
        assert_eq!(*opened.lock().unwrap(), ["http://casparcg.com/"]);
        assert!(!out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))));
        assert_eq!(out.platform_output.commands.len(), 1);
    }
}
