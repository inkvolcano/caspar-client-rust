//! `src/Widgets/KeepAwake` (build 307): Windows does not sleep, start the
//! screen saver or switch the display off while the client runs. On unless
//! Settings > General says otherwise (`KeepAwake`). Nothing in Windows' own
//! power settings is changed; it ends when the client closes. Elsewhere it does
//! nothing.

use crate::host::ConfigStore;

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
#[allow(unsafe_code)] // SetThreadExecutionState: see docs/unsafe.md
pub fn apply(config: &dyn ConfigStore) {
    let on = is_enabled(config);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        // SAFETY: SetThreadExecutionState takes a flags value and no
        // pointers; any combination is valid and the worst failure is a 0
        // return, which (like the original) is ignored.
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
    use crate::host::MemoryConfig;

    // difference: ops/keepawake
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

    /// The request really reaches Windows: the state a call replaces is the
    /// one the call before it set.
    #[cfg(windows)]
    #[test]
    #[allow(unsafe_code)]
    fn windows_holds_the_request_until_it_is_switched_off() {
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        let mut config = MemoryConfig::default();
        set_enabled(&mut config, true);
        // SAFETY: as in `apply`; this re-asserts the same state.
        let previous = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        };
        assert_eq!(
            previous,
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        );
        set_enabled(&mut config, false);
        // SAFETY: as above.
        let previous = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert_eq!(previous, ES_CONTINUOUS);
    }
}
