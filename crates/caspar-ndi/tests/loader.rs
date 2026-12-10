//! Loading a runtime library the way NdiManager::loadLibrary does: resolve
//! NDIlib_v5_load, call it, use the table it returns. The "runtimes" here are
//! small C libraries built for the test with the system C compiler; where
//! there is none, the test says so and passes.

#![cfg(unix)]

use std::mem::offset_of;
use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_ndi::sdk::NdiLibV5;
use caspar_ndi::{LoadError, NdiApi, NdiManager};

const SLOTS: [(&str, usize); 13] = [
    ("initialize", offset_of!(NdiLibV5, initialize)),
    ("destroy", offset_of!(NdiLibV5, destroy)),
    ("version", offset_of!(NdiLibV5, version)),
    ("find_create_v2", offset_of!(NdiLibV5, find_create_v2)),
    ("find_destroy", offset_of!(NdiLibV5, find_destroy)),
    (
        "find_wait_for_sources",
        offset_of!(NdiLibV5, find_wait_for_sources),
    ),
    (
        "find_get_current_sources",
        offset_of!(NdiLibV5, find_get_current_sources),
    ),
    ("recv_create_v3", offset_of!(NdiLibV5, recv_create_v3)),
    ("recv_destroy", offset_of!(NdiLibV5, recv_destroy)),
    ("recv_capture_v3", offset_of!(NdiLibV5, recv_capture_v3)),
    (
        "recv_free_video_v2",
        offset_of!(NdiLibV5, recv_free_video_v2),
    ),
    (
        "recv_free_audio_v3",
        offset_of!(NdiLibV5, recv_free_audio_v3),
    ),
    (
        "recv_free_metadata",
        offset_of!(NdiLibV5, recv_free_metadata),
    ),
];

/// A fake runtime in C. `body` is what NDIlib_v5_load does.
fn build(name: &str, body: &str) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!("caspar-ndi-loader-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut c = String::from(
        "#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n\
         static int initialised;\n\
         static bool initialize(void) { initialised = 1; return true; }\n\
         static void destroy(void) { initialised = 0; }\n\
         static const char* version(void) { return \"6.3.0-c\"; }\n\
         static void* find_create_v2(const void* s) { (void)s; return NULL; }\n\
         static void nothing(void) {}\n",
    );
    c.push_str(&format!(
        "static void* table[{}];\n",
        std::mem::size_of::<NdiLibV5>() / std::mem::size_of::<usize>()
    ));
    c.push_str("static void fill(void) {\n");
    for (slot, offset) in SLOTS {
        let f = match slot {
            "initialize" | "destroy" | "version" | "find_create_v2" => slot,
            _ => "nothing",
        };
        c.push_str(&format!("  table[{}] = (void*){f};\n", offset / 8));
    }
    c.push_str("}\n");
    c.push_str(body);
    let src = dir.join(format!("{name}.c"));
    std::fs::write(&src, c).unwrap();
    let lib = dir.join(format!("lib{name}.so"));
    let status = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&lib)
        .arg(&src)
        .status()
        .ok()?;
    status.success().then_some(lib)
}

fn skip() {
    eprintln!("no C compiler: loader test skipped");
}

#[test]
fn a_runtime_library_is_loaded_through_ndilib_v5_load() {
    let Some(lib) = build(
        "fake_ndi",
        "const void* NDIlib_v5_load(void) { fill(); return table; }\n",
    ) else {
        return skip();
    };
    let api = NdiApi::load(&lib).unwrap();
    assert_eq!(api.version(), "6.3.0-c");

    // The manager starts it; the finder fails (NULL), so there are no sources.
    let manager = NdiManager::new();
    manager.initialize_with(std::sync::Arc::new(api)).unwrap();
    assert!(manager.is_available());
    assert!(manager.sources().is_empty());
    manager.uninitialize();
    assert!(!manager.is_available());
}

#[test]
fn a_library_without_the_entry_point_is_refused() {
    let Some(lib) = build(
        "no_entry",
        "void* something_else(void) { fill(); return table; }\n",
    ) else {
        return skip();
    };
    assert_eq!(
        NdiApi::load(&lib).unwrap_err(),
        LoadError::MissingEntryPoint
    );
}

#[test]
fn a_null_table_is_refused() {
    let Some(lib) = build(
        "null_table",
        "const void* NDIlib_v5_load(void) { return NULL; }\n",
    ) else {
        return skip();
    };
    assert_eq!(NdiApi::load(&lib).unwrap_err(), LoadError::NullTable);
}

#[test]
fn a_missing_library_says_where_it_looked() {
    let path = Path::new("/nonexistent/libndi.so.6");
    match NdiApi::load(path).unwrap_err() {
        LoadError::Load { path: p, message } => {
            assert_eq!(p, path);
            assert!(!message.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }
}
