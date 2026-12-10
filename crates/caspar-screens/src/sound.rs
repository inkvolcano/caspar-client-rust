//! Windows system sounds by alias, as Qt's Windows platform plugin plays them
//! for message boxes and menus (`qwindowsuiaaccessibility.cpp`,
//! `playSystemSound`). Qt plays no sounds on other systems, and neither does
//! this.
//!
//! A sound plays only when the operator's sound scheme gives it a file: Qt
//! reads `HKCU\AppEvents\Schemes\Apps\.Default\<alias>\.Current` first and
//! passes `SND_NODEFAULT`, so a sound set to "(None)" stays silent rather
//! than falling back to the default ding.

/// The registry key Qt reads to decide whether `alias` has a sound.
pub fn scheme_key(alias: &str) -> String {
    format!("AppEvents\\Schemes\\Apps\\.Default\\{alias}\\.Current")
}

/// Plays the system sound `alias` (e.g. "SystemExclamation") without
/// waiting for it, if the sound scheme gives it a file. Does nothing on
/// systems other than Windows.
pub fn play_system_sound(alias: &str) {
    imp::play(alias);
}

#[cfg(windows)]
#[path = "sound/windows.rs"]
#[allow(unsafe_code)] // RegGetValueW and PlaySoundW: see docs/unsafe.md
mod imp;

#[cfg(not(windows))]
mod imp {
    pub fn play(_alias: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scheme_key_is_qts() {
        assert_eq!(
            scheme_key("SystemExclamation"),
            "AppEvents\\Schemes\\Apps\\.Default\\SystemExclamation\\.Current"
        );
    }

    #[test]
    fn playing_returns_at_once() {
        // Windows CI: SND_ASYNC returns before the sound ends, an alias with
        // no sound plays nothing; elsewhere it is a no-op.
        let start = std::time::Instant::now();
        play_system_sound("SystemAsterisk");
        play_system_sound("CasparNoSuchSound");
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }
}
