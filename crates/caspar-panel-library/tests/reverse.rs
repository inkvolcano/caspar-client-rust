//! Reverse compatibility (work item 90): the C++ client imports the preset
//! files the Rust client exports.
//!
//! `exported()` writes Export Preset files the way the Rust client does
//! (`write_preset_file`); `oracle/reverse/build.sh` has the C++ client's
//! `LibraryWidget::importPreset` read each one, and keeps what it would store
//! in `tests/reverse/cpp-imports.txt`. That has to be the preset the Rust
//! client exported: same name (the file name to its first dot, which is how
//! the C++ client names an import) and same text.
//!
//! The preset values are what Copy puts on the clipboard; that the C++ client
//! reads those rows is checked in caspar-commands' tests/reverse.rs.

use std::path::Path;

use caspar_panel_library::presets::write_preset_file;

/// File name and preset text, in the order they are exported.
fn exported() -> Vec<(&'static str, String)> {
    let copy = "<?xml version=\"1.0\"?>\n<items>\n    <item>\n        <type>MOVIE</type>\n        <devicename>Main 'A'</devicename>\n        <label>AMB &amp; &lt;intro&gt;</label>\n        <name>AMB</name>\n        <channel>1</channel>\n        <videolayer>10</videolayer>\n    </item>\n</items>\n";
    vec![
        ("Opener.xml", copy.to_string()),
        (
            "Bühne & 'Licht'.xml",
            "<items>\n    <item><type>STILL</type><label>Ü 🎬</label></item>\n</items>\n"
                .to_string(),
        ),
        ("two.dots.xml", "<items/>".to_string()),
        ("no extension", "<items/>\n".to_string()),
        (
            "tabs and spaces.xml",
            "<items>\n\t<item><label>  a\tb  </label></item>\n</items>".to_string(),
        ),
        ("Empty.xml", String::new()),
    ]
}

fn esc(s: &str) -> String {
    let mut out = String::new();
    for u in s.encode_utf16() {
        if !(0x20..0x7f).contains(&u) || matches!(u, 0x5c | 0x7c | 0x3b | 0x28 | 0x29) {
            out.push_str(&format!("\\u{{{u:x}}}"));
        } else {
            out.push(u as u8 as char);
        }
    }
    out
}

/// What the C++ client should store: the exported preset, under the name the
/// Rust client exported it as. An empty preset is skipped on import by both.
fn expected() -> String {
    let mut out = String::new();
    for (file, data) in exported() {
        if data.is_empty() {
            out.push_str(&format!("skipped {}\n", esc(file)));
        } else {
            let name = file.split('.').next().unwrap();
            out.push_str(&format!("preset {}|{}\n", esc(name), esc(&data)));
        }
    }
    out
}

fn write_all(dir: &Path) {
    for (file, data) in exported() {
        write_preset_file(&dir.join(file), &data).unwrap();
    }
}

#[test]
#[ignore = "run by oracle/reverse/build.sh"]
fn write_what_the_rust_client_exports() {
    let dir = std::path::PathBuf::from(std::env::var("REVERSE_PRESETS").expect("REVERSE_PRESETS"));
    std::fs::create_dir_all(&dir).unwrap();
    write_all(&dir);
    // The order the oracle reads them in.
    let order: Vec<&str> = exported().iter().map(|(f, _)| *f).collect();
    std::fs::write(dir.join("ORDER"), order.join("\n") + "\n").unwrap();
}

#[test]
fn the_cpp_client_imports_the_presets_the_rust_client_exports() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reverse/cpp-imports.txt");
    let theirs = std::fs::read_to_string(&golden)
        .expect("tests/reverse/cpp-imports.txt (run oracle/reverse/build.sh)");
    assert_eq!(theirs, expected());

    // And the bytes the oracle read are the bytes the Rust client writes now.
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path());
    for (file, data) in exported() {
        assert_eq!(
            std::fs::read(dir.path().join(file)).unwrap(),
            data.as_bytes()
        );
    }
}
