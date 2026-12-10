//! `Playout::PlayoutType` from `src/Common/Playout.{h,cpp}`: the actions a
//! rundown item can be asked to perform.

use std::fmt;
use std::str::FromStr;

/// The original's values are `QEvent::User + 110` and so on; they are kept as
/// the discriminants so anything that stored them as numbers still matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PlayoutType {
    Stop = 1000 + 110,
    Play = 1000 + 120,
    PlayNow = 1000 + 130,
    PauseResume = 1000 + 140,
    Load = 1000 + 150,
    Next = 1000 + 160,
    Update = 1000 + 170,
    Invoke = 1000 + 180,
    Preview = 1000 + 190,
    Clear = 1000 + 200,
    ClearVideoLayer = 1000 + 210,
    ClearChannel = 1000 + 220,
}

impl PlayoutType {
    /// `Playout::enumConstants()`, in the original's order.
    pub const ALL: [PlayoutType; 12] = [
        PlayoutType::Stop,
        PlayoutType::Play,
        PlayoutType::PlayNow,
        PlayoutType::PauseResume,
        PlayoutType::Load,
        PlayoutType::Next,
        PlayoutType::Update,
        PlayoutType::Invoke,
        PlayoutType::Preview,
        PlayoutType::Clear,
        PlayoutType::ClearVideoLayer,
        PlayoutType::ClearChannel,
    ];

    /// `Playout::toString`: the name stored in rundowns and shown in menus.
    pub fn as_str(self) -> &'static str {
        match self {
            PlayoutType::Stop => "Stop",
            PlayoutType::Play => "Play",
            PlayoutType::PlayNow => "Play Now",
            PlayoutType::PauseResume => "Pause / Resume",
            PlayoutType::Load => "Load",
            PlayoutType::Next => "Next",
            PlayoutType::Update => "Update",
            PlayoutType::Invoke => "Invoke",
            PlayoutType::Preview => "Preview",
            PlayoutType::Clear => "Clear",
            PlayoutType::ClearVideoLayer => "Clear Video Layer",
            PlayoutType::ClearChannel => "Clear Channel",
        }
    }
}

impl fmt::Display for PlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `Playout::fromString` throws `std::invalid_argument` carrying the text; the
/// port returns it as the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownPlayoutType(pub String);

impl fmt::Display for UnknownPlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UnknownPlayoutType {}

impl FromStr for PlayoutType {
    type Err = UnknownPlayoutType;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        PlayoutType::ALL
            .into_iter()
            .find(|t| t.as_str() == value)
            .ok_or_else(|| UnknownPlayoutType(value.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for t in PlayoutType::ALL {
            assert_eq!(t.as_str().parse::<PlayoutType>(), Ok(t));
        }
    }

    #[test]
    fn values_are_qevent_user_offsets() {
        // QEvent::User is 1000.
        assert_eq!(PlayoutType::Stop as i32, 1110);
        assert_eq!(PlayoutType::ClearChannel as i32, 1220);
    }

    #[test]
    fn unknown_name_is_an_error_carrying_the_text() {
        assert_eq!(
            "play".parse::<PlayoutType>(),
            Err(UnknownPlayoutType("play".into()))
        );
    }
}
