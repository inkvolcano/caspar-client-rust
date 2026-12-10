//! The dialog's pictures as Qt 6.4.2 finds them.
//!
//! The tool and push buttons, and the Computer place, use Qt's built-in
//! style images (`qtbase/src/widgets/styles/images`, copied to
//! `assets/qt-file-dialog`; the oracle shows the buttons' icons are those
//! files byte for byte). Folders and files take the icon theme's `folder`
//! and `text-x-generic` (`QFileIconProvider`, via the style's `SP_DirIcon` /
//! `SP_FileIcon`), falling back to the built-in `dirclosed`/`file` images
//! when the desktop names no icon theme (Qt's generic theme). Disabled
//! icons are made as `QCommonStyle::generatedIconPixmap` makes them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// An RGBA picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Unpremultiplied RGBA bytes.
    pub rgba: Vec<u8>,
}

/// Qt's built-in images.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
    /// `SP_ArrowBack` (`left`).
    Back,
    /// `SP_ArrowForward` (`right`).
    Forward,
    /// `SP_FileDialogToParent` (`up`).
    Up,
    /// `SP_FileDialogNewFolder` (`newdirectory`).
    NewFolder,
    /// `SP_FileDialogListView` (`viewlist`).
    ListView,
    /// `SP_FileDialogDetailedView` (`viewdetailed`).
    DetailView,
    /// `SP_DialogOpenButton`.
    Open,
    /// `SP_DialogSaveButton`.
    Save,
    /// `SP_DialogCancelButton`.
    Cancel,
    /// `SP_ComputerIcon`.
    Computer,
    /// `SP_DirIcon` without an icon theme.
    Folder,
    /// `SP_FileIcon` without an icon theme.
    File,
}

macro_rules! png {
    ($name:literal) => {
        (
            include_bytes!(concat!("../../assets/qt-file-dialog/", $name, "-16.png")).as_slice(),
            include_bytes!(concat!("../../assets/qt-file-dialog/", $name, "-32.png")).as_slice(),
        )
    };
}

impl Builtin {
    /// The icon-theme name Qt asks for first (`QCommonStyle::standardIcon`
    /// with a theme, as dumped by oracle/file_dialog); the built-in image
    /// shows when the theme has none Qt can read.
    pub fn theme_name(self) -> &'static str {
        match self {
            Builtin::Back => "go-previous",
            Builtin::Forward => "go-next",
            Builtin::Up => "go-up",
            Builtin::NewFolder => "folder-new",
            Builtin::ListView => "view-list-icons",
            Builtin::DetailView => "view-list-details",
            Builtin::Open => "folder-open",
            Builtin::Save => "document-save",
            Builtin::Cancel => "dialog-cancel",
            Builtin::Computer => "computer",
            Builtin::Folder => "folder",
            Builtin::File => "text-x-generic",
        }
    }

    fn files(self) -> (&'static [u8], &'static [u8]) {
        match self {
            Builtin::Back => png!("left"),
            Builtin::Forward => png!("right"),
            Builtin::Up => png!("up"),
            Builtin::NewFolder => png!("newdirectory"),
            Builtin::ListView => png!("viewlist"),
            Builtin::DetailView => png!("viewdetailed"),
            Builtin::Open => png!("standardbutton-open"),
            Builtin::Save => png!("standardbutton-save"),
            Builtin::Cancel => png!("standardbutton-cancel"),
            Builtin::Computer => png!("computer"),
            Builtin::Folder => png!("dirclosed"),
            Builtin::File => png!("file"),
        }
    }

    /// The picture for `px` device pixels: the 16 px file up to 16, the 32 px
    /// one above, scaled to `px` as `QIcon` scales a pixmap that does not fit.
    pub fn picture(self, px: usize) -> Picture {
        let (small, large) = self.files();
        let source = decode(if px <= 16 { small } else { large }).unwrap_or_else(|| blank(px));
        if source.width == px {
            source
        } else {
            scale(&source, px)
        }
    }
}

fn blank(px: usize) -> Picture {
    Picture {
        width: px,
        height: px,
        rgba: vec![0; px * px * 4],
    }
}

/// Decodes a PNG.
pub fn decode(png: &[u8]) -> Option<Picture> {
    let image = image::load_from_memory(png).ok()?.to_rgba8();
    Some(Picture {
        width: image.width() as usize,
        height: image.height() as usize,
        rgba: image.into_raw(),
    })
}

/// Smooth scaling to `px` square (area average down, bilinear up).
pub fn scale(source: &Picture, px: usize) -> Picture {
    let image = image::RgbaImage::from_raw(
        source.width as u32,
        source.height as u32,
        source.rgba.clone(),
    )
    .expect("picture size");
    let out = image::imageops::resize(
        &image,
        px as u32,
        px as u32,
        image::imageops::FilterType::Triangle,
    );
    Picture {
        width: px,
        height: px,
        rgba: out.into_raw(),
    }
}

/// `QCommonStyle::generatedIconPixmap(QIcon::Disabled, ...)` against the
/// palette's disabled Window colour.
pub fn disabled(source: &Picture, window: [u8; 3]) -> Picture {
    let [red, green, blue] = window.map(i32::from);
    let mut reds = [0u8; 256];
    let mut greens = [0u8; 256];
    let mut blues = [0u8; 256];
    for i in 0..128 {
        reds[i] = ((red * ((i as i32) << 1)) >> 8) as u8;
        greens[i] = ((green * ((i as i32) << 1)) >> 8) as u8;
        blues[i] = ((blue * ((i as i32) << 1)) >> 8) as u8;
        reds[i + 128] = (red + ((i as i32) << 1)).min(255) as u8;
        greens[i + 128] = (green + ((i as i32) << 1)).min(255) as u8;
        blues[i + 128] = (blue + ((i as i32) << 1)).min(255) as u8;
    }
    let mut intensity = (77 * red + 150 * green + 28 * blue) / 255;
    let factor = 191;
    if (red - factor > green && red - factor > blue)
        || (green - factor > red && green - factor > blue)
        || (blue - factor > red && blue - factor > green)
    {
        intensity = (intensity + 91).min(255);
    } else if intensity <= 128 {
        intensity -= 51;
    }
    let mut rgba = source.rgba.clone();
    for pixel in rgba.chunks_exact_mut(4) {
        // qGray.
        let gray =
            (i32::from(pixel[0]) * 11 + i32::from(pixel[1]) * 16 + i32::from(pixel[2]) * 5) / 32;
        let ci = (gray / 3 + (130 - intensity / 3)).clamp(0, 255) as usize;
        pixel[0] = reds[ci];
        pixel[1] = greens[ci];
        pixel[2] = blues[ci];
    }
    Picture {
        rgba,
        ..source.clone()
    }
}

/// The icon theme Qt uses: on KDE `QKdeTheme` reads `[Icons] Theme` from
/// kdeglobals (breeze when unset); Qt's generic theme has none to look in.
pub fn icon_theme(desktop: &str) -> Option<String> {
    if !desktop.split(':').any(|d| d == "KDE") {
        return None;
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(d) => dirs.push(PathBuf::from(d)),
        None => {
            if let Some(home) = std::env::var_os("HOME") {
                dirs.push(PathBuf::from(home).join(".config"));
            }
        }
    }
    let config_dirs = std::env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into());
    dirs.extend(
        config_dirs
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    let theme = dirs.iter().find_map(|dir| {
        let text = std::fs::read_to_string(dir.join("kdeglobals")).ok()?;
        ini_value(&text, "Icons", "Theme")
    });
    Some(theme.unwrap_or_else(|| "breeze".into()))
}

fn ini_value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_group = name == group;
        } else if in_group {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// One `index.theme` directory.
#[derive(Clone, Debug)]
struct ThemeDir {
    path: String,
    size: u32,
    scale: u32,
    kind: DirKind,
    min: u32,
    max: u32,
    threshold: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirKind {
    Fixed,
    Scalable,
    Threshold,
}

impl ThemeDir {
    /// The freedesktop spec's DirectoryMatchesSize.
    fn matches(&self, size: u32, scale: u32) -> bool {
        if self.scale != scale {
            return false;
        }
        match self.kind {
            DirKind::Fixed => self.size == size,
            DirKind::Scalable => (self.min..=self.max).contains(&size),
            DirKind::Threshold => self.size.abs_diff(size) <= self.threshold,
        }
    }

    /// DirectorySizeDistance.
    fn distance(&self, size: u32, scale: u32) -> u32 {
        let want = size * scale;
        match self.kind {
            DirKind::Fixed => (self.size * self.scale).abs_diff(want),
            DirKind::Scalable => {
                if want < self.min * self.scale {
                    self.min * self.scale - want
                } else {
                    want.saturating_sub(self.max * self.scale)
                }
            }
            DirKind::Threshold => {
                if want < (self.size - self.threshold.min(self.size)) * self.scale {
                    self.min * self.scale - want.min(self.min * self.scale)
                } else if want > (self.size + self.threshold) * self.scale {
                    want - self.max * self.scale
                } else {
                    0
                }
            }
        }
    }
}

/// An icon theme read from its `index.theme` files.
struct Theme {
    bases: Vec<PathBuf>,
    dirs: Vec<ThemeDir>,
    inherits: Vec<String>,
}

/// Looks icons up by name in an icon theme and its parents, as
/// `QIcon::fromTheme` does.
pub struct IconLookup {
    search: Vec<PathBuf>,
    themes: HashMap<String, Option<Theme>>,
    theme: Option<String>,
    /// Qt reads `.svg` theme icons only with its SVG icon engine plugin
    /// (`QIconLoader::m_supportsSvg`); without it Breeze, all SVG, gives
    /// nothing and Qt's own pictures show.
    svg: bool,
}

/// Whether Qt 6 would find its SVG icon engine (`iconengines/libqsvgicon.so`,
/// package libqt6svg6 on Debian and Ubuntu) on its library paths:
/// `QT_PLUGIN_PATH`, then the distribution's Qt 6 plugin folder.
pub fn qt_has_svg_icon_engine() -> bool {
    let mut dirs: Vec<PathBuf> = std::env::var("QT_PLUGIN_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    let multiarch = match std::env::consts::ARCH {
        "x86_64" => "x86_64-linux-gnu",
        "aarch64" => "aarch64-linux-gnu",
        "arm" => "arm-linux-gnueabihf",
        other => other,
    };
    dirs.push(PathBuf::from(format!("/usr/lib/{multiarch}/qt6/plugins")));
    dirs.push(PathBuf::from("/usr/lib/qt6/plugins"));
    dirs.push(PathBuf::from("/usr/lib64/qt6/plugins"));
    dirs.iter()
        .any(|d| d.join("iconengines/libqsvgicon.so").is_file())
}

impl IconLookup {
    /// A lookup in `theme` (None: nothing is found).
    pub fn new(theme: Option<String>) -> IconLookup {
        let mut search = Vec::new();
        if let Some(home) = std::env::var_os("HOME") {
            search.push(PathBuf::from(&home).join(".icons"));
        }
        match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            Some(d) => search.push(PathBuf::from(d).join("icons")),
            None => {
                if let Some(home) = std::env::var_os("HOME") {
                    search.push(PathBuf::from(home).join(".local/share/icons"));
                }
            }
        }
        let data = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        search.extend(data.split(':').map(|d| Path::new(d).join("icons")));
        search.push(PathBuf::from("/usr/share/pixmaps"));
        IconLookup {
            search,
            themes: HashMap::new(),
            theme,
            svg: qt_has_svg_icon_engine(),
        }
    }

    fn load(&mut self, name: &str) -> Option<&Theme> {
        if !self.themes.contains_key(name) {
            let bases: Vec<PathBuf> = self
                .search
                .iter()
                .map(|s| s.join(name))
                .filter(|p| p.is_dir())
                .collect();
            let index = bases
                .iter()
                .find_map(|b| std::fs::read_to_string(b.join("index.theme")).ok());
            let theme = index.map(|text| parse_index(&text, bases));
            self.themes.insert(name.to_string(), theme);
        }
        self.themes.get(name).and_then(Option::as_ref)
    }

    /// The icon file for `name` at `size` x `scale`.
    pub fn find(&mut self, name: &str, size: u32, scale: u32) -> Option<PathBuf> {
        let start = self.theme.clone()?;
        let mut queue = vec![start];
        let mut seen = Vec::new();
        let svg = self.svg;
        while let Some(theme_name) = queue.first().cloned() {
            queue.remove(0);
            if seen.contains(&theme_name) {
                continue;
            }
            seen.push(theme_name.clone());
            let Some(theme) = self.load(&theme_name) else {
                continue;
            };
            if let Some(found) = lookup_in(theme, name, size, scale, svg) {
                return Some(found);
            }
            queue.extend(theme.inherits.clone());
            if queue.is_empty() && !seen.iter().any(|s| s == "hicolor") {
                queue.push("hicolor".into());
            }
        }
        None
    }

    /// The picture of a theme icon at `px` device pixels.
    pub fn picture(&mut self, name: &str, size: u32, scale: u32) -> Option<Picture> {
        let file = self.find(name, size, scale)?;
        render(&file, (size * scale) as usize)
    }
}

fn parse_index(text: &str, bases: Vec<PathBuf>) -> Theme {
    let directories = ini_value(text, "Icon Theme", "Directories").unwrap_or_default();
    let scaled = ini_value(text, "Icon Theme", "ScaledDirectories").unwrap_or_default();
    let inherits = ini_value(text, "Icon Theme", "Inherits")
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let dirs = directories
        .split(',')
        .chain(scaled.split(','))
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| {
            let get = |key: &str| ini_value(text, d, key);
            let size = get("Size").and_then(|v| v.parse().ok()).unwrap_or(0);
            ThemeDir {
                path: d.to_string(),
                size,
                scale: get("Scale").and_then(|v| v.parse().ok()).unwrap_or(1),
                kind: match get("Type").as_deref() {
                    Some("Fixed") => DirKind::Fixed,
                    Some("Scalable") => DirKind::Scalable,
                    _ => DirKind::Threshold,
                },
                min: get("MinSize").and_then(|v| v.parse().ok()).unwrap_or(size),
                max: get("MaxSize").and_then(|v| v.parse().ok()).unwrap_or(size),
                threshold: get("Threshold").and_then(|v| v.parse().ok()).unwrap_or(2),
            }
        })
        .collect();
    Theme {
        bases,
        dirs,
        inherits,
    }
}

fn lookup_in(theme: &Theme, name: &str, size: u32, scale: u32, svg: bool) -> Option<PathBuf> {
    const EXTENSIONS: [&str; 3] = ["png", "svg", "xpm"];
    let file_in = |dir: &ThemeDir| {
        theme.bases.iter().find_map(|base| {
            EXTENSIONS
                .iter()
                .filter(|ext| svg || **ext != "svg")
                .map(|ext| base.join(&dir.path).join(format!("{name}.{ext}")))
                .find(|p| p.is_file())
        })
    };
    if let Some(found) = theme
        .dirs
        .iter()
        .filter(|d| d.matches(size, scale))
        .find_map(file_in)
    {
        return Some(found);
    }
    theme
        .dirs
        .iter()
        .filter_map(|d| file_in(d).map(|f| (d.distance(size, scale), f)))
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, f)| f)
}

/// Draws an icon file at `px` square.
fn render(file: &Path, px: usize) -> Option<Picture> {
    let bytes = std::fs::read(file).ok()?;
    let is_svg = file.extension().is_some_and(|e| e == "svg");
    if !is_svg {
        let picture = decode(&bytes)?;
        return Some(if picture.width == px {
            picture
        } else {
            scale(&picture, px)
        });
    }
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px as u32, px as u32)?;
    let size = tree.size();
    let transform = resvg::tiny_skia::Transform::from_scale(
        px as f32 / size.width(),
        px as f32 / size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // tiny-skia is premultiplied.
    let mut rgba = pixmap.take();
    for pixel in rgba.chunks_exact_mut(4) {
        let a = u32::from(pixel[3]);
        if a > 0 && a < 255 {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(Picture {
        width: px,
        height: px,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_images_decode_at_both_sizes() {
        for b in [
            Builtin::Back,
            Builtin::Forward,
            Builtin::Up,
            Builtin::NewFolder,
            Builtin::ListView,
            Builtin::DetailView,
            Builtin::Open,
            Builtin::Save,
            Builtin::Cancel,
            Builtin::Computer,
            Builtin::Folder,
            Builtin::File,
        ] {
            assert_eq!(b.picture(16).width, 16, "{b:?}");
            assert_eq!(b.picture(32).width, 32, "{b:?}");
            assert_eq!(b.picture(20).width, 20, "{b:?}");
        }
    }

    #[test]
    fn disabled_keeps_alpha_and_greys() {
        let p = Builtin::Open.picture(16);
        let d = disabled(&p, [239, 239, 239]);
        for (a, b) in p.rgba.chunks(4).zip(d.rgba.chunks(4)) {
            assert_eq!(a[3], b[3]);
        }
        // A light window makes the warm folder a light grey.
        let mid = &d.rgba[(8 * 16 + 6) * 4..(8 * 16 + 6) * 4 + 3];
        assert!(mid.iter().all(|c| *c > 150), "{mid:?}");
    }

    #[test]
    fn kde_theme_from_kdeglobals() {
        assert_eq!(icon_theme("GNOME"), None);
        assert_eq!(
            ini_value("[Icons]\nTheme=Papirus\n", "Icons", "Theme").as_deref(),
            Some("Papirus")
        );
    }

    #[test]
    fn theme_dirs_follow_the_spec() {
        let theme = parse_index(
            "[Icon Theme]\nDirectories=places/16,places/32,places/scalable\n[places/16]\nSize=16\nType=Fixed\n[places/32]\nSize=32\nType=Fixed\n[places/scalable]\nSize=48\nMinSize=8\nMaxSize=512\nType=Scalable\n",
            Vec::new(),
        );
        assert!(theme.dirs[0].matches(16, 1));
        assert!(!theme.dirs[1].matches(16, 1));
        assert!(theme.dirs[2].matches(16, 1));
        assert_eq!(theme.dirs[1].distance(16, 1), 16);
    }

    #[test]
    fn svg_icons_only_with_qts_svg_engine() {
        let base = std::env::temp_dir().join(format!("caspar-qtfd-icons-{}", std::process::id()));
        std::fs::create_dir_all(base.join("places/16")).unwrap();
        std::fs::write(base.join("places/16/folder.svg"), "<svg/>").unwrap();
        let theme = parse_index(
            "[Icon Theme]\nDirectories=places/16\n[places/16]\nSize=16\nType=Fixed\n",
            vec![base.clone()],
        );
        assert_eq!(
            lookup_in(&theme, "folder", 16, 1, true),
            Some(base.join("places/16/folder.svg"))
        );
        // Breeze is all SVG: without libqsvgicon.so Qt finds nothing and
        // shows its own folder.
        assert_eq!(lookup_in(&theme, "folder", 16, 1, false), None);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
