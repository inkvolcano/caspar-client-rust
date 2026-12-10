//! Rundown files on disk: File > Open, Save, Save As, Open Recent, the
//! auto-save recovery copies, the offer to recover them after a crash, the
//! versions kept on save, and the "unsaved changes" prompts on closing a tab
//! and on quitting.
//!
//! Ported from the file handling in `Widgets/Rundown/RundownTreeWidget.cpp`
//! (`openRundown`, `saveRundown`, `checkForSave`, `writeAutoSaveCopy`,
//! `openAutoSaveCopy`), `Widgets/Rundown/RundownWidget.cpp` (`autoSave*`,
//! `pendingAutoSaves`, `clearAutoSaves`, `checkForSaveBeforeQuit`,
//! `deleteTabFromPane`, `openRundown`) and `Widgets/MainWindow.cpp`
//! (`offerAutoSaveRecovery`). The naming rules are `caspar_common`'s
//! (`auto_save_naming`, `rundown_versions`); keeping a version on save is
//! `caspar_ops::rundown_versions::keep_version`.
//!
//! Nothing here draws. A tab plugs in through [`Tab`], the database and the
//! event bus through [`Store`] and [`Events`], and every dialog is data the
//! shell shows ([`FileDialog`], [`Prompt`], [`RecoveryOffer`]) and answers.
//!
//! Where things are, on every operating system, as in the original:
//!
//! | What | Where |
//! |---|---|
//! | A rundown | wherever it was saved, as `<name>.xml` |
//! | Its versions | `<rundown path> versions/<base name> yyyy-MM-dd HHmmss.xml` |
//! | Recovery copies | `<home>/.CasparCG/Client/AutoSave/<stem>.xml` (`.xml.part` while being written) |
//! | Which copies a running client owns | `<home>/.CasparCG/Client/AutoSave/.session-<id>.lock` and `.copies` ([`Session`], Rust only) |
//! | Recent rundowns | the `OpenRecent` table of `<home>/.CasparCG/Client/Database.s3db` |
//!
//! `<home>` is `QDir::homePath()` (`caspar_settings::paths::home_path`), passed
//! in through [`Env::home`].
//!
//! Checked against the original's own functions by `oracle/rundown_io`; see
//! `tests/oracle.rs` and `DIFFERENCES.md`.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod autosave;
mod env;
mod file;
pub mod open;
pub mod prompts;
pub mod recovery;
mod session;

pub use env::{Env, Events, FileDialog, Serialiser, Store, Tab};
pub use file::{auto_save_stem_for, Opened, Recovered, RundownFile, SaveOutcome, SaveRequest};
pub use prompts::{Answer, Prompt, QuitCheck, QuitStep};
pub use recovery::{RecoveryChoice, RecoveryEntry, RecoveryOffer};
pub use session::Session;

/// `Rundown::DEFAULT_NAME`: what a rundown that has no file yet is called.
pub use caspar_common::global::rundown::DEFAULT_NAME;
