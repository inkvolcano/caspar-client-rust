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
    use super::OscValue::*;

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
