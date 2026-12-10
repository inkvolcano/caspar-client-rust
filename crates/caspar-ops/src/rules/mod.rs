//! Qt helpers this crate needs that are not in `qtcompat` yet.
//!
//! `qt` stands in for qtcompat (QChar classes, `QString::trimmed`, `toInt`,
//! `section`). It goes when the main thread consolidates the Qt helpers.

pub mod qt;
