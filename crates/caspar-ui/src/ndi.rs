//! The NDI panel in the shell: the real [`caspar_panel_ndi::NdiPanelView`]
//! over the process-wide NDI manager, and the shell's [`Config`] as its
//! configuration store.
//!
//! Panels draw while the dock holds the shell immutably, so the panel's
//! writes go into [`ConfigWrites`] and are applied to the shell's config after
//! the dock has drawn ([`ConfigWrites::apply`]).

use caspar_panel_ndi::{ConfigStore, ManagerBackend, NdiPanelView};

use crate::config::Config;

impl ConfigStore for Config {
    fn get(&self, name: &str) -> String {
        Config::get(self, name).to_string()
    }

    fn set(&mut self, name: &str, value: &str) {
        Config::set(self, name, value);
    }
}

/// A config read through, with writes held back until the frame is drawn.
pub struct ConfigWrites<'a> {
    base: &'a Config,
    writes: Vec<(String, String)>,
}

impl<'a> ConfigWrites<'a> {
    /// Reads through `base`, with no writes yet.
    pub fn new(base: &'a Config) -> Self {
        Self {
            base,
            writes: Vec::new(),
        }
    }

    /// The writes, in order.
    pub fn into_writes(self) -> Vec<(String, String)> {
        self.writes
    }

    /// Apply writes taken with [`into_writes`](Self::into_writes).
    pub fn apply(config: &mut Config, writes: Vec<(String, String)>) {
        for (name, value) in writes {
            config.set(name, value);
        }
    }
}

impl ConfigStore for ConfigWrites<'_> {
    fn get(&self, name: &str) -> String {
        match self.writes.iter().rev().find(|(n, _)| n == name) {
            Some((_, value)) => value.clone(),
            None => self.base.get(name).to_string(),
        }
    }

    fn set(&mut self, name: &str, value: &str) {
        self.writes.push((name.to_string(), value.to_string()));
    }
}

/// The shell's NDI panel. Built with the window; NDI itself starts the first
/// time the panel is drawn.
pub fn panel(config: &Config, safe_start: bool) -> NdiPanelView {
    NdiPanelView::new(Box::new(ManagerBackend::new()), safe_start, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_panel_ndi::{NdiPanel, Notice};

    #[test]
    fn writes_read_back_before_they_are_applied() {
        let mut config = Config::schema_defaults();
        let mut writes = ConfigWrites::new(&config);
        assert_eq!(ConfigStore::get(&writes, "Theme"), "Flat");
        writes.set("NdiLayout", "2x1");
        writes.set("NdiLayout", "3x1");
        assert_eq!(ConfigStore::get(&writes, "NdiLayout"), "3x1");
        let pending = writes.into_writes();
        assert_eq!(config.get("NdiLayout"), "");
        ConfigWrites::apply(&mut config, pending);
        assert_eq!(config.get("NdiLayout"), "3x1");
    }

    #[test]
    fn a_safe_start_shows_the_safe_start_notice() {
        let mut config = Config::schema_defaults();
        let mut panel = NdiPanel::new(Box::new(ManagerBackend::new()), true, &config);
        panel.start(&mut config, std::time::Instant::now());
        assert_eq!(panel.notice(), Some(Notice::SafeStart));
    }
}
