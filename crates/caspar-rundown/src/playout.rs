//! `Common/Playout.h` and `Action::ActionType` from `Common/Global.h`.
//!
//! `PlayoutType` itself is `caspar-common`'s; what the rundown adds to it is
//! the [`PlayoutTypeExt`] trait.

pub use caspar_common::playout::PlayoutType;

/// What the rundown tree needs from a [`PlayoutType`] beyond `Common/Playout`.
pub trait PlayoutTypeExt: Sized {
    /// The name the statusbar and the log panel show for an action
    /// (`actionNames` in `RundownTreeWidget::executeCommand`). Play Now reads
    /// "Play" there, and that is kept.
    fn action_name(self) -> &'static str;

    /// A stop or one of the three clears: something coming off air.
    fn takes_off_air(self) -> bool;

    /// The legacy function key dispatch of
    /// `RundownTreeWidget::executePlayoutCommand`: F1 to F12, with Shift+F2
    /// for Play Now. `key` is the number of the function key.
    fn from_function_key(key: u8, shift: bool) -> Option<Self>;
}

impl PlayoutTypeExt for PlayoutType {
    fn action_name(self) -> &'static str {
        match self {
            PlayoutType::Stop => "Stop",
            PlayoutType::Play | PlayoutType::PlayNow => "Play",
            PlayoutType::Load => "Load",
            PlayoutType::PauseResume => "Pause",
            PlayoutType::Next => "Next",
            PlayoutType::Update => "Update",
            PlayoutType::Invoke => "Invoke",
            PlayoutType::Preview => "Preview",
            PlayoutType::Clear => "Clear",
            PlayoutType::ClearVideoLayer => "Clear VL",
            PlayoutType::ClearChannel => "Clear CH",
        }
    }

    fn takes_off_air(self) -> bool {
        matches!(
            self,
            PlayoutType::Stop
                | PlayoutType::Clear
                | PlayoutType::ClearVideoLayer
                | PlayoutType::ClearChannel
        )
    }

    fn from_function_key(key: u8, shift: bool) -> Option<Self> {
        Some(match (key, shift) {
            (1, _) => PlayoutType::Stop,
            (2, true) => PlayoutType::PlayNow,
            (2, false) => PlayoutType::Play,
            (3, _) => PlayoutType::Load,
            (4, _) => PlayoutType::PauseResume,
            (5, _) => PlayoutType::Next,
            (6, _) => PlayoutType::Update,
            (7, _) => PlayoutType::Invoke,
            (8, _) => PlayoutType::Preview,
            (10, _) => PlayoutType::Clear,
            (11, _) => PlayoutType::ClearVideoLayer,
            (12, _) => PlayoutType::ClearChannel,
            _ => return None,
        })
    }
}

/// `Action::ActionType`: what asked for a command to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSource {
    /// A key press.
    KeyPress,
    /// A GPI pulse.
    GpiPulse,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discriminants_are_the_originals() {
        assert_eq!(PlayoutType::Stop as i32, 1000 + 110);
        assert_eq!(PlayoutType::ClearChannel as i32, 1000 + 220);
    }

    #[test]
    fn function_keys() {
        assert_eq!(
            PlayoutType::from_function_key(2, false),
            Some(PlayoutType::Play)
        );
        assert_eq!(
            PlayoutType::from_function_key(2, true),
            Some(PlayoutType::PlayNow)
        );
        assert_eq!(PlayoutType::from_function_key(9, false), None);
        assert_eq!(
            PlayoutType::from_function_key(12, false),
            Some(PlayoutType::ClearChannel)
        );
        // Every key, with and without Shift, as the main window maps F1-F12.
        use PlayoutType::*;
        let keys = [
            (1, Stop),
            (3, Load),
            (4, PauseResume),
            (5, Next),
            (6, Update),
            (7, Invoke),
            (8, Preview),
            (10, Clear),
            (11, ClearVideoLayer),
            (12, ClearChannel),
        ];
        for (key, action) in keys {
            for shift in [false, true] {
                assert_eq!(
                    PlayoutType::from_function_key(key, shift),
                    Some(action),
                    "F{key}"
                );
            }
        }
        for key in [0, 9, 13] {
            assert_eq!(PlayoutType::from_function_key(key, true), None, "F{key}");
        }
    }

    // difference: rundown/play-now-logged-play
    #[test]
    fn play_now_is_logged_as_play() {
        assert_eq!(PlayoutType::PlayNow.action_name(), "Play");
        assert_eq!(PlayoutType::ClearVideoLayer.action_name(), "Clear VL");
    }
}
