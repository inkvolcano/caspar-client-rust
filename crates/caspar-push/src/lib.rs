//! The CasparCG Template Push tool, ported from `src/Push` of the C++ client.
//!
//! Pushing template packs from a dev machine to wherever they need to be: a
//! client on the same network directly, or a relay or a private GitHub
//! repository that clients anywhere else pull from.
//!
//! The original is standalone on purpose (only Qt and two header-only rules from
//! `src/Common`), so it builds and runs on a machine that has none of the rest.
//! This crate keeps that: of this workspace it uses `qtcompat`, `caspar-common`
//! (the same two rules, Qt's JSON and number formatting) and `caspar-settings`
//! (where `QSettings` keeps the tool's state).
//!
//! | C++ | Rust |
//! |---|---|
//! | `PushTarget` | [`target`] |
//! | `PushJob`, `humanBytes`, `isProtected`, `localFiles` | [`job`] |
//! | `PushWindow` (behaviour) | [`window`] |
//! | `PushWindow` (widgets) | `ui` in the binary |
//! | `AssignmentsDialog` | [`assignments`] |
//! | `QSettings("CasparCG", "TemplatePush")` | [`settings`], over `caspar_settings` |
//! | `QNetworkAccessManager` | [`http`] |
//! | `QJsonDocument` | [`qjson`], over `caspar_common::qt_json` |
//! | `Common/TemplateRoot.h`, `Common/GitBlobSha.h` | `caspar_common::{template_root, git_blob_sha}` |
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod assignments;
pub mod http;
pub mod job;
pub mod qjson;
pub mod settings;
pub mod target;
pub mod window;
