//! `Common/ServerConfigSchema.h`: every setting CasparCG Server reads from
//! `casparcg.config`, for the config editor: where it is, what kind of value,
//! the default the server uses when it is left out, the values it accepts,
//! and from which version it is read.
//!
//! Taken from the server's own reading code, not from the reference comment
//! in the shipped `casparcg.config`, which is wrong in places (it lists
//! `dci1080p*` modes that do not exist, spells log-path's attribute `disable`
//! where the server reads `disabled`, and gives two wrong defaults).
//!
//! [`check`] predicts, without starting a server, what would stop it from
//! starting and what would make it quietly skip a consumer.

use crate::server_config_xml::{
    append_child, attribute, child, elements, find, has_attribute, lookup, make_element,
    set_attribute, value, Document, NodePtr,
};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// `ServerConfigSchema::Version`, ordered as the original's numbering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Version {
    /// CasparCG Server 2.4.
    #[default]
    V24 = 0,
    /// CasparCG Server 2.5.
    V25 = 1,
    /// The server's main branch.
    Master = 2,
}

/// `ServerConfigSchema::versionText`.
pub fn version_text(version: Version) -> &'static str {
    match version {
        Version::V24 => "2.4",
        Version::V25 => "2.5",
        Version::Master => "2.6 / master",
    }
}

/// `ServerConfigSchema::versionFromText`: from what the server reports
/// (`2.5.0 7a5e4e2 Stable`) or a folder name. Anything newer than 2.5, or
/// unrecognised, reads as master, which shows every setting.
pub fn version_from_text(text: &str) -> Version {
    static NUMBERS: OnceLock<Regex> = OnceLock::new();
    if text.to_lowercase().contains("master") {
        return Version::Master;
    }
    let Some(m) = NUMBERS
        .get_or_init(|| Regex::new(r"([0-9]+)\.([0-9]+)").unwrap())
        .captures(text)
    else {
        return Version::Master;
    };
    let major = qtcompat::to_int(&m[1]).unwrap_or(0);
    let minor = qtcompat::to_int(&m[2]).unwrap_or(0);
    if major < 2 || (major == 2 && minor <= 4) {
        Version::V24
    } else if major == 2 && minor == 5 {
        Version::V25
    } else {
        Version::Master
    }
}

/// `ServerConfigSchema::Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Type {
    /// true / false
    Bool,
    /// A whole number.
    Int,
    /// A decimal number.
    Float,
    /// Free text.
    #[default]
    Text,
    /// A folder; relative is resolved against the server's folder.
    Path,
    /// One of a fixed set of values.
    Enum,
    /// A built-in mode or a custom one from `<video-modes>`.
    VideoMode,
    /// A name or an address.
    Host,
    /// An address literal: the server does not look names up here.
    IPv4,
    /// A network port.
    Port,
    /// Frames, or a number with s, ms, us or ns.
    Timespan,
    /// The element being there is the setting (decklink `<vanc>`).
    Presence,
}

/// `ServerConfigSchema::Field`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Relative to the item: `a/b`, `a/@x`, `@x`, `.`.
    pub path: String,
    /// Value type.
    pub ty: Type,
    /// What the server uses when it is left out, as shown.
    pub default_text: &'static str,
    /// For [`Type::Enum`].
    pub values: Vec<&'static str>,
    /// First server version that reads it.
    pub since: Version,
    /// Label shown in the rundown.
    pub label: &'static str,
    /// Help text shown for it.
    pub help: &'static str,
    /// Must be there for the server to start, or for the item to work.
    pub required: bool,
    /// Whether repeated elements stay grouped when written.
    pub keep_groups: bool,
    /// Whether enum values compare case-sensitively.
    pub case_sensitive: bool,
    /// A heading the form groups it under.
    pub section: &'static str,
}

/// `ServerConfigSchema::videoModes`: the 41 built-in modes, spelled as the
/// server spells them. Looked up without regard to case.
pub fn video_modes() -> &'static [&'static str] {
    &[
        "PAL",
        "NTSC",
        "576p2500",
        "720p2398",
        "720p2400",
        "720p2500",
        "720p2997",
        "720p3000",
        "720p5000",
        "720p5994",
        "720p6000",
        "1080i5000",
        "1080i5994",
        "1080i6000",
        "1080p2398",
        "1080p2400",
        "1080p2500",
        "1080p2997",
        "1080p3000",
        "1080p5000",
        "1080p5994",
        "1080p6000",
        "1556p2398",
        "1556p2400",
        "1556p2500",
        "2160p2398",
        "2160p2400",
        "2160p2500",
        "2160p2997",
        "2160p3000",
        "2160p5000",
        "2160p5994",
        "2160p6000",
        "4kDCIp2398",
        "4kDCIp2400",
        "4kDCIp2500",
        "4kDCIp2997",
        "4kDCIp3000",
        "4kDCIp5000",
        "4kDCIp5994",
        "4kDCIp6000",
    ]
}

/// `ServerConfigSchema::consumerKinds`: the consumers a channel can have, by
/// element name.
pub fn consumer_kinds() -> &'static [&'static str] {
    &[
        "screen",
        "decklink",
        "ndi",
        "system-audio",
        "ffmpeg",
        "artnet",
        "bluefish",
    ]
}

/// `ServerConfigSchema::consumerLabel`.
pub fn consumer_label(kind: &str) -> &str {
    match kind {
        "screen" => "Screen",
        "decklink" => "DeckLink",
        "ndi" => "NDI",
        "system-audio" => "System audio",
        "ffmpeg" => "FFmpeg (file or stream)",
        "artnet" => "Art-Net (DMX lighting)",
        "bluefish" => "Bluefish",
        other => other,
    }
}

fn make_field(
    path: &str,
    ty: Type,
    default_text: &'static str,
    label: &'static str,
    help: &'static str,
    since: Version,
) -> Field {
    Field {
        path: path.to_string(),
        ty,
        default_text,
        values: Vec::new(),
        since,
        label,
        help,
        required: false,
        keep_groups: false,
        case_sensitive: true,
        section: "",
    }
}

/// `Detail::field`, with the original's default arguments.
macro_rules! field {
    ($path:expr, $ty:expr, $default:expr, $label:expr) => {
        field!($path, $ty, $default, $label, "")
    };
    ($path:expr, $ty:expr, $default:expr, $label:expr, $help:expr) => {
        field!($path, $ty, $default, $label, $help, Version::V24)
    };
    ($path:expr, $ty:expr, $default:expr, $label:expr, $help:expr, $since:expr) => {
        make_field(&$path, $ty, $default, $label, $help, $since)
    };
}

/// `Detail::choice`, with the original's default arguments.
macro_rules! choice {
    ($path:expr, $values:expr, $default:expr, $label:expr) => {
        choice!($path, $values, $default, $label, "")
    };
    ($path:expr, $values:expr, $default:expr, $label:expr, $help:expr) => {
        choice!($path, $values, $default, $label, $help, Version::V24)
    };
    ($path:expr, $values:expr, $default:expr, $label:expr, $help:expr, $since:expr) => {
        choice!($path, $values, $default, $label, $help, $since, true)
    };
    ($path:expr, $values:expr, $default:expr, $label:expr, $help:expr, $since:expr, $case:expr) => {{
        let mut f = make_field(&$path, Type::Enum, $default, $label, $help, $since);
        f.values = $values.to_vec();
        f.case_sensitive = $case;
        f
    }};
}

fn required(mut f: Field) -> Field {
    f.required = true;
    f
}

fn in_section(mut fields: Vec<Field>, section: &'static str) -> Vec<Field> {
    for f in &mut fields {
        f.section = section;
    }
    fields
}

fn subregion(prefix: &str) -> Vec<Field> {
    let p = |name: &str| format!("{prefix}subregion/{name}");
    in_section(
        vec![
            field!(
                p("src-x"),
                Type::Int,
                "0",
                "Source x",
                "Offset into the channel."
            ),
            field!(p("src-y"), Type::Int, "0", "Source y"),
            field!(
                p("dest-x"),
                Type::Int,
                "0",
                "Output x",
                "Offset of the picture on the output."
            ),
            field!(p("dest-y"), Type::Int, "0", "Output y"),
            field!(
                p("width"),
                Type::Int,
                "0 (no limit)",
                "Width",
                "Width of the region copied. 0: no limit."
            ),
            field!(p("height"), Type::Int, "0 (no limit)", "Height"),
        ],
        "Part of the channel (subregion)",
    )
}

/// `ServerConfigSchema::fieldsFor`: the settings of one kind of item.
///
/// Pages of the whole file (`general`, `paths`, ...) take paths from
/// `<configuration>`; items (`channel`, a consumer, `producer`, ...) from the
/// item's own element. An unknown kind has none.
pub fn fields_for(kind: &str) -> Vec<Field> {
    let mut f: Vec<Field> = Vec::new();
    match kind {
        "general" => {
            f.extend([
                    field!("lock-clear-phrase", Type::Text, "(none)", "Lock clear phrase",
                           "What a client must send with LOCK n CLEAR. Left out, any client can clear a lock."),
                    choice!("log-level", &["trace", "debug", "info", "warning", "error", "fatal"], "info", "Log level",
                            "How much the server writes to its log.", Version::V24, false),
                    field!("log-align-columns", Type::Bool, "true", "Align log columns"),
                    choice!("accelerator", &["auto", "opengl", "vulkan"], "auto (OpenGL)", "Accelerator",
                            "Only read by servers built with Vulkan support, which the published builds are not. Any other value stops such a server.", Version::Master, false),
                    field!("debugging/remote", Type::Bool, "false", "Remote debugging", "Only has an effect in debug builds of the server."),
                ]);
        }
        "paths" => {
            f.extend([
                    field!("paths/media-path", Type::Path, "media/", "Media folder",
                           "Clips and stills. A relative path is inside the server's folder. Created if missing."),
                    field!("paths/template-path", Type::Path, "template/", "Template folder", "HTML and Flash templates. Must be writable."),
                    field!("paths/data-path", Type::Path, "data/", "Data folder", "Where DATA STORE keeps its files. Must be writable."),
                    required(field!("paths/log-path", Type::Path, "log/", "Log folder",
                                    "Must be in the file - the server does not start without a <log-path>. Must be writable.")),
                    field!("paths/log-path/@disabled", Type::Bool, "false", "Do not write log files",
                           "The attribute is \"disabled\". The shipped example's \"disable\" is not read."),
                ]);
        }
        "scanner" => {
            f.extend([
                    field!("amcp/media-server/host", Type::Host, "127.0.0.1", "Scanner host",
                           "Where the server asks for media and template lists (CLS, TLS, CINF, thumbnails)."),
                    field!("amcp/media-server/port", Type::Port, "8000", "Scanner port"),
                ]);
        }
        "osc" => {
            f.extend([
                field!(
                    "osc/default-port",
                    Type::Port,
                    "6250",
                    "Port sent to on AMCP clients",
                    "OSC goes to this UDP port on the address of every connected AMCP client."
                ),
                field!(
                    "osc/disable-send-to-amcp-clients",
                    Type::Bool,
                    "false",
                    "Do not send OSC to AMCP clients"
                ),
            ]);
        }
        "html" => {
            f.extend([
                field!(
                    "html/enable-gpu",
                    Type::Bool,
                    "false",
                    "Use the GPU for HTML"
                ),
                choice!(
                    "html/angle-backend",
                    &["gl", "d3d11", "d3d9", "vulkan"],
                    "Chromium chooses (gl in 2.4)",
                    "ANGLE backend",
                    "Only used when the GPU is on."
                ),
                field!(
                    "html/remote-debugging-port",
                    Type::Int,
                    "0 (off)",
                    "Remote debugging port",
                    "Open templates in Chrome's inspector at http://server:port. 0: off."
                ),
                field!(
                    "html/cache-path",
                    Type::Path,
                    "cef-cache (none in 2.4)",
                    "Cache folder",
                    "Where Chromium keeps its cache. Beside the server unless set."
                ),
            ]);
        }
        "ndi" => {
            f.extend([
                    field!("ndi/auto-load", Type::Bool, "false", "Load NDI at startup"),
                    field!("ndi/discovery-server", Type::Text, "(none)", "Discovery server",
                           "host:port (5959 if no port is given). Used by NDI outputs that use the advertiser.", Version::Master),
                ]);
        }
        "ffmpeg" => {
            f.extend([
                field!(
                    "ffmpeg/producer/threads",
                    Type::Int,
                    "0 (ffmpeg chooses)",
                    "Decoding threads"
                ),
                choice!(
                    "ffmpeg/producer/auto-deinterlace",
                    &["none", "interlaced", "all"],
                    "interlaced",
                    "Deinterlace",
                    "interlaced: only interlaced sources. all: everything. none: never."
                ),
            ]);
            f.extend(in_section(
                vec![
                    field!(
                        "ffmpeg/producer/options/default",
                        Type::Text,
                        "(none)",
                        "Every input",
                        "\"-name value\" pairs, e.g. -rw_timeout 5000000",
                        Version::Master
                    ),
                    field!(
                        "ffmpeg/producer/options/http",
                        Type::Text,
                        "(none)",
                        "http and https",
                        "e.g. -reconnect_delay_max 30",
                        Version::Master
                    ),
                    field!(
                        "ffmpeg/producer/options/rtmp",
                        Type::Text,
                        "(none)",
                        "rtmp and rtmps",
                        "",
                        Version::Master
                    ),
                    field!(
                        "ffmpeg/producer/options/srt",
                        Type::Text,
                        "(none)",
                        "srt",
                        "",
                        Version::Master
                    ),
                    field!(
                        "ffmpeg/producer/options/udp",
                        Type::Text,
                        "(none)",
                        "udp",
                        "",
                        Version::Master
                    ),
                    field!(
                        "ffmpeg/producer/options/rtsp",
                        Type::Text,
                        "(none)",
                        "rtsp",
                        "",
                        Version::Master
                    ),
                ],
                "Input options (an invalid value makes the clip fail to open)",
            ));
        }
        "audio" => {
            f.extend([
                    field!("system-audio/producer/default-device-name", Type::Text, "(the system's default)", "Audio device",
                           "The sound card system-audio outputs use. In 2.4 the only way to choose one; from 2.5 each output can name its own."),
                ]);
        }
        "flash" => {
            f.extend([
                field!(
                    "flash/enabled",
                    Type::Bool,
                    "false",
                    "Flash templates",
                    "Windows servers only."
                ),
                field!(
                    "flash/buffer-depth",
                    Type::Int,
                    "2, or 4 above 30 fps",
                    "Buffer depth"
                ),
            ]);
        }
        "channel" => {
            f.extend([
                field!(
                    "video-mode",
                    Type::VideoMode,
                    "PAL",
                    "Video mode",
                    "An unknown or empty mode stops the server."
                ),
                choice!(
                    "color-depth",
                    &["8", "16"],
                    "8",
                    "Colour depth",
                    "16 bit: NDI, Art-Net and Bluefish outputs are then skipped.",
                    Version::V25
                ),
                choice!(
                    "color-space",
                    &["bt709", "bt2020"],
                    "bt709",
                    "Colour space",
                    "",
                    Version::V25,
                    false
                ),
            ]);
        }
        "screen" => {
            f.extend([
                field!("name", Type::Text, "Screen consumer", "Window title"),
                field!(
                    "device",
                    Type::Int,
                    "1",
                    "Monitor",
                    "1 is the first monitor."
                ),
                field!("windowed", Type::Bool, "true", "Windowed"),
                field!("borderless", Type::Bool, "false", "Borderless"),
                field!("always-on-top", Type::Bool, "false", "Always on top"),
                field!(
                    "interactive",
                    Type::Bool,
                    "true",
                    "Interactive",
                    "Mouse and keyboard reach HTML templates."
                ),
                field!("vsync", Type::Bool, "false", "Vsync"),
                field!("key-only", Type::Bool, "false", "Key only"),
                field!("sbs-key", Type::Bool, "false", "Fill and key side by side"),
                choice!(
                    "stretch",
                    &["none", "fill", "uniform", "uniform_to_fill"],
                    "fill",
                    "Stretch"
                ),
                choice!(
                    "aspect-ratio",
                    &["4:3", "16:9"],
                    "from the video mode",
                    "Aspect ratio"
                ),
                choice!(
                    "colour-space",
                    &["RGB", "datavideo-full", "datavideo-limited"],
                    "RGB",
                    "Colour conversion",
                    "For DataVideo TC-100 and TC-200 scan converters."
                ),
                field!(
                    "gpu-texture",
                    Type::Bool,
                    "false",
                    "Share the GPU texture",
                    "",
                    Version::V25
                ),
                field!(
                    "delay",
                    Type::Timespan,
                    "0",
                    "Delay",
                    "Frames (2), or a time (40ms). At most one second.",
                    Version::V25
                ),
            ]);
            f.extend(in_section(
                vec![
                    field!("x", Type::Int, "0", "x"),
                    field!("y", Type::Int, "0", "y"),
                    field!("width", Type::Int, "0 (not set)", "Width"),
                    field!("height", Type::Int, "0 (not set)", "Height"),
                ],
                "Window position and size",
            ));
        }
        "decklink" => {
            f.extend([
                    field!("device", Type::Int, "1", "Device", "1 is the first DeckLink output. From 2.5 also a card's persistent ID."),
                    field!("key-only", Type::Bool, "false", "Key only"),
                    field!("video-mode", Type::VideoMode, "the channel's", "Video mode",
                           "Only if its frame rate is the channel's; otherwise the channel's mode is used. Custom modes are refused."),
                    choice!("keyer", &["external", "external_separate_device", "internal", "disabled"], "external", "Keyer",
                            "disabled: 2.5 and later. An unknown value is read as external."),
                    field!("key-device", Type::Int, "device + 1", "Key device", "Only with the external_separate_device keyer."),
                    field!("embedded-audio", Type::Bool, "false", "Embedded audio"),
                    choice!("latency", &["normal", "low"], "normal", "Latency"),
                    field!("buffer-depth", Type::Int, "3", "Buffer depth"),
                    choice!("pixel-format", &["rgba", "yuv"], "rgba (yuv on 16 bit)", "Pixel format",
                            "rgba on a 16-bit channel skips this output. yuv needs a CPU with AVX2.", Version::V25),
                    choice!("color-space", &["bt601", "bt709", "bt2020"], "the channel's", "Colour space", "", Version::V25, false),
                    choice!("duplex", &["full", "half"], "the card's profile", "Duplex"),
                    choice!("wait-for-reference", &["auto", "enable", "disable"], "auto", "Wait for reference"),
                    field!("wait-for-reference-duration", Type::Int, "10", "Reference wait (seconds)"),
                ]);
            f.extend(subregion(""));
            f.extend(in_section(
                vec![
                    field!(
                        "hdr-metadata/max-cll",
                        Type::Float,
                        "1000",
                        "MaxCLL",
                        "",
                        Version::V25
                    ),
                    field!(
                        "hdr-metadata/max-fall",
                        Type::Float,
                        "100",
                        "MaxFALL",
                        "",
                        Version::V25
                    ),
                    field!(
                        "hdr-metadata/min-dml",
                        Type::Float,
                        "0.005",
                        "Min display luminance",
                        "",
                        Version::V25
                    ),
                    field!(
                        "hdr-metadata/max-dml",
                        Type::Float,
                        "1000",
                        "Max display luminance",
                        "",
                        Version::V25
                    ),
                ],
                "HDR metadata (on by itself on a 16-bit channel)",
            ));
            let mut vanc = vec![field!(
                "vanc",
                Type::Presence,
                "off",
                "VANC",
                "Any VANC setting, or this alone, turns VANC output on.",
                Version::Master
            )];
            vanc.extend(
                [
                    field!(
                        "vanc/op47-line",
                        Type::Int,
                        "0 (off)",
                        "OP-47 line",
                        "",
                        Version::Master
                    ),
                    field!(
                        "vanc/op47-line-field2",
                        Type::Int,
                        "0",
                        "OP-47 line, field 2",
                        "",
                        Version::Master
                    ),
                    field!(
                        "vanc/op42-sd-line",
                        Type::Int,
                        "21",
                        "OP-42 SD line",
                        "",
                        Version::Master
                    ),
                    field!(
                        "vanc/scte104-line",
                        Type::Int,
                        "0 (off)",
                        "SCTE-104 line",
                        "",
                        Version::Master
                    ),
                    field!(
                        "vanc/op47-dummy-header",
                        Type::Text,
                        "(none)",
                        "OP-47 dummy header",
                        "Base64.",
                        Version::Master
                    ),
                ]
                .map(|mut x| {
                    x.keep_groups = true;
                    x
                }),
            );
            f.extend(in_section(vanc, "VANC"));
        }
        "port" => {
            f.extend([
                required(field!(
                    "device",
                    Type::Int,
                    "(none)",
                    "Device",
                    "The DeckLink output this port drives, in sync with the main one."
                )),
                field!("key-only", Type::Bool, "false", "Key only"),
                field!("video-mode", Type::VideoMode, "the channel's", "Video mode"),
            ]);
            f.extend(subregion(""));
        }
        "ndi-output" => {
            f.extend([
                field!(
                    "name",
                    Type::Text,
                    "CasparCG n",
                    "Source name",
                    "What receivers list."
                ),
                field!("allow-fields", Type::Bool, "false", "Allow fields"),
                field!(
                    "use-advertiser",
                    Type::Bool,
                    "false",
                    "Use the advertiser",
                    "Needs the NDI 5.5 runtime or newer.",
                    Version::Master
                ),
                field!(
                    "allow-monitoring",
                    Type::Bool,
                    "true",
                    "Allow monitoring",
                    "With the advertiser only.",
                    Version::Master
                ),
                field!(
                    "discovery-server",
                    Type::Text,
                    "the global one",
                    "Discovery server",
                    "host:port, with the advertiser only.",
                    Version::Master
                ),
            ]);
        }
        "system-audio" => {
            f.extend([
                field!(
                    "device-name",
                    Type::Text,
                    "the default device",
                    "Audio device",
                    "An unknown name skips this output; the server logs the names it found.",
                    Version::V25
                ),
                field!(
                    "delay",
                    Type::Timespan,
                    "0",
                    "Delay",
                    "Frames (2), or a time (40ms).",
                    Version::V25
                ),
            ]);
        }
        "ffmpeg-output" => {
            f.extend([
                    required(field!("path", Type::Text, "(none)", "File or URL",
                                    "A file is put in the media folder unless the path is absolute. A file already there is DELETED when the server starts.")),
                    field!("args", Type::Text, "(none)", "Arguments", "ffmpeg-style, e.g. -codec:v libx264 -preset veryfast"),
                    field!("realtime", Type::Bool, "false", "Real time"),
                ]);
        }
        "artnet" => {
            f.extend([
                field!("universe", Type::Int, "0", "Universe"),
                field!(
                    "host",
                    Type::IPv4,
                    "127.0.0.1",
                    "Address",
                    "An IP address; a host name skips this output."
                ),
                field!("port", Type::Port, "6454", "Port"),
                field!(
                    "refresh-rate",
                    Type::Int,
                    "10",
                    "Refresh rate",
                    "At least 1."
                ),
            ]);
        }
        "fixture" => {
            f.extend([
                required(choice!(
                    "type",
                    &["DIMMER", "RGB", "RGBW"],
                    "(none)",
                    "Type",
                    "",
                    Version::V24,
                    false
                )),
                required(field!(
                    "start-address",
                    Type::Int,
                    "(none)",
                    "Start address",
                    "1 is the first DMX channel."
                )),
                required(field!("fixture-count", Type::Int, "(none)", "Fixtures")),
                field!(
                    "fixture-channels",
                    Type::Int,
                    "the type's width",
                    "Channels per fixture"
                ),
            ]);
            f.extend(in_section(
                vec![
                    field!("x", Type::Float, "0", "x"),
                    field!("y", Type::Float, "0", "y"),
                    field!("width", Type::Float, "0", "Width"),
                    field!("height", Type::Float, "0", "Height"),
                    field!("rotation", Type::Float, "0", "Rotation (degrees)"),
                ],
                "Area sampled from the picture",
            ));
        }
        "bluefish" => {
            f.extend([
                field!("device", Type::Int, "1", "Device"),
                choice!(
                    "sdi-stream",
                    &["1", "2", "3", "4", "5", "6", "7", "8"],
                    "1",
                    "SDI stream"
                ),
                field!("embedded-audio", Type::Bool, "false", "Embedded audio"),
                choice!(
                    "keyer",
                    &["disabled", "external", "internal"],
                    "disabled",
                    "Keyer"
                ),
                choice!(
                    "internal-keyer-audio-source",
                    &["videooutputchannel", "sdivideoinput"],
                    "videooutputchannel",
                    "Internal keyer audio"
                ),
                field!(
                    "watchdog",
                    Type::Int,
                    "2",
                    "Watchdog (frames)",
                    "0 turns the bypass relay watchdog off."
                ),
                choice!(
                    "uhd-mode",
                    &["0", "1", "2", "3"],
                    "0",
                    "UHD mode",
                    "0 off, 1 auto, 2 force 2SI, 3 force square division."
                ),
            ]);
        }
        "producer" => {
            f.extend([
                required(field!(
                    "@id",
                    Type::Int,
                    "(none)",
                    "Layer",
                    "Always written: a producer without it stops the server."
                )),
                required(field!(
                    ".",
                    Type::Text,
                    "(none)",
                    "Plays",
                    "What follows PLAY channel-layer, e.g. AMB LOOP or DECKLINK DEVICE 2."
                )),
            ]);
        }
        "tcp" => {
            f.extend([
                required(field!(
                    "port",
                    Type::Port,
                    "(none)",
                    "Port",
                    "A port already in use stops the server."
                )),
                required(choice!(
                    "protocol",
                    &["AMCP"],
                    "(none)",
                    "Protocol",
                    "",
                    Version::V24,
                    false
                )),
                field!(
                    "host",
                    Type::IPv4,
                    "every address",
                    "Listen on",
                    "An IPv4 address; a host name stops the server.",
                    Version::Master
                ),
            ]);
        }
        "predefined-client" => {
            f.extend([
                required(field!("address", Type::IPv4, "(none)", "Address")),
                required(field!("port", Type::Port, "(none)", "Port")),
            ]);
        }
        "custom-mode" => {
            f.extend([
                required(field!(
                    "id",
                    Type::Text,
                    "(none)",
                    "Name",
                    "Must not be a built-in mode's name."
                )),
                required(field!("width", Type::Int, "(none)", "Width")),
                required(field!("height", Type::Int, "(none)", "Height")),
                choice!(
                    "field-count",
                    &["1", "2"],
                    "1",
                    "Fields",
                    "2 for interlaced."
                ),
                field!(
                    "time-scale",
                    Type::Int,
                    "60000",
                    "Time scale",
                    "Frame rate is time scale / duration."
                ),
                field!("duration", Type::Int, "1000", "Duration"),
                field!(
                    "cadence",
                    Type::Text,
                    "48000 / frame rate",
                    "Audio cadence",
                    "Samples per frame, e.g. 1602 1601 1602 1601 1602."
                ),
            ]);
        }
        "template-host" => {
            f.extend([
                field!(
                    "video-mode",
                    Type::VideoMode,
                    "(any)",
                    "Video mode",
                    "Written exactly as the mode is spelled."
                ),
                field!("filename", Type::Text, "cg.fth", "Template host file"),
                field!("width", Type::Int, "the channel's", "Width"),
                field!("height", Type::Int, "the channel's", "Height"),
            ]);
        }
        _ => {}
    }
    f
}

/// `ServerConfigSchema::consumerFieldKind`: which field set an element of a
/// channel's `<consumers>` uses.
pub fn consumer_field_kind(element: &str) -> &str {
    match element {
        "ndi" => "ndi-output",
        "ffmpeg" => "ffmpeg-output",
        other => other,
    }
}

/// `ServerConfigSchema::Page`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// Kind.
    pub kind: &'static str,
    /// Title shown on the page.
    pub title: &'static str,
}

/// `ServerConfigSchema::pages`: the pages of the whole file, in the order the
/// editor lists them.
pub fn pages() -> Vec<Page> {
    [
        ("general", "General"),
        ("paths", "Folders and logging"),
        ("scanner", "Media scanner"),
        ("osc", "OSC"),
        ("html", "HTML templates"),
        ("ffmpeg", "FFmpeg"),
        ("ndi", "NDI"),
        ("audio", "System audio"),
        ("flash", "Flash (Windows)"),
    ]
    .map(|(kind, title)| Page { kind, title })
    .to_vec()
}

// ---------------------------------------------------------------------------
// Values

/// Whether `text` is `true` or `1`.
pub fn is_true(text: &str) -> bool {
    text == "true" || text == "1"
}

/// Whether `text` is a valid IPv4 address.
pub fn is_valid_ipv4(text: &str) -> bool {
    static IP: OnceLock<Regex> = OnceLock::new();
    IP.get_or_init(|| {
        Regex::new(r"^(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])(\.(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])){3}$")
            .unwrap()
    })
    .is_match(text.trim())
}

/// Whether `text` is a valid timespan.
pub fn is_valid_timespan(text: &str) -> bool {
    static SPAN: OnceLock<Regex> = OnceLock::new();
    SPAN.get_or_init(|| {
        Regex::new(r"^([0-9]+|[0-9]+(\.[0-9]+)?(s|ms|us|\x{b5}s|\x{3bc}s|ns))$").unwrap()
    })
    .is_match(text.trim())
}

fn equal_ci(a: &str, b: &str) -> bool {
    qtcompat::compare_case_insensitive(a, b) == std::cmp::Ordering::Equal
}

/// `ServerConfigSchema::valueProblem`: why a value is not one the server
/// takes as meant, or `None`. An empty value is never checked: it means
/// "left out".
pub fn value_problem<S: AsRef<str>>(
    field: &Field,
    text: &str,
    custom_modes: &[S],
) -> Option<String> {
    let value = text.trim();
    if value.is_empty() {
        return None;
    }
    match field.ty {
        Type::Bool => (!matches!(value, "true" | "false" | "1" | "0")).then(|| {
            format!(
                "\"{value}\" is not true or false; the server uses {}.",
                field.default_text
            )
        }),
        Type::Int => qtcompat::to_long_long(value).is_none().then(|| {
            format!(
                "\"{value}\" is not a whole number; the server uses {}.",
                field.default_text
            )
        }),
        Type::Float => qtcompat::to_double(value).is_none().then(|| {
            format!(
                "\"{value}\" is not a number; the server uses {}.",
                field.default_text
            )
        }),
        Type::Port => (!qtcompat::to_int(value).is_some_and(|port| port > 0 && port <= 65535))
            .then(|| format!("\"{value}\" is not a port number (1-65535).")),
        Type::IPv4 => (!is_valid_ipv4(value)).then(|| {
            format!("\"{value}\" is not an IPv4 address; this setting takes no host names.")
        }),
        Type::Timespan => (!is_valid_timespan(value))
            .then(|| format!("\"{value}\" is not a number of frames or a time like 40ms.")),
        Type::Enum => {
            let found = field.values.iter().any(|allowed| {
                if field.case_sensitive {
                    *allowed == value
                } else {
                    equal_ci(allowed, value)
                }
            });
            (!found).then(|| format!("\"{value}\" is not one of {}.", field.values.join(", ")))
        }
        Type::VideoMode => {
            let known = video_modes()
                .iter()
                .copied()
                .chain(custom_modes.iter().map(AsRef::as_ref))
                .any(|mode| equal_ci(mode, value));
            if known {
                None
            } else if qtcompat::string::starts_with_case_insensitive(value, "dci") {
                Some(format!(
                    "\"{value}\" is not a video mode. The example in the shipped config is wrong: \
                     the DCI modes are called 4kDCIp2500 and so on."
                ))
            } else {
                Some(format!("\"{value}\" is not a video mode."))
            }
        }
        _ => None,
    }
}

/// `ServerConfigSchema::customModes`: the ids of `<video-modes>`, which
/// channels and template hosts may name.
pub fn custom_modes(root: Option<&NodePtr>) -> Vec<String> {
    elements(child(root, "video-modes").as_ref(), "video-mode")
        .iter()
        .map(|mode| value(Some(mode), "id"))
        .filter(|id| !id.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------
// Items

fn or(text: String, fallback: &str) -> String {
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

/// `ServerConfigSchema::itemTitle`: what the editor's list calls an item.
pub fn item_title(item: &NodePtr, kind: &str, number: i32) -> String {
    let v = |path: &str| value(Some(item), path);
    match kind {
        "channel" => format!("Channel {number}  ({})", or(v("video-mode"), "PAL")),
        "screen" => format!(
            "Screen {}{}",
            or(v("device"), "1"),
            if is_true(&v("key-only")) {
                " (key)"
            } else {
                ""
            }
        ),
        "decklink" => format!("DeckLink {}", or(v("device"), "1")),
        "ndi" => match v("name") {
            name if name.is_empty() => "NDI".into(),
            name => format!("NDI: {name}"),
        },
        "system-audio" => match v("device-name") {
            device if device.is_empty() => "System audio".into(),
            device => format!("System audio: {device}"),
        },
        "ffmpeg" => match v("path") {
            path if path.is_empty() => "FFmpeg".into(),
            path => format!("FFmpeg: {path}"),
        },
        "artnet" => format!("Art-Net universe {}", or(v("universe"), "0")),
        "bluefish" => format!("Bluefish {}", or(v("device"), "1")),
        "producer" => format!("Layer {}: {}", v("@id"), v(".")),
        "tcp" => format!("AMCP on port {}", v("port")),
        "predefined-client" => format!("{}:{}", v("address"), v("port")),
        "custom-mode" => or(v("id"), "(no name)"),
        "template-host" => or(v("video-mode"), "Any video mode"),
        "port" => format!("Port: device {}", v("device")),
        "fixture" => format!(
            "{} x{} from {}",
            v("type"),
            v("fixture-count"),
            v("start-address")
        ),
        _ => format!("<{}>", item.borrow().name),
    }
}

fn element_with(name: &str, children: &[(&str, &str)]) -> NodePtr {
    let node = make_element(name, "");
    for (child_name, text) in children {
        append_child(&node, &make_element(child_name, text));
    }
    node
}

/// `ServerConfigSchema::newItem`: a new item, filled in enough to work.
/// `context` is the channel a consumer or producer is for.
pub fn new_item(kind: &str, root: Option<&NodePtr>, context: Option<&NodePtr>) -> NodePtr {
    let channels = || elements(child(root, "channels").as_ref(), "channel");
    match kind {
        "channel" => {
            // Most installations run every channel at one mode.
            let mode = channels()
                .last()
                .map(|last| value(Some(last), "video-mode"))
                .filter(|mode| !mode.is_empty())
                .unwrap_or_else(|| "1080i5000".to_string());
            let channel = make_element("channel", "");
            append_child(&channel, &make_element("video-mode", &mode));
            append_child(&channel, &make_element("consumers", ""));
            channel
        }
        "decklink" => element_with("decklink", &[("device", "1")]),
        "ndi" => {
            let mut number = 1;
            if let Some(context) = context {
                for (i, channel) in channels().iter().enumerate() {
                    if std::rc::Rc::ptr_eq(channel, context) {
                        number = i + 1;
                    }
                }
            }
            element_with("ndi", &[("name", &format!("Channel {number}"))])
        }
        // <fixtures> is required, even empty.
        "artnet" => element_with("artnet", &[("fixtures", "")]),
        "producer" => {
            let node = make_element("producer", "");
            let producers = context.and_then(|c| child(Some(c), "producers"));
            let mut next = 10;
            for existing in elements(producers.as_ref(), "producer") {
                let id = qtcompat::to_int(&attribute(Some(&existing), "id")).unwrap_or(0);
                next = next.max(id.saturating_add(10));
            }
            set_attribute(&node, "id", &next.to_string());
            node
        }
        "tcp" => {
            let mut port = 5250;
            for existing in elements(child(root, "controllers").as_ref(), "tcp") {
                let used = qtcompat::to_int(&value(Some(&existing), "port")).unwrap_or(0);
                port = port.max(used.saturating_add(1));
            }
            element_with("tcp", &[("port", &port.to_string()), ("protocol", "AMCP")])
        }
        "predefined-client" => element_with(
            "predefined-client",
            &[("address", "127.0.0.1"), ("port", "5253")],
        ),
        "custom-mode" => element_with(
            "video-mode",
            &[
                ("id", "custom"),
                ("width", "1920"),
                ("height", "1080"),
                ("time-scale", "25000"),
                ("duration", "1000"),
            ],
        ),
        "template-host" => element_with("template-host", &[("filename", "cg.fth")]),
        "port" => element_with("port", &[("device", "2")]),
        "fixture" => element_with(
            "fixture",
            &[
                ("type", "RGB"),
                ("start-address", "1"),
                ("fixture-count", "1"),
            ],
        ),
        // screen, system-audio, ffmpeg, bluefish and anything else: empty.
        other => make_element(other, ""),
    }
}

/// `ServerConfigSchema::starterConfig`: a config the server starts with, for
/// a server folder that has none.
pub fn starter_config() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
     <configuration>\n\
    \x20   <paths>\n\
    \x20       <media-path>media/</media-path>\n\
    \x20       <log-path>log/</log-path>\n\
    \x20       <data-path>data/</data-path>\n\
    \x20       <template-path>template/</template-path>\n\
    \x20   </paths>\n\
    \x20   <channels>\n\
    \x20       <channel>\n\
    \x20           <video-mode>1080i5000</video-mode>\n\
    \x20           <consumers>\n\
    \x20               <screen />\n\
    \x20               <system-audio />\n\
    \x20           </consumers>\n\
    \x20       </channel>\n\
    \x20   </channels>\n\
    \x20   <controllers>\n\
    \x20       <tcp>\n\
    \x20           <port>5250</port>\n\
    \x20           <protocol>AMCP</protocol>\n\
    \x20       </tcp>\n\
    \x20   </controllers>\n\
    \x20   <amcp>\n\
    \x20       <media-server>\n\
    \x20           <host>localhost</host>\n\
    \x20           <port>8000</port>\n\
    \x20       </media-server>\n\
    \x20   </amcp>\n\
     </configuration>\n"
}

// ---------------------------------------------------------------------------
// Checks

/// `ServerConfigSchema::Problem`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Otherwise: one output skipped, or a setting ignored.
    pub stops_server: bool,
    /// Where in the config the problem is.
    pub where_: String,
    /// Text.
    pub text: String,
}

fn problem(stops_server: bool, where_: &str, text: impl Into<String>) -> Problem {
    Problem {
        stops_server,
        where_: where_.to_string(),
        text: text.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn check_fields(
    problems: &mut Vec<Problem>,
    owner: &NodePtr,
    kind: &str,
    where_: &str,
    custom: &[String],
    version: Version,
    fatal_values: bool,
) {
    for field in fields_for(kind) {
        let found = lookup(Some(owner), &field.path);
        let present = found.is_some();
        let text = found.unwrap_or_default();

        if field.ty == Type::Presence {
            continue;
        }

        if present && text.is_empty() && field.path != "." && !field.path.contains('@') {
            // An empty element is read as an empty string, not as the default.
            let stops = fatal_values && field.path != "color-depth";
            problems.push(problem(
                stops,
                where_,
                format!(
                    "{} is in the file but empty, which the server does not read as \"{}\".",
                    field.label, field.default_text
                ),
            ));
            continue;
        }

        if !present || text.is_empty() {
            if field.required && field.since <= version {
                problems.push(problem(
                    fatal_values || kind == "producer",
                    where_,
                    format!("{} is missing.", field.label),
                ));
            }
            continue;
        }

        if field.since > version {
            problems.push(problem(
                false,
                where_,
                format!(
                    "{} is read from version {}; a {} server ignores it.",
                    field.label,
                    version_text(field.since),
                    version_text(version)
                ),
            ));
            continue;
        }

        if let Some(wrong) = value_problem(&field, &text, custom) {
            // Which wrong values stop the server and which fall back quietly.
            let stops = matches!(
                kind,
                "channel" | "tcp" | "predefined-client" | "custom-mode"
            ) || (kind == "general"
                && field.path == "accelerator"
                && version == Version::Master);
            problems.push(problem(
                stops,
                where_,
                format!("{}: {}", field.label, wrong),
            ));
        }
    }
}

fn consumer_slot(consumer: &NodePtr) -> String {
    let name = consumer.borrow().name.clone();
    let v = |path: &str| value(Some(consumer), path);
    match name.as_str() {
        "decklink" => format!("decklink device {}", or(v("device"), "1")),
        "bluefish" => format!("bluefish device {}", or(v("device"), "1")),
        "screen" => format!(
            "screen {} {}",
            or(v("device"), "1"),
            if is_true(&v("key-only")) {
                "key"
            } else {
                "fill"
            }
        ),
        "ffmpeg" => format!("ffmpeg {}", v("path")),
        // ndi, system-audio, artnet: one per channel.
        _ => name,
    }
}

fn name_of(node: &NodePtr) -> String {
    node.borrow().name.clone()
}

/// `ServerConfigSchema::check`: everything that would stop the server or lose
/// an output, worst first.
pub fn check(document: &Document, version: Version, windows: bool) -> Vec<Problem> {
    let mut problems = Vec::new();

    let root = match (&document.root, document.ok) {
        (Some(root), true) => root.clone(),
        _ => {
            problems.push(problem(
                true,
                "File",
                format!(
                    "Not readable XML: {} (line {}).",
                    document.error, document.error_line
                ),
            ));
            return problems;
        }
    };
    let root_ref = Some(&root);

    if name_of(&root) != "configuration" {
        problems.push(problem(
            true,
            "File",
            format!(
                "The outer element is <{}>, not <configuration>.",
                name_of(&root)
            ),
        ));
        return problems;
    }

    let custom = custom_modes(root_ref);

    for needed in ["paths", "channels", "controllers"] {
        if child(root_ref, needed).is_none() {
            problems.push(problem(
                true,
                "File",
                format!("There is no <{needed}>; the server does not start without one."),
            ));
        }
    }
    if child(root_ref, "paths").is_some() && find(root_ref, "paths/log-path").is_none() {
        problems.push(problem(
            true,
            "Folders and logging",
            "There is no <log-path>; the server does not start without one.",
        ));
    }
    if has_attribute(find(root_ref, "paths/log-path").as_ref(), "disable") {
        problems.push(problem(
            false,
            "Folders and logging",
            "log-path has disable=\"...\", which the server does not read. The attribute is disabled=\"...\".",
        ));
    }

    for page in pages() {
        check_fields(
            &mut problems,
            &root,
            page.kind,
            page.title,
            &custom,
            version,
            false,
        );
    }

    // Custom video modes.
    let mut seen_modes: HashSet<String> = video_modes().iter().map(|m| m.to_lowercase()).collect();
    for mode in elements(child(root_ref, "video-modes").as_ref(), "") {
        if name_of(&mode) != "video-mode" {
            problems.push(problem(
                true,
                "Custom video modes",
                format!(
                    "<{}> in <video-modes>: only <video-mode> is allowed.",
                    name_of(&mode)
                ),
            ));
            continue;
        }
        let id = value(Some(&mode), "id");
        let where_ = format!("Custom video mode {}", or(id.clone(), "(no name)"));
        check_fields(
            &mut problems,
            &mode,
            "custom-mode",
            &where_,
            &custom,
            version,
            true,
        );
        if !id.is_empty() {
            if seen_modes.contains(&id.to_lowercase()) {
                problems.push(problem(
                    true,
                    &where_,
                    format!("\"{id}\" is already a video mode."),
                ));
            }
            seen_modes.insert(id.to_lowercase());
        }
        for size in ["width", "height", "time-scale", "duration"] {
            if lookup(Some(&mode), size).as_deref() == Some("0") {
                problems.push(problem(true, &where_, format!("{size} cannot be 0.")));
            }
        }
    }

    // Channels.
    for (index, channel) in elements(child(root_ref, "channels").as_ref(), "")
        .iter()
        .enumerate()
    {
        let where_ = format!("Channel {}", index + 1);
        if name_of(channel) != "channel" {
            problems.push(problem(
                true,
                "Channels",
                format!(
                    "<{}> in <channels>: only <channel> is allowed.",
                    name_of(channel)
                ),
            ));
            continue;
        }
        check_fields(
            &mut problems,
            channel,
            "channel",
            &where_,
            &custom,
            version,
            true,
        );

        let deep = version >= Version::V25 && value(Some(channel), "color-depth") == "16";
        let mut taken: HashMap<String, i32> = HashMap::new();
        for consumer in elements(child(Some(channel), "consumers").as_ref(), "") {
            let name = name_of(&consumer);
            let title = format!("{}, {}", where_, item_title(&consumer, &name, 0));
            if !consumer_kinds().contains(&name.as_str()) {
                problems.push(problem(
                    false,
                    &title,
                    format!("<{name}> is not an output the server knows, so it is skipped."),
                ));
                continue;
            }
            if name == "bluefish" && !windows {
                problems.push(problem(
                    false,
                    &title,
                    "Bluefish outputs exist on Windows servers only.",
                ));
            }

            check_fields(
                &mut problems,
                &consumer,
                consumer_field_kind(&name),
                &title,
                &custom,
                version,
                false,
            );

            let slot = consumer_slot(&consumer);
            let count = taken.entry(slot).or_insert(0);
            *count += 1;
            if *count == 2 {
                problems.push(problem(
                    false,
                    &title,
                    format!(
                        "A second {} output on this channel replaces the first one.",
                        consumer_label(&name)
                    ),
                ));
            }

            let v = |path: &str| value(Some(&consumer), path);
            if deep && matches!(name.as_str(), "ndi" | "artnet" | "bluefish") {
                problems.push(problem(
                    false,
                    &title,
                    "Skipped on a 16-bit channel: this output takes 8 bit only.",
                ));
            }
            if deep && name == "decklink" && v("pixel-format") == "rgba" {
                problems.push(problem(
                    false,
                    &title,
                    "rgba on a 16-bit channel: this output is skipped.",
                ));
            }
            if deep && name == "decklink" && is_true(&v("key-only")) {
                problems.push(problem(
                    false,
                    &title,
                    "Key only on a 16-bit channel: this output is skipped.",
                ));
            }

            if name == "decklink" {
                let mode = v("video-mode");
                if !mode.is_empty() && custom.iter().any(|c| equal_ci(c, &mode)) {
                    problems.push(problem(
                        false,
                        &title,
                        "DeckLink cannot run a custom video mode: this output is skipped.",
                    ));
                }
                for port in elements(child(Some(&consumer), "ports").as_ref(), "") {
                    if name_of(&port) != "port" {
                        problems.push(problem(
                            false,
                            &title,
                            format!(
                                "<{}> in <ports>: only <port> is allowed, so this output is skipped.",
                                name_of(&port)
                            ),
                        ));
                    } else {
                        let port_where = format!("{}, {}", title, item_title(&port, "port", 0));
                        check_fields(
                            &mut problems,
                            &port,
                            "port",
                            &port_where,
                            &custom,
                            version,
                            false,
                        );
                    }
                }
            }

            if name == "artnet" {
                if child(Some(&consumer), "fixtures").is_none() {
                    problems.push(problem(
                        false,
                        &title,
                        "There is no <fixtures>, which this output needs (it may be empty); it is skipped.",
                    ));
                }
                let rate = v("refresh-rate");
                if !rate.is_empty() && qtcompat::to_int(&rate).is_some_and(|r| r < 1) {
                    problems.push(problem(
                        false,
                        &title,
                        "Refresh rate below 1: this output is skipped.",
                    ));
                }

                for fixture in elements(child(Some(&consumer), "fixtures").as_ref(), "") {
                    let fixture_where =
                        format!("{}, {}", title, item_title(&fixture, "fixture", 0));
                    if name_of(&fixture) != "fixture" {
                        problems.push(problem(
                            false,
                            &title,
                            format!(
                                "<{}> in <fixtures>: only <fixture> is allowed.",
                                name_of(&fixture)
                            ),
                        ));
                        continue;
                    }
                    check_fields(
                        &mut problems,
                        &fixture,
                        "fixture",
                        &fixture_where,
                        &custom,
                        version,
                        false,
                    );

                    let f = |path: &str| value(Some(&fixture), path);
                    let ty = f("type").to_uppercase();
                    let width = match ty.as_str() {
                        "DIMMER" => 1,
                        "RGB" => 3,
                        "RGBW" => 4,
                        _ => 0,
                    };
                    let int = |text: &str| qtcompat::to_int(text).unwrap_or(0);
                    let start = int(&f("start-address"));
                    let count = int(&f("fixture-count"));
                    let channels_text = f("fixture-channels");
                    let channels = if channels_text.is_empty() {
                        width
                    } else {
                        int(&channels_text)
                    };
                    if width > 0 && channels < width {
                        problems.push(problem(
                            false,
                            &fixture_where,
                            format!("Channels per fixture is below {width}, the width of {ty}."),
                        ));
                    }
                    if width > 0 && start >= 1 && count >= 1 && channels >= width {
                        // int arithmetic, as the original's: it wraps on absurd values.
                        let last = start
                            .wrapping_sub(1)
                            .wrapping_add((count - 1).wrapping_mul(channels))
                            .wrapping_add(width);
                        if last > 512 {
                            problems.push(problem(
                                true,
                                &fixture_where,
                                format!(
                                    "Reaches DMX channel {last}, past 512. The server does not check this and can crash."
                                ),
                            ));
                        }
                    }
                }
            }
        }

        let mut layers: HashSet<String> = HashSet::new();
        for producer in elements(child(Some(channel), "producers").as_ref(), "") {
            if name_of(&producer) != "producer" {
                problems.push(problem(
                    true,
                    &where_,
                    format!(
                        "<{}> in <producers>: only <producer> is allowed.",
                        name_of(&producer)
                    ),
                ));
                continue;
            }
            let title = format!("{}, {}", where_, item_title(&producer, "producer", 0));
            if producer.borrow().attributes.is_empty() {
                problems.push(problem(
                    true,
                    &title,
                    "A producer with no layer (id=\"...\") stops the server.",
                ));
                continue;
            }
            check_fields(
                &mut problems,
                &producer,
                "producer",
                &title,
                &custom,
                version,
                false,
            );
            let id = attribute(Some(&producer), "id");
            if layers.contains(&id) {
                problems.push(problem(
                    false,
                    &title,
                    format!("A second producer on layer {id} replaces the first."),
                ));
            }
            layers.insert(id);
        }
    }

    // Controllers.
    let mut amcp = false;
    let mut ports: HashSet<String> = HashSet::new();
    for controller in elements(child(root_ref, "controllers").as_ref(), "") {
        if name_of(&controller) != "tcp" {
            problems.push(problem(
                false,
                "Controllers",
                format!(
                    "<{}> is not a controller the server knows; it is ignored.",
                    name_of(&controller)
                ),
            ));
            continue;
        }
        let where_ = item_title(&controller, "tcp", 0);
        check_fields(
            &mut problems,
            &controller,
            "tcp",
            &where_,
            &custom,
            version,
            true,
        );
        amcp = true;
        let port = value(Some(&controller), "port");
        if !port.is_empty() && ports.contains(&port) {
            problems.push(problem(
                true,
                &where_,
                "Two controllers on the same port: the second cannot open it and the server does not start.",
            ));
        }
        ports.insert(port);
    }
    if child(root_ref, "controllers").is_some() && !amcp {
        problems.push(problem(
            false,
            "Controllers",
            "No AMCP port: no client, this one included, can control the server.",
        ));
    }

    // OSC clients.
    for client in elements(find(root_ref, "osc/predefined-clients").as_ref(), "") {
        if name_of(&client) != "predefined-client" {
            problems.push(problem(
                true,
                "OSC",
                format!(
                    "<{}> in <predefined-clients>: only <predefined-client> is allowed.",
                    name_of(&client)
                ),
            ));
            continue;
        }
        let where_ = format!("OSC client {}", item_title(&client, "predefined-client", 0));
        check_fields(
            &mut problems,
            &client,
            "predefined-client",
            &where_,
            &custom,
            version,
            true,
        );
    }

    // Worst first; otherwise in the order found.
    problems.sort_by_key(|p| !p.stops_server);
    problems
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-serverconfig.cpp`, which covers this module and
    //! `server_config_xml`.

    use super::*;
    use crate::server_config_xml::{
        attribute, ensure, move_element, parse, set_value, write, Document,
    };

    fn has_problem(problems: &[Problem], part: &str, stops: bool) -> bool {
        problems
            .iter()
            .any(|p| p.text.contains(part) && p.stops_server == stops)
    }

    fn describe(problems: &[Problem]) -> String {
        problems
            .iter()
            .map(|p| {
                format!(
                    "{}{}: {}",
                    if p.stops_server { "STOP " } else { "" },
                    p.where_,
                    p.text
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    // The shape of the config shipped with the server: settings, then the
    // reference of every option in a comment after the root element.
    const SHIPPED: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\n<configuration>\n    <paths>\n        <media-path>media/</media-path>\n\
        \x20       <log-path disable=\"false\">log/</log-path>\n        <data-path>data/</data-path>\n        <template-path>template/</template-path>\n\
        \x20   </paths>\n    <lock-clear-phrase>secret</lock-clear-phrase>\n    <channels>\n        <channel>\n            <video-mode>720p5000</video-mode>\n\
        \x20           <consumers>\n                <screen />\n                <system-audio />\n            </consumers>\n        </channel>\n    </channels>\n\
        \x20   <controllers>\n        <tcp>\n            <port>5250</port>\n            <protocol>AMCP</protocol>\n        </tcp>\n    </controllers>\n\
        \x20   <amcp>\n        <media-server>\n            <host>localhost</host>\n            <port>8000</port>\n        </media-server>\n    </amcp>\n\
        </configuration>\n\n<!--\n<log-level> info  [trace|debug|info|warning|error|fatal]</log-level>\n<channels><channel><video-mode>PAL</video-mode></channel></channels>\n-->\n";

    // This machine's own shape: tabs, NDI outputs, comments inside a channel.
    const LOCAL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration>\n    <paths>\n        <media-path>C:/CasparCG/media/</media-path>\n\
        \x20       <log-path>log/</log-path>\n        <data-path>data/</data-path>\n        <template-path>C:/CasparCG/templates/</template-path>\n\
        \x20   </paths>\n       <channels>\n        <channel>\n            <video-mode>1080p2500</video-mode>\n            <consumers>\n\
        \t\t\t\t  <ndi>\n                <name>Channel 1</name>\n                <allow-fields>true</allow-fields>\n            </ndi>\n\
        \x20               <!-- <decklink><device>1</device></decklink> -->\n                <screen />\n            </consumers>\n        </channel>\n\
        \x20       <channel>\n            <video-mode>1080p2500</video-mode>\n            <future-setting a=\"1\">x &amp; y</future-setting>\n\
        \x20       </channel>\n    </channels>\n    <controllers><tcp><port>5250</port><protocol>AMCP</protocol></tcp></controllers>\n</configuration>\n";

    #[test]
    fn the_shipped_config_round_trips() {
        let document = parse(SHIPPED);
        assert!(document.ok, "the shipped config reads: {}", document.error);
        assert!(
            document.after.len() == 1
                && document.after[0].borrow().text.contains("<log-level> info"),
            "the reference comment after the root is kept"
        );
        let root = document.root.clone();
        assert_eq!(
            value(root.as_ref(), "channels/channel/video-mode"),
            "720p5000",
            "a value by path"
        );
        assert_eq!(
            elements(
                find(root.as_ref(), "channels/channel/consumers").as_ref(),
                ""
            )
            .len(),
            2,
            "both consumers"
        );
        assert_eq!(
            attribute(find(root.as_ref(), "paths/log-path").as_ref(), "disable"),
            "false",
            "an attribute"
        );

        let written = write(&document);
        let again = parse(&written);
        assert!(
            again.ok && write(&again) == written,
            "writing is stable: written once, it reads back to the same text"
        );
        assert!(
            written.contains("<screen />") && written.contains("<media-path>media/</media-path>"),
            "empty and leaf elements written as they were"
        );
        assert!(
            written.find("</configuration>") < written.find("<!--"),
            "the reference comment stays after the root"
        );
    }

    #[test]
    fn a_hand_edited_config_is_kept() {
        let mine = parse(LOCAL);
        assert!(mine.ok, "a hand-edited config reads");
        let written = write(&mine);
        assert!(
            written.contains("<!-- <decklink><device>1</device></decklink> -->"),
            "a commented-out output is kept where it was"
        );
        assert!(
            written.contains("<future-setting a=\"1\">x &amp; y</future-setting>"),
            "an element no editor knows is kept, escaped"
        );
        assert_eq!(
            value(
                find(mine.root.as_ref(), "channels").as_ref(),
                "channel/consumers/ndi/name"
            ),
            "Channel 1",
            "values inside an indented mess"
        );
    }

    #[test]
    fn setting_by_path() {
        let decklink = make_element("decklink", "");
        set_value(&decklink, "subregion/src-x", "100", false);
        assert_eq!(
            value(Some(&decklink), "subregion/src-x"),
            "100",
            "a value in a group creates the group"
        );
        set_value(&decklink, "subregion/src-x", "", false);
        assert!(
            child(Some(&decklink), "subregion").is_none(),
            "clearing the last value of a group removes the group"
        );
        set_value(&decklink, "vanc/op47-line", "12", true);
        set_value(&decklink, "vanc/op47-line", "", true);
        assert!(
            child(Some(&decklink), "vanc").is_some(),
            "VANC stays on when its last line is cleared: <vanc/> is the setting"
        );

        let document = parse(SHIPPED);
        let root = document.root.clone().unwrap();
        set_value(&root, "paths/log-path/@disabled", "true", false);
        assert_eq!(
            attribute(find(Some(&root), "paths/log-path").as_ref(), "disabled"),
            "true",
            "an attribute by path"
        );
        set_value(&root, "paths/log-path/@disabled", "", false);
        let log_path = find(Some(&root), "paths/log-path");
        assert!(
            log_path.is_some() && !has_attribute(log_path.as_ref(), "disabled"),
            "clearing an attribute keeps an element that still has a value"
        );
        set_value(&root, "log-level", "  debug ", false);
        assert_eq!(
            value(Some(&root), "log-level"),
            "debug",
            "values are trimmed"
        );
        set_value(&root, "log-level", "", false);
        assert!(
            child(Some(&root), "log-level").is_none(),
            "clearing a value leaves it out, never empty"
        );

        let producer = make_element("producer", "");
        set_value(&producer, "@id", "10", false);
        set_value(&producer, ".", "AMB LOOP", false);
        let written = write(&Document {
            ok: true,
            root: Some(producer),
            ..Document::default()
        });
        assert!(
            written.contains("<producer id=\"10\">AMB LOOP</producer>"),
            "a producer's layer and text"
        );
    }

    #[test]
    fn moving_channels_past_a_comment() {
        let ordered = parse(
            "<configuration><channels><channel><video-mode>PAL</video-mode></channel><!-- note -->\
             <channel><video-mode>NTSC</video-mode></channel></channels></configuration>",
        );
        let channels = child(ordered.root.as_ref(), "channels");
        let first = elements(channels.as_ref(), "")[0].clone();
        assert!(move_element(&first, 1), "a channel moves down");
        let first = elements(channels.as_ref(), "")[0].clone();
        assert_eq!(
            value(Some(&first), "video-mode"),
            "NTSC",
            "and the other comes first"
        );
        assert!(!move_element(&first, -1), "nothing moves above the first");
    }

    #[test]
    fn versions() {
        assert_eq!(
            version_from_text("2.5.0 7a5e4e2 Stable"),
            Version::V25,
            "2.5 from what the server reports"
        );
        assert!(
            version_from_text("2.4.3 fd9168c Stable") == Version::V24
                && version_from_text("2.3.3 LTS") == Version::V24,
            "2.4 and older"
        );
        assert!(
            version_from_text("2.6.0 fe19ac0 Dev") == Version::Master
                && version_from_text("CasparCG Server master 2026-10-15") == Version::Master
                && version_from_text("") == Version::Master,
            "newer, master and unknown read as master"
        );
    }

    fn with_channel(channel: &str) -> Document {
        parse(
            &starter_config().replace("            <video-mode>1080i5000</video-mode>\n", channel),
        )
    }

    #[test]
    fn what_the_server_makes_of_it() {
        let starter = parse(starter_config());
        let problems = check(&starter, Version::V25, true);
        assert!(
            starter.ok && problems.is_empty(),
            "the starter config has nothing wrong: {}",
            describe(&problems)
        );

        let problems = check(&parse(SHIPPED), Version::V25, true);
        assert!(
            has_problem(&problems, "disabled=", false),
            "the shipped example's disable=\"false\" is pointed out: {}",
            describe(&problems)
        );

        let problems = check(
            &with_channel("<video-mode>dci1080p2500</video-mode>"),
            Version::V25,
            true,
        );
        assert!(
            has_problem(&problems, "4kDCIp2500", true),
            "a dci mode from the shipped example stops the server: {}",
            describe(&problems)
        );
        let problems = check(
            &with_channel("<video-mode>1080I5000</video-mode>"),
            Version::V25,
            true,
        );
        assert!(
            problems.is_empty(),
            "a mode in other case is accepted, as the server does"
        );
        let problems = check(&with_channel("<video-mode />"), Version::V25, true);
        assert!(
            has_problem(&problems, "empty", true),
            "an empty video mode stops the server"
        );
        let problems = check(
            &with_channel("<video-mode>PAL</video-mode><color-depth>12</color-depth>"),
            Version::V25,
            true,
        );
        assert!(
            has_problem(&problems, "Colour depth", true),
            "colour depth other than 8 or 16 stops the server"
        );
        let problems = check(
            &with_channel("<video-mode>PAL</video-mode><color-depth>16</color-depth>"),
            Version::V24,
            true,
        );
        assert!(
            has_problem(&problems, "a 2.4 server ignores it", false),
            "a 2.5 setting on a 2.4 server is pointed out as ignored"
        );
        let problems = check(
            &with_channel(
                "<video-mode>PAL</video-mode><producers><producer>AMB LOOP</producer></producers>",
            ),
            Version::V25,
            true,
        );
        assert!(
            has_problem(&problems, "no layer", true),
            "a producer without a layer stops the server"
        );
        let problems = check(
            &with_channel(
                "<video-mode>PAL</video-mode><consumers><ndi /><ndi /><Screen /></consumers>",
            ),
            Version::V25,
            true,
        );
        assert!(
            has_problem(&problems, "replaces the first", false),
            "a second NDI output replaces the first"
        );
        assert!(
            has_problem(&problems, "<Screen> is not an output", false),
            "consumer names are case-sensitive"
        );
        let problems = check(
            &with_channel(
                "<video-mode>PAL</video-mode><consumers><screen><device>1</device></screen>\
                 <screen><device>1</device><key-only>true</key-only></screen></consumers>",
            ),
            Version::V25,
            true,
        );
        assert!(
            problems.is_empty(),
            "fill and key on one monitor are two outputs: {}",
            describe(&problems)
        );
        let problems = check(
            &with_channel(
                "<video-mode>PAL</video-mode><consumers><artnet><fixtures><fixture><type>rgbw</type>\
                 <start-address>500</start-address><fixture-count>4</fixture-count></fixture></fixtures></artnet></consumers>",
            ),
            Version::V25,
            true,
        );
        assert!(
            has_problem(&problems, "past 512", true),
            "Art-Net fixtures past DMX 512 are refused: {}",
            describe(&problems)
        );
        let problems = check(&with_channel("<video-mode>PAL</video-mode><consumers><artnet><host>lights.local</host></artnet></consumers>"), Version::V25, true);
        assert!(
            has_problem(&problems, "<fixtures>", false)
                && has_problem(&problems, "not an IPv4 address", false),
            "an Art-Net output without fixtures, or with a host name, is skipped"
        );
        let problems = check(&with_channel("<video-mode>PAL</video-mode><color-depth>16</color-depth><consumers><ndi /></consumers>"), Version::V25, true);
        assert!(
            has_problem(&problems, "8 bit only", false),
            "NDI on a 16-bit channel is skipped"
        );

        let text = starter_config().replace(
            "<protocol>AMCP</protocol>",
            "<protocol>AMCP</protocol><host>localhost</host>",
        );
        let problems = check(&parse(&text), Version::Master, true);
        assert!(
            has_problem(&problems, "not an IPv4 address", true),
            "a host name to listen on stops a master server"
        );

        let text = starter_config().replace(
            "<controllers>",
            "<accelerator>metal</accelerator><controllers>",
        );
        assert!(
            has_problem(
                &check(&parse(&text), Version::Master, true),
                "Accelerator",
                true
            ),
            "an unknown accelerator stops a master server"
        );
        assert!(
            has_problem(
                &check(&parse(&text), Version::V25, true),
                "is read from version 2.6",
                false
            ),
            "and is ignored by 2.5"
        );

        let text = starter_config().replace(
            "    <controllers>\n        <tcp>\n            <port>5250</port>\n            <protocol>AMCP</protocol>\n        </tcp>\n    </controllers>\n",
            "",
        );
        assert!(
            has_problem(
                &check(&parse(&text), Version::V25, true),
                "no <controllers>",
                true
            ),
            "no controllers stops the server"
        );
        let text = starter_config().replace("<log-path>log/</log-path>", "");
        assert!(
            has_problem(
                &check(&parse(&text), Version::V25, true),
                "no <log-path>",
                true
            ),
            "no log path stops the server"
        );
        assert!(
            has_problem(
                &check(&parse("<configuration><paths>"), Version::V25, true),
                "Not readable XML",
                true
            ),
            "broken XML is said to be broken"
        );
    }

    #[test]
    fn new_items() {
        let fresh = parse(starter_config());
        let root = fresh.root.clone();
        let channel = elements(child(root.as_ref(), "channels").as_ref(), "")[0].clone();
        let p1 = new_item("producer", root.as_ref(), Some(&channel));
        append_child(&ensure(&channel, "producers"), &p1);
        let p2 = new_item("producer", root.as_ref(), Some(&channel));
        assert!(
            attribute(Some(&p1), "id") == "10" && attribute(Some(&p2), "id") == "20",
            "new producers get free layers"
        );
        assert_eq!(
            value(Some(&new_item("tcp", root.as_ref(), None)), "port"),
            "5251",
            "a new AMCP controller gets a free port"
        );
        append_child(
            &child(root.as_ref(), "channels").unwrap(),
            &new_item("channel", root.as_ref(), None),
        );
        let last = elements(child(root.as_ref(), "channels").as_ref(), "")
            .last()
            .cloned();
        assert_eq!(
            value(last.as_ref(), "video-mode"),
            "1080i5000",
            "a new channel takes the last channel's mode"
        );
        assert_eq!(
            value(
                Some(&new_item("ndi", root.as_ref(), Some(&channel))),
                "name"
            ),
            "Channel 1",
            "a new NDI output is named after its channel"
        );
        assert!(
            child(Some(&new_item("artnet", root.as_ref(), None)), "fixtures").is_some(),
            "a new Art-Net output has the <fixtures> it needs"
        );
        assert!(
            video_modes().len() == 41 && !video_modes().contains(&"dci1080p2500"),
            "the 41 modes the server has, no dci ones"
        );
    }
}
