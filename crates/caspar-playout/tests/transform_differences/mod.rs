//! What the port sends for an embedded transform, given what the original
//! sends: the deliberate differences (`playout/rotation-stays-in-place`,
//! `playout/entrance-starts-from-its-from-value`,
//! `playout/entrance-tweens-have-the-server-s-names`,
//! `playout/embedded-blend-modes-have-the-server-s-names`) applied to the C++ lines.
//! Everything else in them must match to the byte.

use caspar_playout::media::transform::{server_tween, TransformData, BLEND_NAMES};
use qtcompat::fmt_g;

/// `cpp`: the original's lines, each `prefix` + command + `suffix`.
pub fn port_lines(
    t: &TransformData,
    channel: i32,
    videolayer: i32,
    (prefix, suffix): (&str, &str),
    mut cpp: Vec<String>,
) -> Vec<String> {
    let g = |v: f32| fmt_g(f64::from(v));
    let mixer = format!("{prefix}MIXER {channel}-{videolayer} ");
    let find = |lines: &[String], word: &str| {
        let start = format!("{mixer}{word} ");
        lines.iter().position(|l| l.starts_with(&start))
    };
    let entrance = t.entrance.as_ref().filter(|e| {
        e.duration > 0
            && [
                "opacity",
                "rotation",
                "brightness",
                "contrast",
                "saturation",
                "volume",
            ]
            .contains(&e.property.as_str())
    });
    if t.has_any_transform() {
        let turns = t.rotation.is_some() || entrance.is_some_and(|e| e.property == "rotation");
        let pivot = match t.anchor {
            Some(a) => (a.x, a.y),
            None if turns => (0.5, 0.5),
            None => (0.0, 0.0),
        };
        let (x, y) = (g(pivot.0), g(pivot.1));
        let anchor = find(&cpp, "ANCHOR").expect("an ANCHOR line");
        cpp[anchor] = format!("{mixer}ANCHOR {x} {y} DEFER{suffix}");
        let name = t.blend_mode.and_then(|i| BLEND_NAMES.get(i as usize));
        if let (Some(name), Some(blend)) = (name, find(&cpp, "BLEND")) {
            cpp[blend] = format!("{mixer}BLEND {name}{suffix}");
        }
        if t.fill.is_none() {
            let fill = find(&cpp, "FILL").expect("a FILL line");
            cpp[fill] = format!("{mixer}FILL {x} {y} 1 1 0 Linear DEFER{suffix}");
        }
    }
    if let Some(e) = entrance {
        let word = e.property.to_uppercase();
        let from = g(e.from);
        let animation = format!("{mixer}{word} {} {} ", g(e.to), e.duration);
        for line in cpp.iter_mut().filter(|l| l.starts_with(&animation)) {
            *line = format!("{animation}{} {suffix}", server_tween(&e.tween));
        }
        if t.has_any_transform() {
            let own = find(&cpp, &word).expect("the entrance's own line");
            cpp[own] = format!("{mixer}{word} {from} DEFER{suffix}");
        } else {
            cpp.insert(0, format!("{mixer}{word} {from} {suffix}"));
        }
    }
    cpp
}
