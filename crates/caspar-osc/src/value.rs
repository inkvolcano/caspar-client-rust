//! The `QVariant`s that travel with an OSC event.

/// One argument of an OSC event, typed as the original's `QVariant` was.
///
/// The UDP listeners produce every variant (`LongLong` only from an OSC `h`);
/// the WebSocket listener produces only `Bool`, `Double` and `String`.
#[derive(Debug, Clone, PartialEq)]
pub enum OscValue {
    Bool(bool),
    /// `int` (`qint32`), from an OSC `i`.
    Int(i32),
    /// `qlonglong`, from an OSC `h`.
    LongLong(i64),
    Float(f32),
    Double(f64),
    String(String),
}
