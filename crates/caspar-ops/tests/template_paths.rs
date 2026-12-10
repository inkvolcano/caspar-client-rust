//! Port of `tools/test-paths.cpp`: the path rules of template distribution,
//! run against a table of adversarial inputs rather than reasoned about.

use caspar_ops::template_installer::{git_blob_sha, is_protected, is_safe_relative_path, Throttle};

struct Checks {
    failures: Vec<String>,
}

impl Checks {
    fn check(&mut self, actual: bool, expected: bool, what: &str) {
        if actual != expected {
            self.failures.push(format!(
                "  FAIL  {what}  (expected {}, got {})",
                if expected { "allowed" } else { "refused" },
                if actual { "allowed" } else { "refused" }
            ));
        }
    }
    fn allowed(&mut self, path: &str) {
        self.check(
            is_safe_relative_path(path),
            true,
            &format!("path allowed: {path}"),
        );
    }
    fn refused(&mut self, path: &str, why: &str) {
        self.check(
            is_safe_relative_path(path),
            false,
            &format!("{why}: {path}"),
        );
    }
}

#[test]
fn path_rules() {
    let mut c = Checks {
        failures: Vec::new(),
    };

    // ---- what a real pack looks like ----
    c.allowed("calendar.html");
    c.allowed("css/site.css");
    c.allowed("js/lib/thing.min.js");
    c.allowed("images/team (away).png");
    c.allowed("fonts/Roboto-Bold.woff2");
    c.allowed("a/b/c/d/e/f/g.html"); // 7 segments, the limit is 8

    // ---- escaping the pack ----
    c.refused("../evil.html", "parent");
    c.refused("../../evil.html", "parent twice");
    c.refused("a/../../evil.html", "parent after a segment");
    c.refused("..", "bare parent");
    c.refused(".", "bare current");
    c.refused("a/./b.html", "current segment");
    c.refused("/etc/passwd", "absolute posix");
    c.refused("\\windows\\system32\\a.dll", "absolute windows");
    c.refused("C:/windows/system32/a.dll", "drive letter");
    c.refused("C:a.html", "drive relative");
    c.refused("//server/share/a.html", "unc");
    c.refused("a//b.html", "empty segment");
    c.refused("", "empty path");

    // A backslash is a separator on the machine this lands on.
    c.allowed("css\\site.css");
    c.allowed("js\\lib\\thing.js");
    // And it does not become a way out: the segments are checked after the swap.
    c.refused("..\\evil.html", "backslash parent");
    c.refused("a\\..\\..\\evil.html", "backslash parent twice");

    // ---- Windows will not treat these as files ----
    c.refused("con.html", "device name");
    c.refused("CON", "device name bare");
    c.refused("nul.js", "device name");
    c.refused("lpt1.css", "device name");
    c.refused("aux", "device name");
    c.refused("com9.html", "device name");
    c.allowed("console.html"); // not a device, just starts like one
    c.allowed("connection/aux-panel.js"); // nor is this

    // Windows strips these, so two different paths would become one file.
    c.refused("trailing.", "trailing dot");
    c.refused("trailing ", "trailing space");
    c.refused("dir./file.html", "trailing dot on a directory");

    // ---- an alternate data stream is a second file hidden behind the first ----
    c.refused("a.html:hidden.exe", "NTFS stream");
    c.refused("a.html::$DATA", "NTFS stream raw");

    // ---- characters that do not belong in a filename ----
    c.refused("a<b.html", "redirection character");
    c.refused("a>b.html", "redirection character");
    c.refused("a|b.html", "pipe");
    c.refused("a\"b.html", "quote");
    c.refused("a?b.html", "wildcard");
    c.refused("a*b.html", "wildcard");
    c.refused("a\u{0000}b.html", "embedded null");
    c.refused("evil\u{202E}cod.txt", "right-to-left override");
    c.refused("a\nb.html", "newline");
    c.refused("a\tb.html", "tab");

    // ---- depth ----
    c.refused("a/b/c/d/e/f/g/h/i.html", "too deep");

    // ---- Protected files ----
    c.check(is_protected("project.js"), true, "project.js");
    c.check(is_protected("PROJECT.JS"), true, "PROJECT.JS");
    c.check(is_protected("Project.js"), true, "Project.js");
    c.check(is_protected("extensions.json"), true, "extensions.json");
    c.check(is_protected("Extensions.JSON"), true, "Extensions.JSON");
    c.check(is_protected("webcg/project.js"), false, "webcg/project.js");
    c.check(
        is_protected("js/extensions.json"),
        false,
        "js/extensions.json",
    );
    c.check(is_protected("project.json"), false, "project.json");
    c.check(is_protected("projects.js"), false, "projects.js");
    c.check(is_protected("extension.json"), false, "extension.json");

    // ---- Git blob digests: the values git itself produces ----
    for (content, sha) in [
        ("", "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"),
        ("<h1>hello</h1>", "653debaa84cba3d7fe1daf443b17b74864ff56cf"),
    ] {
        let actual = git_blob_sha(content.as_bytes());
        if actual != sha {
            c.failures.push(format!("  FAIL  digest of \"{content}\"\n        expected {sha}\n        got      {actual}"));
        }
    }
    if git_blob_sha(b"AAAA") == git_blob_sha(b"BBBB") {
        c.failures
            .push("  FAIL  same digest for different content of the same length".into());
    }

    // ---- Bad-token throttle ----
    let mut t = Throttle::new();
    let prober = "203.0.113.5";
    let venue = "198.51.100.9";
    c.check(
        t.is_throttled(prober),
        false,
        "a fresh address is not blocked",
    );
    for _ in 0..4 {
        t.note_bad_token(prober);
    }
    c.check(
        t.is_throttled(prober),
        false,
        "four wrong tokens is not yet a block",
    );
    t.note_bad_token(prober);
    c.check(t.is_throttled(prober), true, "the fifth wrong token blocks");
    c.check(
        t.is_throttled(venue),
        false,
        "another address is untouched by that block",
    );
    t.note_good_token(prober);
    c.check(
        t.is_throttled(prober),
        false,
        "a correct token clears the block",
    );
    for _ in 0..4 {
        t.note_bad_token(venue);
    }
    t.note_good_token(venue);
    for _ in 0..4 {
        t.note_bad_token(venue);
    }
    c.check(
        t.is_throttled(venue),
        false,
        "the count restarts after a correct token rather than carrying over",
    );

    assert!(c.failures.is_empty(), "\n{}", c.failures.join("\n"));
}
