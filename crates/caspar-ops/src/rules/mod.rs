//! Stand-ins for the `src/Common` rules this crate uses.
//!
//! Batch A of `caspar-common` (item 1) is merged and used directly. Items 2
//! and 3 are not yet, so this crate carries the parts of their headers it
//! calls, ported line for line, so that it builds and tests on its own. At
//! merge every `crate::rules::x` becomes `caspar_common::x` and the module
//! goes; nothing here is meant to outlive that.
//!
//! | here | `src/Common` header | owner |
//! |---|---|---|
//! | `media_info_summary` | MediaInfoSummary.h | item 2 |
//! | `watch_folder` | WatchFolderRules.h | item 2 |
//! | `git_blob_sha` | GitBlobSha.h | item 3 |

pub mod git_blob_sha;
pub mod media_info_summary;
pub mod qt;
pub mod watch_folder;
