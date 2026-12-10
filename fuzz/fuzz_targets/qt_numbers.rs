//! `QString::toInt`, `toLongLong` and `toDouble` as qtcompat ports them (every
//! number the client reads from a field, a file or the server), and Qt's
//! shortest number form going back.
//!
//! Besides "no panic": the readers agree with each other, and every finite
//! double and every integer read back from the text Qt writes for it.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);

    let int = qtcompat::to_int(&text);
    let long = qtcompat::to_long_long(&text);
    if let Some(n) = int {
        assert_eq!(
            long,
            Some(i64::from(n)),
            "toInt and toLongLong disagree on {text:?}"
        );
    }
    if let Some(n) = long {
        assert_eq!(int, i32::try_from(n).ok());
        assert_eq!(qtcompat::to_long_long(&n.to_string()), Some(n));
    }
    assert_eq!(qtcompat::to_int_or_zero(&text), int.unwrap_or(0));

    let double = qtcompat::to_double(&text);
    let or_zero = qtcompat::to_double_or_zero(&text);
    if let Some(d) = double {
        // Qt reads "nan" and "inf" (C locale) as ok; an overflow is not ok.
        assert!(
            d.is_finite()
                || text
                    .to_ascii_lowercase()
                    .contains(if d.is_nan() { "nan" } else { "inf" }),
            "toDouble said ok for {d} from {text:?}"
        );
        assert!(or_zero.to_bits() == d.to_bits() || (d.is_nan() && or_zero.is_nan()));
    } else {
        assert!(
            or_zero == 0.0 || or_zero.is_infinite(),
            "{or_zero} for {text:?}"
        );
    }

    // Eight bytes as a double, written as Qt writes it and read back.
    if data.len() >= 8 {
        let d = f64::from_le_bytes(data[..8].try_into().unwrap());
        if d.is_finite() {
            let written = qtcompat::fmt_shortest(d);
            let back = qtcompat::to_double(&written);
            assert!(
                back.map(f64::to_bits) == Some(d.to_bits())
                    || (d == 0.0 && back == Some(0.0))
                    || (d != 0.0 && d.abs() < f64::MIN_POSITIVE && back.is_none()),
                "{d:e} written {written:?} reads {back:?}"
            );
            let _ = qtcompat::fmt_g(d);
            let _ = qtcompat::fmt_f(d, usize::from(data[0] % 20));
        }
    }
});
