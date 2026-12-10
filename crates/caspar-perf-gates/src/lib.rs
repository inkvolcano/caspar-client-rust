//! CI performance gates (work item 189).
//!
//! `perf-gates run` measures the client on the workloads the C++ client's
//! `PERFORMANCE.md` and `docs/performance.md` cover, with the real crates
//! and the real window; `perf-gates compare` fails a pull request that
//! regresses one of them by more than its margin against main or goes over
//! its budget ([`gates::GATES`]); `perf-gates history` keeps the record of
//! main and nightly runs. `.github/workflows/perf.yml` runs them on Linux;
//! `docs/performance-gates.md` says how to read and change them.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod gates;
pub mod history;
pub mod procstat;
pub mod results;
pub mod work;
