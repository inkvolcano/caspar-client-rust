//! What is new since a published build, from what `CHANGES.md` gained since
//! then. Port of `tools/release-notes.py`.
//!
//! The notes are Markdown: one `### <section>` per changelog section that was
//! added or added to since that build, with the lines it gained, newest
//! section first (`CHANGES.md` puts each new section above the one before it).
//! Nothing at all when nothing was added. The release workflow puts this at
//! the top of a release's notes, under `## What's new`, and the client's
//! update window shows it.
//!
//! How "since that build" is found: the build number is a `DEV_BUILD_ID`
//! line in the version file (`crates/caspar-ui/src/shell.rs` here,
//! `src/Common/Version.h.in` in the C++ client). The commit that changed it
//! away from N is the first one after build N; its parent is the source as
//! build N was built. The changelog is compared from there to now.
//!
//! [`notes_from_diff`] is the part that reads the diff, with no git, and is
//! checked against the original Python by `oracle/release_notes/build.sh`.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

/// The version file the Rust client keeps its build number in, relative to
/// the repository root.
pub const VERSION_FILE: &str = "crates/caspar-ui/src/shell.rs";

/// The changelog the notes are read from, relative to the repository root.
pub const CHANGELOG: &str = "docs/user/CHANGES.md";

/// Runs git in `repo` and returns its standard output, undecodable bytes
/// replaced (the original runs git with `errors='replace'`). A git that cannot
/// be started gives an empty string, as a failed command does in the original.
fn git(repo: &Path, args: &[&str]) -> String {
    match Command::new("git").arg("-C").arg(repo).args(args).output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

/// Whether `text` sets the build number to `build`: a line naming
/// `DEV_BUILD_ID` with `"<build>"` after it. Matches both the C++ client's
/// `#define DEV_BUILD_ID "321"` and the Rust client's
/// `pub const DEV_BUILD_ID: &str = "321";`.
pub fn sets_build(text: &str, build: u32) -> bool {
    let quoted = format!("\"{build}\"");
    text.lines().any(|line| {
        line.find("DEV_BUILD_ID")
            .is_some_and(|at| line[at..].contains(&quoted))
    })
}

/// The commit whose tree is the source build `build` was made from (written
/// `<commit>^`), or `None` when no commit moved the build number away from it.
///
/// The original searches with `git log -S` for the marker text; here the
/// search is `-G` on the `DEV_BUILD_ID` line, so that either spelling of the
/// line is found, and each candidate is confirmed the same way the original
/// does: the build number is `build` before the commit and not after it.
pub fn base_commit(repo: &Path, version_file: &str, build: u32) -> Option<String> {
    let pattern = format!("DEV_BUILD_ID.*\"{build}\"");
    let log = git(
        repo,
        &["log", "--format=%H", "-G", &pattern, "--", version_file],
    );
    for commit in log.split_whitespace() {
        let before = git(repo, &["show", &format!("{commit}^:{version_file}")]);
        let after = git(repo, &["show", &format!("{commit}:{version_file}")]);
        if sets_build(&before, build) && !sets_build(&after, build) {
            return Some(format!("{commit}^"));
        }
    }
    None
}

/// The heading of the one section the port added to the C++ client's
/// changelog when it carried it over (`docs/user/ORIGINAL_COMMIT`).
pub const RUST_SECTION: &str = "The Rust Client";

/// `LAST_CPP_BUILD` in a version file's text: the C++ client's last build,
/// where the Rust client's count took over (`docs/releasing.md`).
pub fn last_cpp_build(text: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix("pub const LAST_CPP_BUILD: u32 =")?;
        rest.trim().trim_end_matches(';').trim().parse().ok()
    })
}

/// `changelog` with its `## <heading>` section (up to the next `## `)
/// taken out.
pub fn without_section(changelog: &str, heading: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in changelog.split('\n') {
        if let Some(h) = line.strip_prefix("## ") {
            skipping = py_strip(h) == heading;
        }
        if !skipping {
            out.push(line);
        }
    }
    out.join("\n")
}

/// The notes between two whole changelogs, as [`notes_from_diff`] reads a
/// diff in which every line of `old` was removed and every line of `new`
/// added: a line counts as new only if `old` did not have it anywhere, which
/// is how [`notes_from_diff`] already treats a section that moved.
pub fn notes_between(old: &str, new: &str) -> String {
    let mut diff = String::from("@@ -1 +1 @@\n");
    for line in py_splitlines(old) {
        diff.push('-');
        diff.push_str(line);
        diff.push('\n');
    }
    for line in py_splitlines(new) {
        diff.push('+');
        diff.push_str(line);
        diff.push('\n');
    }
    notes_from_diff(&diff)
}

/// The release notes since build `build`: [`notes_from_diff`] of the
/// changelog's diff from [`base_commit`] to `HEAD`. Empty when the build is
/// not found or nothing was added.
///
/// A C++ build (at or below `LAST_CPP_BUILD` in the version file) was never
/// built from this repository, so there is no commit to compare from. Its
/// changelog is this repository's first one without [`RUST_SECTION`], which
/// is the C++ changelog the port started from; the notes are what `HEAD`'s
/// changelog has that it did not ([`notes_between`]). For the first Rust
/// build that is the whole Rust section.
pub fn notes_since(repo: &Path, version_file: &str, changelog: &str, build: u32) -> String {
    let head_version = git(repo, &["show", &format!("HEAD:{version_file}")]);
    if last_cpp_build(&head_version).is_some_and(|last| build <= last) {
        let added = git(
            repo,
            &["log", "--format=%H", "--diff-filter=A", "--", changelog],
        );
        let Some(first) = added.split_whitespace().last() else {
            return String::new();
        };
        let old = git(repo, &["show", &format!("{first}:{changelog}")]);
        let new = git(repo, &["show", &format!("HEAD:{changelog}")]);
        return notes_between(&without_section(&old, RUST_SECTION), &new);
    }
    let Some(base) = base_commit(repo, version_file, build) else {
        return String::new();
    };
    let diff = git(repo, &["diff", "-U1000000", &base, "HEAD", "--", changelog]);
    notes_from_diff(&diff)
}

/// Python's `str.isspace` for one character, which is what `str.strip`
/// removes: a few more characters than Rust's `char::is_whitespace`
/// (the file, group, record and unit separators) and a few fewer.
fn py_isspace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\x0b'
            | '\x0c'
            | '\r'
            | '\x1c'..='\x1f'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// Python's `str.strip()`.
fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

/// Python's `str.splitlines()`: splits on every line boundary Python knows,
/// `\r\n` counting as one, with no empty entry after a final boundary.
fn py_splitlines(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let boundary = matches!(
            c,
            '\n' | '\r'
                | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !boundary {
            continue;
        }
        lines.push(&s[start..i]);
        let mut end = i + c.len_utf8();
        if c == '\r' {
            if let Some(&(j, '\n')) = chars.peek() {
                chars.next();
                end = j + 1;
            }
        }
        start = end;
    }
    if start < s.len() {
        lines.push(&s[start..]);
    }
    lines
}

/// The release notes in a unified diff of the changelog, taken with enough
/// context (`-U1000000`) that every section's `## ` heading is in it.
///
/// A section moved further up the file shows as removed and added again; its
/// lines are not new, so a line removed anywhere in the diff is not counted
/// as added (blank lines excepted). A section that gained nothing but blank
/// lines and `---` rules is left out. A section's own `### ` sub-headings
/// become `#### `, one level below its heading here.
pub fn notes_from_diff(diff: &str) -> String {
    let lines = py_splitlines(diff);

    let removed: HashSet<&str> = lines
        .iter()
        .filter(|l| l.starts_with('-') && !l.starts_with("---"))
        .map(|l| &l[1..])
        .collect();

    // [heading, added lines]
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut in_body = false;
    for line in &lines {
        if line.starts_with("@@") {
            in_body = true;
            continue;
        }
        let Some(kind) = line.chars().next() else {
            continue;
        };
        if !in_body || !matches!(kind, ' ' | '+' | '-') {
            continue;
        }
        let text = &line[1..];
        if kind == '-' {
            continue;
        }
        if let Some(heading) = text.strip_prefix("## ") {
            sections.push((py_strip(heading).to_string(), Vec::new()));
            continue;
        }
        if kind == '+' {
            if let Some(current) = sections.last_mut() {
                if !removed.contains(text) || py_strip(text).is_empty() {
                    current.1.push(text);
                }
            }
        }
    }

    let mut out = Vec::new();
    for (heading, mut lines) in sections {
        while lines.first().is_some_and(|l| py_strip(l).is_empty()) {
            lines.remove(0);
        }
        while lines.last().is_some_and(|l| py_strip(l).is_empty()) {
            lines.pop();
        }
        if lines.iter().all(|l| matches!(py_strip(l), "" | "---")) {
            continue;
        }
        let body: Vec<String> = lines
            .iter()
            .map(|l| {
                if l.starts_with("### ") {
                    format!("#{l}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        out.push(format!("### {heading}\n\n{}", body.join("\n")));
    }
    out.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(py_splitlines("a\r\nb\rc\nd"), ["a", "b", "c", "d"]);
        assert_eq!(py_splitlines("a\n"), ["a"]);
        assert_eq!(py_splitlines("a\n\nb"), ["a", "", "b"]);
        assert_eq!(py_splitlines("a\u{2028}b\x1cc"), ["a", "b", "c"]);
        assert!(py_splitlines("").is_empty());
    }

    #[test]
    fn strip_matches_python() {
        assert_eq!(py_strip("\x1c x \u{3000}"), "x");
        // U+200B (zero width space) is not whitespace to Python.
        assert_eq!(py_strip("\u{200b}"), "\u{200b}");
    }

    #[test]
    fn build_marker_in_both_spellings() {
        assert!(sets_build("#define DEV_BUILD_ID \"321\"\n", 321));
        assert!(sets_build(
            "    pub const DEV_BUILD_ID: &str = \"321\";\n",
            321
        ));
        assert!(!sets_build("#define DEV_BUILD_ID \"3210\"\n", 321));
        assert!(!sets_build("#define OTHER \"321\"\n", 321));
    }
}
