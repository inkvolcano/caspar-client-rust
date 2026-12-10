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
    /// Default URL.
    pub const DEFAULT_URL: &str = "";
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Stream::`
pub mod stream {
    /// Default port.
    pub const DEFAULT_PORT: i32 = 9250;
    /// Width in the compact view.
    pub const COMPACT_WIDTH: i32 = 288;
    /// Height in the compact view.
    pub const COMPACT_HEIGHT: i32 = 162;
}

/// `Repository::`
pub mod repository {
    /// Default port.
    pub const DEFAULT_PORT: i32 = 8250;
}

/// `Osc::`
pub mod osc {
    /// Default use bundle.
    pub const DEFAULT_USE_BUNDLE: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default refresh rate.
    pub const DEFAULT_REFRESH_RATE: i32 = 200;
    /// Default monitor port.
    pub const DEFAULT_MONITOR_PORT: i32 = 6250;
    /// Default control port.
    pub const DEFAULT_CONTROL_PORT: i32 = 3250;
    /// Default websocket port.
    pub const DEFAULT_WEBSOCKET_PORT: i32 = 4250;
    /// Default output.
    pub const DEFAULT_OUTPUT: &str = "";
    /// Default type.
    pub const DEFAULT_TYPE: &str = "String";
    /// Default output port.
    pub const DEFAULT_OUTPUT_PORT: i32 = 7250;
    /// Default progressbar x.
    pub const DEFAULT_PROGRESSBAR_X: i32 = 64;
    /// Default progressbar y.
    pub const DEFAULT_PROGRESSBAR_Y: i32 = 3;
    /// Default progressbar height.
    pub const DEFAULT_PROGRESSBAR_HEIGHT: i32 = 24;
    /// Progressbar x in the compact view.
    pub const COMPACT_PROGRESSBAR_X: i32 = 64;
    /// Progressbar y in the compact view.
    pub const COMPACT_PROGRESSBAR_Y: i32 = 2;
    /// Progressbar height in the compact view.
    pub const COMPACT_PROGRESSBAR_HEIGHT: i32 = 11;
    /// Default loop x.
    pub const DEFAULT_LOOP_X: i32 = 180;
    /// Default loop y.
    pub const DEFAULT_LOOP_Y: i32 = 15;
    /// Loop x in the compact view.
    pub const COMPACT_LOOP_X: i32 = 180;
    /// Loop y in the compact view.
    pub const COMPACT_LOOP_Y: i32 = 0;
    /// Default play x.
    pub const DEFAULT_PLAY_X: i32 = 102;
    /// Default play y.
    pub const DEFAULT_PLAY_Y: i32 = 15;
    /// Play x in the compact view.
    pub const COMPACT_PLAY_X: i32 = 102;
    /// Play y in the compact view.
    pub const COMPACT_PLAY_Y: i32 = 0;
    /// Default pause x.
    pub const DEFAULT_PAUSE_X: i32 = 102;
    /// Default pause y.
    pub const DEFAULT_PAUSE_Y: i32 = 14;
    /// Pause x in the compact view.
    pub const COMPACT_PAUSE_X: i32 = 102;
    /// Pause y in the compact view.
    pub const COMPACT_PAUSE_Y: i32 = 0;
    /// Default time.
    pub const DEFAULT_TIME: &str = "00:00:00:00";
    /// Filerecorder frame filter.
    pub const FILERECORDER_FRAME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/frame";
    /// Filerecorder fps filter.
    pub const FILERECORDER_FPS_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/fps";
    /// Filerecorder path filter.
    pub const FILERECORDER_PATH_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/path";
    /// Videolayer fps filter.
    pub const VIDEOLAYER_FPS_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/framerate";
    /// Videolayer time filter.
    pub const VIDEOLAYER_TIME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/time";
    /// Videolayer clip filter.
    pub const VIDEOLAYER_CLIP_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/clip";
    /// Videolayer name filter.
    pub const VIDEOLAYER_NAME_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/name";
    /// Videolayer paused filter.
    pub const VIDEOLAYER_PAUSED_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/paused";
    /// Videolayer loop filter.
    pub const VIDEOLAYER_LOOP_FILTER: &str =
        "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/loop";
    /// Audiochannel filter.
    pub const AUDIOCHANNEL_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/mixer/audio/volume";
    /// Item control stop filter.
    pub const ITEM_CONTROL_STOP_FILTER: &str = "/control/#UID#/stop";
    /// Item control play filter.
    pub const ITEM_CONTROL_PLAY_FILTER: &str = "/control/#UID#/play";
    /// Item control playnow filter.
    pub const ITEM_CONTROL_PLAYNOW_FILTER: &str = "/control/#UID#/playnow";
    /// Item control load filter.
    pub const ITEM_CONTROL_LOAD_FILTER: &str = "/control/#UID#/load";
    /// Item control pause filter.
    pub const ITEM_CONTROL_PAUSE_FILTER: &str = "/control/#UID#/pause";
    /// Item control next filter.
    pub const ITEM_CONTROL_NEXT_FILTER: &str = "/control/#UID#/next";
    /// Item control update filter.
    pub const ITEM_CONTROL_UPDATE_FILTER: &str = "/control/#UID#/update";
    /// Item control invoke filter.
    pub const ITEM_CONTROL_INVOKE_FILTER: &str = "/control/#UID#/invoke";
    /// Item control preview filter.
    pub const ITEM_CONTROL_PREVIEW_FILTER: &str = "/control/#UID#/preview";
    /// Item control clear filter.
    pub const ITEM_CONTROL_CLEAR_FILTER: &str = "/control/#UID#/clear";
    /// Item control clearvideolayer filter.
    pub const ITEM_CONTROL_CLEARVIDEOLAYER_FILTER: &str = "/control/#UID#/clearvideolayer";
    /// Item control clearchannel filter.
    pub const ITEM_CONTROL_CLEARCHANNEL_FILTER: &str = "/control/#UID#/clearchannel";
    /// Rundown control stop filter.
    pub const RUNDOWN_CONTROL_STOP_FILTER: &str = "/control/stop";
    /// Rundown control play filter.
    pub const RUNDOWN_CONTROL_PLAY_FILTER: &str = "/control/play";
    /// Rundown control playnow filter.
    pub const RUNDOWN_CONTROL_PLAYNOW_FILTER: &str = "/control/playnow";
    /// Rundown control load filter.
    pub const RUNDOWN_CONTROL_LOAD_FILTER: &str = "/control/load";
    /// Rundown control pause filter.
    pub const RUNDOWN_CONTROL_PAUSE_FILTER: &str = "/control/pause";
    /// Rundown control next filter.
    pub const RUNDOWN_CONTROL_NEXT_FILTER: &str = "/control/next";
    /// Rundown control update filter.
    pub const RUNDOWN_CONTROL_UPDATE_FILTER: &str = "/control/update";
    /// Rundown control invoke filter.
    pub const RUNDOWN_CONTROL_INVOKE_FILTER: &str = "/control/invoke";
    /// Rundown control preview filter.
    pub const RUNDOWN_CONTROL_PREVIEW_FILTER: &str = "/control/preview";
    /// Rundown control clear filter.
    pub const RUNDOWN_CONTROL_CLEAR_FILTER: &str = "/control/clear";
    /// Rundown control clearvideolayer filter.
    pub const RUNDOWN_CONTROL_CLEARVIDEOLAYER_FILTER: &str = "/control/clearvideolayer";
    /// Rundown control clearchannelfilter.
    pub const RUNDOWN_CONTROL_CLEARCHANNELFILTER: &str = "/control/clearchannel";
    /// Rundown control down filter.
    pub const RUNDOWN_CONTROL_DOWN_FILTER: &str = "/control/down";
    /// Rundown control up filter.
    pub const RUNDOWN_CONTROL_UP_FILTER: &str = "/control/up";
    /// Rundown control top filter.
    pub const RUNDOWN_CONTROL_TOP_FILTER: &str = "/control/top";
    /// Rundown control bottom filter.
    pub const RUNDOWN_CONTROL_BOTTOM_FILTER: &str = "/control/bottom";
    /// Rundown control playnowifchannel filter.
    pub const RUNDOWN_CONTROL_PLAYNOWIFCHANNEL_FILTER: &str = "/control/playnowifchannel";
}

/// `Route::`
pub mod route {
    /// Default from channel.
    pub const DEFAULT_FROM_CHANNEL: i32 = 1;
    /// Default from videolayer.
    pub const DEFAULT_FROM_VIDEOLAYER: i32 = 1;
    /// Default output delay.
    pub const DEFAULT_OUTPUT_DELAY: i32 = 0;
}

/// `GpiOutput::`
pub mod gpi_output {
    /// Default port.
    pub const DEFAULT_PORT: i32 = 0;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Mixer::`
pub mod mixer {
    /// Default anchor xpos.
    pub const DEFAULT_ANCHOR_XPOS: f32 = 0.0;
    /// Default anchor ypos.
    pub const DEFAULT_ANCHOR_YPOS: f32 = 0.0;
    /// Default grid.
    pub const DEFAULT_GRID: f32 = 2.0;
    /// Default rotation.
    pub const DEFAULT_ROTATION: f32 = 0.0;
    /// Default brightness.
    pub const DEFAULT_BRIGHTNESS: f32 = 1.0;
    /// Default contrast.
    pub const DEFAULT_CONTRAST: f32 = 1.0;
    /// Default clip left.
    pub const DEFAULT_CLIP_LEFT: f32 = 0.0;
    /// Default clip width.
    pub const DEFAULT_CLIP_WIDTH: f32 = 1.0;
    /// Default clip top.
    pub const DEFAULT_CLIP_TOP: f32 = 0.0;
    /// Default clip height.
    pub const DEFAULT_CLIP_HEIGHT: f32 = 1.0;
    /// Default fill xpos.
    pub const DEFAULT_FILL_XPOS: f32 = 0.0;
    /// Default fill ypos.
    pub const DEFAULT_FILL_YPOS: f32 = 0.0;
    /// Default fill xscale.
    pub const DEFAULT_FILL_XSCALE: f32 = 1.0;
    /// Default fill yscale.
    pub const DEFAULT_FILL_YSCALE: f32 = 1.0;
    /// Default levels min in.
    pub const DEFAULT_LEVELS_MIN_IN: f32 = 0.0;
    /// Default levels max in.
    pub const DEFAULT_LEVELS_MAX_IN: f32 = 1.0;
    /// Default levels min out.
    pub const DEFAULT_LEVELS_MIN_OUT: f32 = 0.0;
    /// Default levels max out.
    pub const DEFAULT_LEVELS_MAX_OUT: f32 = 1.0;
    /// Default levels gamma.
    pub const DEFAULT_LEVELS_GAMMA: f32 = 1.0;
    /// Default opacity.
    pub const DEFAULT_OPACITY: f32 = 1.0;
    /// Default saturation.
    pub const DEFAULT_SATURATION: f32 = 1.0;
    /// Default volume.
    pub const DEFAULT_VOLUME: f32 = 1.0;
    /// Default chromablendstart.
    pub const DEFAULT_CHROMABLENDSTART: f32 = 0.340;
    /// Default chromablendstop.
    pub const DEFAULT_CHROMABLENDSTOP: f32 = 0.440;
    /// Default chromaspill.
    pub const DEFAULT_CHROMASPILL: f32 = 1.0;
    /// Default perspective upperleft x.
    pub const DEFAULT_PERSPECTIVE_UPPERLEFT_X: f32 = 0.0;
    /// Default perspective upperleft y.
    pub const DEFAULT_PERSPECTIVE_UPPERLEFT_Y: f32 = 0.0;
    /// Default perspective upperright x.
    pub const DEFAULT_PERSPECTIVE_UPPERRIGHT_X: f32 = 1.0;
    /// Default perspective upperright y.
    pub const DEFAULT_PERSPECTIVE_UPPERRIGHT_Y: f32 = 0.0;
    /// Default perspective lowerright x.
    pub const DEFAULT_PERSPECTIVE_LOWERRIGHT_X: f32 = 1.0;
    /// Default perspective lowerright y.
    pub const DEFAULT_PERSPECTIVE_LOWERRIGHT_Y: f32 = 1.0;
    /// Default perspective lowerleft x.
    pub const DEFAULT_PERSPECTIVE_LOWERLEFT_X: f32 = 0.0;
    /// Default perspective lowerleft y.
    pub const DEFAULT_PERSPECTIVE_LOWERLEFT_Y: f32 = 1.0;
    /// Default crop left.
    pub const DEFAULT_CROP_LEFT: f32 = 0.0;
    /// Default crop top.
    pub const DEFAULT_CROP_TOP: f32 = 0.0;
    /// Default crop right.
    pub const DEFAULT_CROP_RIGHT: f32 = 1.0;
    /// Default crop bottom.
    pub const DEFAULT_CROP_BOTTOM: f32 = 1.0;
    /// Default duration.
    pub const DEFAULT_DURATION: i32 = 0;
    /// Default defer.
    pub const DEFAULT_DEFER: bool = false;
    /// Default mipmap.
    pub const DEFAULT_MIPMAP: bool = false;
    /// Default blendmode.
    pub const DEFAULT_BLENDMODE: &str = "Normal";
    /// Default tween.
    pub const DEFAULT_TWEEN: &str = "Linear";
    /// Default direction.
    pub const DEFAULT_DIRECTION: &str = "RIGHT";
    /// Default transition.
    pub const DEFAULT_TRANSITION: &str = "CUT";
    /// Default chromakey.
    pub const DEFAULT_CHROMAKEY: &str = "None";
}

/// `Appearance::`
pub mod appearance {
    /// Curve theme.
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
    /// Default transparent color.
    pub const DEFAULT_TRANSPARENT_COLOR: &str = "Transparent";
    // Reds
    /// Bright red color.
    pub const BRIGHT_RED_COLOR: &str = "rgba(220, 50, 50, 128)";
    /// Dark red color.
    pub const DARK_RED_COLOR: &str = "rgba(150, 25, 25, 160)";
    /// Soft red color.
    pub const SOFT_RED_COLOR: &str = "rgba(200, 85, 85, 100)";
    /// Rose color.
    pub const ROSE_COLOR: &str = "rgba(200, 60, 100, 128)";
    // Oranges
    /// Orange color.
    pub const ORANGE_COLOR: &str = "rgba(220, 120, 30, 128)";
    /// Burnt orange color.
    pub const BURNT_ORANGE_COLOR: &str = "rgba(180, 80, 20, 140)";
    /// Peach color.
    pub const PEACH_COLOR: &str = "rgba(220, 160, 100, 100)";
    // Yellows
    /// Gold color.
    pub const GOLD_COLOR: &str = "rgba(200, 170, 40, 128)";
    /// Yellow color.
    pub const YELLOW_COLOR: &str = "rgba(210, 195, 50, 112)";
    /// Amber color.
    pub const AMBER_COLOR: &str = "rgba(200, 150, 30, 128)";
    // Greens
    /// Green color.
    pub const GREEN_COLOR: &str = "rgba(50, 160, 50, 128)";
    /// Dark green color.
    pub const DARK_GREEN_COLOR: &str = "rgba(30, 110, 30, 150)";
    /// Lime color.
    pub const LIME_COLOR: &str = "rgba(120, 185, 40, 120)";
    /// Olive color.
    pub const OLIVE_COLOR: &str = "rgba(110, 130, 40, 128)";
    /// Teal color.
    pub const TEAL_COLOR: &str = "rgba(40, 150, 140, 128)";
    /// Mint color.
    pub const MINT_COLOR: &str = "rgba(80, 190, 140, 100)";
    // Blues
    /// Blue color.
    pub const BLUE_COLOR: &str = "rgba(50, 100, 200, 128)";
    /// Dark blue color.
    pub const DARK_BLUE_COLOR: &str = "rgba(30, 60, 150, 150)";
    /// Light blue color.
    pub const LIGHT_BLUE_COLOR: &str = "rgba(100, 165, 220, 100)";
    /// Sky blue color.
    pub const SKY_BLUE_COLOR: &str = "rgba(70, 150, 210, 112)";
    /// Navy color.
    pub const NAVY_COLOR: &str = "rgba(25, 40, 110, 160)";
    /// Cyan color.
    pub const CYAN_COLOR: &str = "rgba(40, 180, 200, 112)";
    // Purples
    /// Purple color.
    pub const PURPLE_COLOR: &str = "rgba(130, 60, 180, 128)";
    /// Dark purple color.
    pub const DARK_PURPLE_COLOR: &str = "rgba(80, 30, 130, 150)";
    /// Lavender color.
    pub const LAVENDER_COLOR: &str = "rgba(150, 120, 200, 100)";
    /// Magenta color.
    pub const MAGENTA_COLOR: &str = "rgba(180, 50, 150, 128)";
    // Neutrals & Browns
    /// Brown color.
    pub const BROWN_COLOR: &str = "rgba(120, 70, 30, 140)";
    /// Warm gray color.
    pub const WARM_GRAY_COLOR: &str = "rgba(140, 115, 100, 120)";
    /// Cool gray color.
    pub const COOL_GRAY_COLOR: &str = "rgba(90, 105, 125, 120)";
    /// Charcoal color.
    pub const CHARCOAL_COLOR: &str = "rgba(60, 60, 75, 160)";
}

/// `Stylesheet::`
pub mod stylesheet {
    /// Default border color.
    pub const DEFAULT_BORDER_COLOR: &str = "42, 42, 42, 255";
}

/// `TemplateData::`
pub mod template_data {
    /// Default component data XML.
    pub const DEFAULT_COMPONENT_DATA_XML: &str = "<componentData id=\\\"#KEY\\\"><data id=\\\"text\\\" value=\\\"#VALUE\\\"/></componentData>";
}

/// `Output::`
pub mod output {
    /// Default channel.
    pub const DEFAULT_CHANNEL: i32 = 1;
    /// Default videolayer.
    pub const DEFAULT_VIDEOLAYER: i32 = 10;
    /// Default audio videolayer.
    pub const DEFAULT_AUDIO_VIDEOLAYER: i32 = 30;
    /// Default flash videolayer.
    pub const DEFAULT_FLASH_VIDEOLAYER: i32 = 20;
    /// Default delay.
    pub const DEFAULT_DELAY: i32 = 0;
    /// Default duration.
    pub const DEFAULT_DURATION: i32 = 0;
    /// Default allow GPI.
    pub const DEFAULT_ALLOW_GPI: bool = false;
    /// Default allow remote triggering.
    pub const DEFAULT_ALLOW_REMOTE_TRIGGERING: bool = false;
    /// Default remote trigger id.
    pub const DEFAULT_REMOTE_TRIGGER_ID: &str = "";
    /// Default delay in frames.
    pub const DEFAULT_DELAY_IN_FRAMES: &str = "Frames";
    /// Default delay in milliseconds.
    pub const DEFAULT_DELAY_IN_MILLISECONDS: &str = "Milliseconds";
    /// Default playout command.
    pub const DEFAULT_PLAYOUT_COMMAND: &str = "Play";
}

/// `Audio::`
pub mod audio {
    /// Default name.
    pub const DEFAULT_NAME: &str = "";
    /// Default loop.
    pub const DEFAULT_LOOP: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default use auto.
    pub const DEFAULT_USE_AUTO: bool = false;
}

/// `Movie::`
pub mod movie {
    /// Default name.
    pub const DEFAULT_NAME: &str = "";
    /// Default seek.
    pub const DEFAULT_SEEK: i32 = 0;
    /// Default length.
    pub const DEFAULT_LENGTH: i32 = 0;
    /// Default loop.
    pub const DEFAULT_LOOP: bool = false;
    /// Default freeze on load.
    pub const DEFAULT_FREEZE_ON_LOAD: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default auto play.
    pub const DEFAULT_AUTO_PLAY: bool = false;
    /// Default auto loop.
    pub const DEFAULT_AUTO_LOOP: bool = false;
    /// Default auto loop delay.
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `Html::`
pub mod html {
    /// Default URL.
    pub const DEFAULT_URL: &str = "";
    /// Default freeze on load.
    pub const DEFAULT_FREEZE_ON_LOAD: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default use auto.
    pub const DEFAULT_USE_AUTO: bool = false;
}

/// `Still::`
pub mod still {
    /// Default name.
    pub const DEFAULT_NAME: &str = "";
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default use auto.
    pub const DEFAULT_USE_AUTO: bool = false;
    /// Default auto play.
    pub const DEFAULT_AUTO_PLAY: bool = false;
    /// Default auto loop.
    pub const DEFAULT_AUTO_LOOP: bool = false;
    /// Default auto loop delay.
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `ImageScroller::`
pub mod image_scroller {
    /// Default name.
    pub const DEFAULT_NAME: &str = "";
    /// Default blur.
    pub const DEFAULT_BLUR: i32 = 0;
    /// Default speed.
    pub const DEFAULT_SPEED: i32 = 8;
    /// Default premultiply.
    pub const DEFAULT_PREMULTIPLY: bool = false;
    /// Default progressive.
    pub const DEFAULT_PROGRESSIVE: bool = false;
}

/// `Opacity::`
pub mod opacity {
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Fill::`
pub mod fill {
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Custom::`
pub mod custom {
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Rotation::`
pub mod rotation {
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Anchor::`
pub mod anchor {
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Template::`
pub mod template {
    /// Default flashlayer.
    pub const DEFAULT_FLASHLAYER: i32 = 1;
    /// Default invoke.
    pub const DEFAULT_INVOKE: &str = "";
    /// Default templatename.
    pub const DEFAULT_TEMPLATENAME: &str = "";
    /// Default use stored data.
    pub const DEFAULT_USE_STORED_DATA: bool = false;
    /// Default use uppercase data.
    pub const DEFAULT_USE_UPPERCASE_DATA: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default send as JSON.
    pub const DEFAULT_SEND_AS_JSON: bool = false;
    /// 0=Ignore, 1=innerText, 2=innerHTML
    pub const DEFAULT_NEWLINE_BEHAVIOR: i32 = 2;
    /// Default auto loop.
    pub const DEFAULT_AUTO_LOOP: bool = false;
    /// Default auto loop delay.
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `DeckLinkInput::`
pub mod deck_link_input {
    /// Default device.
    pub const DEFAULT_DEVICE: i32 = 2;
    /// Default format.
    pub const DEFAULT_FORMAT: &str = "PAL";
}

/// `FileRecorder::`
pub mod file_recorder {
    /// Default output.
    pub const DEFAULT_OUTPUT: &str = "Output.mxf";
    /// Default dnxhd codec.
    pub const DEFAULT_DNXHD_CODEC: &str = "dnxhd";
    /// Default h264 codec.
    pub const DEFAULT_H264_CODEC: &str = "h264";
    /// Default dnxhd preset.
    pub const DEFAULT_DNXHD_PRESET: &str = "-codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace";
    /// Default h264 preset.
    pub const DEFAULT_H264_PRESET: &str =
        "-codec:v libx264 -flags:v +ilme+ildct -threads:v 4 -filter:v interlace -preset:v veryfast";
    /// Default codec.
    pub const DEFAULT_CODEC: &str = DEFAULT_DNXHD_CODEC;
    /// Default preset.
    pub const DEFAULT_PRESET: &str = DEFAULT_DNXHD_PRESET;
    /// Default with alpha.
    pub const DEFAULT_WITH_ALPHA: bool = false;
}

/// `SolidColor::`
pub mod solid_color {
    /// Default use auto.
    pub const DEFAULT_USE_AUTO: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default color.
    pub const DEFAULT_COLOR: &str = "#FF000000";
}

/// `FadeToBlack::`
pub mod fade_to_black {
    /// Default use auto.
    pub const DEFAULT_USE_AUTO: bool = false;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    /// Default color.
    pub const DEFAULT_COLOR: &str = "#00000000";
    /// Default duration.
    pub const DEFAULT_DURATION: i32 = 12;
    /// Default transition.
    pub const DEFAULT_TRANSITION: &str = "MIX";
}

/// `Library::`
pub mod library {
    /// Tools page index.
    pub const TOOLS_PAGE_INDEX: i32 = 0;
    /// Audio page index.
    pub const AUDIO_PAGE_INDEX: i32 = 1;
    /// Still page index.
    pub const STILL_PAGE_INDEX: i32 = 2;
    /// Template page index.
    pub const TEMPLATE_PAGE_INDEX: i32 = 3;
    /// Movie page index.
    pub const MOVIE_PAGE_INDEX: i32 = 4;
    /// Data page index.
    pub const DATA_PAGE_INDEX: i32 = 5;
    /// Preset page index.
    pub const PRESET_PAGE_INDEX: i32 = 6;
}

/// `Print::`
pub mod print {
    /// Default output.
    pub const DEFAULT_OUTPUT: &str = "Snapshot";
}

/// `ClearOutput::`
pub mod clear_output {
    /// Default clear channel.
    pub const DEFAULT_CLEAR_CHANNEL: bool = true;
    /// Default trigger on next.
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

/// `Group::`
pub mod group {
    /// Default note.
    pub const DEFAULT_NOTE: &str = "";
    /// Default auto play.
    pub const DEFAULT_AUTO_PLAY: bool = false;
    /// Default loop.
    pub const DEFAULT_LOOP: bool = false;
    /// Default auto loop.
    pub const DEFAULT_AUTO_LOOP: bool = false;
    /// Default auto loop delay.
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

/// `TriggerBank::`
pub mod trigger_bank {
    /// Bank count.
    pub const BANK_COUNT: i32 = 9;
}

/// `Rundown::`
pub mod rundown {
    /// Blendmode.
    pub const BLENDMODE: &str = "BLENDMODE";
    /// Brightness.
    pub const BRIGHTNESS: &str = "BRIGHTNESS";
    /// Contrast.
    pub const CONTRAST: &str = "CONTRAST";
    /// Clip.
    pub const CLIP: &str = "CLIP";
    /// Crop.
    pub const CROP: &str = "CROP";
    /// Imagescroller.
    pub const IMAGESCROLLER: &str = "IMAGESCROLLER";
    /// Decklinkinput.
    pub const DECKLINKINPUT: &str = "DECKLINKINPUT";
    /// Ndiinput.
    pub const NDIINPUT: &str = "NDIINPUT";
    /// Print.
    pub const PRINT: &str = "PRINT";
    /// Clearoutput.
    pub const CLEAROUTPUT: &str = "CLEAROUTPUT";
    /// Fill.
    pub const FILL: &str = "FILL";
    /// Gpioutput.
    pub const GPIOUTPUT: &str = "GPIOUTPUT";
    /// Httpget.
    pub const HTTPGET: &str = "HTTPGET";
    /// Httppost.
    pub const HTTPPOST: &str = "HTTPPOST";
    /// Filerecorder.
    pub const FILERECORDER: &str = "FILERECORDER";
    /// Separator.
    pub const SEPARATOR: &str = "SEPARATOR";
    /// Grid.
    pub const GRID: &str = "GRID";
    /// Solidcolor.
    pub const SOLIDCOLOR: &str = "SOLIDCOLOR";
    /// Keyer.
    pub const KEYER: &str = "KEYER";
    /// Levels.
    pub const LEVELS: &str = "LEVELS";
    /// Opacity.
    pub const OPACITY: &str = "OPACITY";
    /// Saturation.
    pub const SATURATION: &str = "SATURATION";
    /// Volume.
    pub const VOLUME: &str = "VOLUME";
    /// HTML.
    pub const HTML: &str = "HTML";
    /// Commit.
    pub const COMMIT: &str = "COMMIT";
    /// Audio.
    pub const AUDIO: &str = "AUDIO";
    /// Still.
    pub const STILL: &str = "STILL";
    /// Template.
    pub const TEMPLATE: &str = "TEMPLATE";
    /// Movie.
    pub const MOVIE: &str = "MOVIE";
    /// Customcommand.
    pub const CUSTOMCOMMAND: &str = "CUSTOMCOMMAND";
    /// Playoutcommand.
    pub const PLAYOUTCOMMAND: &str = "PLAYOUTCOMMAND";
    /// Fadetoblack.
    pub const FADETOBLACK: &str = "FADETOBLACK";
    /// Chromakey.
    pub const CHROMAKEY: &str = "CHROMAKEY";
    /// Oscoutput.
    pub const OSCOUTPUT: &str = "OSCOUTPUT";
    /// Perspective.
    pub const PERSPECTIVE: &str = "PERSPECTIVE";
    /// Rotation.
    pub const ROTATION: &str = "ROTATION";
    /// Reset.
    pub const RESET: &str = "RESET";
    /// Anchor.
    pub const ANCHOR: &str = "ANCHOR";
    /// Routechannel.
    pub const ROUTECHANNEL: &str = "ROUTECHANNEL";
    /// Routevideolayer.
    pub const ROUTEVIDEOLAYER: &str = "ROUTEVIDEOLAYER";
    /// Autoplaygateway.
    pub const AUTOPLAYGATEWAY: &str = "AUTOPLAYGATEWAY";
    /// Focusgateway.
    pub const FOCUSGATEWAY: &str = "FOCUSGATEWAY";
    /// Commandgateway.
    pub const COMMANDGATEWAY: &str = "COMMANDGATEWAY";
    /// Stopautoloops.
    pub const STOPAUTOLOOPS: &str = "STOPAUTOLOOPS";
    /// Shellcommand.
    pub const SHELLCOMMAND: &str = "SHELLCOMMAND";
    /// Maximum number of rundonws.
    pub const MAX_NUMBER_OF_RUNDONWS: i32 = 10;
    /// Default name.
    pub const DEFAULT_NAME: &str = "New Rundown";
    /// Default audio name.
    pub const DEFAULT_AUDIO_NAME: &str = "Audio";
    /// Default still name.
    pub const DEFAULT_STILL_NAME: &str = "Image";
    /// Default imagescroller name.
    pub const DEFAULT_IMAGESCROLLER_NAME: &str = "Image Scroller";
    /// Default template name.
    pub const DEFAULT_TEMPLATE_NAME: &str = "Template";
    /// Default movie name.
    pub const DEFAULT_MOVIE_NAME: &str = "Video";
    /// Default icon width.
    pub const DEFAULT_ICON_WIDTH: i32 = 32;
    /// Default icon height.
    pub const DEFAULT_ICON_HEIGHT: i32 = 32;
    /// Icon width in the compact view.
    pub const COMPACT_ICON_WIDTH: i32 = 16;
    /// Icon height in the compact view.
    pub const COMPACT_ICON_HEIGHT: i32 = 16;
    /// Default item height.
    pub const DEFAULT_ITEM_HEIGHT: i32 = 36;
    /// Item height in the compact view.
    pub const COMPACT_ITEM_HEIGHT: i32 = 21;
    /// Default thumbnail width.
    pub const DEFAULT_THUMBNAIL_WIDTH: i32 = 57;
    /// Default thumbnail height.
    pub const DEFAULT_THUMBNAIL_HEIGHT: i32 = 32;
    /// Thumbnail width in the compact view.
    pub const COMPACT_THUMBNAIL_WIDTH: i32 = 28;
    /// Thumbnail height in the compact view.
    pub const COMPACT_THUMBNAIL_HEIGHT: i32 = 16;
    /// Group indention.
    pub const GROUP_INDENTION: i32 = 65;
}

/// `Panel::`
pub mod panel {
    /// Default preview height.
    pub const DEFAULT_PREVIEW_HEIGHT: i32 = 188;
    /// Default live height.
    pub const DEFAULT_LIVE_HEIGHT: i32 = 188;
    /// Default audiolevels height.
    pub const DEFAULT_AUDIOLEVELS_HEIGHT: i32 = 147;
    /// Default clock height.
    pub const DEFAULT_CLOCK_HEIGHT: i32 = 58;
    /// Preview height in the compact view.
    pub const COMPACT_PREVIEW_HEIGHT: i32 = 25;
    /// Live height in the compact view.
    pub const COMPACT_LIVE_HEIGHT: i32 = 25;
    /// Audiolevels height in the compact view.
    pub const COMPACT_AUDIOLEVELS_HEIGHT: i32 = 25;
    /// Clock height in the compact view.
    pub const COMPACT_CLOCK_HEIGHT: i32 = 25;
    /// Default performance height.
    pub const DEFAULT_PERFORMANCE_HEIGHT: i32 = 110;
    /// Performance height in the compact view.
    pub const COMPACT_PERFORMANCE_HEIGHT: i32 = 25;
    /// Default httplog height.
    pub const DEFAULT_HTTPLOG_HEIGHT: i32 = 200;
    /// Httplog height in the compact view.
    pub const COMPACT_HTTPLOG_HEIGHT: i32 = 25;
    /// Default sheets height.
    pub const DEFAULT_SHEETS_HEIGHT: i32 = 320;
    /// Sheets height in the compact view.
    pub const COMPACT_SHEETS_HEIGHT: i32 = 25;
    /// header + 8 rows of 30 px
    pub const DEFAULT_SHOTBOX_HEIGHT: i32 = 300;
    /// Shotbox height in the compact view.
    pub const COMPACT_SHOTBOX_HEIGHT: i32 = 25;
    /// Default simple inspector height.
    pub const DEFAULT_SIMPLE_INSPECTOR_HEIGHT: i32 = 320;
}

/// `XmlFormatting::`
pub mod xml_formatting {
    /// Enable formatting.
    pub const ENABLE_FORMATTING: bool = true;
    /// Number of spaces.
    pub const NUMBER_OF_SPACES: i32 = 4;
}

/// `Action::`
pub mod action {
    /// `Action::ActionType`
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ActionType {
        /// Fired by a key press.
        KeyPress,
        /// Fired by a GPI pulse.
        GpiPulse,
    }
}

/// `Utils::`
pub mod utils {
    /// `Qt::TimerType`, of which the client only ever names one.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TimerType {
        /// `Qt::PreciseTimer`: millisecond accuracy.
        Precise,
        /// `Qt::CoarseTimer`: within 5% of the interval.
        Coarse,
        /// `Qt::VeryCoarseTimer`: whole seconds.
        VeryCoarse,
    }

    /// Default timer type.
    pub const DEFAULT_TIMER_TYPE: TimerType = TimerType::Precise;
}

/// `ChannelColor::`: the hue a channel number is drawn in.
///
/// The original caches the four settings in function-local statics so the
/// per-frame paint never reads the database; here they are atomics holding
/// the `f64` bits, for the same reason and without a lock.
pub mod channel_color {
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Default angle.
    pub const DEFAULT_ANGLE: f64 = 137.508;
    /// Default offset.
    pub const DEFAULT_OFFSET: f64 = 120.0;
    /// Default saturation.
    pub const DEFAULT_SATURATION: f64 = 0.65;
    /// Default lightness.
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

    /// Hue step, in degrees, between one channel's colour and the next.
    pub fn angle() -> f64 {
        get(&ANGLE)
    }
    /// Hue, in degrees, of channel 1.
    pub fn offset() -> f64 {
        get(&OFFSET)
    }
    /// Saturation of the channel colours.
    pub fn saturation() -> f64 {
        get(&SATURATION)
    }
    /// Lightness of the channel colours.
    pub fn lightness() -> f64 {
        get(&LIGHTNESS)
    }

    /// Sets the angle.
    pub fn set_angle(value: f64) {
        set(&ANGLE, value)
    }
    /// Sets the offset.
    pub fn set_offset(value: f64) {
        set(&OFFSET, value)
    }
    /// Sets the saturation.
    pub fn set_saturation(value: f64) {
        set(&SATURATION, value)
    }
    /// Sets the lightness.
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
        /// Colour of the active-item indicator.
        pub active_indicator: String,
        /// Colour of the autostep highlight.
        pub autostep_highlight: String,
        /// Colour of the preview border.
        pub preview_border: String,
        /// Colour of the PVW button.
        pub pvw_button: String,
        /// Colour of the step button.
        pub step_button: String,
        /// First clock colour.
        pub clock_color1: String,
        /// Second clock colour.
        pub clock_color2: String,
        /// Colour of the clock's shadow.
        pub clock_shadow: String,
        /// Colour of the line between Library sections.
        pub library_section_line: String,

        /// Header line colour of the master panels.
        pub header_line_master: String,
        /// Header block colour of the master panels.
        pub header_block_master: String,
        /// Header text colour of the master panels.
        pub header_text_master: String,
        /// Header line colour of the rundown panels.
        pub header_line_rundown: String,
        /// Header block colour of the rundown panels.
        pub header_block_rundown: String,
        /// Header text colour of the rundown panels.
        pub header_text_rundown: String,
        /// Whether the custom header colours are used.
        pub customize_headers: bool,
        /// Header line colour per panel, overriding the master or rundown one.
        pub line_overrides: HashMap<String, String>,
        /// Header block colour per panel, overriding the master or rundown one.
        pub block_overrides: HashMap<String, String>,
        /// Header text colour per panel, overriding the master or rundown one.
        pub text_overrides: HashMap<String, String>,
    }

    impl ColorCache {
        /// `ColorCache::lineOverride(panel)`: empty when none is set.
        pub fn line_override(&self, panel: &str) -> String {
            self.line_overrides.get(panel).cloned().unwrap_or_default()
        }
        /// `ColorCache::blockOverride(panel)`: empty when none is set.
        pub fn block_override(&self, panel: &str) -> String {
            self.block_overrides.get(panel).cloned().unwrap_or_default()
        }
        /// `ColorCache::textOverride(panel)`: empty when none is set.
        pub fn text_override(&self, panel: &str) -> String {
            self.text_overrides.get(panel).cloned().unwrap_or_default()
        }
        /// Sets the line override.
        pub fn set_line_override(&mut self, panel: &str, value: &str) {
            self.line_overrides
                .insert(panel.to_string(), value.to_string());
        }
        /// Sets the block override.
        pub fn set_block_override(&mut self, panel: &str, value: &str) {
            self.block_overrides
                .insert(panel.to_string(), value.to_string());
        }
        /// Sets the text override.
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
