//! Catching a panic (a panel's, or one in the on-air engine) needs
//! `panic = "unwind"`. `main.rs` already refuses to compile with `abort`;
//! this test also fails if the workspace's profiles stop saying `unwind`, so
//! a change "for size" cannot slip through on a profile that is not built in
//! CI. See docs/panics.md.

#[test]
fn every_profile_unwinds() {
    let manifest = include_str!("../../../Cargo.toml");
    let mut profile = None;
    let mut unwinds = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            profile = line
                .strip_prefix("[profile.")
                .and_then(|rest| rest.strip_suffix(']'))
                .map(str::to_string);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "panic" {
            continue;
        }
        let profile = profile
            .clone()
            .unwrap_or_else(|| panic!("`{line}` outside a [profile.*] table"));
        assert_eq!(
            value.trim(),
            "\"unwind\"",
            "[profile.{profile}] sets {line}; the client needs panic = \"unwind\" (docs/panics.md)"
        );
        unwinds.push(profile);
    }
    for needed in ["dev", "release"] {
        assert!(
            unwinds.iter().any(|p| p == needed),
            "[profile.{needed}] must say panic = \"unwind\" (docs/panics.md)"
        );
    }
}
