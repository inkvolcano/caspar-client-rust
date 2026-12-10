//! `Widgets/SheetsProjectRegistry.{h,cpp}`: which sheet projects exist.
//!
//! A project is a template folder holding a `project.js` (spreadsheetId and
//! apiKey), the same connection file the standalone HTML templates use. The
//! Sheets panel and the template data resolver both read from here, so a project
//! is discovered once and described the same way everywhere.

use crate::settings::Settings;
use caspar_common::template_scan;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// `SheetsProject`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetsProject {
    /// Folder name, e.g. "SEVILLE".
    pub name: String,
    /// The project folder.
    pub folder: String,
    /// The Google spreadsheet's id.
    pub spreadsheet_id: String,
    /// The API key it is read with.
    pub api_key: String,
    /// Device whose template path contains this project.
    pub device_name: String,
    /// The keyless JSON proxy the templates' project.js names (`mainurl`), used
    /// for warming so a refresh costs nothing against the API budget.
    pub proxy_url: String,
    /// The project's own `local` flag: false is a relative path, true is
    /// localhost:3000, which is where this client listens when it hosts the cache.
    pub uses_local_cache: bool,
}

impl SheetsProject {
    /// Whether it names a spreadsheet.
    pub fn is_valid(&self) -> bool {
        !self.spreadsheet_id.is_empty()
    }

    /// The per-minute budget belongs to the API key, so strain is grouped by key.
    /// Six hex characters of its SHA-256: enough to tell two projects apart, far
    /// too little to be worth anything on its own. Empty when there is no key.
    pub fn key_fingerprint(&self) -> String {
        key_fingerprint(&self.api_key)
    }
}

/// `SheetsProject::keyFingerprint` on a bare key.
pub fn key_fingerprint(api_key: &str) -> String {
    if api_key.is_empty() {
        return String::new();
    }
    let digest = Sha256::digest(api_key.as_bytes());
    hex::encode(digest)[..6].to_string()
}

/// `QDir(base).filePath(name)`.
pub(crate) fn file_path(base: &str, name: &str) -> String {
    if base.is_empty() {
        return name.to_string();
    }
    if base.ends_with('/') {
        format!("{base}{name}")
    } else {
        format!("{base}/{name}")
    }
}

/// `QDir(path).dirName()`: the last component.
fn dir_name(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn id_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r#"spreadsheetId(?-u:\s)*=(?-u:\s)*["']([^"']+)["']"#)
}

fn key_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r#"apiKey(?-u:\s)*=(?-u:\s)*["']([^"']+)["']"#)
}

fn proxy_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r#"mainurl(?-u:\s)*=(?-u:\s)*["']([^"']+)["']"#)
}

/// One assignment, matched the same way whether it is const, let, var or bare.
fn local_flag_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r"((?-u:\b)local(?-u:\s)*=(?-u:\s)*)(true|false)")
}

fn api_key_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r#"((?-u:\b)apiKey(?-u:\s)*=(?-u:\s)*["'])([^"']*)"#)
}

/// Sub-folders the way `QDir::entryList(Dirs | NoDotAndDotDot)` lists them:
/// hidden ones left out, sorted by name without regard to case.
fn sub_folders(path: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by(|a, b| qtcompat::compare_case_insensitive(a, b));
    names
}

/// `SheetsProjectRegistry`.
#[derive(Clone, Debug, Default)]
pub struct SheetsProjectRegistry {
    discovered: Vec<SheetsProject>,
}

impl SheetsProjectRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry holding these projects, without looking at any disk.
    pub fn with_projects(projects: Vec<SheetsProject>) -> Self {
        Self {
            discovered: projects,
        }
    }

    /// Rescan every device's template path, and its direct sub-folders, for project.js.
    pub fn discover(&mut self, settings: &dyn Settings) {
        self.discovered.clear();

        for device in settings.devices() {
            let template_path = device.template_path;
            if template_path.is_empty() {
                continue;
            }

            let mut candidates = vec![template_path.clone()];
            for sub in sub_folders(&template_path) {
                candidates.push(file_path(&template_path, &sub));
            }

            for folder in candidates {
                let Some(content) =
                    template_scan::read_text(Path::new(&file_path(&folder, "project.js")))
                else {
                    continue;
                };
                let (Some(id), Some(key)) = (
                    id_regex().captures(&content),
                    key_regex().captures(&content),
                ) else {
                    continue;
                };

                let project = SheetsProject {
                    name: dir_name(&folder),
                    folder: folder.clone(),
                    spreadsheet_id: id[1].to_string(),
                    api_key: key[1].to_string(),
                    device_name: device.name.clone(),
                    proxy_url: proxy_regex()
                        .captures(&content)
                        .map(|m| m[1].to_string())
                        .unwrap_or_default(),
                    uses_local_cache: read_local_flag(&folder).0,
                };

                // Avoid duplicates when several devices share a template path.
                if !self
                    .discovered
                    .iter()
                    .any(|existing| existing.folder == project.folder)
                {
                    self.discovered.push(project);
                }
            }
        }
    }

    /// The projects found.
    pub fn projects(&self) -> &[SheetsProject] {
        &self.discovered
    }

    /// An empty (invalid) project when there is none by that name.
    pub fn project_by_name(&self, name: &str) -> SheetsProject {
        self.discovered
            .iter()
            .find(|p| p.name == name)
            .cloned()
            .unwrap_or_default()
    }

    /// A template is addressed as "PROJECT/template", and a project's name is its
    /// folder name, so the first path segment identifies the project. A template
    /// directly in a device's template path has no project.
    pub fn project_for_template(&self, template_name: &str) -> SheetsProject {
        match template_name.find('/') {
            Some(separator) if separator > 0 => self.project_by_name(&template_name[..separator]),
            _ => SheetsProject::default(),
        }
    }

    /// The project reading `spreadsheet_id`; a default one when none does.
    pub fn project_by_spreadsheet_id(&self, spreadsheet_id: &str) -> SheetsProject {
        self.discovered
            .iter()
            .find(|p| p.spreadsheet_id == spreadsheet_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Rewrites the one `local = true/false` value in the project's project.js and
    /// leaves the rest of the file exactly as it was: it is the operator's file.
    pub fn write_local_flag(
        &mut self,
        project_folder: &str,
        use_local_cache: bool,
    ) -> Result<(), String> {
        let path = file_path(project_folder, "project.js");
        if !Path::new(&path).exists() {
            return Err(format!("No project.js in {project_folder}"));
        }
        let raw = std::fs::read(&path).map_err(|_| format!("Cannot read {path}"))?;
        let content = String::from_utf8_lossy(&raw).into_owned();

        // Nothing is appended: a project without the flag is not one we understand.
        let Some(found) = local_flag_regex().captures(&content) else {
            return Err(format!("No 'local = true/false' found in {path}"));
        };
        let value = found.get(2).unwrap();
        let mut updated = content.clone();
        updated.replace_range(
            value.range(),
            if use_local_cache { "true" } else { "false" },
        );

        std::fs::write(&path, updated.as_bytes()).map_err(|_| format!("Cannot write {path}"))?;

        for project in &mut self.discovered {
            if project.folder == project_folder {
                project.uses_local_cache = use_local_cache;
            }
        }
        Ok(())
    }

    /// Rewrites only the value between the quotes of `apiKey = "..."`.
    pub fn write_api_key(&mut self, project_folder: &str, api_key: &str) -> Result<(), String> {
        let path = file_path(project_folder, "project.js");
        let raw = std::fs::read(&path).map_err(|_| format!("Cannot read {path}"))?;
        let content = String::from_utf8_lossy(&raw).into_owned();

        let Some(found) = api_key_regex().captures(&content) else {
            return Err(format!("No apiKey assignment in {path}"));
        };
        let value = found.get(2).unwrap();
        let mut updated = content.clone();
        updated.replace_range(value.range(), api_key);

        std::fs::write(&path, updated.as_bytes()).map_err(|_| format!("Cannot write {path}"))?;

        for project in &mut self.discovered {
            if project.folder == project_folder {
                project.api_key = api_key.to_string();
            }
        }
        Ok(())
    }
}

/// `readLocalFlag`: the flag's value, and whether there was one.
pub fn read_local_flag(project_folder: &str) -> (bool, bool) {
    let Some(content) =
        template_scan::read_text(Path::new(&file_path(project_folder, "project.js")))
    else {
        return (false, false);
    };
    match local_flag_regex().captures(&content) {
        Some(m) => (&m[2] == "true", true),
        None => (false, false),
    }
}

/// `readApiKey`: the key in the project's project.js, or empty.
pub fn read_api_key(project_folder: &str) -> String {
    template_scan::read_text(Path::new(&file_path(project_folder, "project.js")))
        .and_then(|content| api_key_regex().captures(&content).map(|m| m[2].to_string()))
        .unwrap_or_default()
}

/// `SheetDataResolver::templateFilePath`: the template's HTML, or empty when it
/// cannot be located.
pub fn template_file_path(
    settings: &dyn Settings,
    device_name: &str,
    template_name: &str,
) -> String {
    if device_name.is_empty() || template_name.is_empty() {
        return String::new();
    }
    let template_path = settings.device_by_name(device_name).template_path;
    if template_path.is_empty() {
        return String::new();
    }
    let path = file_path(&template_path, &format!("{template_name}.html"));
    if PathBuf::from(&path).exists() {
        path
    } else {
        String::new()
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 365).
    use super::*;

    fn project(name: &str, folder: &str) -> SheetsProject {
        SheetsProject {
            name: name.into(),
            folder: folder.into(),
            ..SheetsProject::default()
        }
    }

    #[test]
    fn only_the_written_project_changes() {
        let root =
            std::env::temp_dir().join(format!("caspar-sheets-project-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("A"), root.join("B"));
        for dir in [&a, &b] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join("project.js"),
                "var local = false;\nvar apiKey = 'old';\n",
            )
            .unwrap();
        }
        let (a, b) = (
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        );
        let mut registry =
            SheetsProjectRegistry::with_projects(vec![project("A", &a), project("B", &b)]);
        registry.write_local_flag(&a, true).unwrap();
        registry.write_api_key(&a, "new").unwrap();
        let [pa, pb] = [&registry.projects()[0], &registry.projects()[1]];
        assert!(pa.uses_local_cache && pa.api_key == "new");
        assert!(!pb.uses_local_cache && pb.api_key.is_empty());
        assert_eq!(
            std::fs::read_to_string(format!("{a}/project.js")).unwrap(),
            "var local = true;\nvar apiKey = 'new';\n"
        );
        assert_eq!(
            std::fs::read_to_string(format!("{b}/project.js")).unwrap(),
            "var local = false;\nvar apiKey = 'old';\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_leading_slash_names_no_project() {
        let registry =
            SheetsProjectRegistry::with_projects(vec![project("", "/x"), project("P", "/p")]);
        assert_eq!(registry.project_for_template("P/lower").name, "P");
        assert_eq!(
            registry.project_for_template("/lower"),
            SheetsProject::default()
        );
        assert_eq!(
            registry.project_for_template("lower"),
            SheetsProject::default()
        );
    }
}
