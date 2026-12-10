//! `Widgets/ServerConfigFile`: a server's own `casparcg.config`, read from
//! beside its executable, for what the server was told (its scanner port, its
//! NDI outputs) without asking it. Read-only.
//!
//! The original resolves the executable from the device's server path with
//! `ServerProcessControl::serverExecutableFor`; that lives in caspar-updater
//! (`process_control::server_executable_for`), so callers pass the executable
//! in here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::server_config_xml::{self, Document};

/// How long a scanner port is remembered, so a lookup per click reads no file.
pub const SCANNER_PORT_TTL_MS: i64 = 60_000;

/// The scanner port when neither the server's config nor Settings has one.
pub const DEFAULT_SCANNER_PORT: i32 = 8000;

/// `casparcg.config` beside `server_executable`, or `None` without one.
pub fn config_path(server_executable: &str) -> Option<PathBuf> {
    if server_executable.is_empty() {
        return None;
    }
    let dir = Path::new(server_executable).parent()?;
    Some(dir.join("casparcg.config"))
}

/// `ServerConfigFile::load`: `ok` is false when the server has no executable
/// here, or no readable config beside it.
pub fn load(server_executable: &str) -> Document {
    let Some(path) = config_path(server_executable) else {
        return Document::default();
    };
    match std::fs::read(path) {
        Ok(bytes) => server_config_xml::parse(&qtcompat::utf8::from_utf8(&bytes)),
        Err(_) => Document::default(),
    }
}

fn port(text: &str) -> Option<i32> {
    qtcompat::to_int(text.trim()).filter(|p| (1..=65535).contains(p))
}

/// `ServerConfigFile::scannerPort` without the cache: `amcp/media-server/port`
/// from the server's config when it was read, else the `ScannerPort` setting,
/// else 8000.
pub fn scanner_port(document: &Document, setting: &str) -> i32 {
    let from_config = if document.ok {
        port(&server_config_xml::value(
            document.root.as_ref(),
            "amcp/media-server/port",
        ))
    } else {
        None
    };
    from_config
        .or_else(|| port(setting))
        .unwrap_or(DEFAULT_SCANNER_PORT)
}

/// The original's function-static cache: one port per server name, kept for
/// [`SCANNER_PORT_TTL_MS`].
#[derive(Debug, Default)]
pub struct ScannerPorts {
    known: HashMap<String, (i64, i32)>,
}

impl ScannerPorts {
    /// Creates a `ScannerPorts` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The scanner port of `device_name` at `now_ms`. `lookup` runs only when
    /// the remembered port is missing or a minute old; it is
    /// `scanner_port(&load(executable), &setting)` in the client.
    pub fn get(&mut self, device_name: &str, now_ms: i64, lookup: impl FnOnce() -> i32) -> i32 {
        if let Some(&(at, port)) = self.known.get(device_name) {
            if now_ms - at < SCANNER_PORT_TTL_MS {
                return port;
            }
        }
        let port = lookup();
        self.known.insert(device_name.to_string(), (now_ms, port));
        port
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(xml: &str) -> Document {
        server_config_xml::parse(xml)
    }

    #[test]
    fn the_servers_own_config_wins() {
        let doc = config(
            "<configuration><amcp><media-server><port> 8123 </port></media-server></amcp></configuration>",
        );
        assert!(doc.ok);
        assert_eq!(scanner_port(&doc, "9000"), 8123);
    }

    #[test]
    fn then_the_setting_then_8000() {
        let none = config("<configuration><amcp/></configuration>");
        assert_eq!(scanner_port(&none, " 9000 "), 9000);
        assert_eq!(scanner_port(&none, ""), 8000);
        assert_eq!(scanner_port(&Document::default(), "9001"), 9001);
        // Out of range or not a number counts as missing, as in the original.
        let bad = config(
            "<configuration><amcp><media-server><port>70000</port></media-server></amcp></configuration>",
        );
        assert_eq!(scanner_port(&bad, "0"), 8000);
        assert_eq!(scanner_port(&bad, "abc"), 8000);
        assert_eq!(scanner_port(&bad, "65535"), 65535);
    }

    #[test]
    fn a_port_is_remembered_for_a_minute() {
        let mut ports = ScannerPorts::new();
        assert_eq!(ports.get("A", 0, || 8100), 8100);
        assert_eq!(ports.get("A", 59_999, || panic!("cached")), 8100);
        assert_eq!(ports.get("A", 60_000, || 8200), 8200);
        assert_eq!(ports.get("B", 60_000, || 8300), 8300);
    }

    #[test]
    fn load_reads_the_config_beside_the_executable() {
        let dir = std::env::temp_dir().join(format!("caspar-scfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("casparcg.config"),
            "<configuration><amcp><media-server><port>8555</port></media-server></amcp></configuration>",
        )
        .unwrap();
        let exe = dir.join("casparcg.exe");
        let doc = load(exe.to_str().unwrap());
        assert!(doc.ok);
        assert_eq!(scanner_port(&doc, ""), 8555);
        assert!(!load(dir.join("nowhere").join("casparcg.exe").to_str().unwrap()).ok);
        assert!(!load("").ok);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
