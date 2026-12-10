//! `Common/StreamCommand.h`: the AMCP command that asks a server to send its
//! output to the Live panel.
//!
//! The client decodes nothing here. It tells the *server* to encode a UDP
//! mpegts stream and then plays that, so the cost of the Live panel lands on
//! the playout machine and these parameters are the whole of what decides it.
//!
//! The history behind each choice is in the original header and summarised on
//! each function: build 318 measured the scaler, not x264, as the cost and
//! moved to `fps=25` with `fast_bilinear`; build 319 made the stream plain
//! 4:2:0 with repeated headers so late joiners and common decoders can play it;
//! build 320 sized datagrams to whole transport packets.

const KEY_FILTER: &str = "alphaextract,format=pix_fmts=yuv422p,";
const AUDIO_FILTER: &str = "-filter:a \"pan=stereo|c0=FL|c1=FR\"";

/// Everything after the URL as the client sent it up to build 317, kept
/// character for character (double spaces included) as the "Original" preset.
pub fn original_parameters(quality: i32, key: bool, width: i32, height: i32) -> String {
    if width > 0 && height > 0 {
        return format!(
            "-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency \
             -preset:v ultrafast -filter:v {}scale={width}:{height}  {AUDIO_FILTER}",
            if key { KEY_FILTER } else { "" }
        );
    }
    format!(
        "-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency \
         -preset:v ultrafast {}  {AUDIO_FILTER}",
        if key { "-filter:v alphaextract" } else { "" }
    )
}

/// The default since build 318: at most 25 frames a second, scaled with
/// fast_bilinear - the thumbnail to its size, the Live window to 1280 wide with
/// the channel's own shape.
pub fn default_parameters(quality: i32, key: bool, width: i32, height: i32) -> String {
    let key_filter = if key { KEY_FILTER } else { "" };
    let scale = if width > 0 && height > 0 {
        format!("scale={width}:{height}")
    } else {
        "scale=1280:-2".to_string()
    };
    format!(
        "-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency -preset:v ultrafast \
         -x264-params:v repeat-headers=1 -g:v 25 \
         -filter:v fps=25,{key_filter}{scale}:flags=fast_bilinear,format=yuv420p {AUDIO_FILTER}"
    )
}

/// Fill in the tokens a custom string may carry, so a preset can follow the
/// panel's own quality and size settings.
pub fn expand(parameters: &str, quality: i32, key: bool, width: i32, height: i32) -> String {
    parameters
        .replace("{quality}", &quality.to_string())
        .replace("{width}", &width.max(0).to_string())
        .replace("{height}", &height.max(0).to_string())
        .replace("{key}", if key { KEY_FILTER } else { "" })
        .trim_matches(char::is_whitespace)
        .to_string()
}

/// The parameters to actually send. An empty custom string means the built-in
/// one.
pub fn parameters_for(custom: &str, quality: i32, key: bool, width: i32, height: i32) -> String {
    let trimmed = custom.trim_matches(char::is_whitespace);
    if trimmed.is_empty() {
        return default_parameters(quality, key, width, height);
    }
    expand(trimmed, quality, key, width, height)
}

/// Where the stream goes. The server substitutes the client's address for the
/// placeholder, which is why it is sent literally. `pkt_size=1316` is seven
/// whole 188-byte transport packets per datagram (build 320).
pub fn stream_url(port: i32) -> String {
    format!("udp://<client_ip_address>:{port}?pkt_size=1316")
}

/// The AMCP `ADD ... STREAM` line that starts a stream of `channel` on `port`.
pub fn build_add(channel: i32, port: i32, parameters: &str) -> String {
    format!("ADD {channel} STREAM {} {parameters}", stream_url(port))
}

/// The same address, or the server would not find the stream to remove.
pub fn build_remove(channel: i32, port: i32) -> String {
    format!("REMOVE {channel} STREAM {}", stream_url(port))
}

/// A stream settings preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    /// Name shown in the list.
    pub name: &'static str,
    /// FFmpeg parameters it sets.
    pub parameters: &'static str,
    /// What it trades.
    pub note: &'static str,
}

/// Starting points offered in the settings tab. Each says what it trades.
pub fn presets() -> Vec<Preset> {
    vec![
        Preset {
            name: "Default",
            parameters: "",
            note: "At most 25 frames a second with a cheap scaler: about half the server CPU of the \
                   original string for the panel, a third less for the Live window (measured, build 318). \
                   Plain 4:2:0 with its headers repeated, so any decoder can play it and a late start \
                   recovers within a second (build 319).",
        },
        Preset {
            name: "Original (up to build 317)",
            parameters: "-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency \
                         -preset:v ultrafast -filter:v {key}scale={width}:{height} \
                         -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            note: "What the client always sent: every frame, bicubic scaling, the full picture in \
                   the Live window. For a server that will not take the default.",
        },
        Preset {
            name: "Lowest server CPU (12.5 frames a second)",
            parameters: "-format mpegts -codec:v libx264 -crf:v {quality} -tune:v zerolatency \
                         -preset:v ultrafast -x264-params:v repeat-headers=1 -g:v 13 \
                         -filter:v fps=12.5,{key}scale={width}:{height}:flags=fast_bilinear,format=yuv420p \
                         -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            note: "A choppier preview for less work. In the Live window it sends the full picture.",
        },
        Preset {
            name: "mpeg2video",
            parameters: "-format mpegts -codec:v mpeg2video -q:v 8 -filter:v {key}scale={width}:{height} \
                         -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            note: "A different encoder. Measured on a 2.5 server it was hardly cheaper than x264 - \
                   the scaling was the cost - so it is only worth trying if x264 itself is the problem.",
        },
    ]
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-streamcommand.cpp`.
    use super::*;

    #[test]
    fn the_original_is_kept_exactly() {
        assert_eq!(
            original_parameters(23, false, 288, 162),
            "-format mpegts -codec:v libx264 -crf:v 23 -tune:v zerolatency \
             -preset:v ultrafast -filter:v scale=288:162  \
             -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            "the sized form is unchanged"
        );
        assert_eq!(
            original_parameters(23, false, 0, 0),
            "-format mpegts -codec:v libx264 -crf:v 23 -tune:v zerolatency \
             -preset:v ultrafast   -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            "the full-size form is unchanged"
        );
    }

    #[test]
    fn the_default_is_the_measured_one() {
        assert_eq!(
            default_parameters(23, false, 288, 162),
            "-format mpegts -codec:v libx264 -crf:v 23 -tune:v zerolatency -preset:v ultrafast \
             -x264-params:v repeat-headers=1 -g:v 25 \
             -filter:v fps=25,scale=288:162:flags=fast_bilinear,format=yuv420p -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            "the panel: 25 fps, fast_bilinear, its own size, 4:2:0 with repeated headers"
        );
        assert_eq!(
            default_parameters(23, false, 0, 0),
            "-format mpegts -codec:v libx264 -crf:v 23 -tune:v zerolatency -preset:v ultrafast \
             -x264-params:v repeat-headers=1 -g:v 25 \
             -filter:v fps=25,scale=1280:-2:flags=fast_bilinear,format=yuv420p -filter:a \"pan=stereo|c0=FL|c1=FR\"",
            "the window: 1280 wide, the channel's shape kept"
        );

        let mut found = false;
        for preset in presets() {
            if preset.name.starts_with("Original") {
                found = true;
                assert_eq!(
                    parameters_for(preset.parameters, 23, false, 288, 162),
                    original_parameters(23, false, 288, 162).replace("  ", " "),
                    "the Original preset sends the original string"
                );
            }
            assert!(
                !preset.parameters.contains(" -an"),
                "no preset drops the audio: on a 2.5 server that stream never arrives"
            );
        }
        assert!(found, "the original string is offered as a preset");
    }

    #[test]
    fn the_key_channel_form_is_unchanged_too() {
        assert!(
            default_parameters(23, true, 288, 162)
                .contains("fps=25,alphaextract,format=pix_fmts=yuv422p,scale=288:162"),
            "a key channel still extracts alpha before scaling"
        );
        assert!(
            default_parameters(23, true, 0, 0)
                .contains("fps=25,alphaextract,format=pix_fmts=yuv422p,scale=1280:-2"),
            "and in the window it extracts alpha too"
        );
        assert!(
            original_parameters(23, true, 0, 0).contains("-filter:v alphaextract"),
            "the original full-size key form is kept"
        );
    }

    #[test]
    fn nothing_overridden_means_the_default() {
        assert_eq!(
            parameters_for("", 23, false, 288, 162),
            default_parameters(23, false, 288, 162),
            "an empty override is the default"
        );
        assert_eq!(
            parameters_for("   ", 23, false, 288, 162),
            default_parameters(23, false, 288, 162),
            "and so is one of only spaces"
        );
    }

    #[test]
    fn an_override_replaces_everything_after_the_url() {
        assert_eq!(
            parameters_for("-format mpegts -codec:v mjpeg", 23, false, 288, 162),
            "-format mpegts -codec:v mjpeg",
            "an override is used as written"
        );
        assert!(
            !parameters_for("-codec:v mjpeg", 23, false, 288, 162).contains("libx264"),
            "and nothing of the default survives it"
        );
    }

    #[test]
    fn the_placeholders_follow_the_settings() {
        assert_eq!(
            parameters_for(
                "-crf:v {quality} -filter:v {key}scale={width}:{height}",
                18,
                false,
                320,
                180
            ),
            "-crf:v 18 -filter:v scale=320:180",
            "quality and size are filled in"
        );
        assert_eq!(
            parameters_for("-filter:v {key}scale={width}:{height}", 18, true, 320, 180),
            "-filter:v alphaextract,format=pix_fmts=yuv422p,scale=320:180",
            "and the key filter appears only for a key channel"
        );
        assert!(
            !parameters_for("-filter:v {key}scale=1:1", 18, false, 1, 1).contains("alphaextract"),
            "and vanishes cleanly when there is no key"
        );
    }

    #[test]
    fn the_command_keeps_its_shape() {
        let add = build_add(1, 9250, "-format mpegts");
        assert_eq!(
            add, "ADD 1 STREAM udp://<client_ip_address>:9250?pkt_size=1316 -format mpegts",
            "the add command has its placeholder, its port and whole-packet datagrams"
        );
        assert_eq!(
            build_remove(1, 9250),
            "REMOVE 1 STREAM udp://<client_ip_address>:9250?pkt_size=1316",
            "and the remove command names the same address"
        );
        assert!(
            add.starts_with("ADD 1 STREAM udp://<client_ip_address>:9250"),
            "the address placeholder is never expanded here"
        );
    }

    #[test]
    fn every_preset_is_usable() {
        let presets = presets();
        assert!(presets.len() >= 3, "there is more than one thing to try");
        assert!(
            presets[0].parameters.is_empty(),
            "the first preset restores the default by being empty"
        );
        for preset in &presets {
            assert!(!preset.name.is_empty(), "every preset has a name");
            assert!(
                !preset.note.is_empty(),
                "\"{}\" says what it trades",
                preset.name
            );
            if preset.parameters.is_empty() {
                continue;
            }
            assert!(
                preset.parameters.contains("-format mpegts"),
                "\"{}\" still asks for mpegts",
                preset.name
            );
            assert!(
                preset.parameters.contains("-codec:v"),
                "\"{}\" still names a video encoder",
                preset.name
            );
            let expanded = parameters_for(preset.parameters, 23, false, 288, 162);
            assert!(
                !expanded.contains('{') && !expanded.contains('}'),
                "\"{}\" leaves no placeholder behind",
                preset.name
            );
        }
    }
}
