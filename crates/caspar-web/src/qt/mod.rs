//! Ports of the Qt 6.5 behaviour that decides the bytes `HttpRequest` puts on
//! the wire: `QUrl`, `QUrlQuery`, their percent-encoding engine, IP address
//! parsing and IDNA. Kept here until they move to `qtcompat` (see PORTING.md,
//! "Shared code goes through its owner").

pub mod idna;
pub mod ip;
pub mod query;
pub mod recode;
pub mod url;
