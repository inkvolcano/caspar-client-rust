//! `text/uri-list`, as files from a file manager come (X11 and Wayland).

/// The local files in a `text/uri-list` (`QUrl::toLocalFile` of each line
/// that is a `file:` URL; `#` lines are comments).
pub(crate) fn uri_list_paths(data: &[u8]) -> Vec<std::path::PathBuf> {
    String::from_utf8_lossy(crate::trim_nul(data))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        .map(|rest| {
            // file://host/path: the host is dropped (localhost or empty).
            let path = match rest.find('/') {
                Some(i) => &rest[i..],
                None => rest,
            };
            std::path::PathBuf::from(percent_decode(path))
        })
        .collect()
}

/// `%XX` escapes decoded, read from the bytes: the text comes from whatever
/// program drags, so a `%` before non-ASCII text, or a bad escape, is kept
/// as it is (as `QUrl`'s tolerant mode does) and never panics.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi << 4 | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).and_then(|d| u8::try_from(d).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_lists_become_local_paths() {
        let list = b"# from nautilus\r\nfile:///home/op/My%20Pictures/logo.png\r\nfile://localhost/tmp/a.jpg\r\nhttps://example.com/x.png\r\n";
        assert_eq!(
            uri_list_paths(list),
            vec![
                std::path::PathBuf::from("/home/op/My Pictures/logo.png"),
                std::path::PathBuf::from("/tmp/a.jpg"),
            ]
        );
        assert_eq!(percent_decode("a%2"), "a%2");
        // Review of #414: a % before non-ASCII text, or before a byte that
        // is not UTF-8 (U+FFFD after from_utf8_lossy), panicked on a str
        // slice; "%+1" was read as byte 1.
        assert_eq!(percent_decode("50%€.png"), "50%€.png");
        assert_eq!(percent_decode("%€"), "%€");
        assert_eq!(percent_decode("%+1"), "%+1");
        assert_eq!(
            uri_list_paths(b"file:///tmp/50%\xff.png\r\nfile:///tmp/50%\xe2\x82\xac.png"),
            vec![
                std::path::PathBuf::from("/tmp/50%\u{fffd}.png"),
                std::path::PathBuf::from("/tmp/50%€.png"),
            ]
        );
        assert_eq!(percent_decode("%41%"), "A%");
    }
}
