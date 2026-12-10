//! The checks that came with the helpers folded into qtcompat from the
//! crate-local `qt.rs` files (items 308 and 309). Qt's own answers for the
//! same helpers are in `tests/golden/qt.txt` (`oracle/qtcompat`); these keep
//! the hand-picked cases the callers relied on.

use qtcompat::{color, file_info, hash, io, qchar, string};

#[test]
fn shortest_forms() {
    for (d, s) in [
        (100.0, "100"),
        (1e5, "1e+05"),
        (12345.0, "12345"),
        (123000.0, "123000"),
        (1230000.0, "1230000"),
        (12300000.0, "12300000"),
        (1e100, "1e+100"),
        (1.5e-7, "1.5e-07"),
        (5e-324, "5e-324"),
        (f64::MAX, "1.7976931348623157e+308"),
        (0.001, "0.001"),
        (0.0001, "1e-04"),
        (0.00012, "0.00012"),
        (-2.5, "-2.5"),
    ] {
        assert_eq!(qtcompat::fmt_shortest(d), s, "{d}");
    }
}

#[test]
fn letters_and_numbers_per_utf16_unit() {
    assert!(qchar::is_letter_or_number_bmp('a'));
    assert!(qchar::is_letter_or_number_bmp('É'));
    assert!(qchar::is_letter_or_number_bmp('٣'));
    assert!(qchar::is_letter_or_number_bmp('²'));
    assert!(!qchar::is_letter_or_number_bmp('_'));
    assert!(!qchar::is_letter_or_number_bmp('\u{202E}'));
    // Above the basic plane: a surrogate pair to Qt, so not a letter.
    assert!(!qchar::is_letter_or_number_bmp('𝐀'));
}

#[test]
fn md5_and_text_mode() {
    assert_eq!(hash::md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(io::read_text_mode(b"a\r\nb\rc\r\r\n"), b"a\nbc\n");
}

#[cfg(not(windows))]
#[test]
fn absolute_path_is_the_cleaned_folder() {
    assert_eq!(
        file_info::absolute_path("/shows/deep/../Show.xml"),
        "/shows"
    );
    assert_eq!(file_info::absolute_path("/Show.xml"), "/");
    assert_eq!(
        file_info::absolute_path("/shows//er/./Show.xml"),
        "/shows/er"
    );
    assert_eq!(qtcompat::dir::to_native_separators("/a/b"), "/a/b");
}

#[test]
fn names_sort_by_code_unit() {
    let mut names = vec!["b", "a b", "ä", "Z", "a", "_", "10", "9", "A"];
    names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    assert_eq!(names, ["10", "9", "A", "Z", "_", "a", "a b", "b", "ä"]);
}

#[test]
fn hex_as_qt_pads_and_reads_it() {
    // Qt 6.4: arg(v, 2, 16, '0') and arg(v, 4, 16, '0'/' ').
    assert_eq!(string::arg_int(0, 2, 16, '0'), "00");
    assert_eq!(string::arg_int(255, 2, 16, '0'), "ff");
    assert_eq!(string::arg_int(-1, 2, 16, '0'), "-1");
    assert_eq!(string::arg_int(-5, 4, 16, '0'), "-005");
    assert_eq!(string::arg_int(-5, 4, 16, ' '), "  -5");
    assert_eq!(string::arg_int(4096, 2, 16, '0'), "1000");
    // Qt 6.4: toInt(&ok, 16).
    assert_eq!(qtcompat::to_int_base(" F", 16), Some(15));
    assert_eq!(qtcompat::to_int_base("-0x10", 16), Some(-16));
    assert_eq!(qtcompat::to_int_base("+f", 16), Some(15));
    assert_eq!(qtcompat::to_int_base("\t1a\n", 16), Some(26));
    assert_eq!(qtcompat::to_int_base("0x", 16), None);
    assert_eq!(qtcompat::to_int_base("80000000", 16), None);
    assert_eq!(qtcompat::to_int_base("-80000000", 16), Some(i32::MIN));
    assert_eq!(qtcompat::to_int_base("\u{a0}f", 16), None);
    assert_eq!(qtcompat::to_int_base("1 2", 16), None);
    assert_eq!(qtcompat::to_int_base("0x10", 10), None);
}

#[test]
fn q_round_and_bound_match_qt() {
    assert_eq!(color::q_round(2.5), 3);
    assert_eq!(color::q_round(2.4), 2);
    // Qt 6.4 on x86-64/ARM64 rounds half away from zero: qRound(-2.5) is -3.
    assert_eq!(color::q_round(-2.5), -3);
    assert_eq!(color::q_round(-2.6), -3);
    assert_eq!(color::q_round(40.0 * 50.0 / 1000.0), 2);
    assert_eq!(qtcompat::q_bound(0, 5, 3), 3);
    assert_eq!(qtcompat::q_bound(0, -5, 3), 0);
    // An empty range: qMax(min, qMin(max, value)) is min.
    assert_eq!(qtcompat::q_bound(5, 1, 3), 5);
}

#[test]
fn strings_as_qstring_shapes_them() {
    assert_eq!(file_info::complete_base_name("recording.mov"), "recording");
    assert_eq!(
        file_info::complete_base_name("out/archive.tar.gz"),
        "archive.tar"
    );
    assert_eq!(file_info::complete_base_name("noext"), "noext");
    assert_eq!(file_info::complete_base_name(""), "");
    assert_eq!(string::right_justified("7", 3, '0'), "007");
    assert_eq!(string::right_justified("1000", 3, '0'), "1000");
    assert_eq!(string::simplified("  a \t\n b\u{2003} c\u{a0}"), "a b c");
    assert_eq!(string::mid_utf16("a😀b", 1, Some(2)), "😀");
    assert_eq!(string::mid_utf16("abc", 5, None), "");
    assert_eq!(string::section_first_str("a::b", "::"), "a");
    assert!(string::list_contains_case_insensitive(
        &["Seville".into()],
        "SEVILLE"
    ));
}
