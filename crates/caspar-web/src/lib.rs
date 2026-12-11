//! Port of `src/Web` from the C++ client: the HTTP GET and POST rundown
//! actions (`HttpRequest`) and the process-wide log of their responses
//! (`HttpResponseLog`).
//!
//! The bytes on the wire are the ones the original's `QNetworkAccessManager`
//! sends. To get there without Qt, `qtcompat::url` ports the Qt behaviour that
//! decides them (`QUrl`, `QUrlQuery`, percent-encoding, IP and IDNA host handling),
//! `http` writes and reads HTTP/1.1 exactly as Qt does, and `client` adds
//! the connection handling. `oracle/web_url_oracle.cpp` and
//! `oracle/web_http_oracle.cpp` check the result against Qt itself.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod client;
pub mod http;
mod qt_locales;
pub mod request;
pub mod response_log;

pub use client::{Client, RawReply, Reply};
pub use qtcompat::url::UrlQuery;
pub use request::HttpRequest;
pub use response_log::{HttpResponse, HttpResponseLog};
