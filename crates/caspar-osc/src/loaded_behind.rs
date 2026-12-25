//! What a server's report says is loaded behind the picture on each layer.
//!
//! The server reports once for every frame, just before it draws the next
//! one: `caspar_playout::Takes` sends what belongs together then. The C++
//! client's twin is `src/Osc/LoadedBehind.h`.

use std::collections::BTreeMap;

use crate::value::OscValue;

/// The producer behind each layer, by channel and layer; empty where nothing
/// is loaded.
pub type LoadedBehind = BTreeMap<i32, BTreeMap<i32, String>>;

/// Reads one message; `false` when it is about something else.
pub fn read_loaded_behind(path: &str, arguments: &[OscValue], channels: &mut LoadedBehind) -> bool {
    let Some(place) = path.strip_prefix("/channel/") else {
        return false;
    };
    let Some((channel, place)) = place.split_once("/stage/layer/") else {
        return false;
    };
    let Some((layer, what)) = place.split_once("/background/") else {
        return false;
    };
    let (Ok(channel), Ok(layer)) = (channel.parse(), layer.parse()) else {
        return false;
    };
    let Some(OscValue::String(producer)) = arguments.first() else {
        return false;
    };
    // Everything is loaded with a transition around it, whose own content is
    // reported after it.
    let producer = match what {
        "producer" if producer == "empty" => "",
        "producer" | "transition/producer" => producer,
        _ => return false,
    };
    channels
        .entry(channel)
        .or_default()
        .insert(layer, producer.to_string());
    true
}
