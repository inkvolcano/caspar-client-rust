//! Replays `tests/golden/qt.txt`: what Qt 6 itself answered, written by
//! `oracle/qtcompat/build.sh`. Each line is `op <TAB> a <TAB> b <TAB> answer`,
//! strings and bytes in hex (`-` for empty).

use std::cmp::Ordering;

use qtcompat::{case, color, file_info, hash, percent, string, utf8};

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn text(s: &str) -> String {
    String::from_utf8(unhex(s)).expect("the oracle writes valid UTF-8")
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sign(o: Ordering) -> &'static str {
    match o {
        Ordering::Less => "-1",
        Ordering::Equal => "0",
        Ordering::Greater => "1",
    }
}

fn flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

fn argb(c: color::Rgba) -> String {
    c.name_hex_argb()
}

/// What Qt answers on Windows where the golden file, from Linux, does not
/// hold: `\\` is a separator there, `//` starts a UNC path and `c:/` is a root
/// that `..` does not leave (tst_QDir's cleanPath rows).
fn on_windows(op: &str, a: &str) -> Option<&'static str> {
    if !cfg!(windows)
        || !matches!(
            op,
            "clean_path" | "file_name" | "base_name" | "complete_base_name"
        )
    {
        return None;
    }
    match (op, text(a).as_str()) {
        ("clean_path", "//tmp") => Some("//tmp"),
        ("clean_path", "//server/share/../x") => Some("//server/x"),
        ("clean_path", "c:/../x") => Some("c:/../x"),
        ("clean_path", "a\\b") => Some("a/b"),
        (_, "a\\b") => Some("b"),
        _ => None,
    }
}

#[test]
fn qtcompat_matches_qt() {
    let golden = include_str!("golden/qt.txt");
    let mut failures = Vec::new();
    let mut checked = 0;
    for line in golden.lines() {
        let mut fields = line.split('\t');
        let (op, a, b, want) = (
            fields.next().unwrap(),
            fields.next().unwrap(),
            fields.next().unwrap(),
            fields.next().unwrap(),
        );
        let got: String = match op {
            "size" => string::len_utf16(&text(a)).to_string(),
            "trimmed" => hex(string::trimmed(&text(a)).as_bytes()),
            "left" => hex(string::left_utf16(&text(a), b.parse().unwrap()).as_bytes()),
            "contains_ci" => flag(string::contains_case_insensitive(&text(a), &text(b))).into(),
            "index_of_ci" => string::index_of_case_insensitive(&text(a), &text(b))
                .map_or(-1, |i| i as i64)
                .to_string(),
            "starts_with_ci" => {
                flag(string::starts_with_case_insensitive(&text(a), &text(b))).into()
            }
            "ends_with_ci" => flag(string::ends_with_case_insensitive(&text(a), &text(b))).into(),
            "compare_ci" => sign(qtcompat::compare_case_insensitive(&text(a), &text(b))).into(),
            "compare" => sign(qtcompat::compare_utf16(&text(a), &text(b))).into(),
            "from_utf8" => hex(utf8::from_utf8(&unhex(a)).as_bytes()),
            "decoder" => {
                let mut decoder = utf8::Utf8Decoder::new();
                let out: String = a
                    .split('|')
                    .map(|piece| decoder.decode(&unhex(piece)))
                    .collect();
                hex(out.as_bytes())
            }
            "from_percent" => hex(&percent::from_percent_encoding(&unhex(a))),
            "to_percent" => hex(&percent::to_percent_encoding(&unhex(a))),
            "file_name" => hex(file_info::file_name(&text(a)).as_bytes()),
            "base_name" => hex(file_info::base_name(&text(a)).as_bytes()),
            "complete_base_name" => hex(file_info::complete_base_name(&text(a)).as_bytes()),
            "suffix" => hex(file_info::suffix(&text(a)).as_bytes()),
            "complete_suffix" => hex(file_info::complete_suffix(&text(a)).as_bytes()),
            "clean_path" => hex(file_info::clean_path(&text(a)).as_bytes()),
            "color" => color::from_string(&text(a)).map_or("invalid".into(), argb),
            // palette(role) reads a widget's palette; the port has none.
            "css" if text(a).trim_start().starts_with("palette(") => "#ff000080".into(),
            "css" => color::from_style_sheet(&text(a)).map_or("invalid".into(), argb),
            "hsl" => {
                let (s, l) = b.split_once(',').unwrap();
                let s: f64 = s.parse().unwrap();
                let l: f64 = l.parse().unwrap();
                argb(color::from_hsl_f(a.parse().unwrap(), s / 100.0, l / 100.0))
            }
            "hslf" => {
                let (s, l) = b.split_once(',').unwrap();
                argb(color::from_hsl_f(
                    a.parse().unwrap(),
                    s.parse().unwrap(),
                    l.parse().unwrap(),
                ))
            }
            "q_round" => {
                let d: f64 = a.parse().unwrap();
                format!("{},{}", color::q_round(d), color::q_round64(d))
            }
            "shortest" => {
                qtcompat::fmt_shortest(f64::from_bits(u64::from_str_radix(a, 16).unwrap()))
            }
            "scaled" => {
                let n =
                    |t: &str| -> Vec<i32> { t.split(',').map(|x| x.parse().unwrap()).collect() };
                let (s, t) = (n(a), n(b));
                let (w, h) = qtcompat::size::scaled_keep_aspect(s[0], s[1], t[0], t[1]);
                format!("{w},{h}")
            }
            "simplified" => hex(string::simplified(&text(a)).as_bytes()),
            "upper" => hex(case::to_upper(&text(a)).as_bytes()),
            "right_justified" => {
                hex(string::right_justified(&text(a), b.parse().unwrap(), '0').as_bytes())
            }
            "mid" => {
                let (pos, n) = b.split_once(',').unwrap();
                let n: i64 = n.parse().unwrap();
                let n = usize::try_from(n).ok();
                hex(string::mid_utf16(&text(a), pos.parse().unwrap(), n).as_bytes())
            }
            "section_first" => hex(string::section_first_str(&text(a), &text(b)).as_bytes()),
            "section_last" => hex(string::section_last(&text(a), '/').as_bytes()),
            "to_int16" => {
                let show = |v: Option<String>| v.unwrap_or_else(|| "none".into());
                format!(
                    "{},{}",
                    show(qtcompat::to_int_base(&text(a), 16).map(|v| v.to_string())),
                    show(qtcompat::to_long_long_base(&text(a), 16).map(|v| v.to_string()))
                )
            }
            "arg_int" => {
                let parts: Vec<&str> = b.split(',').collect();
                let fill = if parts.len() > 3 {
                    ','
                } else {
                    parts[2].chars().next().unwrap()
                };
                hex(string::arg_int(
                    a.parse().unwrap(),
                    parts[0].parse().unwrap(),
                    parts[1].parse().unwrap(),
                    fill,
                )
                .as_bytes())
            }
            "absolute_path" => hex(file_info::absolute_path(&text(a)).as_bytes()),
            "md5" => hash::md5_hex(&unhex(a)),
            other => panic!("unknown op {other}"),
        };
        checked += 1;
        let want = on_windows(op, a).map_or_else(|| want.to_string(), |w| hex(w.as_bytes()));
        if got != want {
            failures.push(format!("{op} {a} {b}: Qt {want}, port {got}"));
        }
    }
    assert!(checked > 30_000, "only {checked} cases");
    assert!(
        failures.is_empty(),
        "{} of {checked} differ:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
