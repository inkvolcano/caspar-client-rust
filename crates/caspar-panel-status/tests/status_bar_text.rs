//! The status bar's line against Qt: tests/golden/status_bar_text.txt is
//! what Qt's rich-text label shows for each message in
//! oracle/status_bar/cases.txt (`oracle/status_bar/build.sh` rewrites it).

use caspar_panel_status::status_bar::rich_text_plain;

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                let cp = u32::from_str_radix(&hex, 16).expect("hex");
                out.push(char::from_u32(cp).expect("scalar"));
            }
            other => panic!("bad escape {other:?}"),
        }
    }
    out
}

// difference: panel-status/status-bar-messages-read-rich-text
#[test]
fn every_message_reads_as_qt_shows_it() {
    let golden = include_str!("golden/status_bar_text.txt");
    let mut failures = Vec::new();
    let mut cases = 0;
    for line in golden.lines() {
        let (input, expected) = line.split_once('\t').expect("tab");
        let message = unescape(input);
        let html =
            format!("<span style='color: rgba(100,100,100,180);'>12:00:00</span>  {message}");
        // toPlainText writes a no-break space as a space.
        let got = rich_text_plain(&html).replace('\u{a0}', " ");
        cases += 1;
        if got != unescape(expected) {
            failures.push(format!("{input:?}: got {got:?}, Qt {expected:?}"));
        }
    }
    assert!(cases > 300, "golden has {cases} cases");
    assert!(
        failures.is_empty(),
        "{} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
