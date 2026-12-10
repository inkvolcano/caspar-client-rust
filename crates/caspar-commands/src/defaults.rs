//! The defaults from `Common/Global.h` that the commands use.
//!
//! A local copy of the namespaces the commands need; caspar-common's port of
//! Global.h is the shared home and this module is reconciled with it at merge.

#![allow(dead_code)]

pub mod http {
    pub const DEFAULT_URL: &str = "";
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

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
    pub const FILERECORDER_FRAME_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/frame";
    pub const FILERECORDER_FPS_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/fps";
    pub const FILERECORDER_PATH_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/output/port/#PORT#/file/path";
    pub const VIDEOLAYER_FPS_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/framerate";
    pub const VIDEOLAYER_TIME_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/time";
    pub const VIDEOLAYER_CLIP_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/clip";
    pub const VIDEOLAYER_NAME_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/file/name";
    pub const VIDEOLAYER_PAUSED_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/paused";
    pub const VIDEOLAYER_LOOP_FILTER: &str = "#IPADDRESS#/channel/#CHANNEL#/stage/layer/#VIDEOLAYER#/foreground/loop";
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

pub mod route {
    pub const DEFAULT_FROM_CHANNEL: i32 = 1;
    pub const DEFAULT_FROM_VIDEOLAYER: i32 = 1;
    pub const DEFAULT_OUTPUT_DELAY: i32 = 0;
}

pub mod gpi_output {
    pub const DEFAULT_PORT: i32 = 0;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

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

pub mod audio {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_LOOP: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
}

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

pub mod html {
    pub const DEFAULT_URL: &str = "";
    pub const DEFAULT_FREEZE_ON_LOAD: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
}

pub mod still {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_AUTO_PLAY: bool = false;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

pub mod image_scroller {
    pub const DEFAULT_NAME: &str = "";
    pub const DEFAULT_BLUR: i32 = 0;
    pub const DEFAULT_SPEED: i32 = 8;
    pub const DEFAULT_PREMULTIPLY: bool = false;
    pub const DEFAULT_PROGRESSIVE: bool = false;
}

pub mod opacity {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod fill {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod custom {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod rotation {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod anchor {
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod template {
    pub const DEFAULT_FLASHLAYER: i32 = 1;
    pub const DEFAULT_INVOKE: &str = "";
    pub const DEFAULT_TEMPLATENAME: &str = "";
    pub const DEFAULT_USE_STORED_DATA: bool = false;
    pub const DEFAULT_USE_UPPERCASE_DATA: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_SEND_AS_JSON: bool = false;
    pub const DEFAULT_NEWLINE_BEHAVIOR: i32 = 2;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

pub mod deck_link_input {
    pub const DEFAULT_DEVICE: i32 = 2;
    pub const DEFAULT_FORMAT: &str = "PAL";
}

pub mod file_recorder {
    pub const DEFAULT_OUTPUT: &str = "Output.mxf";
    pub const DEFAULT_DNXHD_CODEC: &str = "dnxhd";
    pub const DEFAULT_H264_CODEC: &str = "h264";
    pub const DEFAULT_DNXHD_PRESET: &str = "-codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace";
    pub const DEFAULT_H264_PRESET: &str = "-codec:v libx264 -flags:v +ilme+ildct -threads:v 4 -filter:v interlace -preset:v veryfast";
    pub const DEFAULT_CODEC: &str = DEFAULT_DNXHD_CODEC;
    pub const DEFAULT_PRESET: &str = DEFAULT_DNXHD_PRESET;
    pub const DEFAULT_WITH_ALPHA: bool = false;
}

pub mod solid_color {
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_COLOR: &str = "#FF000000";
}

pub mod fade_to_black {
    pub const DEFAULT_USE_AUTO: bool = false;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
    pub const DEFAULT_COLOR: &str = "#00000000";
    pub const DEFAULT_DURATION: i32 = 12;
    pub const DEFAULT_TRANSITION: &str = "MIX";
}

pub mod print {
    pub const DEFAULT_OUTPUT: &str = "Snapshot";
}

pub mod clear_output {
    pub const DEFAULT_CLEAR_CHANNEL: bool = true;
    pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;
}

pub mod group {
    pub const DEFAULT_NOTE: &str = "";
    pub const DEFAULT_AUTO_PLAY: bool = false;
    pub const DEFAULT_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP: bool = false;
    pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
}

pub mod trigger_bank {
    pub const BANK_COUNT: i32 = 9;
}

pub mod template_data {
    pub const DEFAULT_COMPONENT_DATA_XML: &str = "<componentData id=\\\"#KEY\\\"><data id=\\\"text\\\" value=\\\"#VALUE\\\"/></componentData>";
}

pub mod color {
    pub const DEFAULT_AUTOPLAYGATEWAY_COLOR: &str = "rgba(0, 150, 136, 128)";
    pub const DEFAULT_FOCUSGATEWAY_COLOR: &str = "rgba(100, 80, 180, 128)";
    pub const DEFAULT_COMMANDGATEWAY_COLOR: &str = "rgba(180, 100, 40, 128)";
    pub const DEFAULT_SEPARATOR_COLOR: &str = "rgba(150, 25, 25, 160)";
    pub const DEFAULT_TRANSPARENT_COLOR: &str = "Transparent";
}

pub mod xml_formatting {
    pub const ENABLE_FORMATTING: bool = true;
    pub const NUMBER_OF_SPACES: usize = 4;
}
