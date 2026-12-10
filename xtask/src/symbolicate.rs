//! `cargo xtask symbolicate`: where a release build crashed, by function and
//! line, from a crash report.
//!
//! The cross-platform port of the original's `tools/read-crash-dump.ps1`
//! (and of `caspar-log`'s `read-crash-dump`, which still drives cdb on
//! Windows). It reads
//!
//! - a log (`Client_<day>.log`), whose panics and unhandled exceptions carry
//!   a frames block, `module+offset` per frame, written by
//!   `caspar_log::frames`;
//! - a Windows crash dump (`casparcg-client.exe.<pid>.dmp`);
//! - or a bug report folder (Help > Collect a Bug Report, unzipped), which
//!   holds both,
//!
//! and looks each frame of the client up in the symbols of the build that
//! crashed: the release's symbols asset, fetched with `gh` once into a cache
//! folder, or a file or folder given with `--symbols` (a dry run's
//! artifact, a local build). See docs/crash-reports.md.
//!
//! The lookup is done by whichever tool is installed: llvm-symbolizer
//! (every platform), addr2line (Linux symbols), atos (macOS symbols, on a
//! Mac), cdb (Windows symbols, on Windows).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::minidump;

const USAGE: &str = "\
usage: cargo xtask symbolicate <log | .dmp | bug report folder> [options]

  --symbols <path>    the build's symbols: a .debug file, a .dSYM, a .pdb with
                      the .exe beside it, a folder holding them, or the release
                      asset (.tar.xz, .zip) itself. Default: fetched from the
                      release with gh.
  --release <tag>     v2.3.1-322: the build that crashed. Default: what the
                      log's frames block says. Needed for a dump on its own.
  --platform <name>   linux-x86_64, macos-aarch64, macos-x86_64 or
                      windows-x86_64. Default: what the log says; windows for
                      a dump.
  --repo <owner/name> where the release is (repeatable). Default:
                      inkvolcano/caspar-client-rust, then
                      inkvolcano/casparcg-builds.";

/// The repositories releases are published to, in the order they are asked
/// (as `CASPAR_UPDATE_SOURCE` in the release workflows).
pub const DEFAULT_REPOS: [&str; 2] = [
    "inkvolcano/caspar-client-rust",
    "inkvolcano/casparcg-builds",
];

/// The start of a frames block's header (`caspar_log::frames::HEADER`).
pub const HEADER: &str = "frames for cargo xtask symbolicate";

/// The names the client's executable has had: the packages' and cargo's.
const CLIENT_EXES: [&str; 4] = [
    "casparcg-client.exe",
    "caspar-client.exe",
    "casparcg-client",
    "caspar-client",
];

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    report: PathBuf,
    symbols: Option<PathBuf>,
    release: Option<String>,
    platform: Option<String>,
    repos: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut report = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--symbols" => o.symbols = Some(PathBuf::from(value()?)),
            "--release" => {
                let v = value()?;
                o.release = Some(if v.starts_with('v') {
                    v
                } else {
                    format!("v{v}")
                })
            }
            "--platform" => o.platform = Some(value()?),
            "--repo" => o.repos.push(value()?),
            "-h" | "--help" => return Err(USAGE.into()),
            a if a.starts_with('-') => return Err(format!("unknown option {a}\n{USAGE}")),
            a if report.is_none() => report = Some(PathBuf::from(a)),
            a => return Err(format!("one report at a time ({a})\n{USAGE}")),
        }
    }
    o.report = report.ok_or(USAGE)?;
    if o.repos.is_empty() {
        o.repos = DEFAULT_REPOS.iter().map(|s| s.to_string()).collect();
    }
    Ok(o)
}

// ---- reports --------------------------------------------------------------

/// Where a frame was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// `module+0x1234`.
    Module { name: String, offset: u64 },
    /// Outside every module the process had loaded.
    Address(u64),
}

/// A frame of a crash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Its number in the report, innermost 0.
    pub index: usize,
    /// Where it was.
    pub location: Location,
}

/// A crash as a log reports it: one frames block and the entry it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    /// The entry's first line (`[...] [F] thread 'main' panicked at ...`).
    pub title: String,
    /// `v2.3.1-322`.
    pub release: String,
    /// `linux-x86_64`.
    pub platform: String,
    /// The client's module name in the frames.
    pub exe: String,
    /// The frames, innermost first.
    pub frames: Vec<Frame>,
}

/// `(release v2.3.1-322, linux-x86_64, exe casparcg-client):`, the rest of
/// a header line, as (release, platform, exe).
fn parse_header(rest: &str) -> Option<(String, String, String)> {
    let inner = rest.trim().strip_prefix('(')?.strip_suffix("):")?;
    let mut parts = inner.splitn(3, ", ");
    let release = parts.next()?.strip_prefix("release ")?.to_string();
    let platform = parts.next()?.to_string();
    let exe = parts.next()?.strip_prefix("exe ")?.to_string();
    Some((release, platform, exe))
}

fn parse_hex(s: &str) -> Option<u64> {
    u64::from_str_radix(s.strip_prefix("0x")?, 16).ok()
}

/// `  #3 casparcg-client+0x1f`, or `  #3 0x7f3a2c1fe640`.
fn parse_frame(line: &str) -> Option<Frame> {
    let rest = line.trim_start().strip_prefix('#')?;
    let (index, place) = rest.split_once(' ')?;
    let index = index.parse().ok()?;
    let place = place.trim();
    let location = match place.rsplit_once("+0x") {
        Some((name, offset)) if !name.is_empty() => Location::Module {
            name: name.to_string(),
            offset: u64::from_str_radix(offset, 16).ok()?,
        },
        _ => Location::Address(parse_hex(place)?),
    };
    Some(Frame { index, location })
}

/// Every frames block in a log, with the entry it belongs to.
pub fn parse_log(text: &str) -> Vec<Crash> {
    let mut crashes = Vec::new();
    let mut title = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with('[') {
            title = line.to_string();
        }
        let Some(at) = line.find(HEADER) else {
            continue;
        };
        let Some((release, platform, exe)) = parse_header(&line[at + HEADER.len()..]) else {
            continue;
        };
        let mut frames = Vec::new();
        while let Some(frame) = lines.peek().and_then(|l| parse_frame(l)) {
            frames.push(frame);
            lines.next();
        }
        crashes.push(Crash {
            title: title.clone(),
            release,
            platform,
            exe,
            frames,
        });
    }
    crashes
}

// ---- symbols --------------------------------------------------------------

/// The object format a platform's symbols are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Linux: the `.debug` file split from the executable.
    Elf,
    /// macOS: the DWARF file in a `.dSYM`.
    MachO,
    /// Windows: the `.exe` with its `.pdb` beside it.
    Pe,
}

/// The object format of `platform`'s symbols.
pub fn kind_of(platform: &str) -> Option<Kind> {
    match platform.split('-').next()? {
        "linux" => Some(Kind::Elf),
        "macos" => Some(Kind::MachO),
        "windows" => Some(Kind::Pe),
        _ => None,
    }
}

/// The release assets that hold `platform`'s symbols for `tag`, as the
/// release workflows name them (packaging/README.md). None of them is ever
/// taken for a client by the updater (`asset_for` skips "symbols").
pub fn symbol_assets(tag: &str, platform: &str) -> Vec<String> {
    let arch = platform.split_once('-').map_or("", |(_, a)| a);
    let arch = if arch == "aarch64" { "arm64" } else { arch };
    match kind_of(platform) {
        Some(Kind::Pe) => vec![
            format!("casparcg-client-{tag}-symbols.zip"),
            format!("casparcg-client-{tag}-windows.zip"),
        ],
        Some(Kind::Elf) => vec![format!("casparcg-client-{tag}-linux-{arch}-symbols.tar.xz")],
        Some(Kind::MachO) => vec![format!("casparcg-client-{tag}-macos-{arch}-symbols.tar.xz")],
        None => Vec::new(),
    }
}

/// Symbols ready to read: the file the tools are given, and how addresses
/// in it are counted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbols {
    /// What they are.
    pub kind: Kind,
    /// The `.debug` file, the DWARF file in the `.dSYM`, or the `.exe`.
    pub object: PathBuf,
    /// The address the object is linked at: 0 for a position-independent
    /// ELF, `__TEXT`'s vmaddr in Mach-O, `ImageBase` in a PE (where
    /// llvm-symbolizer is given offsets instead).
    pub base: u64,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        out.push(path.clone());
        if path.is_dir() {
            walk(&path, out);
        }
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_archive(path: &Path) -> bool {
    let name = name_of(path);
    [".zip", ".tar.xz", ".tar.gz", ".tgz", ".tar"]
        .iter()
        .any(|e| name.ends_with(e))
}

/// Unpacks an archive into `into`: tar reads all of them on Windows and
/// macOS (bsdtar), unzip the zips on Linux.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let ok = |c: &mut Command| c.status().is_ok_and(|s| s.success());
    let done = if name_of(archive).ends_with(".zip") {
        ok(Command::new("unzip")
            .arg("-oq")
            .arg(archive)
            .arg("-d")
            .arg(into))
            || ok(Command::new("tar")
                .arg("-xf")
                .arg(archive)
                .arg("-C")
                .arg(into))
    } else {
        ok(Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(into))
    };
    if done {
        Ok(())
    } else {
        Err(format!("could not unpack {}", archive.display()))
    }
}

/// The symbols of `kind` in `path`: a symbols file, an executable, a
/// `.dSYM`, a folder holding one, or an archive of one (unpacked beside
/// itself, into `<archive>.d`).
pub fn find_symbols(path: &Path, kind: Kind) -> Result<Symbols, String> {
    if path.is_file() && is_archive(path) {
        let into = PathBuf::from(format!("{}.d", path.display()));
        if !into.exists() {
            unpack(path, &into)?;
        }
        return find_symbols(&into, kind);
    }
    let mut files = vec![path.to_path_buf()];
    if path.is_dir() {
        walk(path, &mut files);
    }
    // Archives inside a folder (a fetched release, a downloaded artifact)
    // are unpacked beside themselves, then looked through with the rest.
    if path.is_dir() {
        let mut unpacked = false;
        for archive in files.iter().filter(|p| p.is_file() && is_archive(p)) {
            let into = PathBuf::from(format!("{}.d", archive.display()));
            if !into.exists() {
                unpack(archive, &into)?;
                unpacked = true;
            }
        }
        if unpacked {
            files = vec![path.to_path_buf()];
            walk(path, &mut files);
        }
    }
    let object = match kind {
        Kind::Elf => files
            .iter()
            .find(|p| p.is_file() && name_of(p).ends_with(".debug"))
            .or_else(|| {
                // An unstripped executable: the client's, or the one given.
                files
                    .iter()
                    .find(|p| {
                        p.is_file() && CLIENT_EXES[2..].contains(&name_of(p).as_str()) && is_elf(p)
                    })
                    .or_else(|| (path.is_file() && is_elf(path)).then_some(&files[0]))
            })
            .cloned(),
        Kind::MachO => files
            .iter()
            .filter(|p| p.is_dir() && name_of(p).ends_with(".dsym"))
            .find_map(|d| {
                let dwarf = d.join("Contents/Resources/DWARF");
                let mut inside = Vec::new();
                walk(&dwarf, &mut inside);
                inside.into_iter().find(|p| p.is_file())
            })
            .or_else(|| {
                // A DWARF file given on its own.
                (path.is_file() && read_macho_text_vmaddr(path).is_some())
                    .then(|| path.to_path_buf())
            }),
        Kind::Pe => {
            // The client's .exe; failing that (a test build), the only one.
            let exes: Vec<&PathBuf> = files
                .iter()
                .filter(|p| p.is_file() && name_of(p).ends_with(".exe"))
                .collect();
            let exe = exes
                .iter()
                .find(|p| CLIENT_EXES[..2].contains(&name_of(p).as_str()))
                .or((exes.len() == 1).then(|| &exes[0]))
                .map(|p| p.to_path_buf());
            let pdb = files
                .iter()
                .find(|p| p.is_file() && name_of(p).ends_with(".pdb"))
                .cloned();
            match (exe, pdb) {
                (Some(exe), Some(pdb)) => {
                    // The tools look for the .pdb beside the .exe.
                    let beside = exe.with_file_name(pdb.file_name().expect("a file"));
                    if !beside.exists() {
                        fs::copy(&pdb, &beside)
                            .map_err(|e| format!("{}: {e}", beside.display()))?;
                    }
                    Some(exe)
                }
                (None, Some(_)) => {
                    return Err(format!(
                        "{} has the .pdb but not the .exe it belongs to; the tools need both \
                         (the release's -windows.zip holds the .exe)",
                        path.display()
                    ))
                }
                _ => None,
            }
        }
    };
    let object = object.ok_or_else(|| {
        format!(
            "no {} symbols in {}",
            match kind {
                Kind::Elf => "Linux (.debug)",
                Kind::MachO => "macOS (.dSYM)",
                Kind::Pe => "Windows (.exe and .pdb)",
            },
            path.display()
        )
    })?;
    let data = fs::read(&object).map_err(|e| format!("{}: {e}", object.display()))?;
    let base = match kind {
        Kind::Elf => elf_base(&data).unwrap_or(0),
        Kind::MachO => macho_text_vmaddr(&data).unwrap_or(0x1_0000_0000),
        Kind::Pe => pe_image_base(&data).unwrap_or(0x1_4000_0000),
    };
    Ok(Symbols { kind, object, base })
}

fn is_elf(path: &Path) -> bool {
    fs::read(path).is_ok_and(|d| d.starts_with(b"\x7fELF"))
}

fn le_u16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}
fn le_u32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}
fn le_u64(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// The lowest `PT_LOAD` address of a 64-bit ELF: 0 for a position-independent
/// executable, which is what Rust builds on Linux.
pub fn elf_base(d: &[u8]) -> Option<u64> {
    if !d.starts_with(b"\x7fELF") || d.get(4) != Some(&2) {
        return None;
    }
    let phoff = le_u64(d, 0x20)? as usize;
    let phentsize = le_u16(d, 0x36)? as usize;
    let phnum = le_u16(d, 0x38)? as usize;
    (0..phnum)
        .filter_map(|i| {
            let at = phoff + i * phentsize;
            (le_u32(d, at)? == 1)
                .then(|| le_u64(d, at + 0x10))
                .flatten()
        })
        .min()
        .map(|v| v & !0xfff)
}

/// `__TEXT`'s vmaddr in a 64-bit Mach-O (a dSYM's DWARF file has the same
/// load commands as the executable).
pub fn macho_text_vmaddr(d: &[u8]) -> Option<u64> {
    if le_u32(d, 0)? != 0xfeed_facf {
        return None;
    }
    let ncmds = le_u32(d, 16)? as usize;
    let mut at = 32;
    for _ in 0..ncmds {
        let cmd = le_u32(d, at)?;
        let size = le_u32(d, at + 4)? as usize;
        if cmd == 0x19 && d.get(at + 8..at + 14)? == b"__TEXT" && d.get(at + 14) == Some(&0) {
            return le_u64(d, at + 24);
        }
        if size == 0 {
            return None;
        }
        at += size;
    }
    None
}

fn read_macho_text_vmaddr(path: &Path) -> Option<u64> {
    macho_text_vmaddr(&fs::read(path).ok()?)
}

/// `ImageBase` of a PE32+ executable.
pub fn pe_image_base(d: &[u8]) -> Option<u64> {
    if d.get(..2)? != b"MZ" {
        return None;
    }
    let pe = le_u32(d, 0x3c)? as usize;
    if d.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let optional = pe + 24;
    match le_u16(d, optional)? {
        0x20b => le_u64(d, optional + 24),
        0x10b => le_u32(d, optional + 28).map(u64::from),
        _ => None,
    }
}

/// The symbols of `release` on `platform`: from the cache, or fetched from
/// the first of `repos` that has them.
fn fetch(release: &str, platform: &str, repos: &[String]) -> Result<PathBuf, String> {
    let assets = symbol_assets(release, platform);
    if assets.is_empty() {
        return Err(format!("no symbols are published for platform {platform}"));
    }
    let cache = std::env::temp_dir()
        .join("casparcg-symbols")
        .join(release)
        .join(platform);
    if assets.iter().all(|a| cache.join(a).exists()) {
        return Ok(cache);
    }
    fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    for repo in repos {
        println!("  fetching {} from {repo}...", assets.join(", "));
        let mut gh = Command::new("gh");
        gh.args([
            "release",
            "download",
            release,
            "--repo",
            repo,
            "--clobber",
            "--dir",
        ])
        .arg(&cache);
        for a in &assets {
            gh.args(["--pattern", a]);
        }
        match gh.status() {
            Ok(s) if s.success() && assets.iter().all(|a| cache.join(a).exists()) => {
                return Ok(cache)
            }
            Ok(_) => {}
            Err(e) => {
                return Err(format!(
                    "gh did not run ({e}). Download {} from the release {release} and pass it with --symbols.",
                    assets.join(" and ")
                ))
            }
        }
    }
    Err(format!(
        "{} is not in the release {release} of {}. Releases before this tool carry only the \
         Windows symbols; a dry run's are in its workflow run's artifacts. Pass them with --symbols.",
        assets.join(" and "),
        repos.join(" or ")
    ))
}

// ---- looking addresses up -------------------------------------------------

/// What one address resolved to: one entry per function, the innermost
/// (inlined) first, each as (function, `file:line`).
pub type Resolved = Vec<(String, String)>;

fn which(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(std::env::var_os)
        {
            dirs.push(PathBuf::from(&base).join("LLVM\\bin"));
            dirs.push(PathBuf::from(&base).join("Windows Kits\\10\\Debuggers\\x64"));
        }
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// The output of `addr2line -a -f -i` and `llvm-symbolizer --output-style=GNU
/// -a -f -i`: for each address a `0x...` line, then function and `file:line`
/// pairs, innermost first.
pub fn parse_gnu(output: &str) -> Vec<Resolved> {
    let mut all: Vec<Resolved> = Vec::new();
    let mut lines = output.lines();
    let mut pending: Option<String> = None;
    for line in lines.by_ref() {
        let line = line.trim_end();
        if parse_hex(line).is_some() && pending.is_none() {
            all.push(Vec::new());
            continue;
        }
        match pending.take() {
            None => pending = Some(line.to_string()),
            Some(function) => {
                if let Some(current) = all.last_mut() {
                    let unknown = function == "??" && line.starts_with("??");
                    if !unknown {
                        // addr2line ends the line with " (discriminator 3)".
                        let place = line.split(" (discriminator").next().unwrap_or(line);
                        current.push((function, shorten(place)));
                    }
                }
            }
        }
    }
    all
}

/// One line of `atos -i`: `function (in module) (file.rs:12)`.
pub fn parse_atos_line(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with("0x") {
        return None;
    }
    let function = line.split(" (in ").next().unwrap_or(line).to_string();
    let place = line
        .rsplit_once(" (")
        .map(|(_, p)| p.trim_end_matches(')'))
        .filter(|p| p.contains(':'))
        .unwrap_or("")
        .to_string();
    Some((function, place))
}

/// A source path as short as it reads well: the workspace's from `crates/`,
/// the standard library's from `library/`, a dependency's from its
/// `name-version/`.
pub fn shorten(place: &str) -> String {
    let p = place.replace('\\', "/");
    if let Some(at) = p.find("/crates/") {
        return p[at + 1..].to_string();
    }
    if let Some(at) = p.find("/library/") {
        if p.contains("/rustc/") {
            return p[at + 1..].to_string();
        }
    }
    if let Some(at) = p.find("/registry/src/") {
        let rest = &p[at + "/registry/src/".len()..];
        if let Some((_, inner)) = rest.split_once('/') {
            return inner.to_string();
        }
    }
    p
}

/// Looks `offsets` (return addresses, as offsets into the client) up in
/// `symbols`. Each is looked up one byte back, inside the call.
pub fn resolve(symbols: &Symbols, offsets: &[u64]) -> Result<(String, Vec<Resolved>), String> {
    let addresses: Vec<String> = offsets
        .iter()
        .map(|o| format!("0x{:x}", symbols.base + o.saturating_sub(1)))
        .collect();
    let relative: Vec<String> = offsets
        .iter()
        .map(|o| format!("0x{:x}", o.saturating_sub(1)))
        .collect();
    let run = |tool: &Path, args: &[String]| -> Option<String> {
        let out = Command::new(tool).args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let object = symbols.object.display().to_string();
    let gnu = |extra: &[&str], addresses: &[String]| -> Vec<String> {
        let mut args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        args.extend(addresses.iter().cloned());
        args
    };

    if symbols.kind == Kind::MachO && cfg!(target_os = "macos") {
        if let Some(atos) = which("atos") {
            let mut all = Vec::new();
            for a in &addresses {
                let base = format!("0x{:x}", symbols.base);
                let out = run(
                    &atos,
                    &[
                        "-o".into(),
                        object.clone(),
                        "-l".into(),
                        base,
                        "-i".into(),
                        a.clone(),
                    ],
                )
                .unwrap_or_default();
                all.push(
                    out.lines()
                        .filter_map(parse_atos_line)
                        .filter(|(f, _)| !f.starts_with("0x"))
                        .map(|(f, p)| (f, shorten(&p)))
                        .collect(),
                );
            }
            return Ok(("atos".into(), all));
        }
    }
    if let Some(tool) = which("llvm-symbolizer") {
        let obj = format!("--obj={object}");
        let mut extra = vec![obj.as_str(), "--output-style=GNU", "-a", "-f", "-C", "-i"];
        let list = if symbols.kind == Kind::Pe {
            extra.push("--relative-address");
            &relative
        } else {
            &addresses
        };
        if let Some(out) = run(&tool, &gnu(&extra, list)) {
            return Ok(("llvm-symbolizer".into(), parse_gnu(&out)));
        }
    }
    if symbols.kind != Kind::Pe {
        let tools: &[&str] = if symbols.kind == Kind::Elf {
            &["llvm-addr2line", "addr2line"]
        } else {
            &["llvm-addr2line"]
        };
        for name in tools {
            if let Some(tool) = which(name) {
                let extra = ["-e", object.as_str(), "-a", "-f", "-C", "-i"];
                if let Some(out) = run(&tool, &gnu(&extra, &addresses)) {
                    return Ok((name.to_string(), parse_gnu(&out)));
                }
            }
        }
    }
    if symbols.kind == Kind::Pe {
        if let Some(cdb) = which("cdb") {
            return Ok(("cdb".into(), resolve_cdb(&cdb, symbols, &addresses)?));
        }
    }
    Err(match symbols.kind {
        Kind::Elf => "no llvm-symbolizer or addr2line found (install LLVM or binutils)".into(),
        Kind::MachO => "no atos (on a Mac) or llvm-symbolizer found (install LLVM)".into(),
        Kind::Pe => "no llvm-symbolizer (any OS) or cdb (Windows) found: install LLVM, or \
                     Debugging Tools for Windows from the Windows SDK"
            .into(),
    })
}

/// cdb opens an executable as if it were a dump (`-z`) and `ln` names the
/// nearest symbol to each address, with its line under `.lines`.
fn resolve_cdb(
    cdb: &Path,
    symbols: &Symbols,
    addresses: &[String],
) -> Result<Vec<Resolved>, String> {
    let dir = symbols.object.parent().unwrap_or(Path::new("."));
    let mut script = String::from(".lines -e; ");
    for a in addresses {
        let _ = write!(script, ".echo ====; ln {a}; ");
    }
    script.push('q');
    let out = Command::new(cdb)
        .arg("-z")
        .arg(&symbols.object)
        .arg("-y")
        .arg(dir)
        .args(["-c", &script])
        .output()
        .map_err(|e| format!("cdb did not run: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut all: Vec<Resolved> = Vec::new();
    let mut started = false;
    for line in text.lines() {
        if line.trim() == "====" {
            all.push(Vec::new());
            started = true;
            continue;
        }
        let line = line.trim();
        if !started
            || line.is_empty()
            || line.starts_with("Exact matches")
            || line.starts_with("quit")
        {
            continue;
        }
        // `[file.rs @ 12] (00000001`40001234)   module!function+0x12   |  ...`
        if let Some(current) = all.last_mut() {
            if current.is_empty() && line.contains('!') {
                let (place, rest) = match line.strip_prefix('[').and_then(|l| l.split_once(']')) {
                    Some((p, r)) => (shorten(&p.replace(" @ ", ":")), r),
                    None => (String::new(), line),
                };
                let function = rest
                    .split_whitespace()
                    .find(|w| w.contains('!'))
                    .unwrap_or(rest)
                    .to_string();
                current.push((function, place));
            }
        }
    }
    Ok(all)
}

// ---- printing --------------------------------------------------------------

fn print_frame(out: &mut String, index: usize, place: &str, resolved: Option<&Resolved>) {
    match resolved.filter(|r| !r.is_empty()) {
        Some(r) => {
            for (i, (function, at)) in r.iter().enumerate() {
                let lead = if i == 0 {
                    format!("  #{index:<3}")
                } else {
                    "        inlined into".to_string()
                };
                let at = if at.is_empty() || at.starts_with("??") {
                    String::new()
                } else {
                    format!("\n{:12}at {at}", "")
                };
                let _ = writeln!(out, "{lead} {function}{at}");
            }
        }
        None => {
            let _ = writeln!(out, "  #{index:<3} {place}");
        }
    }
}

/// The crash with every frame of the client looked up.
pub fn render(crash: &Crash, symbols: &Symbols) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}", crash.title);
    let _ = writeln!(
        out,
        "  release {}, {}, symbols {}",
        crash.release,
        crash.platform,
        symbols.object.display()
    );
    let client: Vec<(usize, u64)> = crash
        .frames
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match &f.location {
            Location::Module { name, offset } if *name == crash.exe => Some((i, *offset)),
            _ => None,
        })
        .collect();
    let offsets: Vec<u64> = client.iter().map(|(_, o)| *o).collect();
    let resolved = match resolve(symbols, &offsets) {
        Ok((tool, r)) => {
            let _ = writeln!(out, "  (looked up with {tool})");
            r
        }
        Err(e) => {
            let _ = writeln!(out, "  ! {e}");
            Vec::new()
        }
    };
    for (i, frame) in crash.frames.iter().enumerate() {
        let place = match &frame.location {
            Location::Module { name, offset } => format!("{name}+0x{offset:x}"),
            Location::Address(a) => format!("0x{a:x}"),
        };
        let r = client
            .iter()
            .position(|(at, _)| *at == i)
            .and_then(|k| resolved.get(k));
        print_frame(&mut out, frame.index, &place, r);
    }
    out
}

// ---- the command -----------------------------------------------------------

fn symbols_for(o: &Options, release: &str, platform: &str) -> Result<Symbols, String> {
    let kind = kind_of(platform).ok_or_else(|| format!("unknown platform {platform}"))?;
    let path = match &o.symbols {
        Some(p) => p.clone(),
        None => fetch(release, platform, &o.repos)?,
    };
    find_symbols(&path, kind)
}

fn is_dump(path: &Path) -> bool {
    name_of(path).ends_with(".dmp")
}

fn is_log(path: &Path) -> bool {
    name_of(path).ends_with(".log")
}

/// Symbolicates one dump: the cdb stack walk where cdb is (as
/// read-crash-dump does), else the exception and a scan of the faulting
/// thread's stack.
fn dump_report(o: &Options, path: &Path, release: Option<&str>) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dump = minidump::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = format!("{}\n", path.display());
    let release = release.ok_or(
        "which build wrote this dump? Pass --release v2.3.1-<build> (the build in the title bar)",
    )?;
    let platform = o.platform.as_deref().unwrap_or("windows-x86_64");
    let symbols = symbols_for(o, release, platform)?;
    let client = dump
        .modules
        .iter()
        .find(|m| CLIENT_EXES.contains(&m.name.to_lowercase().as_str()))
        .or(dump.modules.first())
        .ok_or("the dump lists no modules")?;

    if cfg!(windows) {
        if let Some(cdb) = which("cdb") {
            let _ = writeln!(
                out,
                "  release {release}, cdb with {}",
                symbols.object.display()
            );
            let dir = symbols.object.parent().unwrap_or(Path::new("."));
            // .ecxr: the thread and registers at the crash, not the thread
            // that wrote the dump. kn 30: its 30 nearest frames, numbered.
            let run = Command::new(cdb)
                .arg("-z")
                .arg(path)
                .arg("-y")
                .arg(format!("{};srv*", dir.display()))
                .arg("-i")
                .arg(dir)
                .args(["-c", ".lines -e; .ecxr; kn 30; q"])
                .output()
                .map_err(|e| format!("cdb did not run: {e}"))?;
            for line in String::from_utf8_lossy(&run.stdout).lines() {
                let noise = [
                    "NatVis",
                    "***",
                    "Symbol search",
                    "Executable search",
                    "Microsoft (R)",
                    "Copyright",
                ];
                if !noise.iter().any(|n| line.starts_with(n)) {
                    let _ = writeln!(out, "{line}");
                }
            }
            return Ok(out);
        }
    }

    let Some(exception) = &dump.exception else {
        let _ = writeln!(
            out,
            "  no exception in this dump: the client wrote it for a panic. The log of that day \
             has the panic with its frames; symbolicate the log."
        );
        return Ok(out);
    };
    let _ = writeln!(
        out,
        "  exception 0x{:08X} on thread {}, release {release}, symbols {}",
        exception.code,
        exception.thread,
        symbols.object.display()
    );
    let mut offsets = Vec::new();
    if client.contains(exception.address) {
        offsets.push(exception.address - client.base + 1);
    }
    let stack = dump.stacks.iter().find(|s| s.thread == exception.thread);
    let scanned: Vec<u64> = stack
        .map(|s| minidump::scan(s, exception.rsp, client, 400))
        .unwrap_or_default()
        .into_iter()
        .map(|a| a - client.base)
        .collect();
    offsets.extend(&scanned);
    let (tool, resolved) = resolve(&symbols, &offsets)?;
    let _ = writeln!(out, "  (looked up with {tool})");
    if !client.contains(exception.address) {
        let place = dump
            .modules
            .iter()
            .find(|m| m.contains(exception.address))
            .map_or(format!("0x{:x}", exception.address), |m| {
                format!("{}+0x{:x}", m.name, exception.address - m.base)
            });
        let _ = writeln!(out, "  the fault is outside the client, in {place}");
    }
    let _ = writeln!(
        out,
        "  frames found by scanning the stack: return addresses into {}, so an older call can \
         show up among them",
        client.name
    );
    let mut shown = 0;
    for (i, offset) in offsets.iter().enumerate() {
        let r = resolved.get(i).filter(|r| !r.is_empty());
        if r.is_none() && i > 0 {
            continue; // a data pointer into the module, not code
        }
        print_frame(&mut out, shown, &format!("{}+0x{offset:x}", client.name), r);
        shown += 1;
        if shown >= 40 {
            break;
        }
    }
    Ok(out)
}

/// `cargo xtask symbolicate ...`.
pub fn run(args: &[String]) -> ExitCode {
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut files = vec![o.report.clone()];
    if o.report.is_dir() {
        files.clear();
        walk(&o.report, &mut files);
    } else if !o.report.exists() {
        eprintln!("  ! no {}", o.report.display());
        return ExitCode::FAILURE;
    }
    let logs: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.is_file() && !is_dump(p))
        .collect();
    let dumps: Vec<&PathBuf> = files.iter().filter(|p| p.is_file() && is_dump(p)).collect();

    let mut crashes = Vec::new();
    for log in logs.iter().filter(|p| !o.report.is_dir() || is_log(p)) {
        let Ok(bytes) = fs::read(log) else { continue };
        crashes.extend(parse_log(&String::from_utf8_lossy(&bytes)));
    }
    let mut failed = false;
    if crashes.is_empty() && dumps.is_empty() {
        eprintln!(
            "  ! no crash with frames in {} (a log from build 322 or later, or a .dmp)",
            o.report.display()
        );
        return ExitCode::FAILURE;
    }
    for crash in &mut crashes {
        if let Some(r) = &o.release {
            crash.release = r.clone();
        }
        if let Some(p) = &o.platform {
            crash.platform = p.clone();
        }
        match symbols_for(&o, &crash.release, &crash.platform) {
            Ok(symbols) => println!("{}", render(crash, &symbols)),
            Err(e) => {
                println!("{}\n  ! {e}\n", crash.title);
                failed = true;
            }
        }
    }
    // A dump's build: --release, or the one the logs beside it name.
    let release = o.release.clone().or_else(|| {
        crashes
            .iter()
            .map(|c| c.release.clone())
            .find(|r| r != "unknown")
    });
    for dump in dumps {
        match dump_report(&o, dump, release.as_deref()) {
            Ok(text) => println!("{text}"),
            Err(e) => {
                println!("{}\n  ! {e}\n", dump.display());
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[2026-12-10 07:30:15.038] [7fe39d9fe6c0] [I] started
[2026-12-10 07:30:15.040] [7fe39d9fe6c0] [F] thread 'main' panicked at crates/caspar-ui/src/app.rs:12:5:
index out of bounds
stack backtrace:
   0: <unknown>
frames for cargo xtask symbolicate (release v2.3.1-322, linux-x86_64, exe casparcg-client):
  #0 casparcg-client+0x4a1f3c
  #1 libc.so.6+0x29d8f
  #2 0x7f3a2c1fe640
[2026-12-10 07:30:16.000] [7fe39d9fe6c0] [I] after
";

    #[test]
    fn reads_the_frames_block_of_a_log() {
        let crashes = parse_log(LOG);
        assert_eq!(crashes.len(), 1);
        let c = &crashes[0];
        assert!(
            c.title.contains("[F] thread 'main' panicked"),
            "{}",
            c.title
        );
        assert_eq!(
            (c.release.as_str(), c.platform.as_str(), c.exe.as_str()),
            ("v2.3.1-322", "linux-x86_64", "casparcg-client")
        );
        assert_eq!(
            c.frames,
            vec![
                Frame {
                    index: 0,
                    location: Location::Module {
                        name: "casparcg-client".into(),
                        offset: 0x4a1f3c
                    }
                },
                Frame {
                    index: 1,
                    location: Location::Module {
                        name: "libc.so.6".into(),
                        offset: 0x29d8f
                    }
                },
                Frame {
                    index: 2,
                    location: Location::Address(0x7f3a2c1fe640)
                },
            ]
        );
    }

    #[test]
    fn a_windows_exception_line_carries_its_block() {
        let log = "[2026-12-10 07:30:15.040] [1a2c] [F] Unhandled exception 0xC0000005 at 0x7ff6 (casparcg-client.exe+0x1234); crash dump written to C:\\x.dmp\n\
                   frames for cargo xtask symbolicate (release v2.3.1-322, windows-x86_64, exe casparcg-client.exe):\n  #0 casparcg-client.exe+0x1235\n";
        let c = &parse_log(log)[0];
        assert_eq!(c.platform, "windows-x86_64");
        assert_eq!(c.frames.len(), 1);
        assert!(c.title.contains("Unhandled exception"));
    }

    #[test]
    fn asset_names_match_the_release_workflows() {
        assert_eq!(
            symbol_assets("v2.3.1-322", "windows-x86_64"),
            vec![
                "casparcg-client-v2.3.1-322-symbols.zip",
                "casparcg-client-v2.3.1-322-windows.zip"
            ]
        );
        assert_eq!(
            symbol_assets("v2.3.1-322", "linux-x86_64"),
            vec!["casparcg-client-v2.3.1-322-linux-x86_64-symbols.tar.xz"]
        );
        assert_eq!(
            symbol_assets("v2.3.1-322", "macos-aarch64"),
            vec!["casparcg-client-v2.3.1-322-macos-arm64-symbols.tar.xz"]
        );
        assert!(symbol_assets("v2.3.1-322", "plan9-x").is_empty());
    }

    /// The asset names the release workflows and packaging/symbols.sh write.
    #[test]
    fn the_workflows_write_these_names() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let script = fs::read_to_string(root.join("packaging/symbols.sh")).unwrap();
        assert!(script.contains("casparcg-client-$TAG-$PLATFORM-symbols.tar.xz"));
        let windows = fs::read_to_string(root.join("packaging/windows/package.ps1")).unwrap();
        assert!(windows.contains("\"casparcg-client-$tag-symbols.zip\""));
    }

    #[test]
    fn options() {
        let o = parse_args(&["x.log".into(), "--release".into(), "2.3.1-322".into()]).unwrap();
        assert_eq!(o.report, PathBuf::from("x.log"));
        assert_eq!(o.release.as_deref(), Some("v2.3.1-322"));
        assert_eq!(o.repos, DEFAULT_REPOS.map(String::from).to_vec());
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["a".into(), "b".into()]).is_err());
        assert!(parse_args(&["a".into(), "--what".into()]).is_err());
    }

    #[test]
    fn gnu_output() {
        let out = "0x00000000004a1f3b\ninner\n/home/runner/work/r/r/crates/caspar-ui/src/app.rs:12\nouter\n/rustc/abc123/library/core/src/ops.rs:250 (discriminator 3)\n0x0000000000000001\n??\n??:0\n";
        assert_eq!(
            parse_gnu(out),
            vec![
                vec![
                    (
                        "inner".to_string(),
                        "crates/caspar-ui/src/app.rs:12".to_string()
                    ),
                    (
                        "outer".to_string(),
                        "library/core/src/ops.rs:250".to_string()
                    ),
                ],
                vec![],
            ]
        );
    }

    #[test]
    fn atos_output() {
        assert_eq!(
            parse_atos_line("caspar_ui::app::draw (in caspar-client) (app.rs:12)"),
            Some(("caspar_ui::app::draw".into(), "app.rs:12".into()))
        );
        assert_eq!(
            parse_atos_line("main (in caspar-client) + 12"),
            Some(("main".into(), "".into()))
        );
        assert_eq!(parse_atos_line("0x100001234"), None);
    }

    #[test]
    fn short_paths() {
        assert_eq!(
            shorten("/Users/runner/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/egui-0.38.0/src/ui.rs:10"),
            "egui-0.38.0/src/ui.rs:10"
        );
        assert_eq!(
            shorten("D:\\a\\r\\r\\crates\\caspar-log\\src\\frames.rs:3"),
            "crates/caspar-log/src/frames.rs:3"
        );
        assert_eq!(shorten("src/main.rs:1"), "src/main.rs:1");
    }

    #[test]
    fn object_bases() {
        // The xtask binary itself is an ELF on Linux, a Mach-O on macOS and a
        // PE on Windows.
        let me = fs::read(std::env::current_exe().unwrap()).unwrap();
        if cfg!(target_os = "linux") {
            assert_eq!(elf_base(&me), Some(0), "a position-independent executable");
        }
        if cfg!(target_os = "macos") {
            assert_eq!(macho_text_vmaddr(&me), Some(0x1_0000_0000));
        }
        if cfg!(windows) {
            assert!(pe_image_base(&me).is_some());
        }
        assert_eq!(elf_base(b"MZ"), None);
        assert_eq!(macho_text_vmaddr(b"\x7fELF"), None);
        assert_eq!(pe_image_base(b"\x7fELF"), None);
    }

    /// The real thing, on this machine: the test binary's own frames, as
    /// caspar-log writes them, looked up in the test binary.
    #[test]
    #[inline(never)]
    fn resolves_its_own_frames() {
        let exe = std::env::current_exe().unwrap();
        let kind = if cfg!(target_os = "linux") {
            Kind::Elf
        } else if cfg!(target_os = "macos") {
            return; // the test binary's DWARF stays in the object files
        } else {
            return; // checked by the symbols workflow, on a real build
        };
        let symbols = Symbols {
            kind,
            base: elf_base(&fs::read(&exe).unwrap()).unwrap(),
            object: exe,
        };
        let offset = resolves_its_own_frames as fn() as usize as u64 - this_base();
        match resolve(&symbols, &[offset + 1]) {
            Ok((_, r)) => {
                let (function, place) = &r[0][0];
                assert!(function.contains("resolves_its_own_frames"), "{function}");
                assert!(place.contains("symbolicate.rs"), "{place}");
            }
            Err(e) => eprintln!("skipped: {e}"),
        }
    }

    /// Where this test binary is loaded (std only: from /proc/self/maps).
    fn this_base() -> u64 {
        let maps = fs::read_to_string("/proc/self/maps").unwrap();
        let exe = std::env::current_exe().unwrap();
        let line = maps
            .lines()
            .find(|l| l.ends_with(&*exe.to_string_lossy()))
            .unwrap();
        u64::from_str_radix(line.split('-').next().unwrap(), 16).unwrap()
    }

    #[test]
    fn a_dump_is_scanned_without_a_debugger() {
        if cfg!(windows) {
            return; // cdb may be there and take over
        }
        let dir = std::env::temp_dir().join(format!("symbolicate-dump-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let base = 0x1_4000_0000;
        let dump = dir.join("casparcg-client.exe.1.dmp");
        fs::write(
            &dump,
            minidump::tests::build("casparcg-client.exe", base, base + 0x10, &[base + 0x20]),
        )
        .unwrap();
        let o = Options {
            report: dump.clone(),
            symbols: Some(dir.join("nothing-here")),
            ..Options::default()
        };
        // No --release: it says what it needs.
        let e = dump_report(&o, &dump, None).unwrap_err();
        assert!(e.contains("--release"), "{e}");
        // No symbols: it says which.
        let e = dump_report(&o, &dump, Some("v2.3.1-322")).unwrap_err();
        assert!(e.contains("Windows (.exe and .pdb)"), "{e}");
        let _ = fs::remove_dir_all(&dir);
    }
}
