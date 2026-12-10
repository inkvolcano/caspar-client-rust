//! The CasparCG Template Push tool, ported from `src/Push` of the C++ client.
//!
//! Pushing template packs from a dev machine to wherever they need to be: a
//! client on the same network directly, or a relay or a private GitHub
//! repository that clients anywhere else pull from.
//!
//! The original is standalone on purpose (only Qt, nothing of the client's own),
//! so it builds and runs on a machine that has none of the rest. This crate keeps
//! that: it depends on `qtcompat` and nothing else of this workspace.
//!
//! | C++ | Rust |
//! |---|---|
//! | `PushTarget` | [`target`] |
//! | `PushJob`, `humanBytes`, `isProtected`, `localFiles` | [`job`] |
//! | `PushWindow` (behaviour) | [`window`] |
//! | `PushWindow` (widgets) | `ui` in the binary |
//! | `AssignmentsDialog` | [`assignments`] |
//! | `QSettings("CasparCG", "TemplatePush")` | [`settings`] |
//! | `QNetworkAccessManager` | [`http`] |
//! | `QJsonDocument` | [`qjson`] |
//! | `Common/TemplateRoot.h`, `Common/GitBlobSha.h` | [`deps`] (until `caspar-common` has them) |

pub mod assignments;
pub mod deps;
pub mod http;
pub mod job;
pub mod qjson;
pub mod settings;
pub mod target;
pub mod window;
