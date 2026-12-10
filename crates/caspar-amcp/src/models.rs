//! `Caspar/Models`: what a server lists.

/// One row of a `CLS` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparMedia {
    pub name: String,
    /// `MOVIE`, `STILL`, `AUDIO`.
    pub kind: String,
    /// The length as the Library shows it, or empty when the server sent none.
    pub timecode: String,
    /// Bytes, or -1 when unknown.
    pub size: i64,
    /// `YYYYMMDDhhmmss` as sent, or empty.
    pub timestamp: String,
}

/// One row of a `TLS` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparTemplate {
    pub name: String,
}

/// One row of a `DATA LIST` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparData {
    pub name: String,
}

/// One row of a `THUMBNAIL LIST` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparThumbnail {
    pub name: String,
    pub timestamp: String,
    pub size: String,
}
