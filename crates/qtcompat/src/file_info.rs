//! `QFileInfo` name parts and `QDir::cleanPath`, worked out from the path
//! text alone as Qt does, with the separators of the platform it runs on.

/// Whether a path separator, as `QFileInfo` sees one on this platform.
fn is_separator(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// `QFileInfo::fileName()`: what follows the last separator (on Windows, a
/// bare drive prefix such as `C:` is not part of the name either).
pub fn file_name(path: &str) -> &str {
    match path.rfind(is_separator) {
        Some(at) => &path[at + 1..],
        None => {
            let bytes = path.as_bytes();
            if cfg!(windows)
                && bytes.len() >= 2
                && bytes[1] == b':'
                && bytes[0].is_ascii_alphabetic()
            {
                &path[2..]
            } else {
                path
            }
        }
    }
}

/// `QFileInfo::baseName()`: the file name up to its first dot.
pub fn base_name(path: &str) -> &str {
    let name = file_name(path);
    match name.find('.') {
        Some(at) => &name[..at],
        None => name,
    }
}

/// `QFileInfo::completeBaseName()`: the file name up to its last dot.
pub fn complete_base_name(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(at) => &name[..at],
        None => name,
    }
}

/// `QFileInfo::suffix()`: the file name after its last dot.
pub fn suffix(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(at) => &name[at + 1..],
        None => "",
    }
}

/// `QFileInfo::completeSuffix()`: the file name after its first dot.
pub fn complete_suffix(path: &str) -> &str {
    let name = file_name(path);
    match name.find('.') {
        Some(at) => &name[at + 1..],
        None => "",
    }
}

/// `QDir::cleanPath`: separators collapsed, `.` dropped, `..` taken back
/// where there is something to take back, no trailing separator. On Windows,
/// backslashes count as separators and a drive or UNC prefix stays.
pub fn clean_path(path: &str) -> String {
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
    } else if let Some(rest) = path.strip_prefix('/') {
        ("/", rest)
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

/// `QFileInfo(path).absolutePath()`: the folder of the path made absolute
/// (against the current directory when it is relative) and cleaned, with `/`
/// separators. `"/Show.xml"` is in `"/"`, `"C:/Show.xml"` in `"C:/"`.
pub fn absolute_path(path: &str) -> String {
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let absolute = if is_absolute(&path) {
        path
    } else {
        let current = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        format!("{}/{}", current.trim_end_matches('/'), path)
    };
    // QFileInfo::absoluteFilePath(): cleaned, but a trailing separator stays
    // ("/a/b/" is the nameless file in "/a/b"; checked against Qt 6.4).
    let mut clean = clean_path(&absolute).replace('\\', "/");
    if absolute.ends_with('/') && !clean.ends_with('/') {
        clean.push('/');
    }
    match clean.rfind('/') {
        Some(0) => "/".to_string(),
        Some(at) if clean[..at].ends_with(':') => clean[..=at].to_string(),
        Some(at) => clean[..at].to_string(),
        None => clean,
    }
}

/// `QFileInfo::isAbsolute()` on `/`-separated text: a leading `/`, or on
/// Windows a drive letter, colon and `/`.
fn is_absolute(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    let bytes = path.as_bytes();
    cfg!(windows)
        && bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'/'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_parts() {
        assert_eq!(complete_base_name("C:/shows/Tonight.xml"), "Tonight");
        assert_eq!(complete_base_name("archive.tar.gz"), "archive.tar");
        assert_eq!(complete_base_name("C:/shows/"), "");
        assert_eq!(base_name("/tmp/Opening.v2.xml"), "Opening");
        assert_eq!(base_name("/tmp/.xml"), "");
        assert_eq!(base_name("noext"), "noext");
        assert_eq!(suffix("archive.tar.gz"), "gz");
        assert_eq!(complete_suffix("archive.tar.gz"), "tar.gz");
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
}
