//! The port against the original, compiled: `oracle/amcp_oracle.cpp` ran the
//! C++ client's own `CasparDevice` over the cases in `tests/golden/*.cases`
//! and wrote what it did to `*.golden`. These tests run the Rust port over the
//! same cases and require the same output, character for character.
//!
//! Regenerate with `oracle/build.sh /path/to/casparcg-client`.

use caspar_amcp::commands::{self as c, Corners};
use caspar_amcp::notify::{interpret, DeviceEvent};
use caspar_amcp::parser::{LineDecoder, ReplyParser};

const COMMAND_CASES: &str = include_str!("golden/commands.cases");
const COMMAND_GOLDEN: &str = include_str!("golden/commands.golden");
const COMMAND_DIVERGENT: &str = include_str!("golden/commands.divergent");
const REPLY_CASES: &str = include_str!("golden/replies.cases");
const REPLY_GOLDEN: &str = include_str!("golden/replies.golden");
const REPLY_DIVERGENT: &str = include_str!("golden/replies.divergent");
const DECODING_CASES: &str = include_str!("golden/decoding.cases");
const DECODING_GOLDEN: &str = include_str!("golden/decoding.golden");

/// The oracle's `show`: every hidden character made visible, in brackets.
fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for ch in text.chars() {
        match ch {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            other => shown.push(other),
        }
    }
    shown.push(']');
    shown
}

/// The oracle's `unescape`.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.peek() {
                Some('r') => {
                    chars.next();
                    out.push('\r');
                    continue;
                }
                Some('n') => {
                    chars.next();
                    out.push('\n');
                    continue;
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                    continue;
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                    continue;
                }
                _ => {}
            }
        }
        out.push(ch);
    }
    out
}

fn dispatch(a: &[&str]) -> Vec<String> {
    let i = |n: usize| -> i32 { a[n].parse().unwrap_or(0) };
    let f = |n: usize| -> f32 { a[n].parse().unwrap_or(0.0) };
    let s = |n: usize| -> String { unescape(a[n]) };
    let b = |n: usize| -> bool { a[n] == "1" };
    let corners = |n: usize| Corners {
        upper_left: (f(n), f(n + 1)),
        upper_right: (f(n + 2), f(n + 3)),
        lower_right: (f(n + 4), f(n + 5)),
        lower_left: (f(n + 6), f(n + 7)),
    };
    let one = |m: String| vec![m];

    match a[0] {
        "refreshData" => one(c::refresh_data()),
        "refreshMedia" => one(c::refresh_media()),
        "refreshTemplate" => one(c::refresh_template()),
        "refreshChannels" => one(c::refresh_channels()),
        "refreshThumbnail" => one(c::refresh_thumbnail()),
        "refreshFlashVersion" => one(c::refresh_flash_version()),
        "refreshServerVersion" => one(c::refresh_server_version()),
        "refreshTemplateHostVersion" => one(c::refresh_template_host_version()),
        "retrieveThumbnail" => one(c::retrieve_thumbnail(&s(1))),
        "sendCommand" => one(c::send_command(&s(1))),
        "clearChannel" => one(c::clear_channel(i(1))),
        "clearMixerChannel" => one(c::clear_mixer_channel(i(1))),
        "clearVideolayer" => one(c::clear_videolayer(i(1), i(2))),
        "clearMixerVideolayer" => one(c::clear_mixer_videolayer(i(1), i(2))),
        "pause" => one(c::pause(i(1), i(2))),
        "resume" => one(c::resume(i(1), i(2))),
        "stop" => one(c::stop(i(1), i(2))),
        "play" => one(c::play(i(1), i(2))),
        "print" => one(c::print(i(1), &s(2))),
        "loadRouteChannel" => one(c::load_route_channel(i(1), i(2), i(3))),
        "loadRouteChannelDelay" => one(c::load_route_channel_delay(i(1), i(2), i(3), i(4))),
        "playRouteChannel" => one(c::play_route_channel(i(1), i(2), i(3))),
        "playRouteChannelDelay" => one(c::play_route_channel_delay(i(1), i(2), i(3), i(4))),
        "loadRouteVideolayer" => one(c::load_route_videolayer(i(1), i(2), i(3), i(4))),
        "loadRouteVideolayerDelay" => {
            one(c::load_route_videolayer_delay(i(1), i(2), i(3), i(4), i(5)))
        }
        "playRouteVideolayer" => one(c::play_route_videolayer(i(1), i(2), i(3), i(4))),
        "playRouteVideolayerDelay" => {
            one(c::play_route_videolayer_delay(i(1), i(2), i(3), i(4), i(5)))
        }
        "addTemplate" => one(c::add_template(i(1), i(2), i(3), &s(4), b(5))),
        "addTemplateData" => one(c::add_template_data(i(1), i(2), i(3), &s(4), b(5), &s(6))),
        "invokeTemplate" => one(c::invoke_template(i(1), i(2), i(3), &s(4))),
        "nextTemplate" => one(c::next_template(i(1), i(2), i(3))),
        "playTemplate" => one(c::play_template(i(1), i(2), i(3))),
        "playTemplateName" => one(c::play_template_name(i(1), i(2), i(3), &s(4))),
        "playTemplateData" => one(c::play_template_data(i(1), i(2), i(3), &s(4), &s(5))),
        "removeTemplate" => one(c::remove_template(i(1), i(2), i(3))),
        "stopTemplate" => one(c::stop_template(i(1), i(2), i(3))),
        "updateTemplate" => one(c::update_template(i(1), i(2), i(3), &s(4))),
        "playHtml" => one(c::play_html(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadHtml" => one(c::load_html(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "playMovie" => one(c::play_movie(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            i(8),
            i(9),
            b(10),
            b(11),
        )),
        "loadMovie" => one(c::load_movie(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            i(8),
            i(9),
            b(10),
            b(11),
            b(12),
        )),
        "playAudio" => one(c::play_audio(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "loadAudio" => one(c::load_audio(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "playColor" => one(c::play_color(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadColor" => one(c::load_color(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "playStill" => one(c::play_still(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadStill" => one(c::load_still(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "startFileRecorder" => one(c::start_file_recorder(i(1), &s(2), &s(3), b(4))),
        "stopFileRecorder" => one(c::stop_file_recorder(i(1), &s(2))),
        "startStream" => one(c::start_stream(i(1), i(2), i(3), b(4), &s(5), i(6), i(7))),
        "stopStream" => one(c::stop_stream(i(1), i(2))),
        "playDeviceInput" => one(c::play_device_input(i(1), i(2), i(3), &s(4))),
        "loadDeviceInput" => one(c::load_device_input(i(1), i(2), i(3), &s(4))),
        "playImageScroll" => one(c::play_image_scroll(
            i(1),
            i(2),
            &s(3),
            i(4),
            i(5),
            b(6),
            b(7),
        )),
        "loadImageScroll" => one(c::load_image_scroll(
            i(1),
            i(2),
            &s(3),
            i(4),
            i(5),
            b(6),
            b(7),
        )),
        "setCommit" => one(c::set_commit(i(1))),
        "setReset" => one(c::set_reset(i(1), i(2))),
        "setChroma" => one(c::set_chroma(i(1), i(2), &s(3), f(4), f(5), f(6))),
        "setBlendMode" => one(c::set_blend_mode(i(1), i(2), &s(3))),
        "setGrid" => one(c::set_grid(i(1), i(2), i(3), &s(4), b(5))),
        "setKeyer" => one(c::set_keyer(i(1), i(2), i(3), b(4))),
        "setVolume" => one(c::set_volume(i(1), i(2), f(3), b(4))),
        "setVolumeTween" => one(c::set_volume_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setOpacity" => one(c::set_opacity(i(1), i(2), f(3), b(4))),
        "setOpacityTween" => one(c::set_opacity_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setBrightness" => one(c::set_brightness(i(1), i(2), f(3), b(4))),
        "setBrightnessTween" => one(c::set_brightness_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setContrast" => one(c::set_contrast(i(1), i(2), f(3), b(4))),
        "setContrastTween" => one(c::set_contrast_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setSaturation" => one(c::set_saturation(i(1), i(2), f(3), b(4))),
        "setSaturationTween" => one(c::set_saturation_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setRotation" => one(c::set_rotation(i(1), i(2), f(3), b(4))),
        "setRotationTween" => one(c::set_rotation_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setLevels" => one(c::set_levels(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            f(7),
            b(8),
        )),
        "setLevelsTween" => one(c::set_levels_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            f(7),
            i(8),
            &s(9),
            b(10),
        )),
        "setFill" => c::set_fill(i(1), i(2), f(3), f(4), f(5), f(6), b(7), b(8)).to_vec(),
        "setFillTween" => {
            c::set_fill_tween(i(1), i(2), f(3), f(4), f(5), f(6), i(7), &s(8), b(9), b(10)).to_vec()
        }
        "setClipping" => one(c::set_clipping(i(1), i(2), f(3), f(4), f(5), f(6), b(7))),
        "setClippingTween" => one(c::set_clipping_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            i(7),
            &s(8),
            b(9),
        )),
        "setCrop" => one(c::set_crop(i(1), i(2), f(3), f(4), f(5), f(6), b(7))),
        "setCropTween" => one(c::set_crop_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            i(7),
            &s(8),
            b(9),
        )),
        "setPerspective" => c::set_perspective(i(1), i(2), corners(3), b(11), b(12)).to_vec(),
        "setPerspectiveTween" => {
            c::set_perspective_tween(i(1), i(2), corners(3), i(11), &s(12), b(13), b(14)).to_vec()
        }
        "setAnchor" => one(c::set_anchor(i(1), i(2), f(3), f(4), b(5))),
        "setAnchorTween" => one(c::set_anchor_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            i(5),
            &s(6),
            b(7),
        )),
        "setMasterVolume" => one(c::set_master_volume(i(1), f(2))),
        "setLoop" => one(c::set_loop(i(1), i(2), b(3))),
        other => panic!("no Rust counterpart for {other}"),
    }
}

/// Every case file line, as the oracle reads them (it drops the last
/// character of each line, the newline).
fn case_lines(cases: &str) -> impl Iterator<Item = &str> {
    cases
        .split_inclusive('\n')
        .map(|l| l.strip_suffix('\n').unwrap_or(l))
}

/// Output split into blocks: each case line with the lines written for it.
fn blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        if let Some(written) = line.strip_prefix("  ") {
            blocks
                .last_mut()
                .expect("a case first")
                .1
                .push(written.to_string());
        } else {
            blocks.push((line.to_string(), Vec::new()));
        }
    }
    blocks
}

#[test]
fn every_command_is_the_text_the_original_sends() {
    let mut out = String::new();
    for line in case_lines(COMMAND_CASES) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let args: Vec<&str> = line.split('|').collect();
        out.push_str(line);
        out.push('\n');
        for written in dispatch(&args) {
            out.push_str(&format!("  {}\n", show(&written)));
        }
    }

    let ours = blocks(&out);
    let original = blocks(COMMAND_GOLDEN);
    let divergent = blocks(COMMAND_DIVERGENT);
    assert_eq!(
        ours.len(),
        original.len(),
        "as many cases as the original ran"
    );

    for ((case, got), (original_case, wanted)) in ours.iter().zip(original.iter()) {
        assert_eq!(case, original_case);
        match divergent.iter().find(|(c, _)| c == case) {
            Some((_, expected)) => {
                assert_eq!(got, expected, "{case} against commands.divergent");
                assert_ne!(got, wanted, "{case} no longer differs from the original");
            }
            None => assert_eq!(got, wanted, "{case} against the original"),
        }
    }
}

fn describe(event: &DeviceEvent) -> Vec<String> {
    let list = |items: &[String]| items.iter().map(|i| show(i)).collect::<Vec<_>>().join(" ");
    match event {
        DeviceEvent::ConnectionStateChanged { connected } => {
            vec![format!(
                "connectionState {}",
                if *connected { "up" } else { "down" }
            )]
        }
        DeviceEvent::InfoChanged(l) => vec![format!("info {}", list(l))],
        DeviceEvent::InfoSystemChanged(l) => vec![format!("infoSystem {}", list(l))],
        DeviceEvent::VersionChanged(v) => vec![format!("version {}", show(v))],
        DeviceEvent::ResponseChanged(r) => vec![format!("response {}", show(r))],
        // The log line's cue, not one of the original's signals.
        DeviceEvent::Received(_) => Vec::new(),
        DeviceEvent::CommandFailed { code, line } => vec![format!("failed {code} {}", show(line))],
        DeviceEvent::ThumbnailRetrieveChanged(d) => vec![format!("thumbnailRetrieve {}", show(d))],
        DeviceEvent::MediaChanged(items) => std::iter::once(format!("media {}", items.len()))
            .chain(items.iter().map(|m| {
                format!(
                    "  {} {} {} {} {}",
                    show(&m.name),
                    show(&m.kind),
                    show(&m.timecode),
                    m.size,
                    show(&m.timestamp)
                )
            }))
            .collect(),
        DeviceEvent::TemplateChanged(items) => {
            std::iter::once(format!("templates {}", items.len()))
                .chain(items.iter().map(|t| format!("  {}", show(&t.name))))
                .collect()
        }
        DeviceEvent::DataChanged(items) => std::iter::once(format!("data {}", items.len()))
            .chain(items.iter().map(|t| format!("  {}", show(&t.name))))
            .collect(),
        DeviceEvent::ThumbnailChanged(items) => {
            std::iter::once(format!("thumbnails {}", items.len()))
                .chain(items.iter().map(|t| {
                    format!(
                        "  {} {} {}",
                        show(&t.name),
                        show(&t.timestamp),
                        show(&t.size)
                    )
                }))
                .collect()
        }
    }
}

/// The Rust port's run over the reply cases, in the oracle's format.
fn run_replies() -> String {
    let mut out = String::new();
    let mut parser = ReplyParser::new();
    for line in case_lines(REPLY_CASES) {
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with("=== ") {
            parser = ReplyParser::new();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        out.push_str(&format!("< {}\n", show(&unescape(line))));
        let events = match line {
            "!connected" | "!disconnected" => {
                parser.reset();
                vec![DeviceEvent::ConnectionStateChanged {
                    connected: line == "!connected",
                }]
            }
            _ => parser
                .feed_line(&unescape(line))
                .map(|r| interpret(&r))
                .unwrap_or_default(),
        };
        for event in &events {
            for text in describe(event) {
                out.push_str(&format!("  > {text}\n"));
            }
        }
    }
    out
}

/// Split output into its transcripts, by name.
fn sections(text: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = vec![(String::new(), String::new())];
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("=== ") {
            sections.push((name.to_string(), String::new()));
        } else {
            let body = &mut sections.last_mut().unwrap().1;
            body.push_str(line);
            body.push('\n');
        }
    }
    sections
}

#[test]
fn every_reply_is_read_as_the_original_reads_it() {
    let ours = sections(&run_replies());
    let original = sections(REPLY_GOLDEN);
    let divergent = sections(REPLY_DIVERGENT);
    assert_eq!(ours.len(), original.len(), "the same transcripts");

    for ((name, got), (original_name, wanted)) in ours.iter().zip(original.iter()) {
        assert_eq!(name, original_name);
        match divergent.iter().find(|(n, _)| !n.is_empty() && n == name) {
            // The original's failure handling never reset the parser; the port
            // does. Those transcripts are held to the reviewed expectation in
            // replies.divergent, and must still differ from the original - if
            // they stop differing, the original changed and the list is stale.
            Some((_, expected)) => {
                assert_eq!(
                    got, expected,
                    "transcript \"{name}\" against replies.divergent"
                );
                assert_ne!(
                    got, wanted,
                    "transcript \"{name}\" no longer differs from the original"
                );
            }
            None => assert_eq!(got, wanted, "transcript \"{name}\" against the original"),
        }
    }
}

/// `cargo test -p caspar-amcp --test golden -- --ignored --nocapture` prints
/// the port's own run, for reviewing a change to replies.divergent.
#[test]
#[ignore = "prints the port's replies for review; checks nothing"]
fn print_the_ports_replies() {
    print!("{}", run_replies());
}

/// The oracle's `unescapeBytes`: the escapes, plus \xNN for a raw byte.
fn unescape_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'r' => {
                    out.push(b'\r');
                    i += 2;
                    continue;
                }
                b'n' => {
                    out.push(b'\n');
                    i += 2;
                    continue;
                }
                b't' => {
                    out.push(b'\t');
                    i += 2;
                    continue;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                    continue;
                }
                b'x' if i + 3 < bytes.len() => {
                    if let Ok(v) = u8::from_str_radix(&text[i + 2..i + 4], 16) {
                        out.push(v);
                        i += 4;
                        continue;
                    }
                }
                _ => {}
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

#[test]
fn socket_bytes_are_decoded_as_qts_decoder_decodes_them() {
    let mut out = String::new();
    for line in case_lines(DECODING_CASES) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        let mut decoder = LineDecoder::new();
        for chunk in line.split('|') {
            for decoded in decoder.push(&unescape_bytes(chunk)) {
                let units: Vec<String> = decoded.encode_utf16().map(|u| format!("{u:x}")).collect();
                out.push_str(&format!("  {} {}\n", show(&decoded), units.join(" ")));
            }
        }
    }
    let wanted: Vec<&str> = DECODING_GOLDEN.lines().collect();
    let got: Vec<&str> = out.lines().collect();
    for (n, (w, g)) in wanted.iter().zip(got.iter()).enumerate() {
        assert_eq!(g, w, "line {} of decoding.golden", n + 1);
    }
    assert_eq!(got.len(), wanted.len());
}
