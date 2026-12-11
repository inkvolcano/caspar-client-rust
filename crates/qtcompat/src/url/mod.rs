//! Ports of the Qt 6.5 behaviour that decides the bytes `HttpRequest` puts on
//! the wire: `QUrl`, `QUrlQuery`, their percent-encoding engine and IDNA
//! (IP address parsing is [`crate::ip`]). Behind the `url` feature, because IDNA needs the `idna` crate.

pub mod idna;
/// IP address parsing, which needs no feature; kept here under its old path.
pub use crate::ip;
pub mod query;
pub mod qurl;
pub mod recode;

pub use query::UrlQuery;
pub use qurl::QUrl;
