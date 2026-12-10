//! The Type column: `QMimeDatabase::mimeTypeForFile(info).comment()`, read
//! from the system's shared-mime-info database as Qt 6 on Linux reads it
//! (`globs2` for the name, then a look at the content, then the type's
//! untranslated `<comment>`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One `globs2` line: weight, type, pattern, case-sensitive.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Glob {
    weight: u32,
    mime: String,
    pattern: String,
    case_sensitive: bool,
}

/// The parts of the database the dialog reads.
#[derive(Default)]
pub struct MimeDb {
    globs: Vec<Glob>,
    dirs: Vec<PathBuf>,
    comments: std::cell::RefCell<HashMap<String, String>>,
    /// `icons` and `generic-icons`: type -> icon name.
    icons: HashMap<String, String>,
    generic_icons: HashMap<String, String>,
}

impl MimeDb {
    /// The database under `$XDG_DATA_HOME` and `$XDG_DATA_DIRS`.
    pub fn system() -> MimeDb {
        let mut dirs = Vec::new();
        if let Some(home) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            dirs.push(PathBuf::from(home));
        } else if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share"));
        }
        let data_dirs = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        dirs.extend(data_dirs.split(':').map(PathBuf::from));
        let dirs: Vec<PathBuf> = dirs.into_iter().map(|d| d.join("mime")).collect();
        let mut globs = Vec::new();
        for dir in &dirs {
            if let Ok(text) = std::fs::read_to_string(dir.join("globs2")) {
                globs.extend(parse_globs2(&text));
            }
        }
        let read_map = |file: &str| {
            let mut map = HashMap::new();
            // Earlier folders win, as for globs.
            for dir in dirs.iter().rev() {
                if let Ok(text) = std::fs::read_to_string(dir.join(file)) {
                    map.extend(parse_icons(&text));
                }
            }
            map
        };
        let icons = read_map("icons");
        let generic_icons = read_map("generic-icons");
        MimeDb {
            globs,
            dirs,
            comments: Default::default(),
            icons,
            generic_icons,
        }
    }

    #[cfg(test)]
    fn from_globs(text: &str) -> MimeDb {
        MimeDb {
            globs: parse_globs2(text),
            ..Default::default()
        }
    }

    /// The MIME type name for a file: its name first, then its content.
    pub fn type_for_file(&self, path: &Path) -> String {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(mime) = self.type_for_name(&name) {
            return mime;
        }
        let mut head = [0u8; 256];
        let read = std::fs::File::open(path)
            .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
            .unwrap_or(0);
        sniff(&head[..read], path.metadata().map(|m| m.len()).unwrap_or(0))
    }

    /// The best `globs2` match: highest weight, then longest pattern.
    pub fn type_for_name(&self, name: &str) -> Option<String> {
        let lower = name.to_lowercase();
        self.globs
            .iter()
            .filter(|g| {
                if g.case_sensitive {
                    glob_match(&g.pattern, name)
                } else {
                    glob_match(&g.pattern.to_lowercase(), &lower)
                }
            })
            .max_by_key(|g| (g.weight, g.pattern.len()))
            .map(|g| g.mime.clone())
    }

    /// The type's untranslated `<comment>` (`QMimeType::comment`); the
    /// type name itself when it has none.
    pub fn comment(&self, mime: &str) -> String {
        if let Some(c) = self.comments.borrow().get(mime) {
            return c.clone();
        }
        let comment = self
            .dirs
            .iter()
            .find_map(|dir| std::fs::read_to_string(dir.join(format!("{mime}.xml"))).ok())
            .and_then(|xml| untranslated_comment(&xml))
            .unwrap_or_else(|| mime.to_string());
        self.comments
            .borrow_mut()
            .insert(mime.to_string(), comment.clone());
        comment
    }
}

impl MimeDb {
    /// `QMimeType::iconName` and `genericIconName`: the database's names,
    /// else the type with `/` made `-`, and `<media>-x-generic`.
    pub fn icon_names(&self, mime: &str) -> (String, String) {
        let icon = self
            .icons
            .get(mime)
            .cloned()
            .unwrap_or_else(|| mime.replace('/', "-"));
        let generic = self.generic_icons.get(mime).cloned().unwrap_or_else(|| {
            let media = mime.split('/').next().unwrap_or(mime);
            format!("{media}-x-generic")
        });
        (icon, generic)
    }
}

/// `type:icon` lines.
fn parse_icons(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(t, i)| (t.to_string(), i.to_string()))
        .collect()
}

fn parse_globs2(text: &str) -> Vec<Glob> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.split(':');
            let weight = parts.next()?.parse().ok()?;
            let mime = parts.next()?.to_string();
            let pattern = parts.next()?.to_string();
            let flags = parts.next().unwrap_or("");
            Some(Glob {
                weight,
                mime,
                pattern,
                case_sensitive: flags.split(',').any(|f| f == "cs"),
            })
        })
        .collect()
}

fn untranslated_comment(xml: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(start) = rest.find("<comment") {
        let after = &rest[start + "<comment".len()..];
        let close = after.find('>')?;
        let attributes = &after[..close];
        let body = &after[close + 1..];
        let end = body.find("</comment>")?;
        if !attributes.contains("xml:lang") {
            return Some(unescape(&body[..end]));
        }
        rest = &body[end..];
    }
    None
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// What `QMimeDatabase` finds in the content when no name matched: an empty
/// file, text, or unknown data.
fn sniff(head: &[u8], size: u64) -> String {
    if size == 0 {
        return "application/x-zerosize".into();
    }
    // shared-mime-info's text test: no control bytes other than whitespace.
    let text = std::str::from_utf8(head).is_ok()
        && head
            .iter()
            .all(|b| *b >= 0x20 || matches!(b, b'\n' | b'\r' | b'\t' | 0x0c | 0x1b));
    if text {
        "text/plain".into()
    } else {
        "application/octet-stream".into()
    }
}

/// fnmatch with `*`, `?` and `[...]`, as the globs use them.
pub fn glob_match(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|i| go(&p[1..], &n[i..])),
            Some('?') => !n.is_empty() && go(&p[1..], &n[1..]),
            Some('[') => {
                let Some(close) = p.iter().skip(1).position(|c| *c == ']') else {
                    return n.first() == Some(&'[') && go(&p[1..], &n[1..]);
                };
                let set = &p[1..=close];
                let Some(c) = n.first() else { return false };
                let (negate, set) = match set.first() {
                    Some('!') | Some('^') => (true, &set[1..]),
                    _ => (false, set),
                };
                let mut hit = false;
                let mut i = 0;
                while i < set.len() {
                    if i + 2 < set.len() && set[i + 1] == '-' {
                        hit |= (set[i]..=set[i + 2]).contains(c);
                        i += 3;
                    } else {
                        hit |= set[i] == *c;
                        i += 1;
                    }
                }
                hit != negate && go(&p[close + 2..], &n[1..])
            }
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heaviest_then_longest_glob_wins() {
        let db = MimeDb::from_globs(
            "# comment\n50:application/xml:*.xml\n50:text/plain:*.txt\n60:application/x-special:*.special.xml\n50:text/x-readme:README:cs\n",
        );
        assert_eq!(
            db.type_for_name("smoke.xml").as_deref(),
            Some("application/xml")
        );
        assert_eq!(
            db.type_for_name("Big Show.XML").as_deref(),
            Some("application/xml")
        );
        assert_eq!(
            db.type_for_name("a.special.xml").as_deref(),
            Some("application/x-special")
        );
        assert_eq!(db.type_for_name("README").as_deref(), Some("text/x-readme"));
        assert_eq!(db.type_for_name("readme"), None);
    }

    #[test]
    fn comment_without_language() {
        let xml = r#"<mime-type type="application/xml">
  <comment>XML document</comment>
  <comment xml:lang="nl">XML-document</comment></mime-type>"#;
        assert_eq!(untranslated_comment(xml).as_deref(), Some("XML document"));
        let later = r#"<comment xml:lang="af">x</comment><comment>A &amp; B</comment>"#;
        assert_eq!(untranslated_comment(later).as_deref(), Some("A & B"));
    }

    #[test]
    fn content_when_no_name_matches() {
        assert_eq!(sniff(b"", 0), "application/x-zerosize");
        assert_eq!(sniff(b"hello\n", 6), "text/plain");
        assert_eq!(sniff(&[0, 1, 2], 3), "application/octet-stream");
    }

    #[test]
    fn globs() {
        assert!(glob_match("*.[ch]", "a.c"));
        assert!(!glob_match("*.[!ch]", "a.c"));
        assert!(glob_match("?.xml", "a.xml"));
        assert!(glob_match("*", ""));
    }

    #[test]
    fn icon_names_like_qmimetype() {
        let mut db = MimeDb::default();
        db.generic_icons
            .extend(parse_icons("application/xml:text-x-generic\n"));
        assert_eq!(
            db.icon_names("application/xml"),
            ("application-xml".into(), "text-x-generic".into())
        );
        assert_eq!(
            db.icon_names("image/png"),
            ("image-png".into(), "image-x-generic".into())
        );
    }
}
