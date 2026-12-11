//! Replays `tests/golden/numbers.txt.gz`: how Qt 6 writes doubles, written by
//! `oracle/qtcompat/build.sh` from `oracle/qtcompat/numbers.cpp`. Each line is
//! the double's bits in hex, a tab, then
//! `arg(d)|arg(float(d))|number(d,'f',0)|'f',1|'f',2|arg(d,0,'f',3)|number(d,'g',3)|number(d,'f',9)`.

use std::io::Read;

use qtcompat::{fmt_f, fmt_g, fmt_g_precision};

#[test]
fn numbers_are_written_as_qt_writes_them() {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("golden/numbers.txt.gz")[..])
        .read_to_string(&mut text)
        .unwrap();
    let mut lines = 0;
    let mut failures = Vec::new();
    for line in text.lines() {
        let (bits, expected) = line.split_once('\t').unwrap();
        let d = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
        let ours = [
            fmt_g(d),
            fmt_g(d as f32 as f64),
            fmt_f(d, 0),
            fmt_f(d, 1),
            fmt_f(d, 2),
            fmt_f(d, 3),
            fmt_g_precision(d, 3),
            fmt_f(d, 9),
        ]
        .join("|");
        if ours != expected {
            failures.push(format!(
                "{d:e}: qt {expected}\n{:>w$}  us {ours}",
                "",
                w = 0
            ));
        }
        lines += 1;
    }
    assert!(lines > 30_000, "the golden file is complete");
    assert!(
        failures.is_empty(),
        "{} of {lines} differ, first ones:\n{}",
        failures.len(),
        failures[..failures.len().min(10)].join("\n")
    );
}

#[test]
fn ties_round_away_from_zero() {
    // What the C++ client puts on the wire for a mixer value of 12345.25.
    assert_eq!(fmt_g(12345.25), "12345.3");
    assert_eq!(fmt_g(-70.25), "-70.25");
    assert_eq!(fmt_f(-70.25, 1), "-70.3");
    assert_eq!(fmt_f(50.625, 2), "50.63");
    assert_eq!(fmt_f(-0.04, 1), "-0.0");
    assert_eq!(fmt_f(-0.0, 2), "0.00");
}
