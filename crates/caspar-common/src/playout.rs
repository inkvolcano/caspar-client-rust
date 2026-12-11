//! `Common/Playout.{h,cpp}`: the playout commands an item or a hotkey can
//! send, and the names they are stored and shown under.

use std::fmt;

/// `QEvent::User`, which the original numbers the commands from.
const USER: i32 = 1000;

/// `Playout::PlayoutType`. The discriminants are the original's
/// (`QEvent::User + 110` and so on), in case one was ever stored as a number.
/// The order is the discriminants' order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum PlayoutType {
    /// Stop the item.
    Stop = USER + 110,
    /// Play the item.
    Play = USER + 120,
    /// Play the item now, ignoring its delay.
    PlayNow = USER + 130,
    /// Pause the item, or resume it when paused.
    PauseResume = USER + 140,
    /// Load the item without playing it.
    Load = USER + 150,
    /// Step a template, or fire an item that waits for `Next`.
    Next = USER + 160,
    /// Update the item on air with its current data.
    Update = USER + 170,
    /// Invoke a template function.
    Invoke = USER + 180,
    /// Load the item on the preview channel.
    Preview = USER + 190,
    /// Clear the item from its layer.
    Clear = USER + 200,
    /// Clear the item's video layer.
    ClearVideoLayer = USER + 210,
    /// Clear the item's whole channel.
    ClearChannel = USER + 220,
}

/// `Playout::enumConstants()`: every command, in the order the menus list them.
pub const ENUM_CONSTANTS: [PlayoutType; 12] = [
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

/// `Playout::fromString` threw `std::invalid_argument` with the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownPlayoutType(pub String);

impl fmt::Display for UnknownPlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UnknownPlayoutType {}

impl PlayoutType {
    /// [`ENUM_CONSTANTS`], for callers that name it through the type.
    pub const ALL: [PlayoutType; 12] = ENUM_CONSTANTS;

    /// `Playout::toString`: the name stored in rundowns and `GpiPort.Action`
    /// and shown in menus.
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

    /// `Playout::fromString`: exact, case-sensitive names only.
    pub fn from_name(value: &str) -> Result<Self, UnknownPlayoutType> {
        ENUM_CONSTANTS
            .iter()
            .copied()
            .find(|t| t.as_str() == value)
            .ok_or_else(|| UnknownPlayoutType(value.to_string()))
    }
}

impl fmt::Display for PlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PlayoutType {
    type Err = UnknownPlayoutType;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_name(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_round_trips() {
        for t in ENUM_CONSTANTS {
            assert_eq!(PlayoutType::from_name(t.as_str()), Ok(t));
        }
        assert_eq!(PlayoutType::PauseResume.to_string(), "Pause / Resume");
        assert_eq!(PlayoutType::Stop as i32, 1110);
        assert_eq!(PlayoutType::ClearChannel as i32, 1220);
    }

    #[test]
    fn unknown_names_are_refused() {
        assert!(PlayoutType::from_name("play").is_err());
        assert!(PlayoutType::from_name("PlayNow").is_err());
        assert!(PlayoutType::from_name("").is_err());
    }
}
