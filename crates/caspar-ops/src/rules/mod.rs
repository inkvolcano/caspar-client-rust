//! Stand-ins for the `src/Common` rules this crate uses.
//!
//! Wave-1 items 1 and 2 port these headers into `caspar-common`, each with its
//! own `tools/test-*.cpp` suite. Until those merge, this crate carries the
//! parts it calls, ported line for line from the same headers, so that it
//! builds and tests on its own. At merge every `crate::rules::x` becomes
//! `caspar_common::x` and this folder is deleted; nothing here is meant to
//! outlive that.
//!
//! | here | `src/Common` header | owner |
//! |---|---|---|
//! | `as_run` | AsRunLog.h | item 1 |
//! | `find_replace` | FindReplaceRules.h | item 1 |
//! | `readiness` | ReadinessRules.h | item 1 |
//! | `rundown_versions` | RundownVersions.h | item 1 |
//! | `shotbox` | ShotboxRules.h | item 1 |
//! | `time_trigger` | TimeTriggerRules.h | item 1 |
//! | `media_info_summary` | MediaInfoSummary.h | item 2 |
//! | `watch_folder` | WatchFolderRules.h | item 2 |
//! | `git_blob_sha` | GitBlobSha.h | item 3 |

pub mod as_run;
pub mod find_replace;
pub mod git_blob_sha;
pub mod media_info_summary;
pub mod qt;
pub mod readiness;
pub mod rundown_versions;
pub mod shotbox;
pub mod time_trigger;
pub mod watch_folder;
