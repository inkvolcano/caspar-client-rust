//! `Common/Global.h`: the defaults, names and limits the whole client shares.
//!
//! The header is mostly constants grouped in namespaces; each namespace is a
//! module here with the same name in snake case, and each constant keeps its
//! name (including the original's `MAX_NUMBER_OF_RUNDONWS` spelling, so a
//! search for it finds both). `QString` constants are `&str`, `float` is
//! `f32`, `double` is `f64`.
//!
//! The header also holds three pieces of behaviour, ported below the
//! constants: `ChannelColor` (the hue each channel number gets),
//! `ColorCache` (custom colours read once from the settings) and
//! `WidgetHeaderCSS` (the style sheet those colours become).

/// `Http::`
pub mod http {
    pub const DEFAULT_URL: &str = "";
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Stream::`
pub mod stream {
    pub const DEFAULT_PORT: i32 = 9250;
    pub const COMPACT_WIDTH: i32 = 288;
    pub const COMPACT_HEIGHT: i32 = 162;
}

/// `Repository::`
pub mod repository {
    pub const DEFAULT_PORT: i32 = 8250;
}

/// `Osc::`
pub mod osc {
    pub const DEFAULT_USE_BUNDLE: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_REFRESH_RATE: i32 = 200;
    pub const DEFAULT_MONITOR_PORT: i32 = 6250;
    pub const DEFAULT_CONTROL_PORT: i32 = 3250;
    pub const DEFAULT_WEBSOCKET_PORT: i32 = 4250;
    pub const DEFAULT_OUTPUT: &str = "";
    pub const DEFAULT_TYPE: &str = "String";
    pub const DEFAULT_OUTPUT_PORT: i32 = 7250;
    pub const DEFAULT_PROGRESSBAR_X: i32 = 64;
    pub const DEFAULT_PROGRESSBAR_Y: i32 = 3;
    pub const DEFAULT_PROGRESSBAR_HEIGHT: i32 = 24;
    pub const COMPACT_PROGRESSBAR_X: i32 = 64;
    pub const COMPACT_PROGRESSBAR_Y: i32 = 2;
    pub const COMPACT_PROGRESSBAR_HEIGHT: i32 = 11;
    pub const DEFAULT_LOOP_X: i32 = 180;
    pub const DEFAULT_LOOP_Y: i32 = 15;
    pub const COMPACT_LOOP_X: i32 = 180;
    pub const COMPACT_LOOP_Y: i32 = 0;
    pub const DEFAULT_PLAY_X: i32 = 102;
    pub const DEFAULT_PLAY_Y: i32 = 15;
    pub const COMPACT_PLAY_X: i32 = 102;
    pub const COMPACT_PLAY_Y: i32 = 0;
    pub const DEFAULT_PAUSE_X: i32 = 102;
    pub const DEFAULT_PAUSE_Y: i32 = 14;
    pub const COMPACT_PAUSE_X: i32 = 102;
    pub const COMPACT_PAUSE_Y: i32 = 0;
    pub const DEFAULT_TIME: &str = "00:00:00:00";
    pub const FILERECORDER_FRAME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/frame";
    pub const FILERECORDER_FPS_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/fps";
    pub const FILERECORDER_PATH_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/path";
    pub const VIDEOLAYER_FPS_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/framerate";
    pub const VIDEOLAYER_TIME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/time";
    pub const VIDEOLAYER_CLIP_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/clip";
    pub const VIDEOLAYER_NAME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/name";
    pub const VIDEOLAYER_PAUSED_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/paused";
    pub const VIDEOLAYER_LOOP_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/loop";
    pub const AUDIOCHANNEL_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/mixer/audio/volume";
    pub const ITEM_CONTROL_STOP_FILTER: &str = "/control/#UID#/stop";
    pub const ITEM_CONTROL_PLAY_FILTER: &str = "/control/#UID#/play";
    pub const ITEM_CONTROL_PLAYNOW_FILTER: &str = "/control/#UID#/playnow";
    pub const ITEM_CONTROL_LOAD_FILTER: &str = "/control/#UID#/load";
    pub const ITEM_CONTROL_PAUSE_FILTER: &str = "/control/#UID#/pause";
    pub const ITEM_CONTROL_NEXT_FILTER: &str = "/control/#UID#/next";
    pub const ITEM_CONTROL_UPDATE_FILTER: &str = "/control/#UID#/update";
    pub const ITEM_CONTROL_INVOKE_FILTER: &str = "/control/#UID#/invoke";
    pub const ITEM_CONTROL_PREVIEW_FILTER: &str = "/control/#UID#/preview";
    pub const ITEM_CONTROL_CLEAR_FILTER: &str = "/control/#UID#/clear";
    pub const ITEM_CONTROL_CLEARVIDEOLAYER_FILTER: &str = "/control/#UID#/clearvideolayer";
    pub const ITEM_CONTROL_CLEARCHANNEL_FILTER: &str = "/control/#UID#/clearchannel";
    pub const RUNDOWN_CONTROL_STOP_FILTER: &str = "/control/stop";
    pub const RUNDOWN_CONTROL_PLAY_FILTER: &str = "/control/play";
    pub const RUNDOWN_CONTROL_PLAYNOW_FILTER: &str = "/control/playnow";
    pub const RUNDOWN_CONTROL_LOAD_FILTER: &str = "/control/load";
    pub const RUNDOWN_CONTROL_PAUSE_FILTER: &str = "/control/pause";
    pub const RUNDOWN_CONTROL_NEXT_FILTER: &str = "/control/next";
    pub const RUNDOWN_CONTROL_UPDATE_FILTER: &str = "/control/update";
    pub const RUNDOWN_CONTROL_INVOKE_FILTER: &str = "/control/invoke";
    pub const RUNDOWN_CONTROL_PREVIEW_FILTER: &str = "/control/preview";
    pub const RUNDOWN_CONTROL_CLEAR_FILTER: &str = "/control/clear";
    pub const RUNDOWN_CONTROL_CLEARVIDEOLAYER_FILTER: &str = "/control/clearvideolayer";
    pub const RUNDOWN_CONTROL_CLEARCHANNELFILTER: &str = "/control/clearchannel";
    pub const RUNDOWN_CONTROL_DOWN_FILTER: &str = "/control/down";
    pub const RUNDOWN_CONTROL_UP_FILTER: &str = "/control/up";
    pub const RUNDOWN_CONTROL_TOP_FILTER: &str = "/control/top";
    pub const RUNDOWN_CONTROL_BOTTOM_FILTER: &str = "/control/bottom";
    pub const RUNDOWN_CONTROL_PLAYNOWIFCHANNEL_FILTER: &str = "/control/playnowifchannel";
}

/// `Route::`
pub mod route {
    pub const DEFAULT_FROM_CHANNEL: i32 = 1;
    pub const DEFAULT_FROM_VIDEOLAYER: i32 = 1;
    pub const DEFAULT_OUTPUT_DELAY: i32 = 0;
}

/// `GpiOutput::`
pub mod gpi_output {
    pub const DEFAULT_PORT: i32 = 0;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Mixer::`
pub mod mixer {
    pub const DEFAULT_ANCHOR_XPOS: f32 = 0.0;
    pub const DEFAULT_ANCHOR_YPOS: f32 = 0.0;
    pub const DEFAULT_GRID: f32 = 2.0;
    pub const DEFAULT_ROTATION: f32 = 0.0;
    pub const DEFAULT_BRIGHTNESS: f32 = 1.0;
    pub const DEFAULT_CONTRAST: f32 = 1.0;
    pub const DEFAULT_CLIP_LEFT: f32 = 0.0;
    pub const DEFAULT_CLIP_WIDTH: f32 = 1.0;
    pub const DEFAULT_CLIP_TOP: f32 = 0.0;
    pub const DEFAULT_CLIP_HEIGHT: f32 = 1.0;
    pub const DEFAULT_FILL_XPOS: f32 = 0.0;
    pub const DEFAULT_FILL_YPOS: f32 = 0.0;
    pub const DEFAULT_FILL_XSCALE: f32 = 1.0;
    pub const DEFAULT_FILL_YSCALE: f32 = 1.0;
    pub const DEFAULT_LEVELS_MIN_IN: f32 = 0.0;
    pub const DEFAULT_LEVELS_MAX_IN: f32 = 1.0;
    pub const DEFAULT_LEVELS_MIN_OUT: f32 = 0.0;
    pub const DEFAULT_LEVELS_MAX_OUT: f32 = 1.0;
    pub const DEFAULT_LEVELS_GAMMA: f32 = 1.0;
    pub const DEFAULT_OPACITY: f32 = 1.0;
    pub const DEFAULT_SATURATION: f32 = 1.0;
    pub const DEFAULT_VOLUME: f32 = 1.0;
    pub const DEFAULT_CHROMABLENDSTART: f32 = 0.340;
    pub const DEFAULT_CHROMABLENDSTOP: f32 = 0.440;
    pub const DEFAULT_CHROMASPILL: f32 = 1.0;
    pub const DEFAULT_PERSPECTIVE_UPPERLEFT_X: f32 = 0.0;
    pub const DEFAULT_PERSPECTIVE_UPPERLEFT_Y: f32 = 0.0;
    pub const DEFAULT_PERSPECTIVE_UPPERRIGHT_X: f32 = 1.0;
    pub const DEFAULT_PERSPECTIVE_UPPERRIGHT_Y: f32 = 0.0;
    pub const DEFAULT_PERSPECTIVE_LOWERRIGHT_X: f32 = 1.0;
    pub const DEFAULT_PERSPECTIVE_LOWERRIGHT_Y: f32 = 1.0;
    pub const DEFAULT_PERSPECTIVE_LOWERLEFT_X: f32 = 0.0;
    pub const DEFAULT_PERSPECTIVE_LOWERLEFT_Y: f32 = 1.0;
    pub const DEFAULT_CROP_LEFT: f32 = 0.0;
    pub const DEFAULT_CROP_TOP: f32 = 0.0;
    pub const DEFAULT_CROP_RIGHT: f32 = 1.0;
    pub const DEFAULT_CROP_BOTTOM: f32 = 1.0;
    pub const DEFAULT_DURATION: i32 = 0;
    pub const DEFAULT_DEFER: bool = false;
    pub const DEFAULT_MIPMAP: bool = false;
    pub const DEFAULT_BLENDMODE: &str = "Normal";
    pub const DEFAULT_TWEEN: &str = "Linear";
    pub const DEFAULT_DIRECTION: &str = "RIGHT";
    pub const DEFAULT_TRANSITION: &str = "CUT";
    pub const DEFAULT_CHROMAKEY: &str = "None";
}

/// `Appearance::`
pub mod appearance {
    pub const CURVE_THEME: &str = "Curve";
}

/// `Color::`
pub mod color {
    /// Active indicator (bright green)
    pub const DEFAULT_ACTIVE_COLOR: &str = "rgba(0, 255, 0, 255)";
    /// Navy
    pub const DEFAULT_CONSUMER_COLOR: &str = "rgba(25, 40, 110, 160)";
    /// Orange
    pub const DEFAULT_GPI_COLOR: &str = "rgba(220, 120, 30, 128)";
    /// Blue
    pub const DEFAULT_GROUP_COLOR: &str = "rgba(50, 100, 200, 128)";
    /// Cool Gray
    pub const DEFAULT_AUDIO_COLOR: &str = "rgba(90, 105, 125, 120)";
    /// Gold
    pub const DEFAULT_STILL_COLOR: &str = "rgba(200, 170, 40, 128)";
    /// Sky Blue
    pub const DEFAULT_MOVIE_COLOR: &str = "rgba(70, 150, 210, 112)";
    /// Amber
    pub const DEFAULT_PRINT_COLOR: &str = "rgba(200, 150, 30, 128)";
    /// Soft Red
    pub const DEFAULT_CLEAR_OUTPUT_COLOR: &str = "rgba(200, 85, 85, 100)";
    /// Purple
    pub const DEFAULT_COLOR_PRODUCER_COLOR: &str = "rgba(130, 60, 180, 128)";
    /// Burnt Orange
    pub const DEFAULT_MIXER_COLOR: &str = "rgba(180, 80, 20, 140)";
    /// Olive
    pub const DEFAULT_HTTP_COLOR: &str = "rgba(110, 130, 40, 128)";
    /// Green
    pub const DEFAULT_PRODUCER_COLOR: &str = "rgba(50, 160, 50, 128)";
    /// Teal
    pub const DEFAULT_TEMPLATE_COLOR: &str = "rgba(40, 150, 140, 128)";
    /// Dark Red
    pub const DEFAULT_SEPARATOR_COLOR: &str = "rgba(150, 25, 25, 160)";
    /// Teal
    pub const DEFAULT_AUTOPLAYGATEWAY_COLOR: &str = "rgba(0, 150, 136, 128)";
    /// Purple
    pub const DEFAULT_FOCUSGATEWAY_COLOR: &str = "rgba(100, 80, 180, 128)";
    /// Burnt Orange
    pub const DEFAULT_COMMANDGATEWAY_COLOR: &str = "rgba(180, 100, 40, 128)";
    /// Brown
    pub const DEFAULT_STORED_DATA_COLOR: &str = "rgba(120, 70, 30, 140)";
    /// Slate
    pub const DEFAULT_SHELLCOMMAND_COLOR: &str = "rgba(70, 80, 95, 150)";
    pub const DEFAULT_TRANSPARENT_COLOR: &str = "Transparent";
    // Reds
    pub const BRIGHT_RED_COLOR: &str = "rgba(220, 50, 50, 128)";
    pub const DARK_RED_COLOR: &str = "rgba(150, 25, 25, 160)";
    pub const SOFT_RED_COLOR: &str = "rgba(200, 85, 85, 100)";
    pub const ROSE_COLOR: &str = "rgba(200, 60, 100, 128)";
    // Oranges
    pub const ORANGE_COLOR: &str = "rgba(220, 120, 30, 128)";
    pub const BURNT_ORANGE_COLOR: &str = "rgba(180, 80, 20, 140)";
    pub const PEACH_COLOR: &str = "rgba(220, 160, 100, 100)";
    // Yellows
    pub const GOLD_COLOR: &str = "rgba(200, 170, 40, 128)";
    pub const YELLOW_COLOR: &str = "rgba(210, 195, 50, 112)";
    pub const AMBER_COLOR: &str = "rgba(200, 150, 30, 128)";
    // Greens
    pub const GREEN_COLOR: &str = "rgba(50, 160, 50, 128)";
    pub const DARK_GREEN_COLOR: &str = "rgba(30, 110, 30, 150)";
    pub const LIME_COLOR: &str = "rgba(120, 185, 40, 120)";
    pub const OLIVE_COLOR: &str = "rgba(110, 130, 40, 128)";
    pub const TEAL_COLOR: &str = "rgba(40, 150, 140, 128)";
    pub const MINT_COLOR: &str = "rgba(80, 190, 140, 100)";
    // Blues
    pub const BLUE_COLOR: &str = "rgba(50, 100, 200, 128)";
    pub const DARK_BLUE_COLOR: &str = "rgba(30, 60, 150, 150)";
    pub const LIGHT_BLUE_COLOR: &str = "rgba(100, 165, 220, 100)";
    pub const SKY_BLUE_COLOR: &str = "rgba(70, 150, 210, 112)";
    pub const NAVY_COLOR: &str = "rgba(25, 40, 110, 160)";
    pub const CYAN_COLOR: &str = "rgba(40, 180, 200, 112)";
    // Purples
    pub const PURPLE_COLOR: &str = "rgba(130, 60, 180, 128)";
    pub const DARK_PURPLE_COLOR: &str = "rgba(80, 30, 130, 150)";
    pub const LAVENDER_COLOR: &str = "rgba(150, 120, 200, 100)";
    pub const MAGENTA_COLOR: &str = "rgba(180, 50, 150, 128)";
    // Neutrals & Browns
    pub const BROWN_COLOR: &str = "rgba(120, 70, 30, 140)";
    pub const WARM_GRAY_COLOR: &str = "rgba(140, 115, 100, 120)";
    pub const COOL_GRAY_COLOR: &str = "rgba(90, 105, 125, 120)";
    pub const CHARCOAL_COLOR: &str = "rgba(60, 60, 75, 160)";
}

/// `Stylesheet::`
pub mod stylesheet {
    pub const DEFAULT_BORDER_COLOR: &str = "42, 42, 42, 255";
}

/// `TemplateData::`
pub mod template_data {
    pub const DEFAULT_COMPONENT_DATA_XML: &str = "<componentData id=\\\"#KEY\\\"><data id=\\\"text\\\" value=\\\"#VALUE\\\"/></componentData>";
}

/// `Output::`
pub mod output {
    pub const DEFAULT_CHANNEL: i32 = 1;
    pub const DEFAULT_VIDEOLAYER: i32 = 10;
    pub const DEFAULT_AUDIO_VIDEOLAYER: i32 = 30;
    pub const DEFAULT_FLASH_VIDEOLAYER: i32 = 20;
    pub const DEFAULT_DELAY: i32 = 0;
    pub const DEFAULT_DURATION: i32 = 0;
    pub const DEFAULT_ALLOW_GPI: bool = false;
    pub const DEFAULT_ALLOW_REMOTE_TRIGGERING: bool = false;
    pub const DEFAULT_REMOTE_TRIGGER_ID: &str = "";
    pub const DEFAULT_DELAY_IN_FRAMES: &str = "Frames";
    pub const DEFAULT_DELAY_IN_MILLISECONDS: &str = "Milliseconds";
    pub const DEFAULT_PLAYOUT_COMMAND: &str = "Play";
}

/// `Audio::`
pub mod audio {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_LOOP: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
}

/// `Movie::`
pub mod movie {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_SEEK: i32 = 0;
    pub const DEFAULT_LENGTH: i32 = 0;
    pub const DEFAULT_LOOP: bool = false;
    pub const DEFAULT_FREEZE_ON_LOAD: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_AUTO_PLAY: bool = false;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `Html::`
pub mod html {
    pub const DEFAULT_URL: &str = "";
    pub const DEFAULT_FREEZE_ON_LOAD: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
}

/// `Still::`
pub mod still {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_AUTO_PLAY: bool = false;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `ImageScroller::`
pub mod image_scroller {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_BLUR: i32 = 0;
    pub const DEFAULT_SPEED: i32 = 8;
    pub const DEFAULT_PREMULTIPLY: bool = false;
    pub const DEFAULT_PROGRESSIVE: bool = false;
}

/// `Opacity::`
pub mod opacity {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Fill::`
pub mod fill {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Custom::`
pub mod custom {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Rotation::`
pub mod rotation {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Anchor::`
pub mod anchor {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Template::`
pub mod template {
    pub const DEFAULT_FLASHLAYER: i32 = 1;
    pub const DEFAULT_INVOKE: &str = "";
    pub const DEFAULT_TEMPLATENAME: &str = "";
    pub const DEFAULT_USE_STORED_DATA: bool = false;
    pub const DEFAULT_USE_UPPERCASE_DATA: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_SEND_AS_JSON: bool = false;
    /// 0=Ignore, 1=innerText, 2=innerHTML
    pub const DEFAULT_NEWLINE_BEHAVIOR: i32 = 2;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `DeckLinkInput::`
pub mod deck_link_input {
    pub const DEFAULT_DEVICE: i32 = 2;
    pub const DEFAULT_FORMAT: &str = "PAL";
}

/// `FileRecorder::`
pub mod file_recorder {
    pub const DEFAULT_OUTPUT: &str = "Output.mxf";
    pub const DEFAULT_DNXHD_CODEC: &str = "dnxhd";
    pub const DEFAULT_H264_CODEC: &str = "h264";
    pub const DEFAULT_DNXHD_PRESET: &str = "-codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace";
    pub const DEFAULT_H264_PRESET: &str =
        "-codec:v libx264 -flags:v +ilme+ildct -threads:v 4 -filter:v interlace -preset:v veryfast";
    pub const DEFAULT_CODEC: &str = DEFAULT_DNXHD_CODEC;
    pub const DEFAULT_PRESET: &str = DEFAULT_DNXHD_PRESET;
    pub const DEFAULT_WITH_ALPHA: bool = false;
}

/// `SolidColor::`
pub mod solid_color {
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_COLOR: &str = "#FF000000";
}

/// `FadeToBlack::`
pub mod fade_to_black {
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_COLOR: &str = "#00000000";
    pub const DEFAULT_DURATION: i32 = 12;
    pub const DEFAULT_TRANSITION: &str = "MIX";
}

/// `Library::`
pub mod library {
    pub const TOOLS_PAGE_INDEX: i32 = 0;
    pub const AUDIO_PAGE_INDEX: i32 = 1;
    pub const STILL_PAGE_INDEX: i32 = 2;
    pub const TEMPLATE_PAGE_INDEX: i32 = 3;
    pub const MOVIE_PAGE_INDEX: i32 = 4;
    pub const DATA_PAGE_INDEX: i32 = 5;
    pub const PRESET_PAGE_INDEX: i32 = 6;
}

/// `Print::`
pub mod print {
    pub const DEFAULT_OUTPUT: &str = "Snapshot";
}

/// `ClearOutput::`
pub mod clear_output {
    pub const DEFAULT_CLEAR_CHANNEL: bool = true;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Group::`
pub mod group {
    pub const DEFAULT_NOTE: &str = "";
    pub const DEFAULT_AUTO_PLAY: bool = false;
    pub const DEFAULT_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `TriggerBank::`
pub mod trigger_bank {
    pub const BANK_COUNT: i32 = 9;
}

/// `Rundown::`
pub mod rundown {
    pub const BLENDMODE: &str = "BLENDMODE";
    pub const BRIGHTNESS: &str = "BRIGHTNESS";
    pub const CONTRAST: &str = "CONTRAST";
    pub const CLIP: &str = "CLIP";
    pub const CROP: &str = "CROP";
    pub const IMAGESCROLLER: &str = "IMAGESCROLLER";
    pub const DECKLINKINPUT: &str = "DECKLINKINPUT";
    pub const NDIINPUT: &str = "NDIINPUT";
    pub const PRINT: &str = "PRINT";
    pub const CLEAROUTPUT: &str = "CLEAROUTPUT";
    pub const FILL: &str = "FILL";
    pub const GPIOUTPUT: &str = "GPIOUTPUT";
    pub const HTTPGET: &str = "HTTPGET";
    pub const HTTPPOST: &str = "HTTPPOST";
    pub const FILERECORDER: &str = "FILERECORDER";
    pub const SEPARATOR: &str = "SEPARATOR";
    pub const GRID: &str = "GRID";
    pub const SOLIDCOLOR: &str = "SOLIDCOLOR";
    pub const KEYER: &str = "KEYER";
    pub const LEVELS: &str = "LEVELS";
    pub const OPACITY: &str = "OPACITY";
    pub const SATURATION: &str = "SATURATION";
    pub const VOLUME: &str = "VOLUME";
    pub const HTML: &str = "HTML";
    pub const COMMIT: &str = "COMMIT";
    pub const AUDIO: &str = "AUDIO";
    pub const STILL: &str = "STILL";
    pub const TEMPLATE: &str = "TEMPLATE";
    pub const MOVIE: &str = "MOVIE";
    pub const CUSTOMCOMMAND: &str = "CUSTOMCOMMAND";
    pub const PLAYOUTCOMMAND: &str = "PLAYOUTCOMMAND";
    pub const FADETOBLACK: &str = "FADETOBLACK";
    pub const CHROMAKEY: &str = "CHROMAKEY";
    pub const OSCOUTPUT: &str = "OSCOUTPUT";
    pub const PERSPECTIVE: &str = "PERSPECTIVE";
    pub const ROTATION: &str = "ROTATION";
    pub const RESET: &str = "RESET";
    pub const ANCHOR: &str = "ANCHOR";
    pub const ROUTECHANNEL: &str = "ROUTECHANNEL";
    pub const ROUTEVIDEOLAYER: &str = "ROUTEVIDEOLAYER";
    pub const AUTOPLAYGATEWAY: &str = "AUTOPLAYGATEWAY";
    pub const FOCUSGATEWAY: &str = "FOCUSGATEWAY";
    pub const COMMANDGATEWAY: &str = "COMMANDGATEWAY";
    pub const STOPAUTOLOOPS: &str = "STOPAUTOLOOPS";
    pub const SHELLCOMMAND: &str = "SHELLCOMMAND";
    pub const MAX_NUMBER_OF_RUNDONWS: i32 = 10;
    pub const DEFAULT_NAME: &str = "New Rundown";
    pub const DEFAULT_AUDIO_NAME: &str = "Audio";
    pub const DEFAULT_STILL_NAME: &str = "Image";
    pub const DEFAULT_IMAGESCROLLER_NAME: &str = "Image Scroller";
    pub const DEFAULT_TEMPLATE_NAME: &str = "Template";
    pub const DEFAULT_MOVIE_NAME: &str = "Video";
    pub const DEFAULT_ICON_WIDTH: i32 = 32;
    pub const DEFAULT_ICON_HEIGHT: i32 = 32;
    pub const COMPACT_ICON_WIDTH: i32 = 16;
    pub const COMPACT_ICON_HEIGHT: i32 = 16;
    pub const DEFAULT_ITEM_HEIGHT: i32 = 36;
    pub const COMPACT_ITEM_HEIGHT: i32 = 21;
    pub const DEFAULT_THUMBNAIL_WIDTH: i32 = 57;
    pub const DEFAULT_THUMBNAIL_HEIGHT: i32 = 32;
    pub const COMPACT_THUMBNAIL_WIDTH: i32 = 28;
    pub const COMPACT_THUMBNAIL_HEIGHT: i32 = 16;
    pub const GROUP_INDENTION: i32 = 65;
}

/// `Panel::`
pub mod panel {
    pub const DEFAULT_PREVIEW_HEIGHT: i32 = 188;
    pub const DEFAULT_LIVE_HEIGHT: i32 = 188;
    pub const DEFAULT_AUDIOLEVELS_HEIGHT: i32 = 147;
    pub const DEFAULT_CLOCK_HEIGHT: i32 = 58;
    pub const COMPACT_PREVIEW_HEIGHT: i32 = 25;
    pub const COMPACT_LIVE_HEIGHT: i32 = 25;
    pub const COMPACT_AUDIOLEVELS_HEIGHT: i32 = 25;
    pub const COMPACT_CLOCK_HEIGHT: i32 = 25;
    pub const DEFAULT_PERFORMANCE_HEIGHT: i32 = 110;
    pub const COMPACT_PERFORMANCE_HEIGHT: i32 = 25;
    pub const DEFAULT_HTTPLOG_HEIGHT: i32 = 200;
    pub const COMPACT_HTTPLOG_HEIGHT: i32 = 25;
    pub const DEFAULT_SHEETS_HEIGHT: i32 = 320;
    pub const COMPACT_SHEETS_HEIGHT: i32 = 25;
    /// header + 8 rows of 30 px
    pub const DEFAULT_SHOTBOX_HEIGHT: i32 = 300;
    pub const COMPACT_SHOTBOX_HEIGHT: i32 = 25;
    pub const DEFAULT_SIMPLE_INSPECTOR_HEIGHT: i32 = 320;
}

/// `XmlFormatting::`
pub mod xml_formatting {
    pub const ENABLE_FORMATTING: bool = true;
    pub const NUMBER_OF_SPACES: i32 = 4;
}

/// `Action::`
pub mod action {
    /// `Action::ActionType`
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ActionType {
        KeyPress,
        GpiPulse,
    }
}

/// `Utils::`
pub mod utils {
    /// `Qt::TimerType`, of which the client only ever names one.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TimerType {
        Precise,
        Coarse,
        VeryCoarse,
    }

    pub const DEFAULT_TIMER_TYPE: TimerType = TimerType::Precise;
}

/// `ChannelColor::`: the hue a channel number is drawn in.
///
/// The original caches the four settings in function-local statics so the
/// per-frame paint never reads the database; here they are atomics holding
/// the `f64` bits, for the same reason and without a lock.
pub mod channel_color {
    use std::sync::atomic::{AtomicU64, Ordering};

    pub const DEFAULT_ANGLE: f64 = 137.508;
    pub const DEFAULT_OFFSET: f64 = 120.0;
    pub const DEFAULT_SATURATION: f64 = 0.65;
    pub const DEFAULT_LIGHTNESS: f64 = 0.30;

    // 137.508, 120.0, 0.65 and 0.30 as IEEE-754 bits; checked by a test.
    static ANGLE: AtomicU64 = AtomicU64::new(0x4061_3041_8937_4bc7);
    static OFFSET: AtomicU64 = AtomicU64::new(0x405e_0000_0000_0000);
    static SATURATION: AtomicU64 = AtomicU64::new(0x3fe4_cccc_cccc_cccd);
    static LIGHTNESS: AtomicU64 = AtomicU64::new(0x3fd3_3333_3333_3333);

    fn get(cell: &AtomicU64) -> f64 {
        f64::from_bits(cell.load(Ordering::Relaxed))
    }

    fn set(cell: &AtomicU64, value: f64) {
        cell.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn angle() -> f64 {
        get(&ANGLE)
    }
    pub fn offset() -> f64 {
        get(&OFFSET)
    }
    pub fn saturation() -> f64 {
        get(&SATURATION)
    }
    pub fn lightness() -> f64 {
        get(&LIGHTNESS)
    }

    pub fn set_angle(value: f64) {
        set(&ANGLE, value)
    }
    pub fn set_offset(value: f64) {
        set(&OFFSET, value)
    }
    pub fn set_saturation(value: f64) {
        set(&SATURATION, value)
    }
    pub fn set_lightness(value: f64) {
        set(&LIGHTNESS, value)
    }

    /// Saturation of the active indicator, brighter than the badge.
    pub fn active_saturation() -> f64 {
        (saturation() + 0.20).min(1.0)
    }

    /// Lightness of the active indicator, brighter than the badge.
    pub fn active_lightness() -> f64 {
        (lightness() + 0.20).min(0.50)
    }

    /// Hue in degrees, `[0, 360)` for channels from 0 up with the default
    /// settings.
    ///
    /// The wrap truncates toward zero as the original's `static_cast<int>`
    /// does, so a negative angle or offset can give a negative hue; kept.
    pub fn hue(channel: i32) -> f64 {
        hue_with(channel, angle(), offset())
    }

    /// [`hue`] with explicit settings, for callers that hold their own.
    pub fn hue_with(channel: i32, angle: f64, offset: f64) -> f64 {
        let h = channel as f64 * angle + offset;
        h - ((h / 360.0) as i32) as f64 * 360.0
    }
}

/// `ColorCache::` and `WidgetHeaderCSS::`: custom colours loaded once at
/// startup and updated from the settings dialog, so painting never reads the
/// database.
///
/// The values live in a [`color_cache::ColorCache`]; [`color_cache::color_cache`] is the one the client
/// shares, as the original's statics are.
pub mod color_cache {
    use std::collections::HashMap;
    use std::sync::{OnceLock, RwLock};

    /// Every cached colour. An empty string is "not set", as in the original.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct ColorCache {
        pub active_indicator: String,
        pub autostep_highlight: String,
        pub preview_border: String,
        pub pvw_button: String,
        pub step_button: String,
        pub clock_color1: String,
        pub clock_color2: String,
        pub clock_shadow: String,
        pub library_section_line: String,

        pub header_line_master: String,
        pub header_block_master: String,
        pub header_text_master: String,
        pub header_line_rundown: String,
        pub header_block_rundown: String,
        pub header_text_rundown: String,
        pub customize_headers: bool,
        pub line_overrides: HashMap<String, String>,
        pub block_overrides: HashMap<String, String>,
        pub text_overrides: HashMap<String, String>,
    }

    impl ColorCache {
        /// `ColorCache::lineOverride(panel)`: empty when none is set.
        pub fn line_override(&self, panel: &str) -> String {
            self.line_overrides.get(panel).cloned().unwrap_or_default()
        }
        pub fn block_override(&self, panel: &str) -> String {
            self.block_overrides.get(panel).cloned().unwrap_or_default()
        }
        pub fn text_override(&self, panel: &str) -> String {
            self.text_overrides.get(panel).cloned().unwrap_or_default()
        }
        pub fn set_line_override(&mut self, panel: &str, value: &str) {
            self.line_overrides
                .insert(panel.to_string(), value.to_string());
        }
        pub fn set_block_override(&mut self, panel: &str, value: &str) {
            self.block_overrides
                .insert(panel.to_string(), value.to_string());
        }
        pub fn set_text_override(&mut self, panel: &str, value: &str) {
            self.text_overrides
                .insert(panel.to_string(), value.to_string());
        }
    }

    /// The client-wide cache.
    pub fn color_cache() -> &'static RwLock<ColorCache> {
        static CACHE: OnceLock<RwLock<ColorCache>> = OnceLock::new();
        CACHE.get_or_init(|| RwLock::new(ColorCache::default()))
    }

    /// The panels whose header colours can be set one by one, with the tab
    /// widget each one is drawn in.
    pub const HEADER_PANELS: &[(&str, &str)] = &[
        ("Library", "tabWidgetLibrary"),
        ("Inspector", "tabWidgetInspector"),
        ("AudioLevels", "tabWidgetAudioLevels"),
        ("Preview", "tabWidgetPreview"),
        ("Live", "tabWidgetLive"),
        ("Clock", "tabWidgetClock"),
        ("ServerStatus", "tabWidgetServer"),
        ("Activity", "tabWidgetActivity"),
        ("TriggerBanks", "tabWidgetBanks"),
        ("NDI", "tabWidgetNdi"),
        ("Performance", "tabWidgetPerformance"),
    ];

    fn tab_rules(css: &mut String, selector: &str, block: &str, text: &str) {
        if !block.is_empty() || !text.is_empty() {
            css.push_str(&format!("{selector} QTabBar::tab:selected {{ "));
            if !block.is_empty() {
                css.push_str(&format!("background-color: {block}; "));
            }
            if !text.is_empty() {
                css.push_str(&format!("color: {text}; "));
            }
            css.push_str("} ");
        }
    }

    /// `WidgetHeaderCSS::generate()`: the style-sheet rules for the header
    /// colours in `cache`, character for character.
    ///
    /// The original fills each value in with `QString::arg`, which would also
    /// replace a `%1` inside a colour; a colour never holds one, so plain
    /// formatting gives the same text.
    pub fn widget_header_css(cache: &ColorCache) -> String {
        let mut css = String::new();

        let master_line = &cache.header_line_master;
        let master_block = &cache.header_block_master;
        let master_text = &cache.header_text_master;
        if !master_line.is_empty() {
            css.push_str(&format!(
                "QTabWidget::pane {{ border-top-color: {master_line}; }} \
                 #treeWidgetRundown {{ border-top-color: {master_line}; }} "
            ));
        }
        if !master_block.is_empty() || !master_text.is_empty() {
            css.push_str("QTabBar::tab:selected { ");
            if !master_block.is_empty() {
                css.push_str(&format!("background-color: {master_block}; "));
            }
            if !master_text.is_empty() {
                css.push_str(&format!("color: {master_text}; "));
            }
            css.push_str("} ");
        }

        let rundown_line = &cache.header_line_rundown;
        for widget in ["tabWidgetRundown", "tabWidgetRundownSecondary"] {
            if !rundown_line.is_empty() {
                css.push_str(&format!(
                    "#{widget}::pane {{ border-top-color: {rundown_line}; }} "
                ));
            }
            tab_rules(
                &mut css,
                &format!("#{widget}"),
                &cache.header_block_rundown,
                &cache.header_text_rundown,
            );
        }
        if !rundown_line.is_empty() {
            css.push_str(&format!(
                "#treeWidgetRundown {{ border-top-color: {rundown_line}; }} "
            ));
        }

        if cache.customize_headers {
            for (key, widget) in HEADER_PANELS {
                let line = cache.line_override(key);
                let block = cache.block_override(key);
                let text = cache.text_override(key);
                if line.is_empty() && block.is_empty() && text.is_empty() {
                    continue;
                }
                if !line.is_empty() {
                    css.push_str(&format!("#{widget}::pane {{ border-top-color: {line}; }} "));
                }
                tab_rules(&mut css, &format!("#{widget}"), &block, &text);
            }
        }

        let section_line = &cache.library_section_line;
        if !section_line.is_empty() {
            css.push_str(&format!(
                "QToolBox::tab:selected {{ border-bottom-color: {section_line}; }} "
            ));
        }

        css
    }
}

#[cfg(test)]
mod tests {
    //! `channel_color` is ported from `src/Tests/ChannelColorTest.cpp`. Its
    //! settings are process-wide, so those tests hold a lock while they run
    //! and put the defaults back first, as the original's `init()` does.

    use super::channel_color as cc;
    use super::color_cache::{widget_header_css, ColorCache};
    use std::sync::{Mutex, MutexGuard};

    pub(crate) fn channel_color_lock() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        cc::set_angle(cc::DEFAULT_ANGLE);
        cc::set_offset(cc::DEFAULT_OFFSET);
        cc::set_saturation(cc::DEFAULT_SATURATION);
        cc::set_lightness(cc::DEFAULT_LIGHTNESS);
        guard
    }

    #[test]
    fn defaults_are_the_initial_values() {
        let _guard = channel_color_lock();
        assert_eq!(cc::angle(), 137.508);
        assert_eq!(cc::offset(), 120.0);
        assert_eq!(cc::saturation(), 0.65);
        assert_eq!(cc::lightness(), 0.30);
    }

    #[test]
    fn hue_in_range() {
        let _guard = channel_color_lock();
        for ch in 0..20 {
            let h = cc::hue(ch);
            assert!((0.0..360.0).contains(&h), "hue({ch}) = {h} out of range");
        }
    }

    #[test]
    fn hue_distinct_for_first_channels() {
        let _guard = channel_color_lock();
        let (h0, h1, h2) = (cc::hue(0), cc::hue(1), cc::hue(2));
        assert!((h0 - h1).abs() > 1.0);
        assert!((h1 - h2).abs() > 1.0);
        assert!((h0 - h2).abs() > 1.0);
    }

    #[test]
    fn custom_angle_changes_output() {
        let _guard = channel_color_lock();
        let default_hue1 = cc::hue(1);
        cc::set_angle(90.0);
        assert!((default_hue1 - cc::hue(1)).abs() > 1.0);
    }

    #[test]
    fn custom_offset_changes_output() {
        let _guard = channel_color_lock();
        let default_hue0 = cc::hue(0);
        cc::set_offset(0.0);
        assert!((default_hue0 - cc::hue(0)).abs() > 1.0);
    }

    #[test]
    fn active_saturation_capped() {
        let _guard = channel_color_lock();
        cc::set_saturation(0.95);
        assert!(cc::active_saturation() <= 1.0);
    }

    #[test]
    fn active_lightness_capped() {
        let _guard = channel_color_lock();
        cc::set_lightness(0.45);
        assert!(cc::active_lightness() <= 0.50);
    }

    #[test]
    fn getters_match_setters() {
        let _guard = channel_color_lock();
        cc::set_angle(100.0);
        cc::set_offset(50.0);
        cc::set_saturation(0.5);
        cc::set_lightness(0.2);
        assert_eq!(cc::angle(), 100.0);
        assert_eq!(cc::offset(), 50.0);
        assert_eq!(cc::saturation(), 0.5);
        assert_eq!(cc::lightness(), 0.2);
    }

    #[test]
    fn no_colours_no_css() {
        assert_eq!(widget_header_css(&ColorCache::default()), "");
    }

    #[test]
    fn per_panel_overrides_need_customisation_on() {
        let mut cache = ColorCache::default();
        cache.set_line_override("Library", "#ff0000");
        assert_eq!(widget_header_css(&cache), "");
        cache.customize_headers = true;
        assert_eq!(
            widget_header_css(&cache),
            "#tabWidgetLibrary::pane { border-top-color: #ff0000; } "
        );
    }
}
