//! Every command `CasparDevice` sends, as the text it sends.
//!
//! Each function is the C++ method of the same name (in snake case) and
//! returns exactly the string the original passes to `writeMessage`, spaces
//! from empty optional parts included: `PLAY 1-10 "AMB" MIX 20 Linear RIGHT   `
//! has three trailing spaces because SEEK, LENGTH and LOOP were all off. The
//! connection trims each message before it goes on the wire, as the original
//! does, but the as-run log is handed the untrimmed text, so it is kept.
//!
//! Methods the original overloads on argument count take a `_tween` (with a
//! duration and easing) or `_delay` (with a frame delay) suffix here.
//!
//! One deliberate difference: Qt's chained `QString::arg` substitutes `%N`
//! sequences found in an earlier argument, so a clip named `50%2` was sent
//! mangled. These builders insert each value once, as written.

use caspar_common::stream_command;

/// A float as `QString::arg(float)` writes it.
fn g(value: f32) -> String {
    qtcompat::fmt_g(value as f64)
}

fn flag(on: bool, word: &'static str) -> &'static str {
    if on {
        word
    } else {
        ""
    }
}

fn bit(on: bool) -> &'static str {
    if on {
        "1"
    } else {
        "0"
    }
}

fn defer(on: bool) -> &'static str {
    flag(on, "DEFER")
}

// ------------------------------------------------------------------ queries --

pub fn refresh_data() -> String {
    "DATA LIST".into()
}
pub fn refresh_flash_version() -> String {
    "VERSION FLASH".into()
}
pub fn refresh_server_version() -> String {
    "VERSION SERVER".into()
}
pub fn refresh_template_host_version() -> String {
    "VERSION TEMPLATEHOST".into()
}
pub fn refresh_media() -> String {
    "CLS".into()
}
pub fn refresh_template() -> String {
    "TLS".into()
}
pub fn refresh_channels() -> String {
    "INFO".into()
}
pub fn refresh_thumbnail() -> String {
    "THUMBNAIL LIST".into()
}
pub fn retrieve_thumbnail(name: &str) -> String {
    format!("THUMBNAIL RETRIEVE \"{name}\"")
}
pub fn send_command(command: &str) -> String {
    command.to_string()
}

// ---------------------------------------------------------------- transport --

pub fn clear_channel(channel: i32) -> String {
    format!("CLEAR {channel}")
}
pub fn clear_mixer_channel(channel: i32) -> String {
    format!("MIXER {channel} CLEAR")
}
pub fn clear_videolayer(channel: i32, videolayer: i32) -> String {
    format!("CLEAR {channel}-{videolayer}")
}
pub fn clear_mixer_videolayer(channel: i32, videolayer: i32) -> String {
    format!("MIXER {channel}-{videolayer} CLEAR")
}
pub fn pause(channel: i32, videolayer: i32) -> String {
    format!("PAUSE {channel}-{videolayer}")
}
pub fn resume(channel: i32, videolayer: i32) -> String {
    format!("RESUME {channel}-{videolayer}")
}
pub fn stop(channel: i32, videolayer: i32) -> String {
    format!("STOP {channel}-{videolayer}")
}
pub fn play(channel: i32, videolayer: i32) -> String {
    format!("PLAY {channel}-{videolayer}")
}
pub fn print(channel: i32, output: &str) -> String {
    format!("ADD {channel} IMAGE \"{output}\"")
}

// ------------------------------------------------------------------- routes --

pub fn load_route_channel(to_channel: i32, to_videolayer: i32, from_channel: i32) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}")
}
pub fn load_route_channel_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    output_delay: i32,
) -> String {
    format!(
        "LOADBG {to_channel}-{to_videolayer} route://{from_channel} FRAMES_DELAY {output_delay}"
    )
}
pub fn play_route_channel(to_channel: i32, to_videolayer: i32, from_channel: i32) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel}")
}
pub fn play_route_channel_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    output_delay: i32,
) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel} FRAMES_DELAY {output_delay}")
}
pub fn load_route_videolayer(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer}")
}
pub fn load_route_videolayer_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
    output_delay: i32,
) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer} FRAMES_DELAY {output_delay}")
}
pub fn play_route_videolayer(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer}")
}
pub fn play_route_videolayer_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
    output_delay: i32,
) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer} FRAMES_DELAY {output_delay}")
}

// ---------------------------------------------------------------- templates --

pub fn add_template(
    channel: i32,
    videolayer: i32,
    flashlayer: i32,
    name: &str,
    play_on_load: bool,
) -> String {
    format!(
        "CG {channel}-{videolayer} ADD {flashlayer} \"{name}\" {}",
        bit(play_on_load)
    )
}

/// The original writes the name unquoted and the play flag quoted in this
/// form, unlike every other template command. Kept: servers accept it, and
/// changing what is sent is not this port's call.
pub fn add_template_data(
    channel: i32,
    videolayer: i32,
    flashlayer: i32,
    name: &str,
    play_on_load: bool,
    data: &str,
) -> String {
    format!(
        "CG {channel}-{videolayer} ADD {flashlayer} {name} \"{}\" \"{data}\"",
        bit(play_on_load)
    )
}

/// The label is escaped, because an HTML template's invoke can carry
/// parameters with quotes in them.
pub fn invoke_template(channel: i32, videolayer: i32, flashlayer: i32, label: &str) -> String {
    let value = label.replace('\\', "\\\\").replace('"', "\\\"");
    format!("CG {channel}-{videolayer} INVOKE {flashlayer} \"{value}\"")
}
pub fn next_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} NEXT {flashlayer}")
}
pub fn play_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} PLAY {flashlayer}")
}
pub fn play_template_name(channel: i32, videolayer: i32, flashlayer: i32, name: &str) -> String {
    format!("CG {channel}-{videolayer} ADD {flashlayer} \"{name}\" 1")
}
pub fn play_template_data(
    channel: i32,
    videolayer: i32,
    flashlayer: i32,
    name: &str,
    data: &str,
) -> String {
    format!("CG {channel}-{videolayer} ADD {flashlayer} \"{name}\" 1 \"{data}\"")
}
pub fn remove_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} REMOVE {flashlayer}")
}
pub fn stop_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} STOP {flashlayer}")
}
pub fn update_template(channel: i32, videolayer: i32, flashlayer: i32, data: &str) -> String {
    format!("CG {channel}-{videolayer} UPDATE {flashlayer} \"{data}\"")
}

// -------------------------------------------------------------------- media --

/// With AUTO, PLAY becomes a LOADBG that the server starts when the layer in
/// front finishes; this is how the client's autoplay chains clips.
#[allow(clippy::too_many_arguments)]
pub fn play_html(
    channel: i32,
    videolayer: i32,
    url: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    use_auto: bool,
) -> String {
    if use_auto {
        return load_html(
            channel, videolayer, url, transition, duration, easing, direction, false, use_auto,
        );
    }
    format!(
        "PLAY {channel}-{videolayer} [HTML] \"{url}\" {transition} {duration} {easing} {direction}"
    )
}

#[allow(clippy::too_many_arguments)]
pub fn load_html(
    channel: i32,
    videolayer: i32,
    url: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    freeze_on_load: bool,
    use_auto: bool,
) -> String {
    format!(
        "{} {channel}-{videolayer} [HTML] \"{url}\" {transition} {duration} {easing} {direction} {}",
        if freeze_on_load { "LOAD" } else { "LOADBG" },
        flag(use_auto, "AUTO")
    )
}

fn seek_part(seek: i32) -> String {
    if seek > 0 {
        format!("SEEK {seek}")
    } else {
        String::new()
    }
}

fn length_part(length: i32) -> String {
    if length > 0 {
        format!("LENGTH {length}")
    } else {
        String::new()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn play_movie(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    seek: i32,
    length: i32,
    looping: bool,
    use_auto: bool,
) -> String {
    if use_auto {
        return load_movie(
            channel, videolayer, name, transition, duration, easing, direction, seek, length,
            looping, false, use_auto,
        );
    }
    format!(
        "PLAY {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {} {} {}",
        seek_part(seek),
        length_part(length),
        flag(looping, "LOOP")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn load_movie(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    seek: i32,
    length: i32,
    looping: bool,
    freeze_on_load: bool,
    use_auto: bool,
) -> String {
    format!(
        "{} {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {} {} {} {}",
        if freeze_on_load { "LOAD" } else { "LOADBG" },
        seek_part(seek),
        length_part(length),
        flag(looping, "LOOP"),
        flag(use_auto, "AUTO")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn play_audio(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    looping: bool,
    use_auto: bool,
) -> String {
    if use_auto {
        return load_audio(
            channel, videolayer, name, transition, duration, easing, direction, looping, use_auto,
        );
    }
    format!(
        "PLAY {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {}",
        flag(looping, "LOOP")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn load_audio(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    looping: bool,
    use_auto: bool,
) -> String {
    format!(
        "LOADBG {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {} {}",
        flag(looping, "LOOP"),
        flag(use_auto, "AUTO")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn play_color(
    channel: i32,
    videolayer: i32,
    color: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    use_auto: bool,
) -> String {
    if use_auto {
        return load_color(
            channel, videolayer, color, transition, duration, easing, direction, use_auto,
        );
    }
    format!("PLAY {channel}-{videolayer} \"{color}\" {transition} {duration} {easing} {direction}")
}

#[allow(clippy::too_many_arguments)]
pub fn load_color(
    channel: i32,
    videolayer: i32,
    color: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    use_auto: bool,
) -> String {
    format!(
        "LOADBG {channel}-{videolayer} \"{color}\" {transition} {duration} {easing} {direction} {}",
        flag(use_auto, "AUTO")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn play_still(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    use_auto: bool,
) -> String {
    if use_auto {
        return load_still(
            channel, videolayer, name, transition, duration, easing, direction, use_auto,
        );
    }
    format!("PLAY {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction}")
}

#[allow(clippy::too_many_arguments)]
pub fn load_still(
    channel: i32,
    videolayer: i32,
    name: &str,
    transition: &str,
    duration: i32,
    easing: &str,
    direction: &str,
    use_auto: bool,
) -> String {
    // The original's format string has seven placeholders and is given eight
    // arguments, so Qt drops the last one: AUTO is never sent for a still.
    // Kept, because sending it would change what plays on air - a still would
    // start by itself when the layer in front of it ends.
    let _ = use_auto;
    format!("LOADBG {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction}")
}

// ---------------------------------------------------------------- consumers --

/// The consumer's index is the CRC-16 of the file name, so the same name
/// finds the same consumer to remove - including one the C++ client started.
pub fn file_recorder_index(filename: &str) -> u16 {
    qtcompat::checksum(filename.as_bytes())
}

pub fn start_file_recorder(channel: i32, filename: &str, preset: &str, with_alpha: bool) -> String {
    format!(
        "ADD {channel}-{} FILE \"{filename}\" {preset} {}",
        file_recorder_index(filename),
        flag(with_alpha, "SEPARATE_KEY")
    )
}

pub fn stop_file_recorder(channel: i32, filename: &str) -> String {
    format!("REMOVE {channel}-{} FILE", file_recorder_index(filename))
}

/// `parameters` overrides what is sent after the URL; empty means the built-in
/// default. See [`caspar_common::stream_command`].
pub fn start_stream(
    channel: i32,
    port: i32,
    quality: i32,
    key: bool,
    parameters: &str,
    width: i32,
    height: i32,
) -> String {
    stream_command::build_add(
        channel,
        port,
        &stream_command::parameters_for(parameters, quality, key, width, height),
    )
}

pub fn stop_stream(channel: i32, port: i32) -> String {
    stream_command::build_remove(channel, port)
}

// ---------------------------------------------------------------- producers --

pub fn play_device_input(channel: i32, videolayer: i32, device: i32, format: &str) -> String {
    format!("PLAY {channel}-{videolayer} DECKLINK DEVICE {device} FORMAT {format}")
}
pub fn load_device_input(channel: i32, videolayer: i32, device: i32, format: &str) -> String {
    format!("LOADBG {channel}-{videolayer} DECKLINK DEVICE {device} FORMAT {format}")
}

#[allow(clippy::too_many_arguments)]
pub fn play_image_scroll(
    channel: i32,
    videolayer: i32,
    name: &str,
    blur: i32,
    speed: i32,
    premultiply: bool,
    progressive: bool,
) -> String {
    format!(
        "PLAY {channel}-{videolayer} \"{name}\" BLUR {blur} SPEED {speed} {} {}",
        flag(premultiply, "PREMULTIPLY"),
        flag(progressive, "PROGRESSIVE")
    )
}

#[allow(clippy::too_many_arguments)]
pub fn load_image_scroll(
    channel: i32,
    videolayer: i32,
    name: &str,
    blur: i32,
    speed: i32,
    premultiply: bool,
    progressive: bool,
) -> String {
    format!(
        "LOADBG {channel}-{videolayer} \"{name}\" BLUR {blur} SPEED {speed} {} {}",
        flag(premultiply, "PREMULTIPLY"),
        flag(progressive, "PROGRESSIVE")
    )
}

// -------------------------------------------------------------------- mixer --

pub fn set_reset(channel: i32, videolayer: i32) -> String {
    format!("MIXER {channel}-{videolayer} CLEAR")
}
pub fn set_commit(channel: i32) -> String {
    format!("MIXER {channel} COMMIT")
}
pub fn set_master_volume(channel: i32, master_volume: f32) -> String {
    format!("MIXER {channel} MASTERVOLUME {}", g(master_volume))
}
pub fn set_loop(channel: i32, videolayer: i32, looping: bool) -> String {
    format!("CALL {channel}-{videolayer} LOOP {}", bit(looping))
}
pub fn set_chroma(
    channel: i32,
    videolayer: i32,
    key: &str,
    threshold: f32,
    spread: f32,
    spill: f32,
) -> String {
    format!(
        "MIXER {channel}-{videolayer} CHROMA {key} {} {} {}",
        g(threshold),
        g(spread),
        g(spill)
    )
}
pub fn set_blend_mode(channel: i32, videolayer: i32, blend_mode: &str) -> String {
    format!("MIXER {channel}-{videolayer} BLEND {blend_mode}")
}
pub fn set_grid(channel: i32, grid: i32, duration: i32, easing: &str, defer_: bool) -> String {
    format!(
        "MIXER {channel} GRID {grid} {duration} {easing} {}",
        defer(defer_)
    )
}
pub fn set_keyer(channel: i32, videolayer: i32, keyer: i32, defer_: bool) -> String {
    format!(
        "MIXER {channel}-{videolayer} KEYER {keyer} {}",
        defer(defer_)
    )
}

/// The single-value mixer properties all share two shapes: immediate, and
/// tweened over a duration with an easing.
macro_rules! single_value {
    ($name:ident, $tween:ident, $word:literal) => {
        pub fn $name(channel: i32, videolayer: i32, value: f32, defer_: bool) -> String {
            format!(
                concat!("MIXER {}-{} ", $word, " {} {}"),
                channel,
                videolayer,
                g(value),
                defer(defer_)
            )
        }
        pub fn $tween(
            channel: i32,
            videolayer: i32,
            value: f32,
            duration: i32,
            easing: &str,
            defer_: bool,
        ) -> String {
            format!(
                concat!("MIXER {}-{} ", $word, " {} {} {} {}"),
                channel,
                videolayer,
                g(value),
                duration,
                easing,
                defer(defer_)
            )
        }
    };
}

single_value!(set_volume, set_volume_tween, "VOLUME");
single_value!(set_opacity, set_opacity_tween, "OPACITY");
single_value!(set_brightness, set_brightness_tween, "BRIGHTNESS");
single_value!(set_contrast, set_contrast_tween, "CONTRAST");
single_value!(set_saturation, set_saturation_tween, "SATURATION");
single_value!(set_rotation, set_rotation_tween, "ROTATION");

#[allow(clippy::too_many_arguments)]
pub fn set_levels(
    channel: i32,
    videolayer: i32,
    min_in: f32,
    max_in: f32,
    gamma: f32,
    min_out: f32,
    max_out: f32,
    defer_: bool,
) -> String {
    format!(
        "MIXER {channel}-{videolayer} LEVELS {} {} {} {} {} {}",
        g(min_in),
        g(max_in),
        g(gamma),
        g(min_out),
        g(max_out),
        defer(defer_)
    )
}

#[allow(clippy::too_many_arguments)]
pub fn set_levels_tween(
    channel: i32,
    videolayer: i32,
    min_in: f32,
    max_in: f32,
    gamma: f32,
    min_out: f32,
    max_out: f32,
    duration: i32,
    easing: &str,
    defer_: bool,
) -> String {
    format!(
        "MIXER {channel}-{videolayer} LEVELS {} {} {} {} {} {duration} {easing} {}",
        g(min_in),
        g(max_in),
        g(gamma),
        g(min_out),
        g(max_out),
        defer(defer_)
    )
}

fn mipmap(channel: i32, videolayer: i32, use_mipmap: bool) -> String {
    format!("MIXER {channel}-{videolayer} MIPMAP {}", bit(use_mipmap))
}

/// FILL and PERSPECTIVE send MIPMAP first, so the original sends two messages.
#[allow(clippy::too_many_arguments)]
pub fn set_fill(
    channel: i32,
    videolayer: i32,
    position_x: f32,
    position_y: f32,
    scale_x: f32,
    scale_y: f32,
    defer_: bool,
    use_mipmap: bool,
) -> [String; 2] {
    [
        mipmap(channel, videolayer, use_mipmap),
        format!(
            "MIXER {channel}-{videolayer} FILL {} {} {} {} {}",
            g(position_x),
            g(position_y),
            g(scale_x),
            g(scale_y),
            defer(defer_)
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
pub fn set_fill_tween(
    channel: i32,
    videolayer: i32,
    position_x: f32,
    position_y: f32,
    scale_x: f32,
    scale_y: f32,
    duration: i32,
    easing: &str,
    defer_: bool,
    use_mipmap: bool,
) -> [String; 2] {
    [
        mipmap(channel, videolayer, use_mipmap),
        format!(
            "MIXER {channel}-{videolayer} FILL {} {} {} {} {duration} {easing} {}",
            g(position_x),
            g(position_y),
            g(scale_x),
            g(scale_y),
            defer(defer_)
        ),
    ]
}

/// CLIP and CROP share a shape: four values, optionally tweened.
macro_rules! four_value {
    ($name:ident, $tween:ident, $word:literal) => {
        #[allow(clippy::too_many_arguments)]
        pub fn $name(
            channel: i32,
            videolayer: i32,
            a: f32,
            b: f32,
            c: f32,
            d: f32,
            defer_: bool,
        ) -> String {
            format!(
                concat!("MIXER {}-{} ", $word, " {} {} {} {} {}"),
                channel,
                videolayer,
                g(a),
                g(b),
                g(c),
                g(d),
                defer(defer_)
            )
        }
        #[allow(clippy::too_many_arguments)]
        pub fn $tween(
            channel: i32,
            videolayer: i32,
            a: f32,
            b: f32,
            c: f32,
            d: f32,
            duration: i32,
            easing: &str,
            defer_: bool,
        ) -> String {
            format!(
                concat!("MIXER {}-{} ", $word, " {} {} {} {} {} {} {}"),
                channel,
                videolayer,
                g(a),
                g(b),
                g(c),
                g(d),
                duration,
                easing,
                defer(defer_)
            )
        }
    };
}

four_value!(set_clipping, set_clipping_tween, "CLIP");
four_value!(set_crop, set_crop_tween, "CROP");

/// The four corners, upper left then clockwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corners {
    pub upper_left: (f32, f32),
    pub upper_right: (f32, f32),
    pub lower_right: (f32, f32),
    pub lower_left: (f32, f32),
}

impl Corners {
    fn text(&self) -> String {
        [
            self.upper_left.0,
            self.upper_left.1,
            self.upper_right.0,
            self.upper_right.1,
            self.lower_right.0,
            self.lower_right.1,
            self.lower_left.0,
            self.lower_left.1,
        ]
        .iter()
        .map(|v| g(*v))
        .collect::<Vec<_>>()
        .join(" ")
    }
}

pub fn set_perspective(
    channel: i32,
    videolayer: i32,
    corners: Corners,
    defer_: bool,
    use_mipmap: bool,
) -> [String; 2] {
    [
        mipmap(channel, videolayer, use_mipmap),
        format!(
            "MIXER {channel}-{videolayer} PERSPECTIVE {} {}",
            corners.text(),
            defer(defer_)
        ),
    ]
}

pub fn set_perspective_tween(
    channel: i32,
    videolayer: i32,
    corners: Corners,
    duration: i32,
    easing: &str,
    defer_: bool,
    use_mipmap: bool,
) -> [String; 2] {
    [
        mipmap(channel, videolayer, use_mipmap),
        format!(
            "MIXER {channel}-{videolayer} PERSPECTIVE {} {duration} {easing} {}",
            corners.text(),
            defer(defer_)
        ),
    ]
}

pub fn set_anchor(
    channel: i32,
    videolayer: i32,
    position_x: f32,
    position_y: f32,
    defer_: bool,
) -> String {
    format!(
        "MIXER {channel}-{videolayer} ANCHOR {} {} {}",
        g(position_x),
        g(position_y),
        defer(defer_)
    )
}

#[allow(clippy::too_many_arguments)]
pub fn set_anchor_tween(
    channel: i32,
    videolayer: i32,
    position_x: f32,
    position_y: f32,
    duration: i32,
    easing: &str,
    defer_: bool,
) -> String {
    format!(
        "MIXER {channel}-{videolayer} ANCHOR {} {} {duration} {easing} {}",
        g(position_x),
        g(position_y),
        defer(defer_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percent_in_a_name_is_sent_as_written() {
        // The one place this port knowingly differs from the original, whose
        // chained QString::arg turned "50%2" into "50Linear".
        assert_eq!(
            play_still(1, 10, "50%2", "MIX", 20, "Linear", "RIGHT", false),
            "PLAY 1-10 \"50%2\" MIX 20 Linear RIGHT"
        );
    }
}
