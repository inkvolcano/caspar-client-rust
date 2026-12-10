//! Every link in the operator's documents lands somewhere (work item 249):
//! the in-page links of `MANUAL.html` and `CHANGES.html` (What's New follows
//! them) go to an `id` in the same file, and the relative links of the
//! Markdown an operator or tester reads go to a file in the repository.
//! Web addresses are listed, not fetched: CI has no network to trust.

use std::collections::HashSet;
use std::path::Path;

use caspar_docs::repository_root;

/// The values of `attr="..."` in `text`.
fn attribute_values<'a>(text: &'a str, attr: &str) -> Vec<&'a str> {
    let needle = format!("{attr}=\"");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(&needle) {
        let before = rest[..at].chars().last();
        rest = &rest[at + needle.len()..];
        let Some(end) = rest.find('"') else { break };
        if before.is_some_and(char::is_whitespace) {
            out.push(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn in_page_links_of_the_manual_and_change_list_land() {
    let root = repository_root();
    for name in ["MANUAL.html", "CHANGES.html"] {
        let html = read(&root.join("docs/user").join(name));
        let ids: HashSet<&str> = attribute_values(&html, "id")
            .into_iter()
            .chain(attribute_values(&html, "name"))
            .collect();
        let hrefs = attribute_values(&html, "href");
        assert!(hrefs.len() > 20, "{name}: only {} links", hrefs.len());
        for href in hrefs {
            match href.strip_prefix('#') {
                Some(id) => assert!(ids.contains(id), "{name}: {href} goes nowhere"),
                None => assert!(
                    href.starts_with("https://"),
                    "{name}: {href} is neither in-page nor https"
                ),
            }
        }
    }
}

/// Markdown links `](target)` that are not web addresses or in-page.
fn relative_links(markdown: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = markdown;
    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find(')') else { break };
        let target = rest[..end].trim();
        if !target.contains("://") && !target.starts_with('#') && !target.starts_with("mailto:") {
            out.push(target.split('#').next().unwrap_or(target));
        }
        rest = &rest[end..];
    }
    out
}

#[test]
fn relative_links_of_the_operator_and_tester_documents_land() {
    let root = repository_root();
    let mut files = vec![
        root.join("docs/user/migrating.md"),
        root.join("docs/releasing.md"),
    ];
    for entry in std::fs::read_dir(root.join("docs/testing")).unwrap() {
        files.push(entry.unwrap().path());
    }
    let mut checked = 0;
    for file in files {
        let text = read(&file);
        let dir = file.parent().unwrap();
        for target in relative_links(&text) {
            assert!(
                dir.join(target).exists(),
                "{}: link to {target} goes nowhere",
                file.display()
            );
            checked += 1;
        }
    }
    assert!(checked > 5, "only {checked} links checked");
}

#[test]
fn the_link_reader_finds_what_it_should() {
    assert_eq!(
        attribute_values(r##"<a href="#a">x</a><h2 id="a" data-id="no">"##, "id"),
        ["a"]
    );
    assert_eq!(
        relative_links("[a](b.md) [c](https://x) [d](#e) [f](../g.md#h)"),
        ["b.md", "../g.md"]
    );
}
