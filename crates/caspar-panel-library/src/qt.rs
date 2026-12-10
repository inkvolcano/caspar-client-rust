//! Qt behaviour this crate needs that `qtcompat` does not have yet. Moves to
//! `qtcompat` at merge.

/// `QString::contains(needle, Qt::CaseInsensitive)`: each UTF-16 unit folded
/// to its simple lowercase before comparing.
pub fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    let fold = |text: &str| -> Vec<u32> {
        text.encode_utf16()
            .map(|unit| match char::from_u32(unit as u32) {
                Some(c) => {
                    let mut lower = c.to_lowercase();
                    match (lower.next(), lower.next()) {
                        (Some(l), None) => l as u32,
                        _ => c as u32,
                    }
                }
                None => unit as u32,
            })
            .collect()
    };
    let haystack = fold(haystack);
    let needle = fold(needle);
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// `QFileInfo::baseName()`: the file name up to its first dot.
pub fn base_name(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.find('.') {
        Some(dot) => name[..dot].to_string(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn contains_ignores_case() {
        assert!(contains_case_insensitive("SEVILLE/l3rd", "seville"));
        assert!(contains_case_insensitive("Ångström", "åNG"));
        assert!(contains_case_insensitive("anything", ""));
        assert!(!contains_case_insensitive("abc", "abcd"));
    }

    #[test]
    fn base_name_stops_at_the_first_dot() {
        assert_eq!(base_name(Path::new("/tmp/Opening.v2.xml")), "Opening");
        assert_eq!(base_name(Path::new("Preset.xml")), "Preset");
        assert_eq!(base_name(Path::new("/tmp/.xml")), "");
        assert_eq!(base_name(Path::new("noext")), "noext");
    }
}
