//! The client's documentation tooling, ported from the C++ client's `tools/`.
//!
//! * [`release_notes`]: what `CHANGES.md` gained since a published build, for
//!   a release's notes and the update window (`tools/release-notes.py`). The
//!   `release-notes` binary is its command line.
//! * [`changelog`]: every feature the fork added is described in both
//!   `CHANGES.md` and `CHANGES.html` (`tools/check-changelog.py`). The check
//!   itself runs as `tests/changelog.rs` against `docs/user/`.
//!
//! The user documentation itself lives in `docs/user/` at the root of the
//! repository; see `docs/developer-guide.md`.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod changelog;
pub mod release_notes;

/// The repository root, found from this crate's own location.
pub fn repository_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the crate sits in crates/ of the repository")
}
