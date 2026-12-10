//! File > Open Rundown and Open Recent Rundown: which file. The path half of
//! `RundownWidget::openRundown(const OpenRundownEvent&)`; the tab it then
//! makes is the tabs' business, and reading the file is
//! [`RundownFile::open`](crate::RundownFile::open).

use crate::env::{FileDialog, Store, RUNDOWN_FILTER};

/// What an `OpenRundownEvent` needs next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenRequest {
    /// Open this path (Open Recent, a version, a file handed to the client).
    Path(String),
    /// Ask which file; an empty answer means cancelled and nothing happens.
    Ask(FileDialog),
}

/// `event_path` is the event's path: empty for File > Open Rundown..., which
/// asks, starting in the folder of the most recent rundown, or in the home
/// folder when there is none.
pub fn open_request(event_path: &str, store: &dyn Store, home: &str) -> OpenRequest {
    if !event_path.is_empty() {
        return OpenRequest::Path(event_path.to_string());
    }

    let directory = match store.open_recent().first() {
        Some(recent) => qtcompat::file_info::absolute_path(recent),
        None => home.to_string(),
    };
    OpenRequest::Ask(FileDialog {
        title: "Open Rundown",
        directory,
        filter: RUNDOWN_FILTER,
    })
}
