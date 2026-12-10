//! Ports of the Qt 6.5 behaviour that decides the bytes `HttpRequest` puts on
//! the wire: `QUrl`, `QUrlQuery`, their percent-encoding engine, IP address
//! parsing and IDNA. Behind the `url` feature, because IDNA needs the `idna` crate.

pub mod idna;
pub mod ip;
pub mod query;
pub mod recode;
pub mod qurl;

pub use qurl::QUrl;
pub use query::UrlQuery;
