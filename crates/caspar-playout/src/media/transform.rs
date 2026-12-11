//! The MIXER commands an item's embedded transform sends, from
//! `src/Core/Commands/TransformData.cpp` (`applyDeferred`, `commit`,
//! `applyEntrance`).
//!
//! The data itself (and its XML) belongs to the commands crate (item 8);
//! this is a local copy of its shape with only what the commands need.

use caspar_amcp::commands as amcp;

/// A MIXER FILL item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
    /// Horizontal scale.
    pub scale_x: f32,
    /// Vertical scale.
    pub scale_y: f32,
    /// Whether mipmapping is on.
    pub mipmap: bool,
}

impl Default for Fill {
    fn default() -> Self {
        Fill {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            mipmap: false,
        }
    }
}

/// A MIXER CLIP item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Default for Clip {
    fn default() -> Self {
        Clip {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }
}

/// A MIXER CROP item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        }
    }
}

/// A MIXER ANCHOR item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
}

impl Default for Anchor {
    fn default() -> Self {
        Anchor { x: 0.5, y: 0.5 }
    }
}

/// A MIXER PERSPECTIVE item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perspective {
    /// The four corners, as one value.
    pub corners: amcp::Corners,
    /// Whether mipmapping is on.
    pub mipmap: bool,
}

impl Default for Perspective {
    fn default() -> Self {
        Perspective {
            corners: amcp::Corners {
                upper_left: (0.0, 0.0),
                upper_right: (1.0, 0.0),
                lower_right: (1.0, 1.0),
                lower_left: (0.0, 1.0),
            },
            mipmap: false,
        }
    }
}

/// A MIXER LEVELS item as it plays out: its command and play state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// Minimum input level.
    pub min_in: f32,
    /// Maximum input level.
    pub max_in: f32,
    /// Gamma.
    pub gamma: f32,
    /// Minimum output level.
    pub min_out: f32,
    /// Maximum output level.
    pub max_out: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Levels {
            min_in: 0.0,
            max_in: 1.0,
            gamma: 1.0,
            min_out: 0.0,
            max_out: 1.0,
        }
    }
}

/// An animation started once the content is on air.
#[derive(Debug, Clone, PartialEq)]
pub struct Entrance {
    /// "opacity", "rotation", "brightness", "contrast", "saturation" or
    /// "volume"; anything else sends nothing.
    pub property: String,
    /// Stored and read back but never sent: the animation starts from
    /// whatever the deferred values left.
    pub from: f32,
    /// Value at the end.
    pub to: f32,
    /// Frames. Zero or less sends nothing.
    pub duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
}

impl Default for Entrance {
    fn default() -> Self {
        Entrance {
            property: String::new(),
            from: 0.0,
            to: 1.0,
            duration: 0,
            tween: "Linear".into(),
        }
    }
}

/// The blend modes by the index stored in a rundown.
pub const BLEND_NAMES: [&str; 29] = [
    "Normal",
    "Lighten",
    "Darken",
    "Multiply",
    "Average",
    "Add",
    "Subtract",
    "Difference",
    "Negation",
    "Exclusion",
    "Screen",
    "Overlay",
    "SoftLight",
    "HardLight",
    "ColorDodge",
    "ColorBurn",
    "LinearDodge",
    "LinearBurn",
    "LinearLight",
    "VividLight",
    "PinLight",
    "HardMix",
    "Reflect",
    "Glow",
    "Phoenix",
    "Contrast",
    "Saturation",
    "Color",
    "Luminosity",
];

/// Every property is optional; only an item with at least one set sends the
/// deferred block at all.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TransformData {
    /// MIXER FILL settings, when the item sets them.
    pub fill: Option<Fill>,
    /// MIXER CLIP settings, when the item sets them.
    pub clip: Option<Clip>,
    /// MIXER CROP settings, when the item sets them.
    pub crop: Option<Crop>,
    /// MIXER ANCHOR settings, when the item sets them.
    pub anchor: Option<Anchor>,
    /// MIXER PERSPECTIVE settings, when the item sets them.
    pub perspective: Option<Perspective>,
    /// Opacity.
    pub opacity: Option<f32>,
    /// Rotation, in degrees.
    pub rotation: Option<f32>,
    /// Brightness.
    pub brightness: Option<f32>,
    /// Contrast.
    pub contrast: Option<f32>,
    /// Saturation.
    pub saturation: Option<f32>,
    /// Volume.
    pub volume: Option<f32>,
    /// MIXER LEVELS settings, when the item sets them.
    pub levels: Option<Levels>,
    /// Blend mode.
    pub blend_mode: Option<i32>,
    /// Whether the layer is a keyer.
    pub keyer: Option<bool>,
    /// An animation of one property as the item enters, when set.
    pub entrance: Option<Entrance>,
}

impl TransformData {
    /// `hasAnyTransform()`: the entrance does not count.
    pub fn has_any_transform(&self) -> bool {
        self.fill.is_some()
            || self.clip.is_some()
            || self.crop.is_some()
            || self.anchor.is_some()
            || self.perspective.is_some()
            || self.opacity.is_some()
            || self.rotation.is_some()
            || self.brightness.is_some()
            || self.contrast.is_some()
            || self.saturation.is_some()
            || self.volume.is_some()
            || self.levels.is_some()
            || self.blend_mode.is_some()
            || self.keyer.is_some()
    }

    /// `applyDeferred`: every property is sent, either the item's value or
    /// CasparCG's default, so mixer state left by an earlier item on the same
    /// layer does not leak into this one. All are deferred until [`commit`].
    ///
    /// [`commit`]: TransformData::commit
    pub fn apply_deferred(&self, channel: i32, videolayer: i32) -> Vec<String> {
        let (c, l) = (channel, videolayer);
        let mut out = Vec::new();

        // The original calls the tweened overload with 0 frames and Linear.
        let fill = self.fill.unwrap_or_default();
        out.extend(amcp::set_fill_tween(
            c,
            l,
            fill.x,
            fill.y,
            fill.scale_x,
            fill.scale_y,
            0,
            "Linear",
            true,
            fill.mipmap,
        ));

        let clip = self.clip.unwrap_or_default();
        out.push(amcp::set_clipping(
            c,
            l,
            clip.x,
            clip.y,
            clip.width,
            clip.height,
            true,
        ));

        let crop = self.crop.unwrap_or_default();
        out.push(amcp::set_crop(
            c,
            l,
            crop.left,
            crop.top,
            crop.right,
            crop.bottom,
            true,
        ));

        // The anchor is the pivot for the rotation, so it goes first; with a
        // rotation and no anchor the pivot is the centre, otherwise 0 0.
        out.push(match (self.anchor, self.rotation) {
            (Some(a), _) => amcp::set_anchor(c, l, a.x, a.y, true),
            (None, Some(_)) => amcp::set_anchor(c, l, 0.5, 0.5, true),
            (None, None) => amcp::set_anchor(c, l, 0.0, 0.0, true),
        });
        out.push(amcp::set_rotation(c, l, self.rotation.unwrap_or(0.0), true));

        let perspective = self.perspective.unwrap_or_default();
        out.extend(amcp::set_perspective(
            c,
            l,
            perspective.corners,
            true,
            perspective.mipmap,
        ));

        out.push(amcp::set_opacity(c, l, self.opacity.unwrap_or(1.0), true));
        out.push(amcp::set_brightness(
            c,
            l,
            self.brightness.unwrap_or(1.0),
            true,
        ));
        out.push(amcp::set_contrast(c, l, self.contrast.unwrap_or(1.0), true));
        out.push(amcp::set_saturation(
            c,
            l,
            self.saturation.unwrap_or(1.0),
            true,
        ));
        out.push(amcp::set_volume(c, l, self.volume.unwrap_or(1.0), true));

        let lv = self.levels.unwrap_or_default();
        out.push(amcp::set_levels(
            c, l, lv.min_in, lv.max_in, lv.gamma, lv.min_out, lv.max_out, true,
        ));

        match self.blend_mode {
            // An index out of range sends nothing at all, not even Normal.
            Some(index) => {
                if let Some(name) = usize::try_from(index).ok().and_then(|i| BLEND_NAMES.get(i)) {
                    out.push(amcp::set_blend_mode(c, l, name));
                }
            }
            None => out.push(amcp::set_blend_mode(c, l, "Normal")),
        }

        out.push(amcp::set_keyer(
            c,
            l,
            i32::from(self.keyer.unwrap_or(false)),
            true,
        ));
        out
    }

    /// `commit`: applies everything deferred at once.
    pub fn commit(channel: i32) -> Vec<String> {
        vec![amcp::set_commit(channel)]
    }

    /// `applyEntrance`: one tweened, not deferred, property.
    pub fn apply_entrance(&self, channel: i32, videolayer: i32) -> Vec<String> {
        let Some(e) = &self.entrance else {
            return Vec::new();
        };
        if e.duration <= 0 {
            return Vec::new();
        }
        let (c, l) = (channel, videolayer);
        let command = match e.property.as_str() {
            "opacity" => amcp::set_opacity_tween(c, l, e.to, e.duration, &e.tween, false),
            "rotation" => amcp::set_rotation_tween(c, l, e.to, e.duration, &e.tween, false),
            "brightness" => amcp::set_brightness_tween(c, l, e.to, e.duration, &e.tween, false),
            "contrast" => amcp::set_contrast_tween(c, l, e.to, e.duration, &e.tween, false),
            "saturation" => amcp::set_saturation_tween(c, l, e.to, e.duration, &e.tween, false),
            "volume" => amcp::set_volume_tween(c, l, e.to, e.duration, &e.tween, false),
            _ => return Vec::new(),
        };
        vec![command]
    }

    /// What the media items' `executePlay` sends around the content: the
    /// deferred block and its commit when the item has any transform, then
    /// the content, then the entrance.
    pub fn wrap_play(&self, channel: i32, videolayer: i32, content: Vec<String>) -> Vec<String> {
        let mut out = Vec::new();
        if self.has_any_transform() {
            out.extend(self.apply_deferred(channel, videolayer));
            out.extend(TransformData::commit(channel));
        }
        out.extend(content);
        if self.entrance.is_some() {
            out.extend(self.apply_entrance(channel, videolayer));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_set_sends_nothing_around_the_content() {
        let t = TransformData::default();
        assert_eq!(t.wrap_play(1, 10, vec!["PLAY 1-10".into()]), ["PLAY 1-10"]);
    }

    #[test]
    fn one_property_resets_all_others_then_commits() {
        let t = TransformData {
            opacity: Some(0.5),
            ..Default::default()
        };
        let out = t.wrap_play(1, 10, vec!["PLAY".into()]);
        // No MIPMAP 0 ahead of the reset FILL and PERSPECTIVE (decided fix:
        // servers from 2.2 on reject it).
        assert!(!out.iter().any(|c| c.contains("MIPMAP")));
        assert!(out.contains(&"MIXER 1-10 OPACITY 0.5 DEFER".to_string()));
        assert!(out.contains(&"MIXER 1-10 ANCHOR 0 0 DEFER".to_string()));
        assert!(out.contains(&"MIXER 1-10 BLEND Normal".to_string()));
        let commit = out.iter().position(|c| c == "MIXER 1 COMMIT").unwrap();
        assert_eq!(out[commit + 1], "PLAY");
        assert_eq!(out.len(), commit + 2);
    }

    #[test]
    fn rotation_without_anchor_pivots_on_the_centre() {
        let t = TransformData {
            rotation: Some(45.0),
            ..Default::default()
        };
        let out = t.apply_deferred(2, 20);
        assert!(out.contains(&"MIXER 2-20 ANCHOR 0.5 0.5 DEFER".to_string()));
        assert!(out.contains(&"MIXER 2-20 ROTATION 45 DEFER".to_string()));
    }

    // difference: playout/embedded-blend-mode-index-out-range
    #[test]
    fn a_blend_mode_out_of_range_sends_no_blend_command() {
        let t = TransformData {
            blend_mode: Some(29),
            ..Default::default()
        };
        assert!(!t.apply_deferred(1, 10).iter().any(|c| c.contains("BLEND")));
    }

    #[test]
    fn entrance_needs_a_duration_and_a_known_property() {
        let mut t = TransformData {
            entrance: Some(Entrance {
                property: "opacity".into(),
                to: 1.0,
                duration: 25,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(t.apply_entrance(1, 10), ["MIXER 1-10 OPACITY 1 25 Linear "]);
        t.entrance.as_mut().unwrap().duration = 0;
        assert!(t.apply_entrance(1, 10).is_empty());
        t.entrance.as_mut().unwrap().duration = 25;
        t.entrance.as_mut().unwrap().property = "fill".into();
        assert!(t.apply_entrance(1, 10).is_empty());
        // An entrance alone is not a transform: no deferred block.
        assert_eq!(t.wrap_play(1, 10, vec![]), Vec::<String>::new());
    }
}
