//! What `QSqlQuery::value(n).toInt()`, `.toLongLong()` and `.toString()` give
//! for each SQLite storage class, so a row reads the same as it did in C++.
//!
//! Qt's SQLite driver hands back an integer column as a `qlonglong`, a real as
//! a `double`, text as a `QString`, a blob as a `QByteArray` and NULL as a null
//! `QString`. The conversions below are Qt 6's `QMetaType` converters for those.

use rusqlite::types::ValueRef;

/// `QVariant::toInt()`.
pub(crate) fn to_int(value: ValueRef<'_>) -> i32 {
    match value {
        ValueRef::Null => 0,
        // qlonglong -> int is a plain C++ conversion: it wraps.
        ValueRef::Integer(i) => i as i32,
        // double -> int is qRound.
        ValueRef::Real(f) => q_round(f) as i32,
        ValueRef::Text(t) | ValueRef::Blob(t) => {
            qtcompat::to_int(&String::from_utf8_lossy(t)).unwrap_or(0)
        }
    }
}

/// `QVariant::toLongLong()`.
pub(crate) fn to_long_long(value: ValueRef<'_>) -> i64 {
    match value {
        ValueRef::Null => 0,
        ValueRef::Integer(i) => i,
        ValueRef::Real(f) => q_round(f),
        ValueRef::Text(t) | ValueRef::Blob(t) => {
            qtcompat::to_long_long(&String::from_utf8_lossy(t)).unwrap_or(0)
        }
    }
}

/// `QVariant::toString()`, with NULL as an empty string.
pub(crate) fn to_string(value: ValueRef<'_>) -> String {
    to_opt_string(value).unwrap_or_default()
}

/// `QVariant::toString()`, keeping a NULL apart as `None` (Qt's null `QString`,
/// which the driver binds back as NULL when the value is written again).
pub(crate) fn to_opt_string(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        // QString::number(d, 'g', QLocale::FloatingPointShortest). Rust's `{}`
        // is also the shortest round trip; the two differ only in when they
        // switch to an exponent, and no column the client writes holds a real.
        ValueRef::Real(f) => Some(f.to_string()),
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(String::from_utf8_lossy(t).into_owned()),
    }
}

/// `qRound64`: halves away from zero.
fn q_round(f: f64) -> i64 {
    f.round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_match_qvariant() {
        assert_eq!(to_int(ValueRef::Null), 0);
        assert_eq!(to_int(ValueRef::Integer(5250)), 5250);
        assert_eq!(to_int(ValueRef::Text(b" 42 ")), 42);
        assert_eq!(to_int(ValueRef::Text(b"4.5")), 0);
        assert_eq!(to_int(ValueRef::Text(b"3000000000")), 0);
        assert_eq!(to_int(ValueRef::Real(2.5)), 3);
        assert_eq!(to_long_long(ValueRef::Text(b"3000000000")), 3_000_000_000);
        assert_eq!(to_string(ValueRef::Integer(-1)), "-1");
        assert_eq!(to_string(ValueRef::Null), "");
        assert_eq!(to_opt_string(ValueRef::Null), None);
        assert_eq!(to_opt_string(ValueRef::Text(b"")), Some(String::new()));
    }
}
