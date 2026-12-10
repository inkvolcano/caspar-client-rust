//! Qt behaviour this batch of `Common/` ports needs that `qtcompat` does not
//! have yet. Private to the crate; meant to move into `qtcompat` (its owner
//! decides) once merged.

/// `QUrl::toPercentEncoding(text)` with no exclude/include sets: every byte of
/// the UTF-8 form except the RFC 3986 unreserved characters
/// (`A-Z a-z 0-9 - . _ ~`) becomes `%XX` with upper-case hex.
pub(crate) fn to_percent_encoding(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `QString::trimmed()`: whitespace off both ends.
pub(crate) fn trimmed(text: &str) -> &str {
    text.trim_matches(char::is_whitespace)
}

/// `QString::simplified()`: trimmed, and every run of whitespace inside
/// becomes a single space.
pub(crate) fn simplified(text: &str) -> String {
    text.split(char::is_whitespace)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `QDir::cleanPath`: separators collapsed, `.` dropped, `..` taken back
/// where there is something to take back, no trailing separator. On Windows,
/// backslashes count as separators and a drive or UNC prefix stays.
pub(crate) fn clean_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };

    let (prefix, rest) = if cfg!(windows) && path.starts_with("//") {
        ("//", &path[2..])
    } else if cfg!(windows)
        && path.len() >= 2
        && path.as_bytes()[0].is_ascii_alphabetic()
        && path.as_bytes()[1] == b':'
    {
        if path[2..].starts_with('/') {
            (&path[..3], &path[3..])
        } else {
            (&path[..2], &path[2..])
        }
    } else if path.starts_with('/') {
        ("/", &path[1..])
    } else {
        ("", &path[..])
    };

    let mut segments: Vec<&str> = Vec::new();
    for segment in rest.split('/') {
        match segment {
            "" | "." => {}
            ".." => match segments.last() {
                Some(&last) if last != ".." => {
                    segments.pop();
                }
                _ => segments.push(".."),
            },
            other => segments.push(other),
        }
    }

    let joined = segments.join("/");
    if prefix.is_empty() && joined.is_empty() {
        return ".".to_string();
    }
    format!("{prefix}{joined}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_matches_qurl() {
        assert_eq!(to_percent_encoding("abc 1&2"), "abc%201%262");
        assert_eq!(to_percent_encoding("A-z_0.9~"), "A-z_0.9~");
        assert_eq!(to_percent_encoding("é/"), "%C3%A9%2F");
    }

    #[test]
    #[cfg(not(windows))]
    fn clean_path_matches_qt_on_unix() {
        // What Qt 6.4.2 printed for QDir::cleanPath on Linux.
        let cases = [
            ("/tmp/", "/tmp"),
            ("/tmp/../tmp/./x", "/tmp/x"),
            ("//tmp", "/tmp"),
            ("/", "/"),
            ("/tmp//a/", "/tmp/a"),
            ("C:/x/../y", "C:/y"),
            ("/a/b/..", "/a"),
            ("a/../../b", "../b"),
            ("../a", "../a"),
            ("./a/./b/", "a/b"),
            ("a//b", "a/b"),
            ("", ""),
            (".", "."),
            ("/..", "/.."),
            ("/../a", "/../a"),
            ("a/..", "."),
            ("//server/share/../x", "/server/x"),
            ("c:/../x", "x"),
            ("a\\b", "a\\b"),
        ];
        for (input, expected) in cases {
            assert_eq!(clean_path(input), expected, "{input}");
        }
    }

    #[test]
    fn simplified_collapses_whitespace() {
        assert_eq!(simplified("  a \t b\n\nc  "), "a b c");
        assert_eq!(simplified("   "), "");
    }
}
