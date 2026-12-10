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

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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
        assert_eq!(percent_decode("%41%"), "A%");
    }
}
