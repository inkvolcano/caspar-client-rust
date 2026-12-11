//! Every non-ASCII character the hosted panels and the shell draw has a glyph
//! in the fonts the window installs, so nothing draws as an empty box.

use eframe::egui::{self, FontFamily, FontId};

/// Characters in string and char literals (and `\u{...}` escapes) of the
/// panel crates, caspar-ops, the Sheets panel and this crate, outside
/// comments.
fn drawn_characters() -> Vec<char> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "caspar-ui" || name == "caspar-ops" || name.starts_with("caspar-panel-") {
            collect(&entry.path().join("src"), &mut files);
        }
        // The Sheets panel and its actions dialog; the rest of the crate
        // (PDF writer, wire formats) draws nothing.
        if name == "caspar-sheets" {
            for file in ["panel_ui.rs", "actions_dialog.rs"] {
                files.push(entry.path().join("src").join(file));
            }
        }
    }
    let mut chars = std::collections::BTreeSet::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for line in text.lines() {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with("#[") {
                continue;
            }
            let mut in_string = false;
            let mut rest = line.chars().peekable();
            while let Some(c) = rest.next() {
                match c {
                    '"' => in_string = !in_string,
                    '\\' if in_string => {
                        if rest.peek() == Some(&'u') {
                            rest.next();
                            if rest.next() == Some('{') {
                                let hex: String = rest.by_ref().take_while(|&c| c != '}').collect();
                                if let Some(c) =
                                    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                                {
                                    chars.insert(c);
                                }
                            }
                        } else {
                            rest.next();
                        }
                    }
                    c if in_string && !c.is_ascii() => {
                        chars.insert(c);
                    }
                    _ => {}
                }
            }
        }
    }
    chars
        .into_iter()
        // Spacing, joiners and control characters (separators in keys) draw
        // nothing; a test's smiley is not drawn.
        .filter(|c| {
            !c.is_whitespace()
                && !c.is_control()
                && !matches!(c, '\u{200b}' | '\u{feff}' | '\u{fe0f}' | '😀')
        })
        .collect()
}

fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

// difference: ui/symbols-emoji-come-from-bundled-fonts
#[test]
fn every_drawn_character_has_a_glyph() {
    let ctx = egui::Context::default();
    ctx.set_fonts(caspar_ui::theme::fonts());
    let mut out = ctx.run_ui(Default::default(), |_ui| {});
    out.textures_delta.clear();
    let chars = drawn_characters();
    assert!(
        chars.contains(&'\u{25b6}'),
        "the scan finds the rundown's type icons"
    );
    let missing: String = chars
        .iter()
        .filter(|&&c| {
            !ctx.fonts_mut(|f| f.has_glyph(&FontId::new(12.0, FontFamily::Proportional), c))
        })
        .collect();
    assert!(missing.is_empty(), "no glyph for {missing:?}");
}
