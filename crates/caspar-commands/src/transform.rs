//! `Core/Commands/TransformData.{h,cpp}`: MIXER settings embedded in a media
//! item, applied when it goes to air.
//!
//! The C++ calls `CasparDevice` directly. The port returns the calls as
//! [`DeviceCall`] data, in the same order with the same arguments, and the
//! device layer turns them into AMCP. Each `DeviceCall` names the
//! `CasparDevice` method and, through `transition`, which of its two overloads
//! the C++ resolved to.

use crate::ptree::{Ptree, PtreeError};
use crate::text;
use crate::xml_writer::XmlWriter;

/// `MIXER FILL` settings.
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

/// `MIXER CLIP` settings.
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

/// `MIXER CROP` settings.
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

/// `MIXER ANCHOR` settings.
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

/// `MIXER PERSPECTIVE` settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perspective {
    /// Upper-left corner, x.
    pub ul_x: f32,
    /// Upper-left corner, y.
    pub ul_y: f32,
    /// Upper-right corner, x.
    pub ur_x: f32,
    /// Upper-right corner, y.
    pub ur_y: f32,
    /// Lower-right corner, x.
    pub lr_x: f32,
    /// Lower-right corner, y.
    pub lr_y: f32,
    /// Lower-left corner, x.
    pub ll_x: f32,
    /// Lower-left corner, y.
    pub ll_y: f32,
    /// Whether mipmapping is on.
    pub mipmap: bool,
}

impl Default for Perspective {
    fn default() -> Self {
        Perspective {
            ul_x: 0.0,
            ul_y: 0.0,
            ur_x: 1.0,
            ur_y: 0.0,
            lr_x: 1.0,
            lr_y: 1.0,
            ll_x: 0.0,
            ll_y: 1.0,
            mipmap: false,
        }
    }
}

/// `MIXER LEVELS` settings.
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

/// An animation run on one property as the item comes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Entrance {
    /// "opacity", "rotation", "brightness", "contrast", "saturation" or "volume".
    pub property: String,
    /// Value at the start.
    pub from: f32,
    /// Value at the end.
    pub to: f32,
    /// Frames.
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
            tween: "Linear".to_string(),
        }
    }
}

/// All optional: only what is set is applied as itself, the rest is reset.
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

/// The duration and easing of the `CasparDevice` overload that takes them.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    /// Frames the change takes.
    pub duration: i32,
    /// Tween (easing curve).
    pub easing: String,
}

/// A `CasparDevice` call, as data.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceCall {
    /// `MIXER FILL`.
    Fill {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Horizontal scale.
        scale_x: f32,
        /// Vertical scale.
        scale_y: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
        /// Whether mipmapping is on.
        mipmap: bool,
    },
    /// `MIXER CLIP`.
    Clipping {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Width.
        width: f32,
        /// Height.
        height: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER CROP`.
    Crop {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Left edge.
        left: f32,
        /// Top edge.
        top: f32,
        /// Right edge.
        right: f32,
        /// Bottom edge.
        bottom: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER ANCHOR`.
    Anchor {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER ROTATION`.
    Rotation {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Rotation, in degrees.
        rotation: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// Perspective.
    #[allow(clippy::enum_variant_names)]
    Perspective {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// The four corners, as one value.
        corners: [f32; 8],
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
        /// Whether mipmapping is on.
        mipmap: bool,
    },
    /// `MIXER OPACITY`.
    Opacity {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Opacity.
        opacity: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER BRIGHTNESS`.
    Brightness {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Brightness.
        brightness: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER CONTRAST`.
    Contrast {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Contrast.
        contrast: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER SATURATION`.
    Saturation {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Saturation.
        saturation: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER VOLUME`.
    Volume {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Volume.
        volume: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER LEVELS`.
    Levels {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Minimum input level.
        min_in: f32,
        /// Maximum input level.
        max_in: f32,
        /// Gamma.
        gamma: f32,
        /// Minimum output level.
        min_out: f32,
        /// Maximum output level.
        max_out: f32,
        /// How the change animates, or `None` to apply it at once.
        transition: Option<Transition>,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER BLEND`.
    BlendMode {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Blend mode.
        blend_mode: String,
    },
    /// `MIXER KEYER`.
    Keyer {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Whether the layer is a keyer.
        keyer: i32,
        /// Whether the MIXER change waits for a `MIXER COMMIT`.
        defer: bool,
    },
    /// `MIXER COMMIT`.
    Commit {
        /// Channel on the server.
        channel: i32,
    },
}

/// The blend modes by the index a transform stores.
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

impl TransformData {
    /// Whether it has any transform.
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

    /// The fill and anchor the item plays with: an item with a rotation (its
    /// own or its entrance's) turns about its middle when it has no anchor,
    /// and without a fill of its own it stays where it is. The same rule as
    /// `caspar-playout`'s `TransformData::placement`, which sends it.
    pub fn placement(&self) -> (Fill, Anchor) {
        let turns = self.rotation.is_some()
            || self
                .entrance
                .as_ref()
                .is_some_and(|e| e.duration > 0 && e.property == "rotation");
        let anchor = self.anchor.unwrap_or(if turns {
            Anchor::default()
        } else {
            Anchor { x: 0.0, y: 0.0 }
        });
        let fill = self.fill.unwrap_or(Fill {
            x: anchor.x,
            y: anchor.y,
            ..Fill::default()
        });
        (fill, anchor)
    }

    /// Where the item's picture ends up on a channel `aspect` wide for its
    /// height: its upper left, upper right, lower right and lower left
    /// corners as fractions of the screen, before the clip cuts it. This is
    /// the server's own sum (`image_kernel.cpp`: crop, perspective, scale and
    /// turn about the anchor, move), with the rotation the item rests at
    /// after its entrance. `tests/real_server/tests/transforms.rs` holds it
    /// to the server's pictures.
    pub fn outline(&self, aspect: f32) -> [(f32, f32); 4] {
        let (fill, anchor) = self.placement();
        let crop = self.crop.unwrap_or_default();
        let p = self.perspective.unwrap_or_default();
        let angle = match &self.entrance {
            Some(e) if e.duration > 0 && e.property == "rotation" => e.to,
            _ => self.rotation.unwrap_or(0.0),
        };
        let (sin, cos) = angle.to_radians().sin_cos();
        // Each corner of the picture, and how far the perspective moves it.
        [
            (crop.left, crop.top, p.ul_x, p.ul_y),
            (crop.right, crop.top, p.ur_x - 1.0, p.ur_y),
            (crop.right, crop.bottom, p.lr_x - 1.0, p.lr_y - 1.0),
            (crop.left, crop.bottom, p.ll_x, p.ll_y - 1.0),
        ]
        .map(|(x, y, dx, dy)| {
            let x = (x + dx - anchor.x) * fill.scale_x;
            let y = (y + dy - anchor.y) * fill.scale_y / aspect;
            (
                x * cos - y * sin + fill.x,
                (x * sin + y * cos) * aspect + fill.y,
            )
        })
    }

    /// Each property from its value or reset to CasparCG's default, deferred,
    /// so nothing a previous item left on the layer leaks into this one.
    pub fn apply_deferred(&self, channel: i32, videolayer: i32) -> Vec<DeviceCall> {
        let (c, l) = (channel, videolayer);
        let mut calls = Vec::new();

        let fill = self.fill.unwrap_or(Fill {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            mipmap: false,
        });
        calls.push(DeviceCall::Fill {
            channel: c,
            videolayer: l,
            x: fill.x,
            y: fill.y,
            scale_x: fill.scale_x,
            scale_y: fill.scale_y,
            transition: Some(Transition {
                duration: 0,
                easing: "Linear".to_string(),
            }),
            defer: true,
            mipmap: self.fill.map(|f| f.mipmap).unwrap_or(false),
        });

        let clip = self.clip.unwrap_or_default();
        calls.push(DeviceCall::Clipping {
            channel: c,
            videolayer: l,
            x: clip.x,
            y: clip.y,
            width: clip.width,
            height: clip.height,
            transition: None,
            defer: true,
        });

        let crop = self.crop.unwrap_or_default();
        calls.push(DeviceCall::Crop {
            channel: c,
            videolayer: l,
            left: crop.left,
            top: crop.top,
            right: crop.right,
            bottom: crop.bottom,
            transition: None,
            defer: true,
        });

        // Anchor before rotation: it is the pivot. Rotation without an anchor
        // turns about the centre.
        let (ax, ay) = match (self.anchor, self.rotation) {
            (Some(a), _) => (a.x, a.y),
            (None, Some(_)) => (0.5, 0.5),
            (None, None) => (0.0, 0.0),
        };
        calls.push(DeviceCall::Anchor {
            channel: c,
            videolayer: l,
            x: ax,
            y: ay,
            transition: None,
            defer: true,
        });

        calls.push(DeviceCall::Rotation {
            channel: c,
            videolayer: l,
            rotation: self.rotation.unwrap_or(0.0),
            transition: None,
            defer: true,
        });

        let p = self.perspective.unwrap_or_default();
        calls.push(DeviceCall::Perspective {
            channel: c,
            videolayer: l,
            corners: [
                p.ul_x, p.ul_y, p.ur_x, p.ur_y, p.lr_x, p.lr_y, p.ll_x, p.ll_y,
            ],
            transition: None,
            defer: true,
            mipmap: p.mipmap,
        });

        calls.push(DeviceCall::Opacity {
            channel: c,
            videolayer: l,
            opacity: self.opacity.unwrap_or(1.0),
            transition: None,
            defer: true,
        });
        calls.push(DeviceCall::Brightness {
            channel: c,
            videolayer: l,
            brightness: self.brightness.unwrap_or(1.0),
            transition: None,
            defer: true,
        });
        calls.push(DeviceCall::Contrast {
            channel: c,
            videolayer: l,
            contrast: self.contrast.unwrap_or(1.0),
            transition: None,
            defer: true,
        });
        calls.push(DeviceCall::Saturation {
            channel: c,
            videolayer: l,
            saturation: self.saturation.unwrap_or(1.0),
            transition: None,
            defer: true,
        });
        calls.push(DeviceCall::Volume {
            channel: c,
            videolayer: l,
            volume: self.volume.unwrap_or(1.0),
            transition: None,
            defer: true,
        });

        let lv = self.levels.unwrap_or_default();
        calls.push(DeviceCall::Levels {
            channel: c,
            videolayer: l,
            min_in: lv.min_in,
            max_in: lv.max_in,
            gamma: lv.gamma,
            min_out: lv.min_out,
            max_out: lv.max_out,
            transition: None,
            defer: true,
        });

        match self.blend_mode {
            // An index outside the list sends nothing, not even the reset.
            Some(index) => {
                if (0..BLEND_NAMES.len() as i32).contains(&index) {
                    calls.push(DeviceCall::BlendMode {
                        channel: c,
                        videolayer: l,
                        blend_mode: BLEND_NAMES[index as usize].to_string(),
                    });
                }
            }
            None => calls.push(DeviceCall::BlendMode {
                channel: c,
                videolayer: l,
                blend_mode: "Normal".to_string(),
            }),
        }

        calls.push(DeviceCall::Keyer {
            channel: c,
            videolayer: l,
            keyer: i32::from(self.keyer.unwrap_or(false)),
            defer: true,
        });
        calls
    }

    /// `commit`.
    pub fn commit(&self, channel: i32) -> Vec<DeviceCall> {
        vec![DeviceCall::Commit { channel }]
    }

    /// `applyEntrance`: the animation to the entrance's end value, not deferred.
    /// Nothing without an entrance, with no duration, or for a property other
    /// than the six it knows.
    pub fn apply_entrance(&self, channel: i32, videolayer: i32) -> Vec<DeviceCall> {
        let Some(e) = &self.entrance else {
            return Vec::new();
        };
        if e.duration <= 0 {
            return Vec::new();
        }
        let (c, l) = (channel, videolayer);
        let t = Some(Transition {
            duration: e.duration,
            easing: e.tween.clone(),
        });
        let call = match e.property.as_str() {
            "opacity" => DeviceCall::Opacity {
                channel: c,
                videolayer: l,
                opacity: e.to,
                transition: t,
                defer: false,
            },
            "rotation" => DeviceCall::Rotation {
                channel: c,
                videolayer: l,
                rotation: e.to,
                transition: t,
                defer: false,
            },
            "brightness" => DeviceCall::Brightness {
                channel: c,
                videolayer: l,
                brightness: e.to,
                transition: t,
                defer: false,
            },
            "contrast" => DeviceCall::Contrast {
                channel: c,
                videolayer: l,
                contrast: e.to,
                transition: t,
                defer: false,
            },
            "saturation" => DeviceCall::Saturation {
                channel: c,
                videolayer: l,
                saturation: e.to,
                transition: t,
                defer: false,
            },
            "volume" => DeviceCall::Volume {
                channel: c,
                videolayer: l,
                volume: e.to,
                transition: t,
                defer: false,
            },
            _ => return Vec::new(),
        };
        vec![call]
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        *self = TransformData::default();
    }

    /// `readProperties`: only what the element has is changed; anything it
    /// does not mention keeps the value it had (which matters for clone sync).
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        if let Some(f) = pt.child("fill") {
            self.fill = Some(Fill {
                x: f.get_f32("x", 0.0),
                y: f.get_f32("y", 0.0),
                scale_x: f.get_f32("scalex", 1.0),
                scale_y: f.get_f32("scaley", 1.0),
                mipmap: f.get_bool("mipmap", false),
            });
        }
        if let Some(c) = pt.child("clip") {
            self.clip = Some(Clip {
                x: c.get_f32("x", 0.0),
                y: c.get_f32("y", 0.0),
                width: c.get_f32("width", 1.0),
                height: c.get_f32("height", 1.0),
            });
        }
        if let Some(c) = pt.child("crop") {
            self.crop = Some(Crop {
                left: c.get_f32("left", 0.0),
                top: c.get_f32("top", 0.0),
                right: c.get_f32("right", 1.0),
                bottom: c.get_f32("bottom", 1.0),
            });
        }
        if let Some(a) = pt.child("anchor") {
            self.anchor = Some(Anchor {
                x: a.get_f32("x", 0.5),
                y: a.get_f32("y", 0.5),
            });
        }
        if let Some(p) = pt.child("perspective") {
            self.perspective = Some(Perspective {
                ul_x: p.get_f32("ulx", 0.0),
                ul_y: p.get_f32("uly", 0.0),
                ur_x: p.get_f32("urx", 1.0),
                ur_y: p.get_f32("ury", 0.0),
                lr_x: p.get_f32("lrx", 1.0),
                lr_y: p.get_f32("lry", 1.0),
                ll_x: p.get_f32("llx", 0.0),
                ll_y: p.get_f32("lly", 1.0),
                mipmap: p.get_bool("mipmap", false),
            });
        }
        if pt.count("opacity") > 0 {
            self.opacity = Some(pt.get_f32("opacity", 1.0));
        }
        if pt.count("rotation") > 0 {
            self.rotation = Some(pt.get_f32("rotation", 0.0));
        }
        if pt.count("brightness") > 0 {
            self.brightness = Some(pt.get_f32("brightness", 1.0));
        }
        if pt.count("contrast") > 0 {
            self.contrast = Some(pt.get_f32("contrast", 1.0));
        }
        if pt.count("saturation") > 0 {
            self.saturation = Some(pt.get_f32("saturation", 1.0));
        }
        if pt.count("volume") > 0 {
            self.volume = Some(pt.get_f32("volume", 1.0));
        }
        if let Some(l) = pt.child("levels") {
            self.levels = Some(Levels {
                min_in: l.get_f32("minin", 0.0),
                max_in: l.get_f32("maxin", 1.0),
                gamma: l.get_f32("gamma", 1.0),
                min_out: l.get_f32("minout", 0.0),
                max_out: l.get_f32("maxout", 1.0),
            });
        }
        if pt.count("blendmode") > 0 {
            self.blend_mode = Some(pt.get_i32("blendmode", 0));
        }
        if pt.count("keyer") > 0 {
            self.keyer = Some(pt.get_bool("keyer", false));
        }
        if let Some(e) = pt.child("entrance") {
            self.entrance = Some(Entrance {
                property: e.get_str("property", "opacity"),
                from: e.get_f32("from", 0.0),
                to: e.get_f32("to", 1.0),
                duration: e.get_i32("duration", 0),
                tween: e.get_str("tween", "Linear"),
            });
        }
        Ok(())
    }

    /// `writeProperties`: nothing at all when nothing is set.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        if !self.has_any_transform() && self.entrance.is_none() {
            return;
        }
        let n = |v: f32| qtcompat::fmt_g(f64::from(v));
        writer.write_start_element("transform");
        if let Some(f) = &self.fill {
            writer.write_start_element("fill");
            writer.write_text_element("x", &n(f.x));
            writer.write_text_element("y", &n(f.y));
            writer.write_text_element("scalex", &n(f.scale_x));
            writer.write_text_element("scaley", &n(f.scale_y));
            if f.mipmap {
                writer.write_text_element("mipmap", "true");
            }
            writer.write_end_element();
        }
        if let Some(c) = &self.clip {
            writer.write_start_element("clip");
            writer.write_text_element("x", &n(c.x));
            writer.write_text_element("y", &n(c.y));
            writer.write_text_element("width", &n(c.width));
            writer.write_text_element("height", &n(c.height));
            writer.write_end_element();
        }
        if let Some(c) = &self.crop {
            writer.write_start_element("crop");
            writer.write_text_element("left", &n(c.left));
            writer.write_text_element("top", &n(c.top));
            writer.write_text_element("right", &n(c.right));
            writer.write_text_element("bottom", &n(c.bottom));
            writer.write_end_element();
        }
        if let Some(a) = &self.anchor {
            writer.write_start_element("anchor");
            writer.write_text_element("x", &n(a.x));
            writer.write_text_element("y", &n(a.y));
            writer.write_end_element();
        }
        if let Some(p) = &self.perspective {
            writer.write_start_element("perspective");
            writer.write_text_element("ulx", &n(p.ul_x));
            writer.write_text_element("uly", &n(p.ul_y));
            writer.write_text_element("urx", &n(p.ur_x));
            writer.write_text_element("ury", &n(p.ur_y));
            writer.write_text_element("lrx", &n(p.lr_x));
            writer.write_text_element("lry", &n(p.lr_y));
            writer.write_text_element("llx", &n(p.ll_x));
            writer.write_text_element("lly", &n(p.ll_y));
            if p.mipmap {
                writer.write_text_element("mipmap", "true");
            }
            writer.write_end_element();
        }
        for (name, value) in [
            ("opacity", self.opacity),
            ("rotation", self.rotation),
            ("brightness", self.brightness),
            ("contrast", self.contrast),
            ("saturation", self.saturation),
            ("volume", self.volume),
        ] {
            if let Some(v) = value {
                writer.write_text_element(name, &n(v));
            }
        }
        if let Some(l) = &self.levels {
            writer.write_start_element("levels");
            writer.write_text_element("minin", &n(l.min_in));
            writer.write_text_element("maxin", &n(l.max_in));
            writer.write_text_element("gamma", &n(l.gamma));
            writer.write_text_element("minout", &n(l.min_out));
            writer.write_text_element("maxout", &n(l.max_out));
            writer.write_end_element();
        }
        if let Some(b) = self.blend_mode {
            writer.write_text_element("blendmode", &b.to_string());
        }
        if let Some(k) = self.keyer {
            writer.write_text_element("keyer", text::bool_text(k));
        }
        if let Some(e) = &self.entrance {
            writer.write_start_element("entrance");
            writer.write_text_element("property", &e.property);
            writer.write_text_element("from", &n(e.from));
            writer.write_text_element("to", &n(e.to));
            writer.write_text_element("duration", &e.duration.to_string());
            writer.write_text_element("tween", &e.tween);
            writer.write_end_element();
        }
        writer.write_end_element();
    }
}
