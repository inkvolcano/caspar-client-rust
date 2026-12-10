//! `src/Widgets/KeepAwake` (build 307): Windows does not sleep, start the
//! screen saver or switch the display off while the client runs. On unless
//! Settings > General says otherwise (`KeepAwake`). Nothing in Windows' own
//! power settings is changed; it ends when the client closes. Elsewhere it does
//! nothing.

use crate::deps::ConfigStore;

/// The setting that keeps the machine awake.
pub const SETTING: &str = "KeepAwake";

/// Whether keep-awake is on (the default).
pub fn is_enabled(config: &dyn ConfigStore) -> bool {
    config.get(SETTING) != "false"
}

/// Turns keep-awake on or off and applies it.
pub fn set_enabled(config: &mut dyn ConfigStore, on: bool) {
    config.set(SETTING, if on { "true" } else { "false" });
    apply(config);
}

/// Asks Windows for it, or stops asking, as the setting says. Held for as long
/// as the calling thread lives, so call it from the main thread.
pub fn apply(config: &dyn ConfigStore) {
    let on = is_enabled(config);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        // SAFETY: a plain Win32 call with flag arguments and no pointers.
        unsafe {
            if on {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            } else {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = on;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::MemoryConfig;

    #[test]
    fn on_unless_switched_off() {
        let mut config = MemoryConfig::default();
        assert!(is_enabled(&config));
        set_enabled(&mut config, false);
        assert_eq!(config.get(SETTING), "false");
        assert!(!is_enabled(&config));
        set_enabled(&mut config, true);
        assert_eq!(config.get(SETTING), "true");
        assert!(is_enabled(&config));
    }
}
