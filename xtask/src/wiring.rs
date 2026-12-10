//! Build wiring: every `.rs` file in a crate is compiled.
//!
//! The port of `tools/check-cmake.py`. The C++ build silently skipped a source
//! that no CMakeLists named; cargo does the same with a file that no `mod`
//! declares. It sits in the tree, reads like part of the crate, and its tests
//! never run. This walks the module tree from every target root cargo would
//! build and reports the files nothing reaches.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The files cargo builds on its own, without a `mod` naming them: the
/// auto-discovered target roots of a crate, and `build.rs`.
pub fn target_roots(krate: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for name in ["src/lib.rs", "src/main.rs", "build.rs"] {
        let p = krate.join(name);
        if p.is_file() {
            roots.push(p);
        }
    }
    for dir in ["src/bin", "examples", "tests", "benches"] {
        let Ok(entries) = fs::read_dir(krate.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().is_some_and(|e| e == "rs") {
                roots.push(p);
            } else if p.is_dir() && p.join("main.rs").is_file() {
                roots.push(p.join("main.rs"));
            }
        }
    }
    roots.sort();
    roots
}

/// Every `.rs` file of a crate that a target could contain.
fn all_sources(krate: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    for dir in ["src", "examples", "tests", "benches"] {
        walk(&krate.join(dir), &mut out);
    }
    let build = krate.join("build.rs");
    if build.is_file() {
        out.insert(build);
    }
    out
}

fn walk(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.insert(p);
        }
    }
}

/// A `mod name;` found in a file: the name, its `#[path]` if it has one, and
/// the inline modules it sits inside.
#[derive(Debug, PartialEq, Eq)]
pub struct ModDecl {
    pub name: String,
    pub path_attr: Option<String>,
    pub inline: Vec<String>,
}

/// The out-of-line module declarations in one file, and every `include!`d path.
///
/// Not a Rust parser: comments, strings and char literals are skipped so a
/// `mod x;` inside them is not counted, braces are tracked so a declaration
/// inside an inline `mod a { ... }` resolves under `a/`, and anything else is
/// read as tokens. That is the whole of what module resolution looks at.
pub fn scan(source: &str) -> (Vec<ModDecl>, Vec<String>) {
    let tokens = tokenize(source);
    let mut decls = Vec::new();
    let mut includes = Vec::new();
    // Inline modules open at each depth: (name, brace depth inside it).
    let mut inline: Vec<(String, usize)> = Vec::new();
    let mut depth = 0usize;
    let mut pending_path: Option<String> = None;

    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Tok::Punct('{') => depth += 1,
            Tok::Punct('}') => {
                if inline.last().is_some_and(|(_, d)| *d == depth) {
                    inline.pop();
                }
                depth = depth.saturating_sub(1);
                pending_path = None;
            }
            Tok::Punct(';') => pending_path = None,
            Tok::Punct('#') => {
                // #[path = "..."] is the only attribute that moves a module.
                if let (
                    Some(Tok::Punct('[')),
                    Some(Tok::Ident(a)),
                    Some(Tok::Punct('=')),
                    Some(Tok::Str(s)),
                ) = (
                    tokens.get(i + 1),
                    tokens.get(i + 2),
                    tokens.get(i + 3),
                    tokens.get(i + 4),
                ) {
                    if a == "path" {
                        pending_path = Some(s.clone());
                    }
                }
            }
            Tok::Ident(kw) if kw == "mod" => {
                if let Some(Tok::Ident(name)) = tokens.get(i + 1) {
                    let name = name.strip_prefix("r#").unwrap_or(name).to_string();
                    match tokens.get(i + 2) {
                        Some(Tok::Punct(';')) => {
                            decls.push(ModDecl {
                                name,
                                path_attr: pending_path.take(),
                                inline: inline.iter().map(|(n, _)| n.clone()).collect(),
                            });
                            i += 3;
                            continue;
                        }
                        Some(Tok::Punct('{')) => {
                            // An inline module with #[path] puts its children
                            // under that path; record it as the name.
                            let dir = pending_path.take().unwrap_or(name);
                            depth += 1;
                            inline.push((dir, depth));
                            i += 3;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            Tok::Ident(kw) if kw == "include" => {
                if let (Some(Tok::Punct('!')), Some(Tok::Punct('(')), Some(Tok::Str(s))) =
                    (tokens.get(i + 1), tokens.get(i + 2), tokens.get(i + 3))
                {
                    includes.push(s.clone());
                }
            }
            _ => {}
        }
        i += 1;
    }
    (decls, includes)
}

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Punct(char),
}

fn tokenize(src: &str) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            // Block comments nest in Rust.
            let mut level = 0;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    level += 1;
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    level -= 1;
                    i += 2;
                    if level == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if ch == 'r' && matches!(c.get(i + 1), Some('"') | Some('#')) && raw_start(&c, i + 1)
        {
            let (s, next) = raw_string(&c, i + 1);
            out.push(Tok::Str(s));
            i = next;
        } else if ch == 'b' && c.get(i + 1) == Some(&'r') && raw_start(&c, i + 2) {
            let (s, next) = raw_string(&c, i + 2);
            out.push(Tok::Str(s));
            i = next;
        } else if ch == '"' || (ch == 'b' && c.get(i + 1) == Some(&'"')) {
            if ch == 'b' {
                i += 1;
            }
            i += 1;
            let mut s = String::new();
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    i += 1;
                }
                if i < c.len() {
                    s.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if ch == '\'' {
            // A char literal ('x', '\n', '\u{..}') or a lifetime ('a).
            if c.get(i + 1) == Some(&'\\') {
                // Skip the backslash and the escaped character, which may be a quote.
                i += 3;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if c.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
        } else if ch.is_alphabetic() || ch == '_' {
            let start = i;
            if ch == 'r' && c.get(i + 1) == Some(&'#') {
                i += 2;
            }
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(c[start..i].iter().collect()));
        } else if ch.is_ascii_digit() {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '.') {
                i += 1;
            }
        } else if ch.is_whitespace() {
            i += 1;
        } else {
            out.push(Tok::Punct(ch));
            i += 1;
        }
    }
    out
}

/// Whether `r` at `i - 1` starts a raw string (`r"`, `r#"`, `r##"` ...).
fn raw_start(c: &[char], mut i: usize) -> bool {
    while c.get(i) == Some(&'#') {
        i += 1;
    }
    c.get(i) == Some(&'"')
}

fn raw_string(c: &[char], mut i: usize) -> (String, usize) {
    let mut hashes = 0;
    while c.get(i) == Some(&'#') {
        hashes += 1;
        i += 1;
    }
    i += 1;
    let mut s = String::new();
    while i < c.len() {
        if c[i] == '"' && (1..=hashes).all(|k| c.get(i + k) == Some(&'#')) {
            return (s, i + 1 + hashes);
        }
        s.push(c[i]);
        i += 1;
    }
    (s, i)
}

/// Where a file's child modules live: its own directory for a crate root or
/// `mod.rs` (and a target root such as `tests/x.rs`), otherwise a directory
/// named after it.
fn child_dir(file: &Path, is_root: bool) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if is_root || name == "mod.rs" {
        dir
    } else {
        dir.join(file.file_stem().unwrap())
    }
}

/// What one declaration names, or every candidate if none exists.
fn resolve(file: &Path, is_root: bool, decl: &ModDecl) -> Result<PathBuf, Vec<PathBuf>> {
    if let Some(p) = &decl.path_attr {
        // Outside an inline module, #[path] is relative to the declaring file's
        // own directory; inside one, to the inline module's directory.
        let base = if decl.inline.is_empty() {
            file.parent().unwrap_or(Path::new("")).to_path_buf()
        } else {
            let mut b = child_dir(file, is_root);
            b.extend(&decl.inline);
            b
        };
        let target = base.join(p);
        return if target.is_file() {
            Ok(target)
        } else {
            Err(vec![target])
        };
    }
    let mut base = child_dir(file, is_root);
    base.extend(&decl.inline);
    let flat = base.join(format!("{}.rs", decl.name));
    let nested = base.join(&decl.name).join("mod.rs");
    if flat.is_file() {
        Ok(flat)
    } else if nested.is_file() {
        Ok(nested)
    } else {
        Err(vec![flat, nested])
    }
}

/// What the walk found in one crate.
#[derive(Debug, Default)]
pub struct Report {
    /// Files no target reaches.
    pub orphans: Vec<PathBuf>,
    /// `mod x;` lines naming a file that is not there (cargo would fail to
    /// build, so this only shows up when a target is cfg'd out).
    pub missing: Vec<(PathBuf, String)>,
    pub reached: usize,
}

pub fn check_crate(krate: &Path) -> Report {
    let mut reached = BTreeSet::new();
    let mut report = Report::default();
    let mut queue: Vec<(PathBuf, bool)> =
        target_roots(krate).into_iter().map(|p| (p, true)).collect();
    while let Some((file, is_root)) = queue.pop() {
        let Ok(canon) = file.canonicalize() else {
            continue;
        };
        if !reached.insert(canon) {
            continue;
        }
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        let (decls, includes) = scan(&source);
        for decl in &decls {
            match resolve(&file, is_root, decl) {
                Ok(p) => queue.push((p, false)),
                Err(_) => report.missing.push((file.clone(), decl.name.clone())),
            }
        }
        for inc in includes {
            // include!("x.rs") is relative to the including file; a generated
            // file under OUT_DIR is not in the tree and is not counted.
            if inc.contains("OUT_DIR") || inc.contains('$') {
                continue;
            }
            let p = file.parent().unwrap_or(Path::new("")).join(inc);
            if p.is_file() {
                // An included file is pasted in place: its `mod`s resolve
                // as the includer's would, which this does not model.
                if let Ok(c) = p.canonicalize() {
                    reached.insert(c);
                }
            }
        }
    }
    report.reached = reached.len();
    for file in all_sources(krate) {
        let canon = file.canonicalize().unwrap_or(file.clone());
        if !reached.contains(&canon) {
            report.orphans.push(file);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(src: &str) -> Vec<(String, Option<String>, Vec<String>)> {
        scan(src)
            .0
            .into_iter()
            .map(|d| (d.name, d.path_attr, d.inline))
            .collect()
    }

    #[test]
    fn plain_and_pub_and_cfg_declarations() {
        let src = "pub mod a;\nmod b;\n#[cfg(test)]\nmod tests;\npub(crate) mod c;";
        let got: Vec<String> = names(src).into_iter().map(|d| d.0).collect();
        assert_eq!(got, ["a", "b", "tests", "c"]);
    }

    #[test]
    fn inline_modules_are_not_files_but_their_children_are_under_them() {
        let src = "mod tests { use super::*; fn f() { if x { } } mod deep; }\nmod after;";
        assert_eq!(
            names(src),
            [
                ("deep".into(), None, vec!["tests".into()]),
                ("after".into(), None, vec![]),
            ]
        );
    }

    #[test]
    fn path_attribute_is_kept() {
        let src = "#[cfg(test)]\n#[path = \"edit_tests.rs\"]\nmod tests;\nmod other;";
        assert_eq!(
            names(src),
            [
                ("tests".into(), Some("edit_tests.rs".into()), vec![]),
                ("other".into(), None, vec![]),
            ]
        );
    }

    #[test]
    fn comments_strings_and_chars_hide_nothing_they_should_not() {
        let src = r####"
            // mod commented;
            /* mod blocked; /* nested */ mod still_blocked; */
            const S: &str = "mod in_string;";
            const R: &str = r#"mod in_raw; " still"#;
            const C: char = '{';
            const Q: char = '\'';
            fn f<'a>(x: &'a str) {}
            mod real;
        "####;
        let got: Vec<String> = names(src).into_iter().map(|d| d.0).collect();
        assert_eq!(got, ["real"]);
    }

    #[test]
    fn include_paths_are_read() {
        let (_, inc) =
            scan("include!(\"tables.rs\");\ninclude!(concat!(env!(\"OUT_DIR\"), \"/x.rs\"));");
        assert_eq!(inc, ["tables.rs"]);
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-wiring-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn a_crate_with_every_file_declared_has_no_orphans() {
        let k = tmp("ok");
        put(
            &k,
            "src/lib.rs",
            "mod a;\nmod b;\n#[path = \"b_tests.rs\"] mod t;",
        );
        put(&k, "src/a.rs", "mod inner;");
        put(&k, "src/a/inner.rs", "");
        put(&k, "src/b/mod.rs", "mod c;");
        put(&k, "src/b/c.rs", "");
        put(&k, "src/b_tests.rs", "");
        put(&k, "src/bin/tool.rs", "");
        put(&k, "tests/golden.rs", "mod common;");
        put(&k, "tests/common/mod.rs", "");
        put(&k, "examples/shell.rs", "");
        put(&k, "examples/multi/main.rs", "mod part;");
        put(&k, "examples/multi/part.rs", "");
        let r = check_crate(&k);
        assert!(r.orphans.is_empty(), "{:?}", r.orphans);
        assert!(r.missing.is_empty(), "{:?}", r.missing);
        assert_eq!(r.reached, 12);
        fs::remove_dir_all(&k).unwrap();
    }

    #[test]
    fn a_file_nothing_declares_is_reported() {
        let k = tmp("orphan");
        put(&k, "src/lib.rs", "mod a;");
        put(&k, "src/a.rs", "");
        put(&k, "src/forgotten.rs", "#[test] fn never_runs() {}");
        put(&k, "src/a/also_forgotten.rs", "");
        put(&k, "tests/common/helper.rs", "");
        let r = check_crate(&k);
        let mut got: Vec<String> = r
            .orphans
            .iter()
            .map(|p| {
                p.strip_prefix(&k)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                "src/a/also_forgotten.rs",
                "src/forgotten.rs",
                "tests/common/helper.rs"
            ]
        );
        fs::remove_dir_all(&k).unwrap();
    }

    #[test]
    fn a_declaration_without_its_file_is_reported() {
        let k = tmp("missing");
        put(&k, "src/lib.rs", "#[cfg(feature = \"x\")] mod gone;");
        let r = check_crate(&k);
        assert_eq!(r.missing.len(), 1);
        assert_eq!(r.missing[0].1, "gone");
        fs::remove_dir_all(&k).unwrap();
    }
}
