//! `Playout::PlayoutType` from `src/Common/Playout.h`, the action a GPI port fires.
//!
//! Temporary local copy: `Playout` belongs in `caspar-common` (batch C of the
//! port). `GpiPortModel` needs it now, so it lives here until that lands, when
//! this module becomes a re-export.

use std::fmt;

/// The C++ enum. Discriminants are the C++ values (`QEvent::User` + n).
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

/// `Playout::fromString` threw `std::invalid_argument` with the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownPlayoutType(pub String);

impl fmt::Display for UnknownPlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown playout type: {}", self.0)
    }
}

impl std::error::Error for UnknownPlayoutType {}

impl PlayoutType {
    /// `Playout::enumConstants()`, in the C++ order.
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

    /// `Playout::toString`: the text stored in `GpiPort.Action`.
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

    /// `Playout::fromString`. Exact, case-sensitive match.
    pub fn from_str_exact(value: &str) -> Result<Self, UnknownPlayoutType> {
        Self::ALL
            .into_iter()
            .find(|t| t.as_str() == value)
            .ok_or_else(|| UnknownPlayoutType(value.to_string()))
    }
}

impl fmt::Display for PlayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_constant() {
        for t in PlayoutType::ALL {
            assert_eq!(PlayoutType::from_str_exact(t.as_str()), Ok(t));
        }
        assert!(PlayoutType::from_str_exact("play").is_err());
    }
}
