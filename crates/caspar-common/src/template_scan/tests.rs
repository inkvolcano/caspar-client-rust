//! Ported from `tools/test-templatescan.cpp`, check for check, with its
//! wording: the size gate, reading the file, leaving out embedded images, and
//! the once-per-file cache - on real files in a temporary folder.

use super::*;
use regex::Regex;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MB: i64 = 1024 * 1024;

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("caspar-scan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_bytes(path: &Path, bytes: usize) {
    std::fs::write(path, vec![b'x'; bytes]).unwrap();
}

#[test]
fn the_size_gate() {
    assert!(
        scan_on_selection(60 * 1024),
        "a 60 KB template is scanned on selection"
    );
    assert!(
        scan_on_selection(SCAN_ON_SELECTION_LIMIT),
        "a file exactly at the limit is scanned"
    );
    assert!(
        !scan_on_selection(SCAN_ON_SELECTION_LIMIT + 1),
        "one byte over is not"
    );
    assert!(
        scan_on_selection(28 * MB),
        "a 28 MB page with its media embedded is, now that reading it is cheap"
    );
    assert!(!scan_on_selection(100 * MB), "a 100 MB file is not");
    assert!(
        skipped_notice(28 * MB).contains("28.0 MB"),
        "the notice says how large it is"
    );
    assert!(
        skipped_notice(28 * MB).contains("Discover Functions"),
        "and names the button that scans anyway"
    );
}

#[test]
fn reading_the_file() {
    let dir = sandbox("read");
    let text_path = dir.join("crlf.html");
    std::fs::write(
        &text_path,
        b"\xEF\xBB\xBF<script>\r\nwindow.debugData = { \"f0\": \"S\xC3\xA9ville\" }\r\n</script>\r\n",
    )
    .unwrap();

    let content = read_text(&text_path);
    assert!(content.is_some(), "a file that exists is read");
    let content = content.unwrap();
    assert!(
        !content.starts_with('\u{feff}'),
        "the byte-order mark is dropped"
    );
    assert!(
        content.starts_with("<script>\r\n"),
        "line endings are kept as written"
    );
    assert!(content.contains("S\u{e9}ville"), "UTF-8 is decoded");
    assert!(
        Regex::new(r"window\.debugData\s*=\s*\{([^}]*)\}")
            .unwrap()
            .is_match(&content),
        "and the declaration readers still find their object"
    );
    assert!(
        read_text(&dir.join("absent.html")).is_none(),
        "a missing file is false"
    );

    let big_path = dir.join("big.html");
    write_bytes(&big_path, (28 * MB) as usize);
    let clock = Instant::now();
    let big = read_text(&big_path);
    assert!(
        big.is_some_and(|c| c.len() == (28 * MB) as usize),
        "a 28 MB file is read whole"
    );
    let took = clock.elapsed().as_millis();
    assert!(
        took < 3000,
        "and in under three seconds, not twenty: {took} ms"
    );
    std::fs::remove_dir_all(&dir).ok();
}

fn matches(content: &str) -> Vec<String> {
    let patterns = [
        r"\bfunction\s+([A-Za-z_$][\w$]*)\s*\(",
        r"window\.([A-Za-z_$][\w$]*)\s*=\s*(?:async\s+)?function",
        r"(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*(?:async\s+)?(?:function\b|\([^)]*\)\s*=>)",
        r"window\.sheetConnection\s*=\s*\{([^}]*)\}",
    ];
    let mut found = Vec::new();
    for p in patterns {
        for m in Regex::new(p).unwrap().captures_iter(content) {
            found.push(m[1].to_string());
        }
    }
    found
}

#[test]
fn leaving_out_embedded_images() {
    // A template shaped like the rolling graphics: every kind of declaration
    // the scans look for, around images in an <img>, in CSS url(), in a JS
    // string and in a template literal.
    let mut payload = vec![b'A'; 200000];
    let alphabet = b"Zz09+/=";
    for i in (0..payload.len()).step_by(7) {
        payload[i] = alphabet[i % 7];
    }
    let payload = String::from_utf8(payload).unwrap();
    let mut page = String::new();
    page += &format!("<html><head><style>.bg {{ background: url(data:image/png;base64,{payload}) }}</style></head><body>\n");
    page += &format!("<img src=\"data:image/png;base64,{payload}\">\n");
    page += "<script>\n";
    page += "window.sheetConnection = { \"tab\": \"LINEUP\", \"key\": \"homelineup\" };\n";
    page += &format!("const logo = 'data:image/png;base64,{payload}';\n");
    page += "function showLower(name) { }\n";
    page += "window.hideLower = async function () { };\n";
    page += &format!("const nextSlide = (a = `data:image/jpeg;base64,{payload}`) => a;\n");
    page += "let base64 = 1; var encoded = function() { return 'base64,'; };\n";
    page += "</script></body></html>\n";

    let lean = without_base64_payloads(page.as_bytes());
    assert!(
        lean.len() < 1000,
        "four 200 KB images are left out: {} bytes remain",
        lean.len()
    );

    let whole = matches(&page);
    let scannable = matches(&String::from_utf8(lean).unwrap());
    assert!(
        whole == scannable,
        "the scans find exactly the same names and declaration: {}",
        scannable.join(", ")
    );
    assert!(
        ["showLower", "hideLower", "nextSlide", "encoded"]
            .iter()
            .all(|n| scannable.iter().any(|s| s == n)),
        "including a declaration written after an image"
    );

    let no_images = b"<script>function plain() {}</script>";
    assert!(
        without_base64_payloads(no_images) == no_images,
        "a template with no images is untouched"
    );
    assert!(
        without_base64_payloads(b"x base64,") == b"x base64,",
        "a marker at the very end is kept"
    );

    let dir = sandbox("lean");
    let lean_path = dir.join("rolling.html");
    std::fs::write(&lean_path, page.as_bytes()).unwrap();
    let read = read_scannable(&lean_path);
    assert!(
        read.as_deref().is_some_and(|r| matches(r) == whole),
        "readScannable reads the file the same way"
    );
    let again = read_scannable(&lean_path);
    assert!(again == read, "and gives the same text when asked again");

    std::thread::sleep(Duration::from_millis(1100)); // file times are whole seconds on some file systems
    std::fs::write(&lean_path, b"<script>function changedSince() {}</script>").unwrap();
    assert!(
        read_scannable(&lean_path).is_some_and(|c| c.contains("changedSince")),
        "a file saved again is read again, not answered from memory"
    );
    assert!(
        read_scannable(&dir.join("gone.html")).is_none(),
        "a missing file is false"
    );

    // The real thing's size: 28 MB, nearly all image.
    let mut big = b"<script>function a(){}</script><img src=\"data:image/png;base64,".to_vec();
    big.extend(std::iter::repeat_n(b'Q', (28 * MB) as usize));
    big.extend_from_slice(b"\"><script>function b(){}</script>");
    let clock = Instant::now();
    let big_lean = without_base64_payloads(&big);
    let big_ms = clock.elapsed().as_millis();
    assert!(
        big_lean.len() < 200 && big_ms < 1500,
        "a 28 MB image is skipped in {big_ms} ms"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_once_per_file_cache() {
    let dir = sandbox("cache");
    let path = dir.join("t.html");
    let key = path.to_string_lossy().to_string();
    write_bytes(&path, 1000);

    let mut cache = Cache::new();
    assert!(
        cache.lookup(&key, &FileStamp::of(&path)).is_none(),
        "a file never scanned is a miss"
    );
    cache.remember(
        &key,
        &FileStamp::of(&path),
        vec!["showLower".into(), "hideLower".into()],
    );
    let found = cache.lookup(&key, &FileStamp::of(&path));
    assert!(found.is_some(), "the same unchanged file is a hit");
    assert!(
        found == Some(&["showLower".to_string(), "hideLower".to_string()][..]),
        "and gives back what was found"
    );
    assert!(cache.count() == 1, "one entry per file");

    write_bytes(&path, 1001);
    assert!(
        cache.lookup(&key, &FileStamp::of(&path)).is_none(),
        "a file that grew is a miss, so it is scanned again"
    );
    cache.remember(&key, &FileStamp::of(&path), vec!["changed".into()]);
    std::thread::sleep(Duration::from_millis(1100));
    write_bytes(&path, 1001); // same size, later time
    assert!(
        cache.lookup(&key, &FileStamp::of(&path)).is_none(),
        "the same size saved later is a miss too"
    );
    let other = dir.join("other.html").to_string_lossy().to_string();
    assert!(
        cache.lookup(&other, &FileStamp::of(&path)).is_none(),
        "a different path is its own entry"
    );
    std::fs::remove_dir_all(&dir).ok();
}
