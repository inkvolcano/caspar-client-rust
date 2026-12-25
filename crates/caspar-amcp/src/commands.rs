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
//!
//! An easing goes out under the server's name for it
//! ([`caspar_common::tween_names`]).

use caspar_common::stream_command;
use caspar_common::tween_names::server_name;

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

/// `CasparDevice::refreshData`: sends `DATA LIST`.
pub fn refresh_data() -> String {
    "DATA LIST".into()
}
/// `CasparDevice::refreshFlashVersion`: sends `VERSION FLASH`.
pub fn refresh_flash_version() -> String {
    "VERSION FLASH".into()
}
/// `CasparDevice::refreshServerVersion`: sends `VERSION SERVER`.
pub fn refresh_server_version() -> String {
    "VERSION SERVER".into()
}
/// `CasparDevice::refreshTemplateHostVersion`: sends `VERSION TEMPLATEHOST`.
pub fn refresh_template_host_version() -> String {
    "VERSION TEMPLATEHOST".into()
}
/// `CasparDevice::refreshMedia`: sends `CLS`.
pub fn refresh_media() -> String {
    "CLS".into()
}
/// `CasparDevice::refreshTemplate`: sends `TLS`.
pub fn refresh_template() -> String {
    "TLS".into()
}
/// `CasparDevice::refreshChannels`: sends `INFO`.
pub fn refresh_channels() -> String {
    "INFO".into()
}
/// `CasparDevice::refreshThumbnail`: sends `THUMBNAIL LIST`.
pub fn refresh_thumbnail() -> String {
    "THUMBNAIL LIST".into()
}
/// `CasparDevice::retrieveThumbnail`: sends `THUMBNAIL RETRIEVE "<name>"`.
pub fn retrieve_thumbnail(name: &str) -> String {
    format!("THUMBNAIL RETRIEVE \"{name}\"")
}
/// `CasparDevice::sendCommand`.
pub fn send_command(command: &str) -> String {
    command.to_string()
}

// ---------------------------------------------------------------- transport --

/// `CasparDevice::clearChannel`: sends `CLEAR <channel>`.
pub fn clear_channel(channel: i32) -> String {
    format!("CLEAR {channel}")
}
/// `CasparDevice::clearMixerChannel`: sends `MIXER <channel> CLEAR`.
pub fn clear_mixer_channel(channel: i32) -> String {
    format!("MIXER {channel} CLEAR")
}
/// `CasparDevice::clearVideolayer`: sends `CLEAR <channel>-<videolayer>`.
pub fn clear_videolayer(channel: i32, videolayer: i32) -> String {
    format!("CLEAR {channel}-{videolayer}")
}
/// `CasparDevice::clearMixerVideolayer`: sends `MIXER <channel>-<videolayer> CLEAR`.
pub fn clear_mixer_videolayer(channel: i32, videolayer: i32) -> String {
    format!("MIXER {channel}-{videolayer} CLEAR")
}
/// `CasparDevice::pause`: sends `PAUSE <channel>-<videolayer>`.
pub fn pause(channel: i32, videolayer: i32) -> String {
    format!("PAUSE {channel}-{videolayer}")
}
/// `CasparDevice::resume`: sends `RESUME <channel>-<videolayer>`.
pub fn resume(channel: i32, videolayer: i32) -> String {
    format!("RESUME {channel}-{videolayer}")
}
/// `CasparDevice::stop`: sends `STOP <channel>-<videolayer>`.
pub fn stop(channel: i32, videolayer: i32) -> String {
    format!("STOP {channel}-{videolayer}")
}
/// `CasparDevice::play`: sends `PLAY <channel>-<videolayer>`.
pub fn play(channel: i32, videolayer: i32) -> String {
    format!("PLAY {channel}-{videolayer}")
}
/// `CasparDevice::print`: sends `ADD <channel> IMAGE "<output>"`.
pub fn print(channel: i32, output: &str) -> String {
    format!("ADD {channel} IMAGE \"{output}\"")
}

// ------------------------------------------------------------------- routes --

/// `CasparDevice::loadRouteChannel`: sends `LOADBG <to_channel>-<to_videolayer> route://<from_channel>`.
pub fn load_route_channel(to_channel: i32, to_videolayer: i32, from_channel: i32) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}")
}
/// `CasparDevice::loadRouteChannel`, with a frame delay: sends `LOADBG <to_channel>-<to_videolayer> route://<from_channel> FRAMES_DELAY <output_delay>`.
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
/// `CasparDevice::playRouteChannel`: sends `PLAY <to_channel>-<to_videolayer> route://<from_channel>`.
pub fn play_route_channel(to_channel: i32, to_videolayer: i32, from_channel: i32) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel}")
}
/// `CasparDevice::playRouteChannel`, with a frame delay: sends `PLAY <to_channel>-<to_videolayer> route://<from_channel> FRAMES_DELAY <output_delay>`.
pub fn play_route_channel_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    output_delay: i32,
) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel} FRAMES_DELAY {output_delay}")
}
/// `CasparDevice::loadRouteVideolayer`: sends `LOADBG <to_channel>-<to_videolayer> route://<from_channel>-<from_videolayer>`.
pub fn load_route_videolayer(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer}")
}
/// `CasparDevice::loadRouteVideolayer`, with a frame delay: sends `LOADBG <to_channel>-<to_videolayer> route://<from_channel>-<from_videolayer> FRAMES_DELAY <output_delay>`.
pub fn load_route_videolayer_delay(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
    output_delay: i32,
) -> String {
    format!("LOADBG {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer} FRAMES_DELAY {output_delay}")
}
/// `CasparDevice::playRouteVideolayer`: sends `PLAY <to_channel>-<to_videolayer> route://<from_channel>-<from_videolayer>`.
pub fn play_route_videolayer(
    to_channel: i32,
    to_videolayer: i32,
    from_channel: i32,
    from_videolayer: i32,
) -> String {
    format!("PLAY {to_channel}-{to_videolayer} route://{from_channel}-{from_videolayer}")
}
/// `CasparDevice::playRouteVideolayer`, with a frame delay: sends `PLAY <to_channel>-<to_videolayer> route://<from_channel>-<from_videolayer> FRAMES_DELAY <output_delay>`.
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

/// `CasparDevice::addTemplate`: sends `CG <channel>-<videolayer> ADD <flashlayer> "<name>" …`.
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
/// `CasparDevice::nextTemplate`: sends `CG <channel>-<videolayer> NEXT <flashlayer>`.
pub fn next_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} NEXT {flashlayer}")
}
/// `CasparDevice::playTemplate`: sends `CG <channel>-<videolayer> PLAY <flashlayer>`.
pub fn play_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} PLAY {flashlayer}")
}
/// `CasparDevice::playTemplate` with a template name (add and play at once): sends `CG <channel>-<videolayer> ADD <flashlayer> "<name>" 1`.
pub fn play_template_name(channel: i32, videolayer: i32, flashlayer: i32, name: &str) -> String {
    format!("CG {channel}-{videolayer} ADD {flashlayer} \"{name}\" 1")
}
/// `CasparDevice::playTemplate` with a template name and data (add and play at once): sends `CG <channel>-<videolayer> ADD <flashlayer> "<name>" 1 "<data>"`.
pub fn play_template_data(
    channel: i32,
    videolayer: i32,
    flashlayer: i32,
    name: &str,
    data: &str,
) -> String {
    format!("CG {channel}-{videolayer} ADD {flashlayer} \"{name}\" 1 \"{data}\"")
}
/// `CasparDevice::removeTemplate`: sends `CG <channel>-<videolayer> REMOVE <flashlayer>`.
pub fn remove_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} REMOVE {flashlayer}")
}
/// `CasparDevice::stopTemplate`: sends `CG <channel>-<videolayer> STOP <flashlayer>`.
pub fn stop_template(channel: i32, videolayer: i32, flashlayer: i32) -> String {
    format!("CG {channel}-{videolayer} STOP {flashlayer}")
}
/// `CasparDevice::updateTemplate`: sends `CG <channel>-<videolayer> UPDATE <flashlayer> "<data>"`.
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
    let easing = server_name(easing);
    if use_auto {
        return load_html(
            channel, videolayer, url, transition, duration, easing, direction, false, use_auto,
        );
    }
    format!(
        "PLAY {channel}-{videolayer} [HTML] \"{url}\" {transition} {duration} {easing} {direction}"
    )
}

/// `CasparDevice::loadHtml`: sends `… <channel>-<videolayer> [HTML] "<url>" <transition> <duration> <easing> <direction> …`.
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
    let easing = server_name(easing);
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

/// `CasparDevice::playMovie`: sends `PLAY <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction> … … …`.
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
    let easing = server_name(easing);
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

/// `CasparDevice::loadMovie`: sends `… <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction> … … … …`.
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
    let easing = server_name(easing);
    format!(
        "{} {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {} {} {} {}",
        if freeze_on_load { "LOAD" } else { "LOADBG" },
        seek_part(seek),
        length_part(length),
        flag(looping, "LOOP"),
        flag(use_auto, "AUTO")
    )
}

/// `CasparDevice::playAudio`: sends `PLAY <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction> …`.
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
    let easing = server_name(easing);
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

/// `CasparDevice::loadAudio`: sends `LOADBG <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction> … …`.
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
    let easing = server_name(easing);
    format!(
        "LOADBG {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction} {} {}",
        flag(looping, "LOOP"),
        flag(use_auto, "AUTO")
    )
}

/// `CasparDevice::playColor`: sends `PLAY <channel>-<videolayer> "<color>" <transition> <duration> <easing> <direction>`.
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
    let easing = server_name(easing);
    if use_auto {
        return load_color(
            channel, videolayer, color, transition, duration, easing, direction, use_auto,
        );
    }
    format!("PLAY {channel}-{videolayer} \"{color}\" {transition} {duration} {easing} {direction}")
}

/// `CasparDevice::loadColor`: sends `LOADBG <channel>-<videolayer> "<color>" <transition> <duration> <easing> <direction> …`.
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
    let easing = server_name(easing);
    format!(
        "LOADBG {channel}-{videolayer} \"{color}\" {transition} {duration} {easing} {direction} {}",
        flag(use_auto, "AUTO")
    )
}

/// `CasparDevice::playStill`: sends `PLAY <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction>`.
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
    let easing = server_name(easing);
    if use_auto {
        return load_still(
            channel, videolayer, name, transition, duration, easing, direction, use_auto,
        );
    }
    format!("PLAY {channel}-{videolayer} \"{name}\" {transition} {duration} {easing} {direction}")
}

/// `CasparDevice::loadStill`: sends `LOADBG <channel>-<videolayer> "<name>" <transition> <duration> <easing> <direction>`.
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
    let easing = server_name(easing);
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

/// `CasparDevice::startFileRecorder`: sends `ADD <channel>-… FILE "<filename>" <preset> …`.
pub fn start_file_recorder(channel: i32, filename: &str, preset: &str, with_alpha: bool) -> String {
    format!(
        "ADD {channel}-{} FILE \"{filename}\" {preset} {}",
        file_recorder_index(filename),
        flag(with_alpha, "SEPARATE_KEY")
    )
}

/// `CasparDevice::stopFileRecorder`: sends `REMOVE <channel>-… FILE`.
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

/// `CasparDevice::stopStream`.
pub fn stop_stream(channel: i32, port: i32) -> String {
    stream_command::build_remove(channel, port)
}

// ---------------------------------------------------------------- producers --

/// `CasparDevice::playDeviceInput`: sends `PLAY <channel>-<videolayer> DECKLINK DEVICE <device> FORMAT <format>`.
pub fn play_device_input(channel: i32, videolayer: i32, device: i32, format: &str) -> String {
    format!("PLAY {channel}-{videolayer} DECKLINK DEVICE {device} FORMAT {format}")
}
/// `CasparDevice::loadDeviceInput`: sends `LOADBG <channel>-<videolayer> DECKLINK DEVICE <device> FORMAT <format>`.
pub fn load_device_input(channel: i32, videolayer: i32, device: i32, format: &str) -> String {
    format!("LOADBG {channel}-{videolayer} DECKLINK DEVICE {device} FORMAT {format}")
}

/// `CasparDevice::playImageScroll`: sends `PLAY <channel>-<videolayer> "<name>" BLUR <blur> SPEED <speed> … …`.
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

/// `CasparDevice::loadImageScroll`: sends `LOADBG <channel>-<videolayer> "<name>" BLUR <blur> SPEED <speed> … …`.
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

/// `CasparDevice::setReset`: sends `MIXER <channel>-<videolayer> CLEAR`.
pub fn set_reset(channel: i32, videolayer: i32) -> String {
    format!("MIXER {channel}-{videolayer} CLEAR")
}
/// `CasparDevice::setCommit`: sends `MIXER <channel> COMMIT`.
pub fn set_commit(channel: i32) -> String {
    format!("MIXER {channel} COMMIT")
}
/// `CasparDevice::setMasterVolume`: sends `MIXER <channel> MASTERVOLUME …`.
pub fn set_master_volume(channel: i32, master_volume: f32) -> String {
    format!("MIXER {channel} MASTERVOLUME {}", g(master_volume))
}
/// `CasparDevice::setLoop`: sends `CALL <channel>-<videolayer> LOOP …`.
pub fn set_loop(channel: i32, videolayer: i32, looping: bool) -> String {
    format!("CALL {channel}-{videolayer} LOOP {}", bit(looping))
}
/// `CasparDevice::setChroma`: sends `MIXER <channel>-<videolayer> CHROMA <key> … … …`.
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
/// `CasparDevice::setBlendMode`: sends `MIXER <channel>-<videolayer> BLEND <blend_mode>`.
pub fn set_blend_mode(channel: i32, videolayer: i32, blend_mode: &str) -> String {
    format!("MIXER {channel}-{videolayer} BLEND {blend_mode}")
}
/// `CasparDevice::setGrid`: sends `MIXER <channel> GRID <grid> <duration> <easing> …`.
pub fn set_grid(channel: i32, grid: i32, duration: i32, easing: &str, defer_: bool) -> String {
    let easing = server_name(easing);
    format!(
        "MIXER {channel} GRID {grid} {duration} {easing} {}",
        defer(defer_)
    )
}
/// `CasparDevice::setKeyer`: sends `MIXER <channel>-<videolayer> KEYER <keyer> …`.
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
        #[doc = concat!("Sends `MIXER <channel>-<videolayer> ", $word, " <value> [DEFER]`, at once.")]
        pub fn $name(channel: i32, videolayer: i32, value: f32, defer_: bool) -> String {
            format!(
                concat!("MIXER {}-{} ", $word, " {} {}"),
                channel,
                videolayer,
                g(value),
                defer(defer_)
            )
        }
        #[doc = concat!("Sends `MIXER <channel>-<videolayer> ", $word, " <value> <duration> <easing> [DEFER]`.")]
        pub fn $tween(
            channel: i32,
            videolayer: i32,
            value: f32,
            duration: i32,
            easing: &str,
            defer_: bool,
        ) -> String {
            let easing = server_name(easing);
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

/// `CasparDevice::setLevels`: sends `MIXER <channel>-<videolayer> LEVELS … … … … … …`.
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

/// `CasparDevice::setLevels`, tweened over a duration with an easing: sends `MIXER <channel>-<videolayer> LEVELS … … … … … <duration> <easing> …`.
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
    let easing = server_name(easing);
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

/// `MIXER MIPMAP 1` ahead of FILL and PERSPECTIVE, only when the item asks
/// for mipmapping. The original sent `MIPMAP 0` every time, which CasparCG
/// 2.2 and later reject (`400 ERROR`); nick decided to fix both clients
/// (2026-12-11), so an item without Use Mipmap sends FILL or PERSPECTIVE
/// alone.
fn with_mipmap(channel: i32, videolayer: i32, use_mipmap: bool, command: String) -> Vec<String> {
    let mut out = Vec::with_capacity(2);
    if use_mipmap {
        out.push(format!("MIXER {channel}-{videolayer} MIPMAP 1"));
    }
    out.push(command);
    out
}

/// FILL and PERSPECTIVE send MIPMAP first when mipmapping is on, so they
/// are one or two messages.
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
) -> Vec<String> {
    with_mipmap(
        channel,
        videolayer,
        use_mipmap,
        format!(
            "MIXER {channel}-{videolayer} FILL {} {} {} {} {}",
            g(position_x),
            g(position_y),
            g(scale_x),
            g(scale_y),
            defer(defer_)
        ),
    )
}

/// `CasparDevice::setFill`, tweened over a duration with an easing: sends `MIXER <channel>-<videolayer> FILL … … … … <duration> <easing> …`.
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
) -> Vec<String> {
    let easing = server_name(easing);
    with_mipmap(
        channel,
        videolayer,
        use_mipmap,
        format!(
            "MIXER {channel}-{videolayer} FILL {} {} {} {} {duration} {easing} {}",
            g(position_x),
            g(position_y),
            g(scale_x),
            g(scale_y),
            defer(defer_)
        ),
    )
}

/// CLIP and CROP share a shape: four values, optionally tweened.
macro_rules! four_value {
    ($name:ident, $tween:ident, $word:literal) => {
        #[doc = concat!("Sends `MIXER <channel>-<videolayer> ", $word, " <a> <b> <c> <d> [DEFER]`, at once.")]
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
        #[doc = concat!("Sends `MIXER <channel>-<videolayer> ", $word, " <a> <b> <c> <d> <duration> <easing> [DEFER]`.")]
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
            let easing = server_name(easing);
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
    /// Upper left `(x, y)`, as fractions of the channel.
    pub upper_left: (f32, f32),
    /// Upper right `(x, y)`.
    pub upper_right: (f32, f32),
    /// Lower right `(x, y)`.
    pub lower_right: (f32, f32),
    /// Lower left `(x, y)`.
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

/// `CasparDevice::setPerspective`: sends `MIXER <channel>-<videolayer> PERSPECTIVE … …`.
pub fn set_perspective(
    channel: i32,
    videolayer: i32,
    corners: Corners,
    defer_: bool,
    use_mipmap: bool,
) -> Vec<String> {
    with_mipmap(
        channel,
        videolayer,
        use_mipmap,
        format!(
            "MIXER {channel}-{videolayer} PERSPECTIVE {} {}",
            corners.text(),
            defer(defer_)
        ),
    )
}

/// `CasparDevice::setPerspective`, tweened over a duration with an easing: sends `MIXER <channel>-<videolayer> PERSPECTIVE … <duration> <easing> …`.
pub fn set_perspective_tween(
    channel: i32,
    videolayer: i32,
    corners: Corners,
    duration: i32,
    easing: &str,
    defer_: bool,
    use_mipmap: bool,
) -> Vec<String> {
    let easing = server_name(easing);
    with_mipmap(
        channel,
        videolayer,
        use_mipmap,
        format!(
            "MIXER {channel}-{videolayer} PERSPECTIVE {} {duration} {easing} {}",
            corners.text(),
            defer(defer_)
        ),
    )
}

/// `CasparDevice::setAnchor`: sends `MIXER <channel>-<videolayer> ANCHOR … … …`.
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

/// `CasparDevice::setAnchor`, tweened over a duration with an easing: sends `MIXER <channel>-<videolayer> ANCHOR … … <duration> <easing> …`.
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
    let easing = server_name(easing);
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
