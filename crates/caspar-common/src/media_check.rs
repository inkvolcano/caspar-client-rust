//! `Common/MediaCheck.h`: deciding whether a rundown item points at media that
//! is not there.
//!
//! The judgement is not "does the file exist" - it is "do we know enough to
//! say it does not":
//!
//! - Two sources can vouch for an item: the Library, which a server fills in
//!   when it scans, and the media or template folder on this machine, which
//!   needs no server at all. Either one is enough.
//! - When neither source could have known - no library rows for that device,
//!   no path configured - the answer is Unknown, not Missing. A client that has
//!   never connected to anything would otherwise flag every single row, which
//!   teaches the operator to ignore the warning.

use qtcompat::string::trimmed;

/// Whether the media an item names is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The item does not point at a file.
    NotApplicable,
    /// Something vouched for it.
    Present,
    /// Something that would have known says no.
    Missing,
    /// Nothing could have known, so nothing is claimed.
    Unknown,
}

/// Item types that name a file. Everything else - gateways, mixer items,
/// playout commands, separators - has nothing to be missing.
pub fn type_uses_media(kind: &str) -> bool {
    matches!(
        kind,
        "MOVIE" | "STILL" | "AUDIO" | "TEMPLATE" | "IMAGESCROLLER"
    )
}

/// Templates live under the template path, everything else under media.
pub fn type_uses_template_path(kind: &str) -> bool {
    kind == "TEMPLATE"
}

/// The file extensions worth trying for a name that carries none. CasparCG
/// media names have no extension, so a name has to be tried against the
/// formats a server would have accepted.
pub fn extensions_for(kind: &str) -> &'static [&'static str] {
    match kind {
        "TEMPLATE" => &[".html", ".htm", ".ft", ".ct", ".swf"],
        "AUDIO" => &[".wav", ".mp3", ".aac", ".flac", ".ogg", ".wma", ".m4a"],
        "STILL" | "IMAGESCROLLER" => &[
            ".png", ".jpg", ".jpeg", ".bmp", ".gif", ".tif", ".tiff", ".webp", ".tga",
        ],
        _ => &[
            ".mov", ".mp4", ".mxf", ".avi", ".mkv", ".wmv", ".webm", ".mpg", ".mpeg", ".ts",
            ".m4v", ".flv",
        ],
    }
}

/// What the two sources found, and whether either was in a position to know.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Evidence {
    /// The Library has a row for this name.
    pub in_library: bool,
    /// The Library holds rows for this device at all.
    pub library_usable: bool,
    /// A file was found under the configured path.
    pub on_disk: bool,
    /// A path is configured and exists on this machine.
    pub path_usable: bool,
}

/// Whether the disk has to be looked at at all. The Library vouching settles
/// the verdict and there is then nothing to explain, so a file lookup - up to
/// thirteen of them for a clip name without an extension, each one a round
/// trip when the media folder is a network share - would change nothing.
pub fn disk_decides(evidence: &Evidence) -> bool {
    !evidence.in_library
}

/// Whether the media named `name` of an item of type `kind` is there, judged on `evidence`.
pub fn verdict_for(kind: &str, name: &str, evidence: &Evidence) -> Verdict {
    if !type_uses_media(kind) {
        return Verdict::NotApplicable;
    }
    // An item nobody has filled in yet is not broken, it is unfinished.
    if trimmed(name).is_empty() {
        return Verdict::NotApplicable;
    }
    // Either source vouching is enough.
    if evidence.in_library || evidence.on_disk {
        return Verdict::Present;
    }
    // Neither found it. Only now does it matter whether either could have.
    if evidence.library_usable || evidence.path_usable {
        return Verdict::Missing;
    }
    Verdict::Unknown
}

/// What to tell the operator. Says which sources were consulted, because
/// "missing" means different things with and without a server.
pub fn explain(kind: &str, name: &str, evidence: &Evidence) -> String {
    if verdict_for(kind, name, evidence) != Verdict::Missing {
        return String::new();
    }
    let place = if evidence.library_usable && evidence.path_usable {
        "It is not in the server's library, and no file of that name is under the configured path."
    } else if evidence.library_usable {
        "It is not in the server's library. No media path is configured, so the disk was not checked."
    } else {
        "No file of that name is under the configured path. The server's library is empty, so it was not checked."
    };
    format!("\"{}\" was not found.\n\n{place}", trimmed(name))
}

#[cfg(test)]
mod tests;
