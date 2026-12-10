//! The `QVariant`s that travel with an OSC event.

/// One argument of an OSC event, typed as the original's `QVariant` was.
///
/// The UDP listeners produce every variant (`LongLong` only from an OSC `h`);
/// the WebSocket listener produces only `Bool`, `Double` and `String`.
#[derive(Debug, Clone, PartialEq)]
pub enum OscValue {
    /// `bool`, from an OSC `T` or `F`.
    Bool(bool),
    /// `int` (`qint32`), from an OSC `i`.
    Int(i32),
    /// `qlonglong`, from an OSC `h`.
    LongLong(i64),
    /// `float`, from an OSC `f`.
    Float(f32),
    /// `double`, from an OSC `d`.
    Double(f64),
    /// `QString`, from an OSC `s`.
    String(String),
}

impl OscValue {
    /// `QVariant::toInt` (Qt 6.4), as every OSC control handler reads its
    /// first argument (`arguments[0].toInt() > 0`).
    ///
    /// Checked against Qt: a bool is 0 or 1; a `qlonglong` keeps its low 32
    /// bits; a float or double is rounded half away from zero (`qRound64`)
    /// and then keeps its low 32 bits, NaN is 0; a string is
    /// `QString::toLongLong` (surrounding white space allowed, an optional
    /// sign, decimal digits only, 0 when it is anything else) keeping its low
    /// 32 bits, so "1.5" and "true" are 0.
    pub fn to_int(&self) -> i32 {
        match self {
            OscValue::Bool(b) => i32::from(*b),
            OscValue::Int(i) => *i,
            OscValue::LongLong(l) => *l as i32,
            OscValue::Float(f) => round64(f64::from(*f)) as i32,
            OscValue::Double(d) => round64(*d) as i32,
            OscValue::String(s) => to_long_long(s) as i32,
        }
    }

    /// `QVariant::toDouble`, as a movie row reads OSC times and frame
    /// rates: a bool is 0 or 1, numbers widen, a string is
    /// `QString::toDouble` (0 when it is not a number).
    pub fn to_double(&self) -> f64 {
        match self {
            OscValue::Bool(b) => f64::from(u8::from(*b)),
            OscValue::Int(i) => f64::from(*i),
            OscValue::LongLong(l) => *l as f64,
            OscValue::Float(f) => f64::from(*f),
            OscValue::Double(d) => *d,
            OscValue::String(s) => qtcompat::to_double_or_zero(s),
        }
    }

    /// `QVariant::toBool` (Qt 6.4), as a movie row reads `foreground/loop`
    /// and `foreground/paused`: a number is true unless it is zero (NaN is
    /// true, as `!qIsNull` has it); a string is false when it is empty,
    /// "0" or "false" in any case, and true otherwise.
    pub fn to_bool(&self) -> bool {
        match self {
            OscValue::Bool(b) => *b,
            OscValue::Int(i) => *i != 0,
            OscValue::LongLong(l) => *l != 0,
            OscValue::Float(f) => *f != 0.0,
            OscValue::Double(d) => *d != 0.0,
            OscValue::String(s) => !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false")),
        }
    }

    /// `QVariant::toString` for the values a server sends as text (a file
    /// name): the string itself; a bool is "true"/"false" and an integer its
    /// decimal digits, as Qt writes them. Floating point values are written
    /// with Rust's shortest round-trip form, which matches Qt's
    /// `FloatingPointShortest` for ordinary values but not for exponents.
    pub fn to_qstring(&self) -> String {
        match self {
            OscValue::Bool(b) => b.to_string(),
            OscValue::Int(i) => i.to_string(),
            OscValue::LongLong(l) => l.to_string(),
            OscValue::Float(f) => f.to_string(),
            OscValue::Double(d) => d.to_string(),
            OscValue::String(s) => s.clone(),
        }
    }
}

/// `qRound64(double)`: half away from zero. NaN is 0; out of range saturates.
fn round64(d: f64) -> i64 {
    if d.is_nan() {
        return 0;
    }
    (if d >= 0.0 { d + 0.5 } else { d - 0.5 }) as i64
}

/// `QString::toLongLong(nullptr, 10)`: 0 when the text is not a number or
/// does not fit.
fn to_long_long(text: &str) -> i64 {
    let t = text.trim();
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    t.parse::<i64>().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn to_bool_reads_as_qvariant_does() {
        use super::OscValue::*;
        for (value, expected) in [
            (Bool(true), true),
            (Bool(false), false),
            (Int(0), false),
            (Int(-1), true),
            (LongLong(1 << 40), true),
            (Float(0.0), false),
            (Double(0.5), true),
            (Double(f64::NAN), true),
            (String(std::string::String::new()), false),
            (String("0".into()), false),
            (String("FaLsE".into()), false),
            (String("true".into()), true),
            (String("no".into()), true),
        ] {
            assert_eq!(value.to_bool(), expected, "{value:?}");
        }
    }

    use super::OscValue::*;

    #[test]
    fn to_double_and_to_qstring() {
        assert_eq!(Bool(true).to_double(), 1.0);
        assert_eq!(Int(-3).to_double(), -3.0);
        assert_eq!(LongLong(1 << 40).to_double(), (1u64 << 40) as f64);
        assert_eq!(Float(0.5).to_double(), 0.5);
        assert_eq!(Double(12.04).to_double(), 12.04);
        assert_eq!(String(" 25 ".into()).to_double(), 25.0);
        assert_eq!(String("x".into()).to_double(), 0.0);
        assert_eq!(String("amb.mp4".into()).to_qstring(), "amb.mp4");
        assert_eq!(Bool(false).to_qstring(), "false");
        assert_eq!(Int(7).to_qstring(), "7");
    }

    /// What Qt 6.4 printed for `QVariant(x).toInt()` (a throwaway program
    /// against qt6-base-dev 6.4.2; values in the order given).
    #[test]
    fn to_int_is_qvariant_to_int() {
        let cases = [
            (Bool(true), 1),
            (Bool(false), 0),
            (Int(5), 5),
            (Int(-3), -3),
            (LongLong(4294967297), 1),
            (LongLong(-1), -1),
            (Float(0.5), 1),
            (Float(0.49), 0),
            (Float(1.5), 2),
            (Float(-0.5), -1),
            (Float(-0.6), -1),
            (Float(2.5), 3),
            (Double(0.5), 1),
            (Double(0.4999), 0),
            (Double(1e12), -727379968),
            (Double(-1e12), 727379968),
            (Double(f64::NAN), 0),
            (String("1".into()), 1),
            (String(" 2 ".into()), 2),
            (String("1.5".into()), 0),
            (String("true".into()), 0),
            (String("0x10".into()), 0),
            (String("+7".into()), 7),
            (String("".into()), 0),
            (String("9999999999".into()), 1410065407),
            (String("abc".into()), 0),
        ];
        for (value, expected) in cases {
            assert_eq!(value.to_int(), expected, "{value:?}");
        }
    }
}
