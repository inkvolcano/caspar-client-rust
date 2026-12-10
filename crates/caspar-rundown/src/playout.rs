//! `Common/Playout.h` and `Action::ActionType` from `Common/Global.h`.
//!
//! A local copy of two small enums. `caspar-common` gets `Playout` from the
//! thread that ports `Common/Playout`; this one is replaced by it at merge.

/// `Playout::PlayoutType`. The discriminants are the original's
/// (`QEvent::User + n`, and `QEvent::User` is 1000), since they are stored in
/// GPI bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PlayoutType {
    Stop = 1110,
    Play = 1120,
    PlayNow = 1130,
    PauseResume = 1140,
    Load = 1150,
    Next = 1160,
    Update = 1170,
    Invoke = 1180,
    Preview = 1190,
    Clear = 1200,
    ClearVideoLayer = 1210,
    ClearChannel = 1220,
}

impl PlayoutType {
    /// The name the statusbar and the log panel show for an action
    /// (`actionNames` in `RundownTreeWidget::executeCommand`). Play Now reads
    /// "Play" there, and that is kept.
    pub fn action_name(self) -> &'static str {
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

    /// A stop or one of the three clears: something coming off air.
    pub fn takes_off_air(self) -> bool {
        matches!(
            self,
            PlayoutType::Stop
                | PlayoutType::Clear
                | PlayoutType::ClearVideoLayer
                | PlayoutType::ClearChannel
        )
    }

    /// The legacy function key dispatch of
    /// `RundownTreeWidget::executePlayoutCommand`: F1 to F12, with Shift+F2
    /// for Play Now. `key` is the number of the function key.
    pub fn from_function_key(key: u8, shift: bool) -> Option<PlayoutType> {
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
    KeyPress,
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
    }

    #[test]
    fn play_now_is_logged_as_play() {
        assert_eq!(PlayoutType::PlayNow.action_name(), "Play");
        assert_eq!(PlayoutType::ClearVideoLayer.action_name(), "Clear VL");
    }
}
