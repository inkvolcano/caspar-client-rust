//! Port of `tools/check-changelog.py`, run against `docs/user/`: every feature
//! the fork added (and the Rust client's own) is described in both
//! `CHANGES.md` and `CHANGES.html`.

use caspar_docs::{changelog, repository_root};

fn read(name: &str) -> String {
    let path = repository_root().join("docs/user").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn every_feature_is_described_in_both_changelogs() {
    let gaps = changelog::check(&read("CHANGES.md"), &read("CHANGES.html"));
    assert!(
        gaps.is_empty(),
        "not described in both CHANGES.md and CHANGES.html:\n{:#?}",
        gaps
    );
}

#[test]
fn the_whats_new_dialog_lists_the_rust_client_section() {
    let html = read("CHANGES.html");
    assert!(html.contains("<a href=\"#rust-client\">"));
    assert!(html.contains("<h2 id=\"rust-client\">"));
}
