//! `qtcompat::xml_utils` against what Qt 6.4.2's `QXmlStreamReader` takes
//! in a name, unit by unit (golden file from `oracle/xml_names/build.sh`).

use qtcompat::xml_utils::is_nc_name;

fn golden(kind: &str) -> Vec<(u16, u16)> {
    let text = include_str!("golden/xml_name_chars.txt");
    let line = text
        .lines()
        .find_map(|line| {
            line.strip_prefix(kind)
                .and_then(|rest| rest.strip_prefix(' '))
        })
        .unwrap();
    line.split(' ')
        .map(|range| {
            let (a, b) = range.split_once('-').unwrap();
            (
                u16::from_str_radix(a, 16).unwrap(),
                u16::from_str_radix(b, 16).unwrap(),
            )
        })
        .collect()
}

#[test]
fn every_bmp_unit_agrees_with_qt() {
    let first = golden("first");
    let later = golden("later");
    let within = |ranges: &[(u16, u16)], c: u16| ranges.iter().any(|&(a, b)| (a..=b).contains(&c));
    let mut wrong = Vec::new();
    for c in 0x80..=0xfffdu16 {
        if (0xd800..0xe000).contains(&c) {
            continue;
        }
        let ch = char::from_u32(u32::from(c)).unwrap();
        // The oracle asks for `<a:Xb>` and `<aXb>`.
        let as_first = is_nc_name(&format!("{ch}b"));
        let as_later = is_nc_name(&format!("a{ch}b"));
        if as_first != within(&first, c) || as_later != within(&later, c) {
            wrong.push(format!("{c:04x}"));
        }
    }
    assert!(wrong.is_empty(), "differ from Qt: {}", wrong.join(" "));
}

#[test]
fn outside_the_bmp_and_ascii() {
    assert!(!is_nc_name("a\u{1f600}b"));
    assert!(!is_nc_name("\u{1f600}"));
    assert!(is_nc_name("_a.b-c1"));
    assert!(!is_nc_name("1a"));
    assert!(!is_nc_name("-a"));
    assert!(!is_nc_name("a:b"));
    assert!(!is_nc_name(""));
    assert!(!is_nc_name("a\u{a0}b"));
    assert!(!is_nc_name("a\u{85}b"));
    assert!(!is_nc_name("a\u{d7}b"));
}
