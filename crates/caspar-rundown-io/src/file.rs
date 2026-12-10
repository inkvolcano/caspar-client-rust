//! One tab's file: which rundown it is, what was last saved, and its recovery
//! copy. The file half of `Widgets/Rundown/RundownTreeWidget.cpp`.

use std::fs;
use std::io::Write;
use std::time::Instant;

use caspar_common::auto_save_naming;
use caspar_ops::rundown_versions::keep_version;

use crate::env::{Env, FileDialog, Tab, RUNDOWN_FILTER};
use crate::DEFAULT_NAME;

/// What `open` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// The file could not be read at all. Nothing about the tab changed and,
    /// like the original, nothing is said.
    NotRead,
    /// The file is now this tab's rundown. `loaded` is false when its XML
    /// was refused; the operator has been told which file and why.
    Read {
        /// Whether the rundown's XML was taken.
        loaded: bool,
    },
}

/// What File > Save or Save As needs next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRequest {
    /// An empty rundown is not saved.
    Nothing,
    /// Save straight to this path: pass it to [`RundownFile::save_to`].
    Path(String),
    /// Ask where, then pass the answer (empty when cancelled) to
    /// [`RundownFile::save_to`].
    Ask(FileDialog),
}

/// What `save_to` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    /// The dialog was cancelled.
    Cancelled,
    /// Written; the tab now belongs to this path.
    Saved(String),
    /// The file could not be written. The tab still belongs to the file it
    /// had and still counts as unsaved (see DIFFERENCES.md).
    Failed(String),
}

/// What became of a recovery copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovered {
    /// On screen and marked unsaved.
    Opened,
    /// Read, but its XML was refused. The original counts this as opened.
    NotLoaded,
    /// The copy could not be read, or is a marker line and nothing else.
    NotRead,
}

impl Recovered {
    /// What `RundownTreeWidget::openAutoSaveCopy` returns.
    pub fn as_original(self) -> bool {
        self != Recovered::NotRead
    }
}

/// `RundownTreeWidget`'s `activeRundown`, `hexHash`, `repositoryRundown`,
/// `autoSaveHash` and `autoSavePath`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RundownFile {
    active_rundown: String,
    hex_hash: String,
    repository_rundown: bool,
    auto_save_hash: String,
    auto_save_path: String,
}

impl Default for RundownFile {
    fn default() -> Self {
        Self::new()
    }
}

impl RundownFile {
    /// A new, empty rundown: "New Rundown", nothing saved yet.
    pub fn new() -> Self {
        RundownFile {
            active_rundown: DEFAULT_NAME.to_string(),
            hex_hash: String::new(),
            repository_rundown: false,
            auto_save_hash: String::new(),
            auto_save_path: String::new(),
        }
    }

    /// `getActiveRundown()`: the path or URL, or [`DEFAULT_NAME`].
    pub fn active_rundown(&self) -> &str {
        &self.active_rundown
    }

    /// Whether the rundown has no file of its own yet.
    pub fn is_untitled(&self) -> bool {
        self.active_rundown == DEFAULT_NAME
    }

    /// The MD5 of the rundown as last opened or saved; empty when it never
    /// was, and after a recovery.
    pub fn hex_hash(&self) -> &str {
        &self.hex_hash
    }

    /// Whether this is a repository rundown, which can be neither saved nor
    /// auto-saved.
    pub fn is_repository_rundown(&self) -> bool {
        self.repository_rundown
    }

    /// `repositoryRundown`, for a host that loads repository rundowns by
    /// its own means; [`opened_from_url`](Self::opened_from_url) sets it too.
    pub fn set_repository_rundown(&mut self, repository_rundown: bool) {
        self.repository_rundown = repository_rundown;
    }

    /// Where this tab's recovery copy was last written; empty when never.
    pub fn auto_save_path(&self) -> &str {
        &self.auto_save_path
    }

    /// The hash of what the recovery copy holds; empty when there is none.
    pub fn auto_save_hash(&self) -> &str {
        &self.auto_save_hash
    }

    /// Records a recovery copy written for this tab elsewhere (an auto-save
    /// tick on another thread, [`crate::autosave::adopt_detached`]).
    pub fn set_auto_save(&mut self, path: &str, hash: &str) {
        self.auto_save_path = path.to_string();
        self.auto_save_hash = hash.to_string();
    }

    /// `openRundownFromUrl` / `doOpenRundownFromUrl`, the part that is file
    /// state: the tab belongs to `url`, `data` is what it holds, and it is a
    /// repository rundown from here on. The download and the repository
    /// subscription are `caspar_panel_rundown::open_from_url`'s.
    pub fn opened_from_url(&mut self, url: &str, data: &str) {
        self.active_rundown = url.to_string();
        self.repository_rundown = true;
        self.hex_hash = qtcompat::hash::md5_hex(data.as_bytes());
        log::debug!("Hash is {}", self.hex_hash);
    }

    /// `RundownTreeWidget::openRundown(path)`.
    pub fn open(&mut self, path: &str, tab: &mut dyn Tab, env: &mut Env) -> Opened {
        self.open_inner(path, tab, env, false)
    }

    fn open_inner(
        &mut self,
        path: &str,
        tab: &mut dyn Tab,
        env: &mut Env,
        suppress_open_recent: bool,
    ) -> Opened {
        let time = Instant::now();

        env.events.status("Opening rundown...");

        log::debug!("Open rundown {path}");

        let mut outcome = Opened::NotRead;
        if let Ok(bytes) = fs::read(path) {
            self.active_rundown = path.to_string();
            let loaded = self.load(&bytes, qtcompat::file_info::file_name(path), path, tab, env);

            log::debug!(
                "Parsing rundown completed in {} msec",
                time.elapsed().as_millis()
            );

            if !suppress_open_recent {
                env.store.insert_open_recent(path);
            }

            log::debug!(
                "RundownTreeWidget::openRundown {} msec ({} items)",
                time.elapsed().as_millis(),
                tab.top_level_count()
            );
            outcome = Opened::Read { loaded };
        }

        env.events.status("");
        outcome
    }

    /// The middle of `openRundown`: the bytes of a file opened in text mode
    /// become the tab's rows and the saved state.
    fn load(
        &mut self,
        bytes: &[u8],
        file_name: &str,
        path: &str,
        tab: &mut dyn Tab,
        env: &mut Env,
    ) -> bool {
        // Opened in text mode, so carriage returns are gone before the hash
        // is taken; a UTF-8 byte-order mark is dropped (QString::fromUtf8
        // drops one, the original then drops one more).
        let mut data = qtcompat::utf8::from_utf8(&qtcompat::io::read_text_mode(bytes));
        if data.starts_with('\u{FEFF}') {
            data.remove(0);
        }

        self.hex_hash = qtcompat::hash::md5_hex(data.as_bytes());
        log::debug!("Hash is {}", self.hex_hash);

        // A rundown that cannot be read is refused rather than ending the
        // client, so this is where whoever opened it finds out which file
        // and why.
        match tab.paste(&data) {
            Ok(()) => true,
            Err(reason) => {
                log::warn!("Could not read rundown {path}: {reason}");
                env.events.status(&format!("Could not read {file_name}"));
                env.events.warning(
                    "Could not open rundown",
                    &format!("{file_name} could not be read.\n\n{reason}"),
                );
                false
            }
        }
    }

    /// `RundownTreeWidget::reloadRundown`, the file part: read the rundown's
    /// own file again. The caller clears the tab's rows and play state first
    /// and reloads a repository rundown through its own download. `None` for
    /// a rundown that has no file.
    pub fn reload(&mut self, tab: &mut dyn Tab, env: &mut Env) -> Option<Opened> {
        if self.is_untitled() || self.repository_rundown {
            return None;
        }
        let path = self.active_rundown.clone();
        Some(self.open(&path, tab, env))
    }

    /// The first half of `RundownTreeWidget::saveRundown(saveAs)`: where to.
    pub fn save_request(&self, save_as: bool, tab: &dyn Tab, env: &Env) -> SaveRequest {
        if tab.top_level_count() == 0 {
            return SaveRequest::Nothing;
        }

        let ask = |directory: String| {
            SaveRequest::Ask(FileDialog {
                title: "Save Rundown",
                directory,
                filter: RUNDOWN_FILTER,
            })
        };

        if self.is_untitled() {
            ask(env.home.to_string())
        } else if save_as {
            ask(qtcompat::file_info::absolute_path(&self.active_rundown))
        } else {
            SaveRequest::Path(self.active_rundown.clone())
        }
    }

    /// The second half of `saveRundown`: write the rundown to `path`, the
    /// path [`save_request`](Self::save_request) gave or the dialog's answer
    /// (empty when cancelled).
    pub fn save_to(&mut self, path: &str, tab: &dyn Tab, env: &mut Env) -> SaveOutcome {
        if path.is_empty() {
            return SaveOutcome::Cancelled;
        }

        // Make sure we have an extension. On *nix system it will not be
        // appended by default.
        let mut path = path.to_string();
        if !ends_with_xml(&path) {
            path.push_str(".xml");
        }
        env.events.status("Saving rundown...");

        // What was there is kept as a version first, when this save changes
        // it (File > Rundown Versions...).
        let data = tab.serialise();
        keep_version(&path, &data, env.now, versions_kept(env));

        // QFile::remove: refuses a read-only file on Windows.
        let _ = qtcompat::file::remove(&path);

        match fs::File::create(&path).and_then(|mut file| file.write_all(&data)) {
            Ok(()) => {
                self.hex_hash = qtcompat::hash::md5_hex(&data);
                log::debug!("Hash is {}", self.hex_hash);

                env.store.insert_open_recent(&path);

                log::debug!("Saved rundown to {path}");
            }
            Err(error) => {
                // The original says nothing here and goes on to make the
                // unwritten path the tab's rundown (DIFFERENCES.md).
                log::warn!("Could not save rundown {path}: {error}");
                let name = qtcompat::file_info::file_name(&path);
                env.events.status(&format!("Could not save {name}"));
                env.events.warning(
                    "Could not save rundown",
                    &format!(
                        "{} could not be written.",
                        qtcompat::dir::to_native_separators(&path)
                    ),
                );
                return SaveOutcome::Failed(path);
            }
        }

        self.active_rundown = path.clone();
        env.events.active_rundown_changed(&self.active_rundown);
        env.events.status("");
        SaveOutcome::Saved(path)
    }

    /// `RundownTreeWidget::checkForSave()`: whether there is something here
    /// that File > Save would change on disk.
    pub fn check_for_save(&self, tab: &dyn Tab) -> bool {
        // Don't save empty rundowns.
        if tab.top_level_count() == 0 {
            return false;
        }

        // We can't save repository rundowns.
        if self.repository_rundown {
            return false;
        }

        qtcompat::hash::md5_hex(&tab.serialise()) != self.hex_hash
    }

    /// `RundownTreeWidget::autoSaveStemFor(activeRundown)` for this tab: the
    /// file name, without `.xml`, its recovery copy gets.
    pub fn auto_save_stem(&self) -> String {
        auto_save_stem_for(&self.active_rundown)
    }

    /// `RundownTreeWidget::writeAutoSaveCopy(directory)`: write this tab's
    /// recovery copy when it has unsaved changes. True when a file was
    /// written.
    pub fn write_auto_save_copy(&mut self, directory: &str, tab: &dyn Tab) -> bool {
        let stem = self.auto_save_stem();
        self.write_auto_save_copy_as(directory, &stem, tab)
    }

    /// The same, under a given stem.
    pub fn write_auto_save_copy_as(&mut self, directory: &str, stem: &str, tab: &dyn Tab) -> bool {
        match self.unsaved_rundown(tab) {
            Some((rundown, content_hash)) => {
                self.write_unsaved_rundown(directory, stem, &rundown, content_hash)
            }
            None => false,
        }
    }

    /// The first half of `writeAutoSaveCopy`: the serialised rundown and its
    /// hash, when there is something in it and something changed - the same
    /// rules as check_for_save(), applied to one serialisation.
    pub(crate) fn unsaved_rundown(&self, tab: &dyn Tab) -> Option<(Vec<u8>, String)> {
        if tab.top_level_count() == 0 || self.repository_rundown {
            return None;
        }

        let rundown = tab.serialise();
        let content_hash = qtcompat::hash::md5_hex(&rundown);

        if content_hash == self.hex_hash {
            return None;
        }
        Some((rundown, content_hash))
    }

    /// The second half of `writeAutoSaveCopy`: the copy on disk.
    pub(crate) fn write_unsaved_rundown(
        &mut self,
        directory: &str,
        stem: &str,
        rundown: &[u8],
        content_hash: String,
    ) -> bool {
        let _ = fs::create_dir_all(directory);

        // The original path travels inside the file rather than in its name,
        // so a restore knows where the rundown belongs without encoding a
        // path in a filename. The rundown itself is written unchanged after
        // this line.
        let mut payload = auto_save_naming::marker_line_for(&self.active_rundown);
        payload.push(b'\n');
        payload.extend_from_slice(rundown);

        // Written to a temporary name and renamed into place, so a recovery
        // file is never a half-written one: the crash this protects against
        // can land here.
        let final_path = format!("{directory}/{stem}.xml");
        let part_path = format!("{final_path}.part");

        // The same content already written to the same place, and still
        // there: the recovery copy is already what it would be, so it is
        // left alone.
        if content_hash == self.auto_save_hash
            && final_path == self.auto_save_path
            && fs::metadata(&final_path).is_ok()
        {
            return false;
        }

        let Ok(mut part) = fs::File::create(&part_path) else {
            return false;
        };

        if part.write_all(&payload).is_err() {
            drop(part);
            let _ = fs::remove_file(&part_path);
            return false;
        }

        drop(part);

        let _ = fs::remove_file(&final_path);
        if fs::rename(&part_path, &final_path).is_err() {
            let _ = fs::remove_file(&part_path);
            return false;
        }

        self.auto_save_hash = content_hash;
        self.auto_save_path = final_path;

        true
    }

    /// `RundownTreeWidget::openAutoSaveCopy(autoSavePath, originalPath)`:
    /// load a recovery copy into this (new) tab. The tab then belongs to the
    /// file the copy was made for, or to no file, and counts as unsaved.
    ///
    /// `original` is [`crate::autosave::original_path`] of the copy.
    pub fn open_auto_save_copy(
        &mut self,
        auto_save_path: &str,
        original: Option<&str>,
        tab: &mut dyn Tab,
        env: &mut Env,
    ) -> Recovered {
        let Ok(mut content) = fs::read(auto_save_path) else {
            return Recovered::NotRead;
        };

        // Drop the marker line the auto-save writer put in front of the
        // rundown; what follows is ordinary rundown XML and has to reach the
        // parser as such.
        if content.starts_with(auto_save_naming::marker()) {
            let Some(newline) = content.iter().position(|&b| b == b'\n') else {
                return Recovered::NotRead;
            };
            content.drain(..=newline);
        }

        // The original writes the stripped copy to "<copy>.restoring" and
        // opens that; here the bytes are loaded as they are, with the same
        // messages. The recent list is not touched.
        env.events.status("Opening rundown...");
        log::debug!("Open rundown {auto_save_path}");
        let loaded = self.load(
            &content,
            qtcompat::file_info::file_name(auto_save_path),
            auto_save_path,
            tab,
            env,
        );
        env.events.status("");

        // A recovered rundown belongs to the file it was recovered for, and
        // it is emphatically unsaved. Clearing the hash is what makes Ctrl+S
        // and the quit prompt treat it as such.
        self.active_rundown = match original {
            Some(original) if !original.is_empty() => original.to_string(),
            _ => DEFAULT_NAME.to_string(),
        };
        self.hex_hash.clear();

        env.events.active_rundown_changed(&self.active_rundown);

        if loaded {
            Recovered::Opened
        } else {
            Recovered::NotLoaded
        }
    }
}

/// `RundownTreeWidget::autoSaveStemFor`: `Rundown::DEFAULT_NAME` is the
/// tab's idea of "no file yet"; the naming rules themselves are
/// `caspar_common::auto_save_naming`.
pub fn auto_save_stem_for(active_rundown: &str) -> String {
    if active_rundown == DEFAULT_NAME {
        return auto_save_naming::stem_for("");
    }
    cap_stem(auto_save_naming::stem_for(active_rundown))
}

/// The longest stem a recovery copy gets, in bytes. A file name can be at
/// most 255 (UTF-16 units on NTFS, bytes on ext4), and the copy's name adds
/// a number when stems collide and `.xml.part` while it is written: the
/// original used the whole stem, so a rundown named close to the limit never
/// got a recovery copy at all (DIFFERENCES.md).
const STEM_MAX_BYTES: usize = 200;

fn cap_stem(stem: String) -> String {
    if stem.len() <= STEM_MAX_BYTES {
        return stem;
    }
    let mut end = STEM_MAX_BYTES;
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    stem[..end].trim_end().to_string()
}

/// `path.toLower().endsWith(".xml")`.
fn ends_with_xml(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".xml")
}

/// Settings > Rundown versions kept (build 314), 10 unless set
/// (`RundownVersionsDialog.cpp`, `versionsKept`).
fn versions_kept(env: &Env) -> usize {
    let keep = qtcompat::to_int_or_zero(&env.store.config("RundownVersionsKept"));
    if keep > 0 {
        keep as usize
    } else {
        caspar_common::rundown_versions::KEEP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: rundown-io/opening-file-drops-every-carriage-return
    #[test]
    fn text_mode_drops_every_carriage_return() {
        assert_eq!(qtcompat::io::read_text_mode(b"a\r\nb\rc\r\r\n"), b"a\nbc\n");
    }

    #[test]
    fn the_extension_is_added_whatever_its_case() {
        assert!(ends_with_xml("a.xml"));
        assert!(ends_with_xml("a.XML"));
        assert!(ends_with_xml(".xMl"));
        assert!(!ends_with_xml("a.xmlx"));
        assert!(!ends_with_xml("xml"));
        assert!(!ends_with_xml("é"));
    }

    #[test]
    fn a_new_rundown_is_untitled_and_has_no_saved_state() {
        let file = RundownFile::new();
        assert!(file.is_untitled());
        assert_eq!(file.active_rundown(), "New Rundown");
        assert_eq!(file.hex_hash(), "");
        assert_eq!(file.auto_save_stem(), "Untitled");
    }

    #[test]
    fn a_rundown_from_a_url_is_a_repository_rundown() {
        let mut file = RundownFile::new();
        file.opened_from_url("http://repo/rundowns/profile/Show", "<items/>");
        assert!(file.is_repository_rundown());
        assert_eq!(file.active_rundown(), "http://repo/rundowns/profile/Show");
        assert_eq!(file.hex_hash(), qtcompat::hash::md5_hex(b"<items/>"));
    }

    // difference: rundown-io/rundown-very-long-name-gets-recovery
    #[test]
    fn a_very_long_name_gets_a_stem_short_enough_for_a_copy() {
        let long = format!("/shows/{}.xml", "é".repeat(120));
        let stem = auto_save_stem_for(&long);
        assert!(stem.len() <= STEM_MAX_BYTES, "{}", stem.len());
        // Cut on a character boundary, and room left for " 2.xml.part".
        assert!(stem.chars().all(|c| c == 'é'));
        assert!(stem.len() + " 99.xml.part".len() <= 255);
        // Shorter names are unchanged.
        assert_eq!(auto_save_stem_for("/shows/Tonight.xml"), "Tonight");
    }

    #[test]
    fn a_stem_is_cut_back_to_the_start_of_a_character() {
        // 'a' then two-byte characters: byte 200 is in the middle of one.
        let stem = cap_stem(format!("a{}", "é".repeat(120)));
        assert_eq!(stem.len(), 199);
        assert_eq!(stem, format!("a{}", "é".repeat(99)));
    }

    #[test]
    fn only_a_copy_that_could_not_be_read_is_not_opened_as_the_original() {
        assert!(Recovered::Opened.as_original());
        assert!(Recovered::NotLoaded.as_original());
        assert!(!Recovered::NotRead.as_original());
    }

    #[test]
    fn a_file_rundown_is_not_a_repository_rundown() {
        assert!(!RundownFile::new().is_repository_rundown());
    }
}
