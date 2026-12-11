//! `TemplateInstaller` as the cache server and the relay client use it: the
//! receiving half of a template push.
//!
//! [`TemplatePacks`] is what those two call. [`InstallerPacks`] is the real
//! one, over `caspar_ops::template_installer` and this crate's [`Settings`]
//! (the original's installer read the same configuration rows from the
//! database inside each call).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use caspar_common::qt_json::Json;
use caspar_ops::host::{ConfigStore, DeviceInfo};
use caspar_ops::template_installer::{self as installer, Throttle};

use crate::settings::Settings;

pub use caspar_ops::template_installer::{is_protected, is_safe_relative_path, is_safe_segment};

/// `TemplateInstaller`, as a trait so tests can stand in for the file system.
pub trait TemplatePacks: Send + Sync {
    /// `TemplatePushEnabled`.
    fn is_enabled(&self) -> bool;
    /// `TemplatePushToken`, trimmed.
    fn token(&self) -> String;
    /// Where packs live.
    fn templates_root(&self) -> String;
    /// Who this client is, for a pusher that has only an address.
    fn identify(&self) -> Json;
    /// Wrong tokens from `peer` have it blocked for now.
    fn is_throttled(&self, peer: &str) -> bool;
    /// `peer` sent a wrong token.
    fn note_bad_token(&self, peer: &str);
    /// `peer` sent the right token: its count is cleared.
    fn note_good_token(&self, peer: &str);
    /// Relative path -> digest; Git blob digests when `git_style`.
    fn pack_digests(&self, pack: &str, git_style: bool) -> BTreeMap<String, String>;
    /// The packs on this machine.
    fn list_packs(&self) -> Json;
    /// The description and whether the pack was found.
    fn describe_pack(&self, pack: &str) -> (Json, bool);
    /// The HTTP status to answer with, and the reason when it is not 200.
    fn install_file(
        &self,
        pack: &str,
        relative_path: &str,
        body: &[u8],
        expected_sha1: &str,
    ) -> (u16, String);
}

/// The installer on this machine's template folder.
pub struct InstallerPacks {
    settings: Arc<dyn Settings>,
    throttle: Mutex<Throttle>,
}

impl InstallerPacks {
    /// Reads its settings and devices from `settings` on every call.
    pub fn new(settings: Arc<dyn Settings>) -> Self {
        Self {
            settings,
            throttle: Mutex::new(Throttle::new()),
        }
    }

    fn config(&self) -> SettingsConfig<'_> {
        SettingsConfig(&*self.settings)
    }
}

/// [`Settings`] as caspar-ops' configuration store.
struct SettingsConfig<'a>(&'a dyn Settings);

impl ConfigStore for SettingsConfig<'_> {
    fn get(&self, name: &str) -> String {
        self.0.get(name)
    }
    fn set(&mut self, name: &str, value: &str) {
        self.0.set(name, value);
    }
}

impl TemplatePacks for InstallerPacks {
    fn is_enabled(&self) -> bool {
        installer::is_enabled(&self.config())
    }

    fn token(&self) -> String {
        installer::token(&self.config())
    }

    fn templates_root(&self) -> String {
        let devices: Vec<DeviceInfo> = self
            .settings
            .devices()
            .into_iter()
            .map(|d| DeviceInfo {
                name: d.name,
                template_path: d.template_path,
                ..DeviceInfo::default()
            })
            .collect();
        installer::templates_root(&self.config(), &devices)
    }

    fn identify(&self) -> Json {
        installer::identify(&self.config(), &self.templates_root())
    }

    fn is_throttled(&self, peer: &str) -> bool {
        self.throttle.lock().unwrap().is_throttled(peer)
    }

    fn note_bad_token(&self, peer: &str) {
        self.throttle.lock().unwrap().note_bad_token(peer);
    }

    fn note_good_token(&self, peer: &str) {
        self.throttle.lock().unwrap().note_good_token(peer);
    }

    fn pack_digests(&self, pack: &str, git_style: bool) -> BTreeMap<String, String> {
        installer::pack_digests(&self.templates_root(), pack, git_style)
    }

    fn list_packs(&self) -> Json {
        installer::list_packs(&self.templates_root())
    }

    fn describe_pack(&self, pack: &str) -> (Json, bool) {
        installer::describe_pack(&self.templates_root(), pack)
    }

    fn install_file(
        &self,
        pack: &str,
        relative_path: &str,
        body: &[u8],
        expected_sha1: &str,
    ) -> (u16, String) {
        match installer::install_file(
            &self.templates_root(),
            pack,
            relative_path,
            body,
            expected_sha1,
        ) {
            Ok(()) => (200, String::new()),
            Err(e) => (e.status, e.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Device, MemorySettings};

    #[test]
    fn root_falls_back_to_the_first_device_with_a_template_path() {
        let settings = MemorySettings::new();
        settings.set_devices(vec![
            Device {
                name: "A".into(),
                template_path: " ".into(),
            },
            Device {
                name: "B".into(),
                template_path: "/srv/templates".into(),
            },
        ]);
        let packs = InstallerPacks::new(Arc::new(settings));
        assert_eq!(packs.templates_root(), "/srv/templates");
    }

    // difference: sheets/templatepacks-src-template-packs-rs-implemented
    #[test]
    fn installs_through_caspar_ops_and_refuses_protected_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().to_string();
        let settings = MemorySettings::new()
            .with("TemplatePushPath", &root)
            .with("TemplatePushEnabled", "true")
            .with("TemplatePushToken", " secret ");
        let packs = InstallerPacks::new(Arc::new(settings));
        assert!(packs.is_enabled());
        assert_eq!(packs.token(), "secret");
        assert_eq!(
            packs.install_file("show", "a/b.html", b"hi", ""),
            (200, String::new())
        );
        assert_eq!(packs.install_file("show", "project.js", b"x", "").0, 409);
        assert_eq!(packs.install_file("..", "a.html", b"x", "").0, 400);
        let digests = packs.pack_digests("show", false);
        assert_eq!(digests.keys().collect::<Vec<_>>(), ["a/b.html"]);
        assert!(packs.describe_pack("show").1);
        for _ in 0..5 {
            packs.note_bad_token("10.0.0.9");
        }
        assert!(packs.is_throttled("10.0.0.9"));
        packs.note_good_token("10.0.0.9");
        assert!(!packs.is_throttled("10.0.0.9"));
    }
}
