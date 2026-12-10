//! Port of `tools/test-install.cpp`: `install_file` writing to a real folder,
//! and a sweep afterwards to prove nothing landed anywhere it should not.

use std::fs;
use std::path::Path;

use caspar_ops::host::{ConfigStore, MemoryConfig};
use caspar_ops::template_installer::sha1_hex;
use caspar_ops::template_installer::{
    git_blob_sha, install_file, install_status, pack_digests, templates_root,
};

fn files_under(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files_under(&p, base, out);
        } else {
            out.push(
                p.strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

// difference: ops/template-installer-backslashes
#[test]
fn installing_files() {
    let sandbox = tempfile::tempdir().unwrap();
    let root_path = sandbox.path().join("templates");
    fs::create_dir_all(&root_path).unwrap();
    fs::create_dir_all(sandbox.path().join("outside")).unwrap();
    let root_owned = root_path.to_string_lossy().to_string();

    // The original points the configuration at the sandbox; so does this.
    let mut config = MemoryConfig::default();
    config.set("TemplatePushPath", &root_owned);
    let root = templates_root(&config, &[]);
    assert_eq!(root, root_owned, "the test root is in use");

    let mut failures: Vec<String> = Vec::new();
    let mut expect = |actual: u16, wanted: u16, what: &str| {
        if actual != wanted {
            failures.push(format!("  FAIL  {what}  (expected {wanted}, got {actual})"));
        }
    };
    let install = |pack: &str, path: &str, body: &[u8], digest: &str| {
        install_status(&install_file(&root, pack, path, body, digest))
    };
    let contents = |rel: &str| fs::read(root_path.join(rel)).unwrap_or_default();

    // ---- the ordinary cases ----
    expect(
        install("SEVILLE", "calendar.html", b"<h1>one</h1>", ""),
        200,
        "a plain file",
    );
    assert_eq!(
        contents("SEVILLE/calendar.html"),
        b"<h1>one</h1>",
        "the bytes written are the bytes given"
    );
    expect(
        install("SEVILLE", "css/site.css", b"body{}", ""),
        200,
        "a nested file",
    );
    assert!(
        root_path.join("SEVILLE/css/site.css").exists(),
        "a missing folder is created"
    );
    expect(
        install("SEVILLE", "css\\deep\\a.css", b"x", ""),
        200,
        "a windows-style path",
    );
    assert!(
        root_path.join("SEVILLE/css/deep/a.css").exists(),
        "a windows-style path lands where a forward-slash one would"
    );
    expect(
        install("SEVILLE", "calendar.html", b"<h1>two</h1>", ""),
        200,
        "replacing a file",
    );
    assert_eq!(
        contents("SEVILLE/calendar.html"),
        b"<h1>two</h1>",
        "a replaced file holds only the new bytes"
    );

    // ---- the ones that must be refused ----
    expect(
        install("SEVILLE", "../escape.html", b"x", ""),
        400,
        "traversal in the path",
    );
    expect(
        install("SEVILLE", "a/../../escape.html", b"x", ""),
        400,
        "traversal after a segment",
    );
    expect(
        install("..", "escape.html", b"x", ""),
        400,
        "traversal in the pack name",
    );
    expect(
        install("../outside", "escape.html", b"x", ""),
        400,
        "a pack name that climbs out",
    );
    expect(
        install("SEVILLE", "/absolute.html", b"x", ""),
        400,
        "an absolute path",
    );
    expect(
        install("SEVILLE", "C:/windows/evil.dll", b"x", ""),
        400,
        "a drive letter",
    );
    expect(
        install("SEVILLE", "con.html", b"x", ""),
        400,
        "a device name",
    );
    expect(
        install("SEVILLE", "a.html:hidden", b"x", ""),
        400,
        "an alternate data stream",
    );
    expect(install("", "a.html", b"x", ""), 400, "an empty pack name");
    expect(install("SEVILLE", "", b"x", ""), 400, "an empty path");

    // ---- the files each client owns ----
    expect(
        install("SEVILLE", "project.js", b"stolen", ""),
        409,
        "project.js is refused",
    );
    expect(
        install("SEVILLE", "EXTENSIONS.JSON", b"stolen", ""),
        409,
        "extensions.json is refused whatever the case",
    );
    assert!(
        !root_path.join("SEVILLE/project.js").exists(),
        "a refused protected file is not written"
    );
    expect(
        install("SEVILLE", "webcg/project.js", b"code", ""),
        200,
        "a nested project.js is ordinary",
    );

    // ---- the digest, when one is given ----
    let body = b"<h1>checked</h1>";
    let good = git_blob_sha(body); // not the sha1 form: deliberately wrong
    expect(
        install("SEVILLE", "digest.html", body, &good),
        422,
        "a git blob digest is not the sha1 this expects",
    );
    let sha1 = sha1_hex(body);
    expect(
        install("SEVILLE", "digest.html", body, &sha1),
        200,
        "the right digest is accepted",
    );
    expect(
        install("SEVILLE", "digest.html", b"different", &sha1),
        422,
        "a wrong digest is refused",
    );
    assert_eq!(
        contents("SEVILLE/digest.html"),
        body,
        "a refused write leaves the existing file alone"
    );

    // ---- with nowhere configured, nothing is written anywhere ----
    expect(
        install_status(&install_file("", "SEVILLE", "nowhere.html", b"x", "")),
        500,
        "no templates folder configured",
    );

    // ---- the map every GitHub comparison is made against ----
    let git_style = pack_digests(&root, "SEVILLE", true);
    assert!(
        git_style.contains_key("calendar.html"),
        "a top-level file is keyed by its name"
    );
    assert!(
        git_style.contains_key("css/site.css"),
        "a nested file is keyed with forward slashes"
    );
    assert!(
        git_style.contains_key("css/deep/a.css"),
        "a deeper file too"
    );
    for key in git_style.keys() {
        assert!(!key.contains('\\'), "no backslash in the key: {key}");
    }
    assert_eq!(
        git_style["calendar.html"],
        git_blob_sha(b"<h1>two</h1>"),
        "a git-style digest is the git blob hash of the content"
    );
    let plain = pack_digests(&root, "SEVILLE", false);
    assert_eq!(
        plain["calendar.html"],
        sha1_hex(b"<h1>two</h1>"),
        "a plain digest is the sha1 of the content"
    );
    assert_ne!(
        plain["calendar.html"], git_style["calendar.html"],
        "the two styles are not the same value"
    );
    assert!(
        pack_digests(&root, "NOSUCHPACK", true).is_empty(),
        "a pack that is not there gives nothing"
    );
    assert!(
        pack_digests(&root, "../outside", true).is_empty(),
        "a pack name that climbs out gives nothing"
    );
    assert_eq!(
        git_style["calendar.html"],
        git_blob_sha(b"<h1>two</h1>"),
        "an unchanged file compares equal"
    );
    assert_ne!(
        git_style["calendar.html"],
        git_blob_sha(b"<h1>three</h1>"),
        "a changed file compares different"
    );

    // ---- where did anything land ----
    let mut everything = Vec::new();
    files_under(sandbox.path(), sandbox.path(), &mut everything);
    let strays: Vec<_> = everything
        .iter()
        .filter(|f| !f.starts_with("templates/"))
        .collect();
    assert!(
        strays.is_empty(),
        "file(s) landed outside the templates root: {strays:?}"
    );

    let mut actual = Vec::new();
    files_under(&root_path, &root_path, &mut actual);
    actual.sort();
    let mut wanted = vec![
        "SEVILLE/calendar.html",
        "SEVILLE/css/site.css",
        "SEVILLE/css/deep/a.css",
        "SEVILLE/digest.html",
        "SEVILLE/webcg/project.js",
    ];
    wanted.sort();
    assert_eq!(
        actual, wanted,
        "the pack does not hold exactly what it should"
    );

    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
