//! What Qt's widget `QFileDialog` (Qt 6.4.2, `qfiledialog.cpp`) does, apart
//! from drawing: the folder it shows (`QFileSystemModel` with the dialog's
//! filters and sort), the history, the Look in list, the line edit, the
//! accept button's text and state, and what Open/Save/Choose does.

use std::path::{Path, PathBuf};

use super::locale::Locale;
use super::mime::MimeDb;

/// What the dialog was opened for (`getOpenFileName`, `getSaveFileName`,
/// `getExistingDirectory`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `QFileDialog::ExistingFile`, `AcceptOpen`.
    Open,
    /// `QFileDialog::AnyFile`, `AcceptSave`.
    Save,
    /// `QFileDialog::Directory` with `ShowDirsOnly`.
    Folder,
}

/// `QFileDialog::ViewMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    /// `Detail`: the four-column tree.
    Detail,
    /// `List`: names only, flowing in columns.
    List,
}

/// The folder shown: a real one, or "Computer" (`QFileSystemModel::myComputer`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    /// The machine's drives (on Linux: `/`).
    Computer,
    /// A folder.
    Dir(PathBuf),
}

impl Root {
    /// The path, empty for Computer.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Root::Computer => None,
            Root::Dir(p) => Some(p),
        }
    }
}

/// One row of the file list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The file name (`/` for the root drive).
    pub name: String,
    /// The full path.
    pub path: PathBuf,
    /// A folder (or the root drive).
    pub is_dir: bool,
    /// Bytes, files only.
    pub size: u64,
    /// Last modified, local time.
    pub modified: Option<chrono::NaiveDateTime>,
    /// The Type column ("Folder", "Drive", or the MIME comment).
    pub type_text: String,
    /// Theme icon names for a file, best first: the MIME type's icon,
    /// then its generic icon (`xdgFileIcon`). Empty for folders.
    pub icon_names: Vec<String>,
}

/// A name filter: the text in the Files of type list and its patterns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameFilter {
    /// `Rundown (*.xml)`.
    pub text: String,
    /// `*.xml`.
    pub patterns: Vec<String>,
}

impl NameFilter {
    /// `QPlatformFileDialogHelper::cleanFilterList`: the patterns between
    /// the last parentheses, or the whole text.
    pub fn parse(text: &str) -> NameFilter {
        let inner = text
            .strip_suffix(')')
            .and_then(|t| t.rfind('(').map(|open| &t[open + 1..]))
            .filter(|inner| {
                inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.,*? +;#-[]@{}/!<>$%&=^~:|".contains(c))
            })
            .unwrap_or(text);
        NameFilter {
            text: text.to_string(),
            patterns: inner
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
        }
    }

    /// Whether a file name passes (case-insensitive, as QFileDialog sets the
    /// model's filter without `QDir::CaseSensitive`).
    pub fn accepts(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.patterns
            .iter()
            .any(|p| super::mime::glob_match(&p.to_lowercase(), &name))
    }
}

/// What pressing the accept button (or Return) led to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing happens.
    Nothing,
    /// The dialog closes with this path.
    Accept(PathBuf),
    /// Qt's warning box (`QMessageBox::warning`) with this text.
    Warn(String),
    /// `"<name> already exists. Do you want to replace it?"` (Yes/No, No default).
    ConfirmOverwrite(PathBuf),
}

/// The accept button: its text and whether it can be pressed
/// (`_q_updateOkButton`, `updateOkButtonText`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptButton {
    /// `&Open`, `&Save` or `&Choose`.
    pub text: &'static str,
    /// Enabled.
    pub enabled: bool,
}

/// The dialog's state.
pub struct Model {
    mode: Mode,
    root: Root,
    entries: Vec<Entry>,
    /// Sort column and ascending (`header()->setSortIndicator(0, Ascending)`).
    sort: (usize, bool),
    filters: Vec<NameFilter>,
    filter: usize,
    /// Back/forward (`currentHistory`, `currentHistoryLocation`).
    history: Vec<Root>,
    position: usize,
    /// The Look in list's "Recent Places" (`QFileDialog::history`), newest last.
    recent: Vec<PathBuf>,
    /// The File name / Directory line edit.
    pub line: String,
    /// The selected row.
    pub selected: Option<usize>,
    /// Detail or List.
    pub view: ViewMode,
    locale: Locale,
    mime: MimeDb,
    home: PathBuf,
}

impl Model {
    /// A dialog for `mode` with Qt name filter strings, starting in
    /// `directory` with `file_name` selected (the `dir` argument of the static
    /// functions: a folder, or a file whose folder is opened).
    pub fn new(
        mode: Mode,
        filters: &[String],
        directory: Option<&Path>,
        file_name: Option<&str>,
        mime: MimeDb,
        locale: Locale,
    ) -> Model {
        let home = home_dir();
        let mut filters: Vec<NameFilter> = filters.iter().map(|f| NameFilter::parse(f)).collect();
        if filters.is_empty() {
            // QFileDialogOptions::defaultNameFilterString.
            filters.push(NameFilter::parse("All Files (*)"));
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| home.clone());
        // QFileDialogArgs: a `dir` naming a file opens its folder and selects it.
        let (dir, selection) = match directory {
            Some(d) if d.as_os_str().is_empty() => (cwd.clone(), None),
            Some(d) if d.is_dir() => (d.to_path_buf(), None),
            Some(d) => (
                d.parent()
                    .filter(|p| p.is_dir())
                    .map(Path::to_path_buf)
                    .unwrap_or(cwd.clone()),
                d.file_name().map(|n| n.to_string_lossy().into_owned()),
            ),
            None => (cwd.clone(), None),
        };
        let dir = if dir.is_absolute() {
            dir
        } else {
            cwd.join(dir)
        };
        let mut model = Model {
            mode,
            root: Root::Dir(dir.clone()),
            entries: Vec::new(),
            sort: (0, true),
            filters,
            filter: 0,
            history: Vec::new(),
            position: 0,
            recent: Vec::new(),
            line: String::new(),
            selected: None,
            view: ViewMode::Detail,
            locale,
            mime,
            home,
        };
        model.set_root(Root::Dir(clean(&dir)));
        if let Some(name) = file_name.map(String::from).or(selection) {
            model.select_file(&name);
        }
        model
    }

    /// The mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The folder shown.
    pub fn root(&self) -> &Root {
        &self.root
    }

    /// The rows, filtered and sorted.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The home folder (the sidebar's second place).
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The name filters of the Files of type list.
    pub fn filters(&self) -> &[NameFilter] {
        &self.filters
    }

    /// The chosen name filter.
    pub fn filter(&self) -> usize {
        self.filter
    }

    /// The Files of type list's text: "Directories" in folder mode.
    pub fn filter_texts(&self) -> Vec<String> {
        match self.mode {
            Mode::Folder => vec!["Directories".into()],
            _ => self.filters.iter().map(|f| f.text.clone()).collect(),
        }
    }

    /// The File name label (`updateFileNameLabel`).
    pub fn file_name_label(&self) -> &'static str {
        match self.mode {
            Mode::Folder => "Directory:",
            _ => "File &name:",
        }
    }

    /// Back is enabled.
    pub fn can_go_back(&self) -> bool {
        self.position > 0
    }

    /// Forward is enabled.
    pub fn can_go_forward(&self) -> bool {
        self.position + 1 < self.history.len()
    }

    /// Parent Directory is enabled (`QFileInfo::exists(model->rootPath())`).
    pub fn can_go_up(&self) -> bool {
        matches!(&self.root, Root::Dir(p) if p.exists())
    }

    /// The sort column and whether it is ascending.
    pub fn sort(&self) -> (usize, bool) {
        self.sort
    }

    /// A click on a header section: that column, ascending first, the other
    /// way on the same column (`QHeaderView` sort indicator).
    pub fn sort_by(&mut self, column: usize) {
        let ascending = if self.sort.0 == column {
            !self.sort.1
        } else {
            true
        };
        self.sort = (column, ascending);
        let selected = self.selected.map(|i| self.entries[i].path.clone());
        self.sort_entries();
        self.selected = selected.and_then(|p| self.entries.iter().position(|e| e.path == p));
    }

    /// Picks another name filter (`_q_useNameFilter`): the list is filtered
    /// again, and in a save dialog the typed name takes the filter's suffix.
    pub fn use_filter(&mut self, index: usize) {
        if index >= self.filters.len() || self.mode == Mode::Folder {
            return;
        }
        self.filter = index;
        if self.mode == Mode::Save {
            self.line = with_filter_suffix(&self.line, &self.filters[index]);
        }
        self.reload();
    }

    /// The Size, Type and Date Modified texts of a row.
    pub fn columns(&self, entry: &Entry) -> [String; 3] {
        let size = if entry.is_dir {
            String::new()
        } else {
            self.locale.data_size(entry.size)
        };
        let date = entry
            .modified
            .map(|t| self.locale.short_date_time(&t))
            .unwrap_or_default();
        [size, entry.type_text.clone(), date]
    }

    /// Goes to a folder (`setDirectory`), adding it to the history unless it
    /// is the one there.
    pub fn set_root(&mut self, root: Root) {
        let root = match root {
            Root::Dir(p) => Root::Dir(clean(&p)),
            r => r,
        };
        self.root = root.clone();
        self.selected = None;
        self.reload();
        // _q_pathChanged.
        if self.history.get(self.position) != Some(&root) {
            if !self.history.is_empty() {
                self.history.truncate(self.position + 1);
                self.history.push(root.clone());
                self.position += 1;
            } else {
                self.history.push(root.clone());
                self.position = 0;
            }
        }
        if let Root::Dir(p) = &root {
            // QFileDialogComboBox::setHistory keeps the visited folders.
            self.recent.retain(|r| r != p);
            self.recent.push(p.clone());
        }
    }

    /// Back (`_q_navigateBackward`).
    pub fn back(&mut self) {
        if self.can_go_back() {
            self.position -= 1;
            let root = self.history[self.position].clone();
            self.set_root(root);
        }
    }

    /// Forward.
    pub fn forward(&mut self) {
        if self.can_go_forward() {
            self.position += 1;
            let root = self.history[self.position].clone();
            self.set_root(root);
        }
    }

    /// Parent Directory (`_q_navigateToParent`): from `/` to Computer.
    pub fn up(&mut self) {
        let next = match &self.root {
            Root::Computer => return,
            Root::Dir(p) => match p.parent() {
                Some(parent) => Root::Dir(parent.to_path_buf()),
                None => Root::Computer,
            },
        };
        self.set_root(next);
        if self.mode == Mode::Folder {
            self.line.clear();
        }
    }

    /// The Look in list when it opens (`QFileDialogComboBox::showPopup`):
    /// the shown folder and each parent up to `/`, "Computer", then
    /// "Recent Places" (not selectable) and the history, newest first.
    pub fn look_in(&self) -> Vec<LookIn> {
        let mut out = Vec::new();
        if let Root::Dir(p) = &self.root {
            let mut dir = Some(p.as_path());
            while let Some(d) = dir {
                out.push(LookIn::Place(Root::Dir(d.to_path_buf())));
                dir = d.parent();
            }
        }
        out.push(LookIn::Place(Root::Computer));
        let mut recent: Vec<PathBuf> = Vec::new();
        for p in &self.recent {
            if !recent.contains(p) {
                recent.insert(0, p.clone());
            }
        }
        if !recent.is_empty() {
            out.push(LookIn::RecentPlaces);
            out.extend(recent.into_iter().map(|p| LookIn::Place(Root::Dir(p))));
        }
        out
    }

    /// The history kept in the settings (`QFileDialog::history`), at most
    /// the last five (`restoreWidgetState`).
    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// Sets the history read from the settings.
    pub fn set_recent(&mut self, mut paths: Vec<PathBuf>) {
        if paths.len() > 5 {
            paths.drain(..paths.len() - 5);
        }
        let current = self.root.path().map(Path::to_path_buf);
        self.recent = paths;
        if let Some(p) = current {
            self.recent.retain(|r| *r != p);
            self.recent.push(p);
        }
    }

    /// A row clicked or moved to (`_q_selectionChanged`): a file's name goes
    /// into the line edit when the line edit does not have focus; in folder
    /// mode folders do too.
    pub fn select_row(&mut self, row: Option<usize>, line_has_focus: bool) {
        self.selected = row.filter(|r| *r < self.entries.len());
        if let Some(entry) = self.selected.map(|r| &self.entries[r]) {
            let strip = self.mode != Mode::Folder && entry.is_dir;
            if !strip && !line_has_focus {
                self.line = entry.name.clone();
            }
        }
    }

    /// Text typed into the line edit (`_q_autoCompleteFileName`): the row
    /// with that name becomes the selection.
    pub fn typed(&mut self, text: String) {
        self.line = text;
        if self.line.starts_with("//") || self.line.starts_with('\\') {
            self.selected = None;
            return;
        }
        let target = self.typed_path();
        if let Some(row) = target.and_then(|t| self.entries.iter().position(|e| e.path == t)) {
            self.selected = Some(row);
        }
    }

    /// A double click or Return on a row (`_q_enterDirectory`): folders are
    /// entered, files accepted.
    pub fn activate(&mut self, row: usize) -> Outcome {
        let Some(entry) = self.entries.get(row).cloned() else {
            return Outcome::Nothing;
        };
        if entry.is_dir {
            self.set_root(Root::Dir(entry.path));
            if self.mode == Mode::Folder {
                self.line.clear();
            }
            Outcome::Nothing
        } else {
            self.selected = Some(row);
            self.line = entry.name;
            self.accept()
        }
    }

    /// The folder typed into an editable Look in field, or picked from the
    /// list (`_q_goToDirectory`).
    pub fn go_to(&mut self, place: &Root) -> Outcome {
        match place {
            Root::Computer => {
                self.set_root(Root::Computer);
                Outcome::Nothing
            }
            Root::Dir(p) => {
                let p = environment_variable(&p.to_string_lossy());
                if Path::new(&p).is_dir() {
                    self.set_root(Root::Dir(PathBuf::from(p)));
                    Outcome::Nothing
                } else {
                    Outcome::Warn(format!(
                        "{p}\nDirectory not found.\nPlease verify the correct directory name was given."
                    ))
                }
            }
        }
    }

    /// The files the line edit names (`typedFiles`), or the selected row.
    fn selected_files(&self) -> Vec<PathBuf> {
        // selectedFiles: the selected rows (folders too in folder mode), else
        // the typed names, else the folder itself in folder mode.
        if let Some(entry) = self.selected.and_then(|r| self.entries.get(r)) {
            if self.line == entry.name || self.line.is_empty() {
                return vec![entry.path.clone()];
            }
        }
        if !self.line.is_empty() {
            return self.typed_path().into_iter().collect();
        }
        match (&self.mode, &self.root) {
            (Mode::Folder, Root::Dir(p)) => vec![p.clone()],
            _ => Vec::new(),
        }
    }

    /// `typedFiles` for one name: relative to the folder, `~` expanded.
    fn typed_path(&self) -> Option<PathBuf> {
        if self.line.is_empty() {
            return None;
        }
        let base = self.root.path()?.to_path_buf();
        let text = if base.join(&self.line).exists() {
            self.line.clone()
        } else {
            tilde_expansion(&self.line, &self.home)
        };
        let path = Path::new(&text);
        Some(clean(&if path.is_absolute() {
            path.to_path_buf()
        } else {
            base.join(path)
        }))
    }

    /// The accept button (`_q_updateOkButton`).
    pub fn accept_button(&self) -> AcceptButton {
        let base = match self.mode {
            Mode::Open => "&Open",
            Mode::Save => "&Save",
            Mode::Folder => "&Choose",
        };
        if self.line.starts_with("//") || self.line.starts_with('\\') {
            return AcceptButton {
                text: base,
                enabled: true,
            };
        }
        let files = self.selected_files();
        let Some(first) = files.first() else {
            return AcceptButton {
                text: base,
                enabled: false,
            };
        };
        if self.line == ".." {
            return AcceptButton {
                text: "&Open",
                enabled: true,
            };
        }
        let exists = |p: &Path| {
            p.exists() || Path::new(&environment_variable(&p.to_string_lossy())).exists()
        };
        match self.mode {
            Mode::Folder => AcceptButton {
                text: base,
                enabled: first.is_dir()
                    || Path::new(&environment_variable(&first.to_string_lossy())).is_dir(),
            },
            Mode::Save => {
                if first.is_dir() {
                    if Some(first.as_path()) == self.root.path() && self.line.is_empty() {
                        return AcceptButton {
                            text: base,
                            enabled: false,
                        };
                    }
                    // 'Save as' at a folder: "Open" for now.
                    return AcceptButton {
                        text: "&Open",
                        enabled: true,
                    };
                }
                let name_len = first.file_name().map(|n| n.len()).unwrap_or(0);
                AcceptButton {
                    text: base,
                    enabled: name_len <= 255,
                }
            }
            Mode::Open => {
                if !exists(first) {
                    return AcceptButton {
                        text: base,
                        enabled: false,
                    };
                }
                if first.is_dir() {
                    return AcceptButton {
                        text: "&Open",
                        enabled: true,
                    };
                }
                AcceptButton {
                    text: base,
                    enabled: true,
                }
            }
        }
    }

    /// The accept button or Return in the line edit (`QFileDialog::accept`).
    pub fn accept(&mut self) -> Outcome {
        let files = self.selected_files();
        let Some(first) = files.into_iter().next() else {
            return Outcome::Nothing;
        };
        if self.line == ".." {
            self.up();
            return Outcome::Nothing;
        }
        let name = first
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| first.display().to_string());
        match self.mode {
            Mode::Folder => {
                let path = if first.exists() {
                    first
                } else {
                    PathBuf::from(environment_variable(&first.to_string_lossy()))
                };
                if !path.exists() {
                    return Outcome::Warn(format!(
                        "{name}\nDirectory not found.\nPlease verify the correct directory name was given."
                    ));
                }
                if path.is_dir() {
                    Outcome::Accept(path)
                } else {
                    Outcome::Nothing
                }
            }
            Mode::Save => {
                if first.is_dir() {
                    self.set_root(Root::Dir(first));
                    return Outcome::Nothing;
                }
                if !first.exists() && name.len() > 255 {
                    return Outcome::Nothing;
                }
                if first.exists() {
                    Outcome::ConfirmOverwrite(first)
                } else {
                    Outcome::Accept(first)
                }
            }
            Mode::Open => {
                let path = if first.exists() {
                    first
                } else {
                    PathBuf::from(environment_variable(&first.to_string_lossy()))
                };
                if !path.exists() {
                    return Outcome::Warn(format!(
                        "{name}\nFile not found.\nPlease verify the correct file name was given."
                    ));
                }
                if path.is_dir() {
                    self.set_root(Root::Dir(path));
                    self.line.clear();
                    return Outcome::Nothing;
                }
                Outcome::Accept(path)
            }
        }
    }

    /// Create New Folder (`_q_createDirectory`): "New Folder", then
    /// "New Folder2", ... ; the new row is selected.
    pub fn create_folder(&mut self) -> Option<PathBuf> {
        let Root::Dir(dir) = &self.root else {
            return None;
        };
        let mut name = String::from("New Folder");
        let mut suffix = 2u64;
        while dir.join(&name).exists() {
            name = format!("New Folder{suffix}");
            suffix += 1;
        }
        let path = dir.join(&name);
        std::fs::create_dir(&path).ok()?;
        self.reload();
        self.selected = self.entries.iter().position(|e| e.path == path);
        Some(path)
    }

    /// Selects a row by name, as `selectFile` does with the initial name;
    /// the line edit gets the name.
    pub fn select_file(&mut self, name: &str) {
        let path = Path::new(name);
        if path.is_absolute() {
            if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                self.set_root(Root::Dir(parent.to_path_buf()));
            }
        }
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.selected = self.entries.iter().position(|e| e.name == file);
        if self.mode != Mode::Folder || self.selected.is_some() {
            self.line = file;
        }
    }

    /// Reads the folder again.
    pub fn reload(&mut self) {
        self.entries = match &self.root {
            Root::Computer => vec![Entry {
                name: "/".into(),
                path: PathBuf::from("/"),
                is_dir: true,
                size: 0,
                modified: None,
                type_text: "Drive".into(),
                icon_names: Vec::new(),
            }],
            Root::Dir(dir) => self.read_dir(dir),
        };
        self.sort_entries();
    }

    fn read_dir(&self, dir: &Path) -> Vec<Entry> {
        let Ok(read) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let filter = &self.filters[self.filter];
        read.filter_map(Result::ok)
            .filter_map(|item| {
                let name = item.file_name().to_string_lossy().into_owned();
                // Hidden files stay hidden (no QDir::Hidden).
                if name.starts_with('.') {
                    return None;
                }
                let path = item.path();
                let meta = std::fs::metadata(&path).ok()?;
                let is_dir = meta.is_dir();
                if self.mode == Mode::Folder && !is_dir {
                    return None;
                }
                if !is_dir && !filter.accepts(&name) {
                    return None;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).naive_local());
                let (type_text, icon_names) = if is_dir {
                    ("Folder".into(), Vec::new())
                } else {
                    let mime = self.mime.type_for_file(&path);
                    let (icon, generic) = self.mime.icon_names(&mime);
                    (self.mime.comment(&mime), vec![icon, generic])
                };
                Some(Entry {
                    name,
                    path,
                    is_dir,
                    size: if is_dir { 0 } else { meta.len() },
                    modified,
                    type_text,
                    icon_names,
                })
            })
            .collect()
    }

    fn sort_entries(&mut self) {
        let (column, ascending) = self.sort;
        // QFileSystemModelSorter; descending reverses the whole order.
        self.entries.sort_by(|l, r| {
            let order = match column {
                0 => r
                    .is_dir
                    .cmp(&l.is_dir)
                    .then_with(|| natural_compare(&l.name, &r.name)),
                1 => r
                    .is_dir
                    .cmp(&l.is_dir)
                    .then(l.size.cmp(&r.size))
                    .then_with(|| natural_compare(&l.name, &r.name)),
                2 => natural_compare(&l.type_text, &r.type_text)
                    .then_with(|| natural_compare(&l.name, &r.name)),
                _ => l
                    .modified
                    .cmp(&r.modified)
                    .then_with(|| natural_compare(&l.name, &r.name)),
            };
            if ascending {
                order
            } else {
                order.reverse()
            }
        });
    }
}

/// One entry of the Look in list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookIn {
    /// A folder or Computer.
    Place(Root),
    /// The disabled "Recent Places" heading.
    RecentPlaces,
}

/// `QCollator` with numeric mode, case-insensitive: digit runs compare by
/// value, the rest by lower-case text.
pub fn natural_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut a = a.chars().peekable();
    let mut b = b.chars().peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = a.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    a.next();
                }
                let mut nb = String::new();
                while let Some(c) = b.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    b.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let order = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = collate_key(x).cmp(&collate_key(y));
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// ICU-like primary order for the characters file names use: punctuation
/// and spaces before digits before letters, letters without case.
fn collate_key(c: char) -> (u8, String) {
    let class = if c.is_alphabetic() {
        2
    } else if c.is_numeric() {
        1
    } else {
        0
    };
    (class, c.to_lowercase().collect())
}

/// In a save dialog, a typed name with a suffix takes the filter's
/// (`_q_useNameFilter`): `*.xml` turns `show.txt` into `show.xml`; a name
/// without one is left alone.
fn with_filter_suffix(line: &str, filter: &NameFilter) -> String {
    // QFileInfo::suffix of the first pattern and of the typed name.
    let suffix = |text: &str| -> Option<String> {
        let name = text.rsplit('/').next().unwrap_or(text);
        name.rfind('.')
            .map(|dot| name[dot + 1..].to_string())
            .filter(|s| !s.is_empty())
    };
    let (Some(new), Some(old)) = (
        filter.patterns.first().and_then(|p| suffix(p)),
        suffix(line),
    ) else {
        return line.to_string();
    };
    format!("{}{new}", &line[..line.len() - old.len()])
}

/// `qt_tildeExpansion`: `~` and `~/...` are the home folder; `~user` is
/// that user's.
fn tilde_expansion(text: &str, home: &Path) -> String {
    if let Some(rest) = text.strip_prefix('~') {
        if rest.is_empty() || rest.starts_with('/') {
            return format!("{}{rest}", home.display());
        }
        let (user, tail) = rest
            .split_once('/')
            .map(|(u, t)| (u, format!("/{t}")))
            .unwrap_or((rest, String::new()));
        if let Some(dir) = user_home(user) {
            return format!("{}{tail}", dir.display());
        }
    }
    text.to_string()
}

fn user_home(user: &str) -> Option<PathBuf> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.first() == Some(&user)).then(|| PathBuf::from(fields.get(5).copied().unwrap_or("")))
    })
}

/// `getEnvironmentVariable`: `$NAME` is that variable's value.
fn environment_variable(text: &str) -> String {
    match text.strip_prefix('$') {
        Some(name) if !name.is_empty() => std::env::var(name).unwrap_or_default(),
        _ => text.to_string(),
    }
}

/// `QDir::cleanPath` for absolute paths.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        out.push("/");
    }
    out
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Shows")).unwrap();
        std::fs::create_dir(dir.path().join("archive")).unwrap();
        std::fs::write(dir.path().join("smoke.xml"), vec![0u8; 8612]).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        std::fs::write(dir.path().join("Big Show.XML"), "<a/>").unwrap();
        std::fs::write(dir.path().join(".hidden.xml"), "<a/>").unwrap();
        dir
    }

    fn mime() -> MimeDb {
        MimeDb::system()
    }

    fn names(model: &Model) -> Vec<&str> {
        model.entries().iter().map(|e| e.name.as_str()).collect()
    }

    /// The oracle's rows (oracle/file_dialog, Flat-open/facts.txt).
    #[test]
    fn rows_like_qfilesystemmodel() {
        let dir = fixture();
        let filters = ["Rundown (*.xml)".to_string()];
        let model = Model::new(
            Mode::Open,
            &filters,
            Some(dir.path()),
            None,
            mime(),
            Locale::C,
        );
        assert_eq!(
            names(&model),
            ["archive", "Shows", "Big Show.XML", "smoke.xml"]
        );
        let smoke = &model.entries()[3];
        assert_eq!(model.columns(smoke)[0], "8.41 KiB");
        assert_eq!(model.columns(&model.entries()[2])[0], "4 bytes");
        assert_eq!(model.columns(&model.entries()[0])[1], "Folder");
        assert_eq!(
            model.accept_button(),
            AcceptButton {
                text: "&Open",
                enabled: false
            }
        );
        let folders = Model::new(Mode::Folder, &[], Some(dir.path()), None, mime(), Locale::C);
        assert_eq!(names(&folders), ["archive", "Shows"]);
        assert_eq!(folders.filter_texts(), ["Directories"]);
        assert_eq!(folders.file_name_label(), "Directory:");
        assert_eq!(
            folders.accept_button(),
            AcceptButton {
                text: "&Choose",
                enabled: true
            }
        );
    }

    #[test]
    fn filters_parse_like_qt() {
        let f = NameFilter::parse("Rundown (*.xml)");
        assert_eq!(f.patterns, ["*.xml"]);
        let f = NameFilter::parse("Images (*.png *.jpg)");
        assert_eq!(f.patterns, ["*.png", "*.jpg"]);
        let f = NameFilter::parse("*.txt");
        assert_eq!(f.patterns, ["*.txt"]);
        assert!(NameFilter::parse("Rundown (*.xml)").accepts("SHOW.XML"));
    }

    #[test]
    fn typing_selects_and_enables() {
        let dir = fixture();
        let filters = ["Rundown (*.xml)".to_string()];
        let mut model = Model::new(
            Mode::Open,
            &filters,
            Some(dir.path()),
            None,
            mime(),
            Locale::C,
        );
        model.typed("smoke.xml".into());
        assert_eq!(model.selected, Some(3));
        assert!(model.accept_button().enabled);
        model.typed("missing.xml".into());
        assert!(!model.accept_button().enabled);
        assert!(
            matches!(model.accept(), Outcome::Warn(t) if t.starts_with("missing.xml\nFile not found."))
        );
        model.typed("Shows".into());
        assert_eq!(model.accept_button().text, "&Open");
        assert_eq!(model.accept(), Outcome::Nothing);
        assert_eq!(model.root(), &Root::Dir(dir.path().join("Shows")));
        assert_eq!(model.line, "");
        assert!(model.can_go_back());
        model.back();
        assert_eq!(model.root(), &Root::Dir(dir.path().to_path_buf()));
        assert!(model.can_go_forward());
        model.typed("smoke.xml".into());
        assert_eq!(
            model.accept(),
            Outcome::Accept(dir.path().join("smoke.xml"))
        );
    }

    #[test]
    fn save_asks_before_replacing() {
        let dir = fixture();
        let filters = ["Rundown (*.xml)".to_string()];
        let mut model = Model::new(
            Mode::Save,
            &filters,
            Some(dir.path()),
            Some("Untitled.xml"),
            mime(),
            Locale::C,
        );
        assert_eq!(model.line, "Untitled.xml");
        assert_eq!(
            model.accept_button(),
            AcceptButton {
                text: "&Save",
                enabled: true
            }
        );
        assert_eq!(
            model.accept(),
            Outcome::Accept(dir.path().join("Untitled.xml"))
        );
        model.typed("smoke.xml".into());
        assert_eq!(
            model.accept(),
            Outcome::ConfirmOverwrite(dir.path().join("smoke.xml"))
        );
        model.typed("..".into());
        assert_eq!(model.accept_button().text, "&Open");
    }

    #[test]
    fn dir_argument_naming_a_file_selects_it() {
        let dir = fixture();
        let filters = ["Rundown (*.xml)".to_string()];
        let model = Model::new(
            Mode::Save,
            &filters,
            Some(&dir.path().join("smoke.xml")),
            None,
            mime(),
            Locale::C,
        );
        assert_eq!(model.root(), &Root::Dir(dir.path().to_path_buf()));
        assert_eq!(model.line, "smoke.xml");
        assert_eq!(model.selected, Some(3));
    }

    #[test]
    fn up_from_root_is_computer() {
        let mut model = Model::new(
            Mode::Open,
            &[],
            Some(Path::new("/")),
            None,
            mime(),
            Locale::C,
        );
        assert!(model.can_go_up());
        model.up();
        assert_eq!(model.root(), &Root::Computer);
        assert_eq!(names(&model), ["/"]);
        let look_in = model.look_in();
        assert_eq!(look_in[0], LookIn::Place(Root::Computer));
        assert_eq!(look_in[1], LookIn::RecentPlaces);
    }

    #[test]
    fn look_in_lists_parents_then_recent() {
        let dir = fixture();
        let mut model = Model::new(Mode::Open, &[], Some(dir.path()), None, mime(), Locale::C);
        model.set_root(Root::Dir(dir.path().join("Shows")));
        let list = model.look_in();
        assert_eq!(list[0], LookIn::Place(Root::Dir(dir.path().join("Shows"))));
        assert_eq!(list[1], LookIn::Place(Root::Dir(dir.path().to_path_buf())));
        let computer = list
            .iter()
            .position(|l| *l == LookIn::Place(Root::Computer))
            .unwrap();
        assert_eq!(list[computer + 1], LookIn::RecentPlaces);
        assert_eq!(
            list[computer + 2],
            LookIn::Place(Root::Dir(dir.path().join("Shows")))
        );
    }

    #[test]
    fn new_folder_names() {
        let dir = fixture();
        let mut model = Model::new(Mode::Open, &[], Some(dir.path()), None, mime(), Locale::C);
        assert_eq!(model.create_folder(), Some(dir.path().join("New Folder")));
        assert_eq!(model.create_folder(), Some(dir.path().join("New Folder2")));
        assert_eq!(
            model
                .selected
                .map(|r| model.entries()[r].name.clone())
                .as_deref(),
            Some("New Folder2")
        );
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["b10", "B2", "a", "_x", "1"];
        v.sort_by(|a, b| natural_compare(a, b));
        assert_eq!(v, ["_x", "1", "a", "B2", "b10"]);
    }

    #[test]
    fn filter_suffix_follows_the_filter() {
        let xml = NameFilter::parse("Rundown (*.xml)");
        assert_eq!(with_filter_suffix("show.txt", &xml), "show.xml");
        assert_eq!(with_filter_suffix("show", &xml), "show");
        assert_eq!(with_filter_suffix("", &xml), "");
    }
}
