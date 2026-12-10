//! The small marks along a row's second line, drawn from outside the item
//! widgets in the original: missing media (`MissingMediaScanner`), a key on
//! the Simple Mode grid (`SimpleModeMarker`), and a reference image or note
//! (`ReferenceImageMarker`).
//!
//! In egui the rows are drawn from data every frame, so the original's
//! sweeps, connections and "kept and hidden" labels have nothing to keep in
//! step: each mark is a function of the row. The missing-media scan is the
//! exception, because it reads the Library and the disk, and is ported whole.

use std::collections::{HashMap, HashSet};

use crate::deps::media_check::{Evidence, MediaCheckRules, Verdict};
use crate::model::{ItemId, RundownItem};

/// x offsets from the row's left edge, all on y = 18.
pub const BADGE_WIDTH: f32 = 55.0;
/// The missing-media mark's x.
pub const MISSING_MEDIA_X: f32 = BADGE_WIDTH + 2.0;
/// The simple-mode mark's x.
pub const SIMPLE_MODE_X: f32 = BADGE_WIDTH + 20.0;
/// The reference-image mark's x.
pub const REFERENCE_IMAGE_X: f32 = BADGE_WIDTH + 38.0;
/// The note mark's x.
pub const NOTE_X: f32 = REFERENCE_IMAGE_X + 18.0;
/// Every mark's y.
pub const MARKER_Y: f32 = 18.0;

/// One mark on a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Its x offset.
    pub x: f32,
    /// Its width.
    pub width: f32,
    /// The glyph drawn.
    pub glyph: &'static str,
    /// The tooltip.
    pub tooltip: String,
    /// The glyph's colour.
    pub color: crate::qt::Rgba,
}

/// `ReferenceImage::hoverHtml`, reduced to what a tooltip in egui can show:
/// the note's text. The picture itself is drawn by the panel from the data
/// URI when the row is hovered.
pub fn note_tooltip(note: &str) -> String {
    note.trim().to_string()
}

/// The marks a row carries, left to right.
pub fn marks(item: &RundownItem) -> Vec<Mark> {
    use crate::qt::Rgba;
    let mut out = Vec::new();
    if let Some(why) = &item.missing_media {
        out.push(Mark {
            x: MISSING_MEDIA_X,
            width: 16.0,
            glyph: "\u{26a0}",
            tooltip: why.clone(),
            color: Rgba::new(255, 190, 60, 255),
        });
    }
    if item.show_in_simple_mode {
        out.push(Mark {
            x: SIMPLE_MODE_X,
            width: 14.0,
            glyph: "\u{25a3}",
            tooltip: "This item has a button on the Simple Mode grid".to_string(),
            color: Rgba::new(150, 200, 255, 255),
        });
    }
    if !item.reference_image.is_empty() {
        out.push(Mark {
            x: REFERENCE_IMAGE_X,
            width: 16.0,
            glyph: "\u{1f5bc}",
            tooltip: note_tooltip(&item.note),
            color: Rgba::new(220, 220, 220, 255),
        });
    }
    if !item.note.trim().is_empty() {
        out.push(Mark {
            x: NOTE_X,
            width: 16.0,
            glyph: "\u{270e}",
            tooltip: note_tooltip(&item.note),
            color: Rgba::new(220, 220, 220, 255),
        });
    }
    out
}

/// What the missing-media scan reads from outside the rundown.
pub trait MediaSources {
    /// Whether Settings > Warn about missing media is on (`WarnMissingMedia`
    /// is not "false").
    fn enabled(&self) -> bool;
    /// Every Library entry as (name, device): media, templates and data.
    fn library(&self) -> Vec<(String, String)>;
    /// The device's media and template folders as configured.
    fn device_paths(&self, device: &str) -> (String, String);
    /// Whether `path` is a folder.
    fn is_dir(&self, path: &str) -> bool;
    /// Whether anything is at `path`.
    fn exists(&self, path: &str) -> bool;
}

/// The command field a row's media name lives in, per type. The model fills
/// `RundownItem::name` from it; this is the list of types that have one.
pub fn has_media_name(item_type: &str) -> bool {
    matches!(
        item_type,
        "MOVIE" | "STILL" | "AUDIO" | "TEMPLATE" | "IMAGESCROLLER"
    )
}

/// What one sweep found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanResult {
    /// Rows checked.
    pub checked: usize,
    /// Rows whose media is missing.
    pub missing: usize,
    /// Rows that could not be told.
    pub unknown: usize,
    /// Each row found missing, with its warning, for Check Before Going Live.
    pub missing_rows: Vec<(ItemId, String)>,
    /// The mark each row should carry now; rows not listed carry none.
    pub marks: HashMap<ItemId, String>,
}

#[derive(Default)]
struct Paths {
    media_path: String,
    template_path: String,
    media_usable: bool,
    template_usable: bool,
}

/// `MissingMediaScanner::scan`: the Library read once, each device's folders
/// once, every row down through the groups, children before their group.
pub fn scan(
    items: &[RundownItem],
    rules: &dyn MediaCheckRules,
    sources: &dyn MediaSources,
) -> ScanResult {
    let mut result = ScanResult::default();
    let enabled = sources.enabled();
    let mut library_keys = HashSet::new();
    let mut devices_with_library = HashSet::new();
    if enabled {
        for (name, device) in sources.library() {
            library_keys.insert(format!("{}|{}", name.to_lowercase(), device.to_lowercase()));
            devices_with_library.insert(device.to_lowercase());
        }
    }
    let mut device_paths: HashMap<String, Paths> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn visit(
        item: &RundownItem,
        enabled: bool,
        rules: &dyn MediaCheckRules,
        sources: &dyn MediaSources,
        library_keys: &HashSet<String>,
        devices_with_library: &HashSet<String>,
        device_paths: &mut HashMap<String, Paths>,
        result: &mut ScanResult,
    ) {
        for child in item.children() {
            visit(
                child,
                enabled,
                rules,
                sources,
                library_keys,
                devices_with_library,
                device_paths,
                result,
            );
        }
        if !enabled || !rules.type_uses_media(&item.item_type) {
            return;
        }

        let item_type = item.item_type.as_str();
        let name = if has_media_name(item_type) {
            item.name.as_str()
        } else {
            ""
        };
        let device = item.device.as_str();

        let paths = device_paths.entry(device.to_string()).or_insert_with(|| {
            let (media_path, template_path) = sources.device_paths(device);
            Paths {
                media_usable: !media_path.is_empty() && sources.is_dir(&media_path),
                template_usable: !template_path.is_empty() && sources.is_dir(&template_path),
                media_path,
                template_path,
            }
        });

        let use_template_path = rules.type_uses_template_path(item_type);
        let mut evidence = Evidence {
            in_library: library_keys.contains(&format!(
                "{}|{}",
                name.to_lowercase(),
                device.to_lowercase()
            )),
            library_usable: devices_with_library.contains(&device.to_lowercase()),
            path_usable: if use_template_path {
                paths.template_usable
            } else {
                paths.media_usable
            },
            on_disk: false,
        };
        let folder = if use_template_path {
            &paths.template_path
        } else {
            &paths.media_path
        };
        evidence.on_disk = evidence.path_usable
            && rules.disk_decides(&evidence)
            && exists_under(folder, name, &rules.extensions_for(item_type), |p| {
                sources.exists(p)
            });

        match rules.verdict_for(item_type, name, &evidence) {
            Verdict::NotApplicable => {}
            Verdict::Missing => {
                result.checked += 1;
                result.missing += 1;
                let why = rules.explain(item_type, name, &evidence);
                result.missing_rows.push((item.id, why.clone()));
                result.marks.insert(item.id, why);
            }
            Verdict::Unknown => {
                result.checked += 1;
                result.unknown += 1;
            }
            Verdict::Present => result.checked += 1,
        }
    }

    for item in items {
        visit(
            item,
            enabled,
            rules,
            sources,
            &library_keys,
            &devices_with_library,
            &mut device_paths,
            &mut result,
        );
    }
    result
}

/// `existsUnder`: the name as given, then with each extension the server
/// would accept. A name may not climb out of the folder.
pub fn exists_under(
    folder: &str,
    name: &str,
    extensions: &[String],
    exists: impl Fn(&str) -> bool,
) -> bool {
    if folder.is_empty() || name.is_empty() {
        return false;
    }
    let relative = name.replace('\\', "/");
    if relative.contains("..") || relative.starts_with('/') || relative.contains(':') {
        return false;
    }
    let join = |rel: &str| {
        if folder.ends_with('/') || folder.ends_with('\\') {
            format!("{folder}{rel}")
        } else {
            format!("{folder}/{rel}")
        }
    };
    if exists(&join(&relative)) {
        return true;
    }
    extensions
        .iter()
        .any(|extension| exists(&join(&format!("{relative}{extension}"))))
}

/// Writes a scan's marks onto the rows, clearing the rest.
pub fn apply_scan(items: &mut [RundownItem], result: &ScanResult) {
    for item in items {
        item.missing_media = result.marks.get(&item.id).cloned();
        if let Some(group) = &mut item.group {
            apply_scan(&mut group.children, result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Group;
    use std::cell::Cell;

    struct Rules;
    impl MediaCheckRules for Rules {
        fn type_uses_media(&self, t: &str) -> bool {
            has_media_name(t)
        }
        fn type_uses_template_path(&self, t: &str) -> bool {
            t == "TEMPLATE"
        }
        fn extensions_for(&self, _: &str) -> Vec<String> {
            vec![".mov".into()]
        }
        fn disk_decides(&self, e: &Evidence) -> bool {
            !e.in_library
        }
        fn verdict_for(&self, _: &str, name: &str, e: &Evidence) -> Verdict {
            if name.is_empty() {
                Verdict::NotApplicable
            } else if e.in_library || e.on_disk {
                Verdict::Present
            } else if e.library_usable || e.path_usable {
                Verdict::Missing
            } else {
                Verdict::Unknown
            }
        }
        fn explain(&self, _: &str, name: &str, _: &Evidence) -> String {
            format!("{name} is not there")
        }
    }

    struct Sources {
        enabled: bool,
        library_reads: Cell<usize>,
    }
    impl MediaSources for Sources {
        fn enabled(&self) -> bool {
            self.enabled
        }
        fn library(&self) -> Vec<(String, String)> {
            self.library_reads.set(self.library_reads.get() + 1);
            vec![("AMB".into(), "Server".into())]
        }
        fn device_paths(&self, device: &str) -> (String, String) {
            if device == "Server" {
                ("/media".into(), String::new())
            } else {
                (String::new(), String::new())
            }
        }
        fn is_dir(&self, path: &str) -> bool {
            path == "/media"
        }
        fn exists(&self, path: &str) -> bool {
            path == "/media/clips/intro.mov"
        }
    }

    fn movie(id: u64, name: &str, device: &str) -> RundownItem {
        let mut item = RundownItem::new(id, "MOVIE", name);
        item.name = name.into();
        item.device = device.into();
        item
    }

    #[test]
    fn marks_missing_media_inside_groups() {
        let mut group = RundownItem::new(10, "GROUP", "g");
        group.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children: vec![
                movie(11, "gone", "Server"),
                movie(12, "clips/intro", "Server"),
            ],
        });
        let mut items = vec![
            movie(1, "amb", "Server"),
            group,
            movie(2, "x", "Elsewhere"),
            RundownItem::new(3, "SEPARATOR", "-"),
        ];
        let sources = Sources {
            enabled: true,
            library_reads: Cell::new(0),
        };
        let result = scan(&items, &Rules, &sources);
        assert_eq!(
            sources.library_reads.get(),
            1,
            "the Library is read once a sweep"
        );
        assert_eq!(result.checked, 4);
        assert_eq!(result.missing, 1);
        assert_eq!(result.unknown, 1, "a device with nothing to go on");
        assert_eq!(
            result.missing_rows,
            vec![(ItemId(11), "gone is not there".to_string())]
        );

        apply_scan(&mut items, &result);
        assert_eq!(
            items[1].children()[0].missing_media.as_deref(),
            Some("gone is not there")
        );
        assert_eq!(items[0].missing_media, None);
    }

    #[test]
    fn turned_off_marks_nothing() {
        let items = vec![movie(11, "gone", "Server")];
        let sources = Sources {
            enabled: false,
            library_reads: Cell::new(0),
        };
        let result = scan(&items, &Rules, &sources);
        assert_eq!(result, ScanResult::default());
        assert_eq!(sources.library_reads.get(), 0);
    }

    #[test]
    fn names_cannot_climb_out_of_the_folder() {
        let all = |_: &str| true;
        assert!(!exists_under("/media", "../etc/passwd", &[], all));
        assert!(!exists_under("/media", "/etc/passwd", &[], all));
        assert!(!exists_under("/media", "C:x", &[], all));
        assert!(!exists_under("", "clip", &[], all));
        assert!(exists_under("/media", "sub\\clip", &[], |p| p == "/media/sub/clip"));
        assert!(exists_under("/media/", "clip", &[".mp4".into()], |p| p
            == "/media/clip.mp4"));
    }

    #[test]
    fn marks_in_order() {
        let mut item = RundownItem::new(1, "MOVIE", "m");
        item.missing_media = Some("why".into());
        item.show_in_simple_mode = true;
        item.reference_image = "data:image/png;base64,AA".into();
        item.note = " cue on applause ".into();
        let m = marks(&item);
        assert_eq!(
            m.iter().map(|m| m.x).collect::<Vec<_>>(),
            [57.0, 75.0, 93.0, 111.0]
        );
        assert_eq!(
            m[1].tooltip,
            "This item has a button on the Simple Mode grid"
        );
        assert_eq!(m[3].tooltip, "cue on applause");
        assert!(marks(&RundownItem::new(2, "MOVIE", "m")).is_empty());
    }
}
