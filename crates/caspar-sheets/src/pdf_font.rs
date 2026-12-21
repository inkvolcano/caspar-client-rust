//! Fonts for run sheet text the core Helvetica fonts cannot hold (Greek,
//! Cyrillic, CJK and so on): a TrueType face of the system that has the
//! character, embedded in the PDF as a subset, as `QPdfWriter` embeds the
//! fonts fontconfig and the platform fall back to.
//!
//! Only faces with TrueType outlines (`glyf`) are used: their subset keeps
//! glyph ids (the glyphs not used are emptied), so the PDF needs no glyph
//! renumbering. A system whose only face for a character has CFF outlines
//! still prints `?` for it.

use read_fonts::tables::cmap::Cmap;
use read_fonts::types::Tag;
use read_fonts::{FileRef, FontData, FontRead, FontRef, TableProvider};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// One face from a font file.
#[derive(Debug)]
pub struct Face {
    data: Arc<Vec<u8>>,
    index: u32,
    /// `head.unitsPerEm`.
    pub units_per_em: u16,
    advances: Vec<u16>,
    /// `hhea` ascender, descender; `head` bounding box.
    pub ascent: i16,
    /// The descender (negative).
    pub descent: i16,
    /// xMin, yMin, xMax, yMax.
    pub bbox: [i16; 4],
    /// The PostScript name, or one made from the file name.
    pub name: String,
    glyphs: Mutex<HashMap<char, Option<u16>>>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2)
        .map_or(0, |s| u16::from_be_bytes([s[0], s[1]]))
}

fn i16_at(b: &[u8], at: usize) -> i16 {
    u16_at(b, at) as i16
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

impl Face {
    fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.data, self.index).ok()
    }

    /// A face of `data` with TrueType outlines, or `None`.
    pub fn load(data: Arc<Vec<u8>>, index: u32, fallback_name: &str) -> Option<Face> {
        let font = FontRef::from_index(&data, index).ok()?;
        let table = |tag: &[u8; 4]| {
            font.table_data(Tag::new(tag))
                .map(|d| d.as_bytes().to_vec())
        };
        table(b"glyf")?;
        table(b"loca")?;
        let head = table(b"head")?;
        let hhea = table(b"hhea")?;
        let hmtx = table(b"hmtx")?;
        let maxp = table(b"maxp")?;
        font.cmap().ok()?;
        let glyph_count = usize::from(u16_at(&maxp, 4));
        let metrics = usize::from(u16_at(&hhea, 34)).clamp(1, glyph_count.max(1));
        let advances = (0..glyph_count)
            .map(|g| u16_at(&hmtx, 4 * g.min(metrics - 1)))
            .collect();
        let name =
            postscript_name(table(b"name").as_deref()).unwrap_or_else(|| fallback_name.to_string());
        let face = Face {
            units_per_em: u16_at(&head, 18).max(16),
            ascent: i16_at(&hhea, 4),
            descent: i16_at(&hhea, 6),
            bbox: [
                i16_at(&head, 36),
                i16_at(&head, 38),
                i16_at(&head, 40),
                i16_at(&head, 42),
            ],
            advances,
            name: sanitize(&name),
            glyphs: Mutex::new(HashMap::new()),
            data,
            index,
        };
        Some(face)
    }

    /// The glyph for `c`, if the face has one.
    pub fn glyph(&self, c: char) -> Option<u16> {
        if let Some(g) = self.glyphs.lock().unwrap().get(&c) {
            return *g;
        }
        let g = self
            .font()
            .and_then(|f| f.cmap().ok())
            .and_then(|cmap| cmap.map_codepoint(c))
            .and_then(|g| u16::try_from(g.to_u32()).ok())
            .filter(|&g| g != 0);
        self.glyphs.lock().unwrap().insert(c, g);
        g
    }

    /// The advance of `glyph` in 1000ths of the font size.
    pub fn width(&self, glyph: u16) -> f64 {
        let advance = self.advances.get(usize::from(glyph)).copied().unwrap_or(0);
        f64::from(advance) * 1000.0 / f64::from(self.units_per_em)
    }

    /// A TrueType font of this face holding only `used` (and the glyphs
    /// they are built from, and glyph 0); every glyph keeps its id.
    pub fn subset(&self, used: &BTreeSet<u16>) -> Vec<u8> {
        let Some(font) = self.font() else {
            return Vec::new();
        };
        let table = |tag: &[u8; 4]| {
            font.table_data(Tag::new(tag))
                .map(|d| d.as_bytes().to_vec())
        };
        let (Some(glyf), Some(loca), Some(head)) = (table(b"glyf"), table(b"loca"), table(b"head"))
        else {
            return Vec::new();
        };
        let long = i16_at(&head, 50) != 0;
        let count = self.advances.len();
        let offset = |g: usize| -> usize {
            if long {
                u32_at(&loca, 4 * g) as usize
            } else {
                usize::from(u16_at(&loca, 2 * g)) * 2
            }
        };
        let glyph_bytes = |g: usize| -> &[u8] {
            let (start, end) = (offset(g), offset(g + 1));
            glyf.get(start..end.max(start)).unwrap_or(&[])
        };
        // Glyph 0 and the used glyphs, then what composites are built from.
        let mut keep: BTreeSet<usize> = used.iter().map(|&g| usize::from(g)).collect();
        keep.insert(0);
        let mut todo: Vec<usize> = keep.iter().copied().collect();
        while let Some(g) = todo.pop() {
            for part in components(glyph_bytes(g)) {
                if usize::from(part) < count && keep.insert(usize::from(part)) {
                    todo.push(usize::from(part));
                }
            }
        }
        let mut new_glyf = Vec::new();
        let mut new_loca = Vec::with_capacity(4 * (count + 1));
        for g in 0..count {
            new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
            if keep.contains(&g) {
                new_glyf.extend_from_slice(glyph_bytes(g));
                while new_glyf.len() % 4 != 0 {
                    new_glyf.push(0);
                }
            }
        }
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let mut new_head = head.clone();
        // Long offsets now; the whole-file checksum is not kept.
        if new_head.len() >= 54 {
            new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
            new_head[8..12].copy_from_slice(&0u32.to_be_bytes());
        }
        // The tables a PDF reader needs from an embedded TrueType font.
        let mut tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
        tables.insert(*b"glyf", new_glyf);
        tables.insert(*b"loca", new_loca);
        tables.insert(*b"head", new_head);
        for tag in [b"hhea", b"hmtx", b"maxp", b"cvt ", b"fpgm", b"prep"] {
            if let Some(data) = table(tag) {
                tables.insert(*tag, data);
            }
        }
        sfnt(&tables)
    }
}

/// The glyphs a composite glyph is built from.
fn components(glyph: &[u8]) -> Vec<u16> {
    let mut parts = Vec::new();
    if glyph.len() < 10 || i16_at(glyph, 0) >= 0 {
        return parts;
    }
    let mut at = 10;
    loop {
        if at + 4 > glyph.len() {
            break;
        }
        let flags = u16_at(glyph, at);
        parts.push(u16_at(glyph, at + 2));
        at += 4;
        at += if flags & 0x0001 != 0 { 4 } else { 2 };
        if flags & 0x0008 != 0 {
            at += 2;
        } else if flags & 0x0040 != 0 {
            at += 4;
        } else if flags & 0x0080 != 0 {
            at += 8;
        }
        if flags & 0x0020 == 0 {
            break;
        }
    }
    parts
}

/// An sfnt file from its tables, in tag order.
fn sfnt(tables: &BTreeMap<[u8; 4], Vec<u8>>) -> Vec<u8> {
    let n = tables.len() as u16;
    let mut power = 1u16;
    let mut log = 0u16;
    while power * 2 <= n {
        power *= 2;
        log += 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(&(power * 16).to_be_bytes());
    out.extend_from_slice(&log.to_be_bytes());
    out.extend_from_slice(&(n * 16 - power * 16).to_be_bytes());
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in tables {
        let mut padded = data.clone();
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        let checksum = padded.chunks(4).fold(0u32, |sum, w| {
            sum.wrapping_add(u32::from_be_bytes([w[0], w[1], w[2], w[3]]))
        });
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += padded.len();
        body.extend_from_slice(&padded);
    }
    out.extend_from_slice(&body);
    out
}

/// nameID 6 from a `name` table: Mac Roman or UTF-16BE records.
fn postscript_name(name: Option<&[u8]>) -> Option<String> {
    let name = name?;
    let count = usize::from(u16_at(name, 2));
    let storage = usize::from(u16_at(name, 4));
    for i in 0..count {
        let r = 6 + 12 * i;
        let (platform, id) = (u16_at(name, r), u16_at(name, r + 6));
        if id != 6 {
            continue;
        }
        let (len, off) = (
            usize::from(u16_at(name, r + 8)),
            usize::from(u16_at(name, r + 10)),
        );
        let bytes = name.get(storage + off..storage + off + len)?;
        let text = if platform == 1 {
            bytes.iter().map(|&b| char::from(b)).collect()
        } else {
            let units: Vec<u16> = bytes.chunks(2).map(|c| u16_at(c, 0)).collect();
            String::from_utf16_lossy(&units)
        };
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

/// A PDF name's characters: printable ASCII but delimiters.
fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| c.is_ascii_graphic() && !"()<>[]{}/%#".contains(*c))
        .collect();
    if s.is_empty() {
        "Font".into()
    } else {
        s
    }
}

/// The fonts searched for characters Helvetica lacks, the first face with
/// the character winning: preferred files first, then every font file of
/// the system's font folders.
///
/// A file is only read whole, and kept, once its `cmap` (read on its own,
/// a few KB) shows it has a character asked for; the others cost a few
/// small reads per search and nothing after it. So a character no font has
/// neither loads the system's fonts into memory nor takes long.
#[derive(Debug, Default)]
pub struct Fallbacks {
    files: Vec<PathBuf>,
    /// The faces of the files read whole, by their place in `files`.
    faces: BTreeMap<usize, Vec<Arc<Face>>>,
    /// Each character's answer, so files are searched once per character.
    found: HashMap<char, Option<(Arc<Face>, u16)>>,
}

impl Fallbacks {
    /// Searches `files` in order.
    pub fn new(files: Vec<PathBuf>) -> Self {
        Fallbacks {
            files,
            faces: BTreeMap::new(),
            found: HashMap::new(),
        }
    }

    /// The face to draw `c` with, and its glyph: from the first file, in
    /// order, that has it, whatever was asked before.
    pub fn find(&mut self, c: char) -> Option<(Arc<Face>, u16)> {
        if (c as u32) < 0x20 {
            return None;
        }
        if let Some(answer) = self.found.get(&c) {
            return answer.clone();
        }
        let answer = self.search(c);
        self.found.insert(c, answer.clone());
        answer
    }

    fn search(&mut self, c: char) -> Option<(Arc<Face>, u16)> {
        for i in 0..self.files.len() {
            if !self.faces.contains_key(&i) {
                if !file_has(&self.files[i], c) {
                    continue;
                }
                self.faces.insert(i, load_file(&self.files[i]));
            }
            for face in &self.faces[&i] {
                if let Some(g) = face.glyph(c) {
                    return Some((face.clone(), g));
                }
            }
        }
        None
    }

    /// How many faces are held in memory.
    #[cfg(test)]
    pub fn loaded_faces(&self) -> usize {
        self.faces.values().map(Vec::len).sum()
    }
}

/// Whether a face of the font file at `path` with TrueType outlines maps
/// `c`, reading only the table directories and `cmap`s.
fn file_has(path: &Path, c: char) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut read_at = |at: u64, len: usize| -> Option<Vec<u8>> {
        let mut buf = vec![0; len];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut buf).ok()?;
        Some(buf)
    };
    let Some(header) = read_at(0, 12) else {
        return false;
    };
    let offsets: Vec<u64> = if &header[0..4] == b"ttcf" {
        let count = u32_at(&header, 8).min(256) as usize;
        match read_at(12, 4 * count) {
            Some(b) => (0..count).map(|i| u64::from(u32_at(&b, 4 * i))).collect(),
            None => return false,
        }
    } else {
        vec![0]
    };
    for offset in offsets {
        let Some(head) = read_at(offset, 12) else {
            continue;
        };
        let tables = usize::from(u16_at(&head, 4)).min(512);
        let Some(dir) = read_at(offset + 12, 16 * tables) else {
            continue;
        };
        let find = |tag: &[u8; 4]| {
            (0..tables)
                .map(|t| &dir[16 * t..16 * t + 16])
                .find(|r| &r[0..4] == tag)
                .map(|r| (u64::from(u32_at(r, 8)), u32_at(r, 12) as usize))
        };
        let (Some(_), Some((at, len))) = (find(b"glyf"), find(b"cmap")) else {
            continue;
        };
        if len > 16 << 20 {
            continue;
        }
        let Some(bytes) = read_at(at, len) else {
            continue;
        };
        let has = Cmap::read(FontData::new(&bytes))
            .ok()
            .and_then(|cmap| cmap.map_codepoint(c))
            .is_some_and(|g| g.to_u32() != 0);
        if has {
            return true;
        }
    }
    false
}

/// Every face with TrueType outlines in a font file (one, or a collection).
pub fn load_file(path: &Path) -> Vec<Arc<Face>> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let data = Arc::new(bytes);
    let count = match FileRef::new(&data) {
        Ok(FileRef::Collection(c)) => c.len(),
        Ok(FileRef::Font(_)) => 1,
        Err(_) => 0,
    };
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (0..count)
        .filter_map(|i| Face::load(data.clone(), i, &stem).map(Arc::new))
        .collect()
}

/// The font files a run sheet falls back to on this system: the faces the
/// platform's own text fallback prefers for CJK first, then every TrueType
/// file under its font folders.
pub fn system_font_files() -> Vec<PathBuf> {
    let (dirs, preferred): (Vec<PathBuf>, &[&str]) = if cfg!(windows) {
        let root =
            std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let mut dirs = vec![root.join("Fonts")];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
        }
        (
            dirs,
            &[
                "segoeui.ttf",
                "arial.ttf",
                "msyh.ttc",
                "YuGothR.ttc",
                "malgun.ttf",
                "msjh.ttc",
                "simsun.ttc",
                "seguisym.ttf",
            ],
        )
    } else if cfg!(target_os = "macos") {
        let mut dirs = vec![
            PathBuf::from("/System/Library/Fonts"),
            PathBuf::from("/System/Library/Fonts/Supplemental"),
            PathBuf::from("/Library/Fonts"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
        (
            dirs,
            &[
                "Arial Unicode.ttf",
                "PingFang.ttc",
                "AppleSDGothicNeo.ttc",
                "STHeiti Medium.ttc",
            ],
        )
    } else {
        let mut dirs = vec![
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(&home).join(".local/share/fonts"));
            dirs.push(PathBuf::from(home).join(".fonts"));
        }
        (
            dirs,
            &[
                "NotoSans-Regular.ttf",
                "DejaVuSans.ttf",
                "DroidSansFallbackFull.ttf",
                "DroidSansFallback.ttf",
                "wqy-zenhei.ttc",
                "wqy-microhei.ttc",
                "NotoSansSymbols2-Regular.ttf",
            ],
        )
    };
    let mut files = Vec::new();
    for dir in &dirs {
        collect_fonts(dir, &mut files, 0);
    }
    files.sort();
    // The preferred files first, in their order.
    let rank = |p: &PathBuf| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        preferred
            .iter()
            .position(|w| w.to_lowercase() == name)
            .unwrap_or(preferred.len())
    };
    files.sort_by_key(rank);
    files
}

fn collect_fonts(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fonts(&path, out, depth + 1);
        } else if path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .is_some_and(|e| e == "ttf" || e == "ttc")
        {
            out.push(path);
        }
    }
}

/// The process's fallback fonts: the system's.
pub fn fallbacks() -> &'static Mutex<Fallbacks> {
    static FALLBACKS: OnceLock<Mutex<Fallbacks>> = OnceLock::new();
    FALLBACKS.get_or_init(|| {
        #[allow(unused_mut)]
        let mut files = system_font_files();
        // Tests find Greek and Cyrillic in the bundled Open Sans first, so
        // they do not depend on the machine's fonts.
        #[cfg(test)]
        files.insert(0, tests::open_sans());
        Mutex::new(Fallbacks::new(files))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Open Sans, which the window bundles: TrueType outlines, Greek and
    /// Cyrillic.
    pub(crate) fn open_sans() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../caspar-ui/assets/fonts/OpenSans-Regular.ttf")
    }

    #[test]
    fn a_face_is_found_for_what_it_has_and_subset() {
        let mut f = Fallbacks::new(vec![open_sans()]);
        let (face, omega) = f.find('Ω').expect("Open Sans has Omega");
        assert_eq!(face.name, "OpenSans");
        assert!(face.width(omega) > 0.0);
        assert!(f.find('\u{4e2d}').is_none(), "no CJK in Open Sans");
        let used: BTreeSet<u16> = [omega].into();
        let subset = face.subset(&used);
        // A font read-fonts can open, with the glyph kept and others gone.
        let font = FontRef::new(&subset).expect("a font");
        assert_eq!(font.cmap().ok().map(|_| ()), None, "no cmap in the subset");
        let loca = font.table_data(Tag::new(b"loca")).unwrap();
        let at = |g: usize| u32_at(loca.as_bytes(), 4 * g);
        assert!(
            at(usize::from(omega) + 1) > at(usize::from(omega)),
            "Omega kept"
        );
        let other = face.glyph('Ж').unwrap();
        assert_eq!(
            at(usize::from(other) + 1),
            at(usize::from(other)),
            "Zhe emptied"
        );
        let full = std::fs::read(open_sans()).unwrap();
        assert!(
            subset.len() < full.len() / 2,
            "{} of {}",
            subset.len(),
            full.len()
        );
    }

    #[test]
    fn a_character_no_font_has_reads_no_font_whole() {
        let mut files = vec![open_sans()];
        files.extend(system_font_files());
        let count = files.len();
        // The first open of a file is the disk's and the virus scanner's time
        // (3.8 s for 148 files on a Windows runner), not this code's.
        assert!(Fallbacks::new(files.clone()).find('\u{10FFFD}').is_none());
        let mut f = Fallbacks::new(files);
        let started = std::time::Instant::now();
        assert!(f.find('\u{10FFFD}').is_none());
        assert!(f.find('\u{10FFFD}').is_none(), "remembered");
        assert_eq!(
            f.loaded_faces(),
            0,
            "no file kept for a miss ({count} files)"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{:?} for {count} files",
            started.elapsed()
        );
        // A hit keeps only the file that has it.
        assert!(f.find('Ω').is_some());
        assert_eq!(f.loaded_faces(), 1);
    }
}
