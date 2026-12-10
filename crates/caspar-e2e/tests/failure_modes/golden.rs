//! `golden/original.txt`: one section per case, `== <case>` then what the
//! original logged (`[W]`, `[C]`, `[F]`), showed and did.

use std::collections::HashMap;
use std::sync::OnceLock;

fn sections() -> &'static HashMap<String, Vec<String>> {
    static SECTIONS: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    SECTIONS.get_or_init(|| {
        let text = include_str!("golden/original.txt");
        let mut map = HashMap::new();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix("== ") {
                current = Some(name.to_string());
                map.insert(name.to_string(), Vec::new());
            } else if let Some(name) = &current {
                map.get_mut(name).unwrap().push(line.to_string());
            }
        }
        map
    })
}

/// The lines the original wrote for `case`.
pub fn original(case: &str) -> &'static [String] {
    sections()
        .get(case)
        .unwrap_or_else(|| panic!("no case {case:?} in golden/original.txt"))
}

/// The one line of `case` that starts with `prefix`, without the prefix.
pub fn line(case: &str, prefix: &str) -> &'static str {
    let found: Vec<_> = original(case)
        .iter()
        .filter_map(|l| l.strip_prefix(prefix))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "{case}: lines starting {prefix:?}: {found:?}"
    );
    found[0]
}

/// Lines written as `box: <title> | <text>` keep their line breaks as `\n`.
pub fn unescape(text: &str) -> String {
    text.replace("\\n", "\n")
}
