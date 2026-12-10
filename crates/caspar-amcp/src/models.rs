//! `Caspar/Models`: what a server lists.

/// One row of a `CLS` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparMedia {
    /// The clip's path in the media folder, `/` separated, no extension.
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
    /// The template's path in the template folder, `/` separated.
    pub name: String,
}

/// One row of a `DATA LIST` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparData {
    /// The stored data's name.
    pub name: String,
}

/// One row of a `THUMBNAIL LIST` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasparThumbnail {
    /// The clip the thumbnail is of, `/` separated.
    pub name: String,
    /// When the thumbnail was made, `YYYYMMDDThhmmss` as sent.
    pub timestamp: String,
    /// Its size in bytes, as sent.
    pub size: String,
}
