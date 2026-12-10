//! OGraf graphics in the Templates list (`LibraryWidget::appendOgrafGraphics`).
//!
//! A server does not know what OGraf is, so the Library walks each device's
//! template folder itself, to a fixed depth and count, and only when OGraf is
//! switched on.
//!
//! [`rules`] is a stand-in for `caspar-common::ograf_library` and the two
//! `Ograf::` helpers the walk uses (`src/Common/OgrafLibrary.h`,
//! `src/Common/OgrafManifest.h`, wave-1 item 2), with the checks of
//! `tools/test-ograflibrary.cpp`. It moves there at merge.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use crate::deps::{DeviceModel, OgrafManifest};
use crate::rows::{Row, TEMPLATE_ICON};
use qtcompat::string::contains_case_insensitive;

/// The OGraf library's limits (`OgrafLibrary`).
pub mod rules {
    /// `OgrafLibrary::maxDepth()`.
    pub fn max_depth() -> usize {
        2
    }

    /// `OgrafLibrary::maxGraphics()`.
    pub fn max_graphics() -> usize {
        500
    }

    /// `OgrafLibrary::isIgnoredDirectory`.
    pub fn is_ignored_directory(name: &str) -> bool {
        let lower = name.to_lowercase();
        matches!(
            lower.as_str(),
            "node_modules"
                | ".git"
                | ".svn"
                | "lib"
                | "libs"
                | "assets"
                | "fonts"
                | "images"
                | "img"
        ) || lower.starts_with('.')
    }

    const SUFFIX: &str = ".ograf.json";

    fn ends_with_suffix(text: &str) -> bool {
        text.len() >= SUFFIX.len()
            && text.is_char_boundary(text.len() - SUFFIX.len())
            && text[text.len() - SUFFIX.len()..].eq_ignore_ascii_case(SUFFIX)
    }

    /// `OgrafLibrary::itemNameFor`.
    pub fn item_name_for(relative_manifest_path: &str) -> String {
        let mut path = relative_manifest_path.replace('\\', "/");
        while path.starts_with('/') {
            path.remove(0);
        }
        if ends_with_suffix(&path) {
            path.truncate(path.len() - SUFFIX.len());
        }
        path
    }

    /// `OgrafLibrary::displayNameFor`.
    pub fn display_name_for(manifest_name: &str, relative_manifest_path: &str) -> String {
        let trimmed = manifest_name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        let item_name = item_name_for(relative_manifest_path);
        match item_name.rfind('/') {
            Some(slash) => item_name[slash + 1..].to_string(),
            None => item_name,
        }
    }

    /// `Ograf::isEnabledIn`.
    pub fn is_enabled_in(setting_value: &str) -> bool {
        setting_value.trim() == "true"
    }

    /// `Ograf::isManifestFileName`.
    pub fn is_manifest_file_name(file_name: &str) -> bool {
        ends_with_suffix(file_name) && file_name.encode_utf16().count() > SUFFIX.len()
    }

    // tools/test-ograflibrary.cpp
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_name_is_what_the_resolver_will_look_up() {
            assert_eq!(
                item_name_for("l3rd.ograf.json"),
                "l3rd",
                "a manifest at the root becomes its bare name"
            );
            assert_eq!(
                item_name_for("SEVILLE/l3rd.ograf.json"),
                "SEVILLE/l3rd",
                "a manifest in a folder keeps the folder"
            );
            assert_eq!(
                item_name_for("a/b/scoreboard.ograf.json"),
                "a/b/scoreboard",
                "and keeps every folder above it"
            );
        }

        #[test]
        fn the_name_survives_how_the_path_arrives() {
            assert_eq!(
                item_name_for("SEVILLE\\l3rd.ograf.json"),
                "SEVILLE/l3rd",
                "a backslash separator is normalised"
            );
            assert_eq!(
                item_name_for("/l3rd.ograf.json"),
                "l3rd",
                "a leading separator is dropped"
            );
            assert_eq!(
                item_name_for("///l3rd.ograf.json"),
                "l3rd",
                "and so are several"
            );
            assert_eq!(
                item_name_for("L3RD.OGRAF.JSON"),
                "L3RD",
                "an upper-case suffix is still a suffix"
            );
        }

        #[test]
        fn the_library_shows_the_graphics_own_name() {
            assert_eq!(
                display_name_for("Lower 3rd - Name", "SEVILLE/l3rd.ograf.json"),
                "Lower 3rd - Name",
                "the manifest name is preferred"
            );
            assert_eq!(
                display_name_for("", "SEVILLE/l3rd.ograf.json"),
                "l3rd",
                "with no name, the leaf of the path stands in"
            );
            assert_eq!(
                display_name_for("   ", "SEVILLE/l3rd.ograf.json"),
                "l3rd",
                "and a name of only spaces is no name"
            );
            assert_eq!(
                display_name_for("", "l3rd.ograf.json"),
                "l3rd",
                "a manifest at the root falls back to itself"
            );
        }

        #[test]
        fn things_inside_a_graphic_are_not_other_graphics() {
            for name in [
                "node_modules",
                "lib",
                "libs",
                "assets",
                "fonts",
                "images",
                "img",
                ".git",
                ".svn",
            ] {
                assert!(
                    is_ignored_directory(name),
                    "\"{name}\" is not descended into"
                );
            }
            assert!(is_ignored_directory("Node_Modules"), "case does not matter");
            assert!(is_ignored_directory("LIB"), "in either direction");
            assert!(is_ignored_directory(".vscode"), "a dot folder is skipped");
            assert!(
                !is_ignored_directory("SEVILLE"),
                "an ordinary folder is entered"
            );
            assert!(
                !is_ignored_directory("lower-thirds"),
                "and so is a plausible one"
            );
            assert!(
                !is_ignored_directory("library"),
                "a name merely starting with lib is not lib"
            );
        }

        #[test]
        fn the_walk_is_capped() {
            assert!(
                max_depth() >= 2,
                "deep enough to find a graphic in its own folder"
            );
            assert!(max_depth() <= 4, "shallow enough not to walk an asset tree");
            assert!(max_graphics() >= 100, "room for a real estate of graphics");
            assert!(
                max_graphics() <= 5000,
                "but a ceiling, so a wrong folder cannot fill the Library"
            );
        }

        #[test]
        fn a_name_and_a_path_round_trip_together() {
            let cases = [
                ("l3rd.ograf.json", "Lower 3rd", "l3rd"),
                ("SEVILLE/l3rd.ograf.json", "Lower 3rd", "SEVILLE/l3rd"),
                ("SEVILLE/l3rd.ograf.json", "", "SEVILLE/l3rd"),
                (
                    "scoreboard/manifest.ograf.json",
                    "Scoreboard",
                    "scoreboard/manifest",
                ),
            ];
            for (path, manifest_name, item) in cases {
                assert_eq!(
                    item_name_for(path),
                    item,
                    "\"{path}\" resolves to \"{item}\""
                );
                assert!(
                    !display_name_for(manifest_name, path).is_empty(),
                    "\"{path}\" has something to show"
                );
            }
        }

        #[test]
        fn a_manifest_is_known_by_its_name() {
            assert!(is_manifest_file_name("l3rd.ograf.json"));
            assert!(is_manifest_file_name("L3RD.OGRAF.JSON"));
            assert!(!is_manifest_file_name(".ograf.json"));
            assert!(!is_manifest_file_name("l3rd.json"));
        }
    }
}

/// A directory listing the way `QDir::entryList(..., QDir::Name)` gives it:
/// hidden entries left out, sorted by UTF-16 code unit.
fn entries(directory: &Path, want_dirs: bool) -> Vec<String> {
    let Ok(read) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .filter_map(Result::ok)
        .filter(|entry| {
            // Follows links, as QDir does unless told not to.
            let Ok(meta) = fs::metadata(entry.path()) else {
                return false;
            };
            if want_dirs {
                meta.is_dir()
            } else {
                meta.is_file()
            }
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    names
}

/// The manifest path relative to the template folder, with `/` separators
/// (`QDir::relativeFilePath`).
fn relative(base: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(base).unwrap_or(path);
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The rows `appendOgrafGraphics` adds to the Templates list, in order. The
/// caller checks the OGraf switch first, as the original does.
///
/// `filter` is the Library filter text; a graphic is kept when its display name
/// or its item name contains it, ignoring case. The count cap is shared by all
/// devices.
pub fn ograf_rows(
    devices: &[DeviceModel],
    filter: &str,
    load: impl Fn(&Path) -> OgrafManifest,
) -> Vec<Row> {
    let filter = filter.trim();
    let mut rows = Vec::new();

    for device in devices {
        let template_path = PathBuf::from(&device.template_path);
        if device.template_path.is_empty() || !template_path.is_dir() {
            continue;
        }

        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
        queue.push_back((template_path.clone(), 0));

        while rows.len() < rules::max_graphics() {
            let Some((directory, depth)) = queue.pop_front() else {
                break;
            };

            for entry in entries(&directory, false) {
                if !rules::is_manifest_file_name(&entry) {
                    continue;
                }

                let manifest_path = directory.join(&entry);
                let manifest = load(&manifest_path);
                if !manifest.valid {
                    continue;
                }

                let relative_path = relative(&template_path, &manifest_path);
                let item_name = rules::item_name_for(&relative_path);
                let display = rules::display_name_for(&manifest.name, &relative_path);

                if !filter.is_empty()
                    && !contains_case_insensitive(&display, filter)
                    && !contains_case_insensitive(&item_name, filter)
                {
                    continue;
                }

                let shown = if display == item_name {
                    display.clone()
                } else {
                    format!("{display}  -  {item_name}")
                };
                let tooltip = if manifest.description.is_empty() {
                    format!("OGraf graphic: {item_name}")
                } else {
                    format!("{item_name}\n\n{}", manifest.description)
                };

                rows.push(Row {
                    cols: vec![
                        shown,
                        "0".to_string(),
                        item_name,
                        device.name.clone(),
                        "TEMPLATE".to_string(),
                        "0".to_string(),
                        String::new(),
                    ],
                    icon: TEMPLATE_ICON,
                    tooltip: Some(tooltip),
                });

                if rows.len() >= rules::max_graphics() {
                    break;
                }
            }

            if depth + 1 >= rules::max_depth() {
                continue;
            }

            for sub in entries(&directory, true) {
                if rules::is_ignored_directory(&sub) {
                    continue;
                }
                queue.push_back((directory.join(sub), depth + 1));
            }
        }
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!(
                "caspar-panel-library-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn file(&self, relative: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "{}").unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn device(name: &str, folder: &Folder) -> DeviceModel {
        DeviceModel {
            name: name.into(),
            address: "127.0.0.1".into(),
            template_path: folder.0.to_string_lossy().into_owned(),
            shadow: "No".into(),
            ..DeviceModel::default()
        }
    }

    /// A loader that names each graphic after its file, upper-cased, except
    /// one called "bad" which does not parse and one called "plain" which has
    /// no name.
    fn load(path: &Path) -> OgrafManifest {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let stem = rules::item_name_for(&file);
        OgrafManifest {
            valid: stem != "bad",
            name: if stem == "plain" {
                String::new()
            } else {
                stem.to_uppercase()
            },
            description: if stem == "l3rd" {
                "A lower third".into()
            } else {
                String::new()
            },
            ..OgrafManifest::default()
        }
    }

    #[test]
    fn graphics_one_level_down_are_found_and_named_for_the_resolver() {
        let folder = Folder::new("found");
        folder.file("SEVILLE/l3rd.ograf.json");
        folder.file("plain.ograf.json");
        folder.file("SEVILLE/bad.ograf.json");
        folder.file("SEVILLE/readme.json");

        let rows = ograf_rows(&[device("Server", &folder)], "", load);
        let shown: Vec<&str> = rows.iter().map(|r| r.text(0)).collect();
        // The root first, then the folder, as the breadth-first walk visits them.
        assert_eq!(shown, ["plain", "L3RD  -  SEVILLE/l3rd"]);

        assert_eq!(
            rows[1].cols,
            [
                "L3RD  -  SEVILLE/l3rd",
                "0",
                "SEVILLE/l3rd",
                "Server",
                "TEMPLATE",
                "0",
                ""
            ]
        );
        assert_eq!(
            rows[1].tooltip.as_deref(),
            Some("SEVILLE/l3rd\n\nA lower third")
        );
        assert_eq!(rows[0].tooltip.as_deref(), Some("OGraf graphic: plain"));
    }

    #[test]
    fn the_walk_stops_at_the_depth_and_skips_asset_folders() {
        let folder = Folder::new("depth");
        folder.file("a/b/deep.ograf.json");
        folder.file("node_modules/x.ograf.json");
        folder.file(".hidden/y.ograf.json");
        folder.file("a/ok.ograf.json");

        let rows = ograf_rows(&[device("Server", &folder)], "", load);
        let names: Vec<&str> = rows.iter().map(|r| r.text(2)).collect();
        assert_eq!(names, ["a/ok"]);
    }

    #[test]
    fn the_filter_matches_either_name_ignoring_case() {
        let folder = Folder::new("filter");
        folder.file("SEVILLE/l3rd.ograf.json");
        folder.file("score.ograf.json");

        let by_path = ograf_rows(&[device("Server", &folder)], "seville", load);
        assert_eq!(by_path.len(), 1);
        let by_display = ograf_rows(&[device("Server", &folder)], " SCORE ", load);
        assert_eq!(by_display.len(), 1);
        assert_eq!(by_display[0].text(2), "score");
    }

    #[test]
    fn a_device_without_a_template_folder_is_skipped() {
        let missing = DeviceModel {
            name: "x".into(),
            address: "".into(),
            template_path: "/no/such/folder/anywhere".into(),
            shadow: "No".into(),
            ..DeviceModel::default()
        };
        let empty = DeviceModel {
            template_path: String::new(),
            ..missing.clone()
        };
        assert!(ograf_rows(&[missing, empty], "", load).is_empty());
    }

    #[test]
    fn files_in_a_folder_are_taken_in_name_order() {
        let folder = Folder::new("order");
        folder.file("b.ograf.json");
        folder.file("C.ograf.json");
        folder.file("a.ograf.json");
        let rows = ograf_rows(&[device("Server", &folder)], "", load);
        let names: Vec<&str> = rows.iter().map(|r| r.text(2)).collect();
        // Case-sensitive, as QDir::Name sorts without QDir::IgnoreCase. (Names
        // differ by more than case so the test runs on case-insensitive disks.)
        assert_eq!(names, ["C", "a", "b"]);
    }
}
