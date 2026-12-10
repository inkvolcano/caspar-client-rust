//! The sheet cache server's side of a connection: request bytes cut into
//! reads of any size -> `RequestReader` -> `handle` (cache reads and writes,
//! `/strain`, `/bypass`, `/templates`, CORS preflight) -> the answer's bytes.
//!
//! Besides "no panic": the reader answers what `parse_request` answers on the
//! first prefix that is not incomplete (what the original's `readFromSocket`
//! did on each `readyRead`), and every answer is one well-formed HTTP
//! response whose Content-Length is its body.
#![no_main]

use caspar_sheets::cache_server::{handle, parse_request, CacheContext, Parsed, RequestReader};
use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use libfuzzer_sys::fuzz_target;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

const TOKEN: &str = "fuzz-token";

struct Sandbox {
    root: std::path::PathBuf,
    ctx: CacheContext,
}

fn sandbox() -> &'static Sandbox {
    static SANDBOX: OnceLock<Sandbox> = OnceLock::new();
    SANDBOX.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("caspar-fuzz-sheets-{}", std::process::id()));
        let settings = Arc::new(MemorySettings::new());
        settings.set("SheetsHostCache", "true");
        settings.set("SheetsCacheDirectory", &root.join("cache").to_string_lossy());
        settings.set("TemplatePushEnabled", "true");
        settings.set("TemplatePushToken", TOKEN);
        settings.set("TemplatePushPath", &root.join("templates").to_string_lossy());
        let settings: Arc<dyn Settings> = settings;
        let ctx = CacheContext {
            settings: settings.clone(),
            resolver: SheetDataResolver::new(
                settings.clone(),
                Arc::new(RwLock::new(SheetsProjectRegistry::new())),
            ),
            packs: Arc::new(InstallerPacks::new(settings)) as Arc<dyn TemplatePacks>,
            run_sheet: None,
        };
        Sandbox { root, ctx }
    })
}

/// Cache and template writes land in the sandbox: empty it now and then so a
/// long run does not fill the disk.
fn tidy(root: &std::path::Path) {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    if RUNS.fetch_add(1, Ordering::Relaxed) % 2000 == 0 {
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::create_dir_all(root.join("cache"));
        let _ = std::fs::create_dir_all(root.join("templates"));
    }
}

fn check_answer(bytes: &[u8]) {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("an answer has a header block");
    let head = std::str::from_utf8(&bytes[..end]).expect("the head is text");
    assert!(head.starts_with("HTTP/1.1 "), "{head}");
    let length: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))
        .expect("Content-Length")
        .parse()
        .unwrap();
    assert_eq!(length, bytes.len() - end - 4, "{head}");
    for line in head.lines() {
        assert!(!line.contains('\r'), "a header line carries a CR: {line:?}");
    }
}

fuzz_target!(|data: &[u8]| {
    let [cut, who, bytes @ ..] = data else {
        return;
    };

    // Reads of 1 to 64 bytes, in a pattern the first byte picks.
    let mut state = u32::from(*cut) | 1;
    let mut reader = RequestReader::new();
    let mut at = 0;
    let (mut got, mut expected) = (Parsed::Incomplete, Parsed::Incomplete);
    while at < bytes.len() {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let step = 1 + (state >> 16) as usize % 64;
        let end = (at + step).min(bytes.len());
        got = reader.push(&bytes[at..end]);
        expected = parse_request(&bytes[..end]);
        at = end;
        if got != Parsed::Incomplete || expected != Parsed::Incomplete {
            break;
        }
    }
    assert_eq!(got, expected);

    let Parsed::Complete(request) = got else {
        return;
    };
    let sandbox = sandbox();
    tidy(&sandbox.root);
    let peer: IpAddr = match who % 3 {
        0 => [127, 0, 0, 1].into(),
        1 => [192, 168, 1, 20].into(),
        _ => "::ffff:127.0.0.1".parse().unwrap(),
    };
    let answer = handle(&sandbox.ctx, &request, peer);
    check_answer(&answer.to_bytes());
});
