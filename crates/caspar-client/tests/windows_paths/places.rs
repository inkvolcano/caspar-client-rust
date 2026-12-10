//! The folders the tests run in.

use std::fs;
use std::path::{Path, PathBuf};

/// One kind of folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// An ordinary temporary folder, as a baseline.
    Plain,
    /// A user name and a show name in other scripts, and an emoji (a
    /// surrogate pair in UTF-16).
    NonAscii,
    /// Characters that `cmd.exe`, PowerShell and `QString::arg` give a
    /// meaning to (`50%D` would be a `for` variable if a `%` survived).
    Specials,
    /// The folder OneDrive for Business redirects Documents to.
    OneDrive,
    /// Deep enough that every file in it is past `MAX_PATH`.
    Long,
    /// The same temporary folder reached through `\\localhost\C$` (Windows
    /// only; skipped when the administrative share is not there).
    Unc,
}

pub const ALL: [Place; 6] = [
    Place::Plain,
    Place::NonAscii,
    Place::Specials,
    Place::OneDrive,
    Place::Long,
    Place::Unc,
];

/// A folder of one kind, removed afterwards.
pub struct Folder {
    _dir: tempfile::TempDir,
    /// The folder, as the operating system takes it.
    pub path: PathBuf,
    /// The same folder as Qt writes it: `/` separators, `//host/share/...`
    /// for UNC.
    pub qt: String,
}

/// `QDir::fromNativeSeparators`.
pub fn qt_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Folder {
    /// `None` when this kind of folder can't be made here (UNC off Windows,
    /// or without the administrative share).
    pub fn new(place: Place) -> Option<Folder> {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();
        let path = match place {
            Place::Plain => base.join("Shows"),
            Place::NonAscii => base.join("Jürgen Müller").join("日本語 ショー 🎬 Ωμέγα"),
            Place::Specials => base.join("100% Show & Co 50%D (Final) [v2] it's ^ok! #1 ~ =;,"),
            Place::OneDrive => base
                .join("OneDrive - Contoso Ltd")
                .join("Documents")
                .join("Shows"),
            Place::Long => {
                let mut path = base.clone();
                // Six 53-character folders: past 300 characters before a
                // file name is added, each name well inside 255.
                for n in 0..6 {
                    path = path.join(format!("{n} {}", "long folder name ".repeat(3).trim_end()));
                }
                assert!(path.as_os_str().len() > 300);
                path
            }
            Place::Unc => unc_of(&base.join("Shows"))?,
        };
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{place:?} {path:?}: {e}"));
        let qt = qt_path(&path);
        Some(Folder {
            _dir: dir,
            path,
            qt,
        })
    }
}

#[cfg(windows)]
fn unc_of(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() < 3 || bytes[1] != b':' {
        return None;
    }
    let share = PathBuf::from(format!(r"\\localhost\{}$\", &text[..1]));
    if fs::read_dir(&share).is_err() {
        eprintln!("no administrative share {share:?}: UNC cases skipped");
        return None;
    }
    Some(PathBuf::from(format!(
        r"\\localhost\{}${}",
        &text[..1],
        &text[2..]
    )))
}

#[cfg(not(windows))]
fn unc_of(_path: &Path) -> Option<PathBuf> {
    None
}

/// Runs `test` once for each kind of folder that can be made here, naming
/// the place in any failure.
pub fn each(test: impl Fn(Place, &Folder)) {
    for place in ALL {
        let Some(folder) = Folder::new(place) else {
            continue;
        };
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(place, &folder)));
        if let Err(panic) = result {
            eprintln!("failed in {place:?}: {}", folder.qt);
            std::panic::resume_unwind(panic);
        }
    }
}
