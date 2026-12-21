//! [`TransformCommand`] for `caspar-commands`' `Command`: the `dynamic_cast` chains of `absorbTransforms`,
//! `extractTransforms` and `getTransformFromCommand`.

use caspar_commands::{Command, TransformData};

use super::{Transform, TransformCommand};
use caspar_commands::transform as td;

/// `getTransformFromCommand`.
fn embedded(command: &Command) -> Option<&TransformData> {
    match command {
        Command::Template(c) => Some(c.transform()),
        Command::Movie(c) => Some(c.transform()),
        Command::Still(c) => Some(c.transform()),
        Command::Audio(c) => Some(c.transform()),
        Command::Html(c) => Some(c.transform()),
        Command::ImageScroller(c) => Some(c.transform()),
        _ => None,
    }
}

fn embedded_mut(command: &mut Command) -> Option<&mut TransformData> {
    match command {
        Command::Template(c) => Some(c.transform_mut()),
        Command::Movie(c) => Some(c.transform_mut()),
        Command::Still(c) => Some(c.transform_mut()),
        Command::Audio(c) => Some(c.transform_mut()),
        Command::Html(c) => Some(c.transform_mut()),
        Command::ImageScroller(c) => Some(c.transform_mut()),
        _ => None,
    }
}

impl TransformCommand for Command {
    fn transform_value(&self, _item_type: &str) -> Option<Transform> {
        Some(match self {
            Command::Fill(c) => Transform::Fill {
                x: c.position_x(),
                y: c.position_y(),
                scale_x: c.scale_x(),
                scale_y: c.scale_y(),
                mipmap: c.use_mipmap(),
            },
            Command::Opacity(c) => Transform::Opacity(c.opacity()),
            Command::Rotation(c) => Transform::Rotation(c.rotation()),
            // TransformData::Clip{getLeft, getTop, getWidth, getHeight}.
            Command::Clip(c) => Transform::Clip {
                x: c.left(),
                y: c.top(),
                width: c.width(),
                height: c.height(),
            },
            Command::Crop(c) => Transform::Crop {
                left: c.left(),
                top: c.top(),
                right: c.right(),
                bottom: c.bottom(),
            },
            Command::Anchor(c) => Transform::Anchor {
                x: c.position_x(),
                y: c.position_y(),
            },
            Command::Brightness(c) => Transform::Brightness(c.brightness()),
            Command::Contrast(c) => Transform::Contrast(c.contrast()),
            Command::Saturation(c) => Transform::Saturation(c.saturation()),
            Command::Volume(c) => Transform::Volume(c.volume()),
            _ => return None,
        })
    }

    fn has_embedded_transforms(&self, _item_type: &str) -> bool {
        embedded(self).is_some()
    }

    fn has_any_transform(&self) -> bool {
        embedded(self).is_some_and(TransformData::has_any_transform)
    }

    fn absorb_transform(&mut self, value: &Transform) {
        let Some(t) = embedded_mut(self) else { return };
        match *value {
            Transform::Fill {
                x,
                y,
                scale_x,
                scale_y,
                mipmap,
            } => {
                t.fill = Some(td::Fill {
                    x,
                    y,
                    scale_x,
                    scale_y,
                    mipmap,
                })
            }
            Transform::Opacity(v) => t.opacity = Some(v),
            Transform::Rotation(v) => t.rotation = Some(v),
            Transform::Clip {
                x,
                y,
                width,
                height,
            } => {
                t.clip = Some(td::Clip {
                    x,
                    y,
                    width,
                    height,
                })
            }
            Transform::Crop {
                left,
                top,
                right,
                bottom,
            } => {
                t.crop = Some(td::Crop {
                    left,
                    top,
                    right,
                    bottom,
                })
            }
            Transform::Anchor { x, y } => t.anchor = Some(td::Anchor { x, y }),
            Transform::Brightness(v) => t.brightness = Some(v),
            Transform::Contrast(v) => t.contrast = Some(v),
            Transform::Saturation(v) => t.saturation = Some(v),
            Transform::Volume(v) => t.volume = Some(v),
        }
    }

    fn take_extractable_transforms(&mut self) -> Vec<Transform> {
        let Some(t) = embedded_mut(self) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(f) = t.fill.take() {
            out.push(Transform::Fill {
                x: f.x,
                y: f.y,
                scale_x: f.scale_x,
                scale_y: f.scale_y,
                mipmap: f.mipmap,
            });
        }
        if let Some(v) = t.opacity.take() {
            out.push(Transform::Opacity(v));
        }
        if let Some(v) = t.rotation.take() {
            out.push(Transform::Rotation(v));
        }
        if let Some(v) = t.brightness.take() {
            out.push(Transform::Brightness(v));
        }
        if let Some(v) = t.contrast.take() {
            out.push(Transform::Contrast(v));
        }
        if let Some(v) = t.saturation.take() {
            out.push(Transform::Saturation(v));
        }
        if let Some(v) = t.volume.take() {
            out.push(Transform::Volume(v));
        }
        if let Some(c) = t.clip.take() {
            out.push(Transform::Clip {
                x: c.x,
                y: c.y,
                width: c.width,
                height: c.height,
            });
        }
        if let Some(c) = t.crop.take() {
            out.push(Transform::Crop {
                left: c.left,
                top: c.top,
                right: c.right,
                bottom: c.bottom,
            });
        }
        if let Some(a) = t.anchor.take() {
            out.push(Transform::Anchor { x: a.x, y: a.y });
        }
        super::hold_in_place(&mut out);
        out
    }

    fn transform_row(
        item_type: &str,
        value: Option<&Transform>,
        channel: i32,
        videolayer: i32,
    ) -> Option<Self> {
        let mut command = Command::for_item_type(item_type)?;
        command.base_mut().set_channel(channel);
        command.base_mut().set_videolayer(videolayer);
        match (&mut command, value) {
            (
                Command::Fill(c),
                Some(&Transform::Fill {
                    x,
                    y,
                    scale_x,
                    scale_y,
                    mipmap,
                }),
            ) => {
                c.set_position_x(x);
                c.set_position_y(y);
                c.set_scale_x(scale_x);
                c.set_scale_y(scale_y);
                // The original leaves mipmap off; see DIFFERENCES.md.
                c.set_use_mipmap(mipmap);
                c.set_defer(true);
            }
            (
                Command::Clip(c),
                Some(&Transform::Clip {
                    x,
                    y,
                    width,
                    height,
                }),
            ) => {
                c.set_left(x);
                c.set_top(y);
                c.set_width(width);
                c.set_height(height);
                c.set_defer(true);
            }
            (
                Command::Crop(c),
                Some(&Transform::Crop {
                    left,
                    top,
                    right,
                    bottom,
                }),
            ) => {
                c.set_left(left);
                c.set_top(top);
                c.set_right(right);
                c.set_bottom(bottom);
                c.set_defer(true);
            }
            (Command::Anchor(c), Some(&Transform::Anchor { x, y })) => {
                c.set_position_x(x);
                c.set_position_y(y);
                c.set_defer(true);
            }
            (Command::Opacity(c), Some(&Transform::Opacity(v))) => {
                c.set_opacity(v);
                c.set_defer(true);
            }
            (Command::Rotation(c), Some(&Transform::Rotation(v))) => {
                c.set_rotation(v);
                c.set_defer(true);
            }
            (Command::Brightness(c), Some(&Transform::Brightness(v))) => {
                c.set_brightness(v);
                c.set_defer(true);
            }
            (Command::Contrast(c), Some(&Transform::Contrast(v))) => {
                c.set_contrast(v);
                c.set_defer(true);
            }
            (Command::Saturation(c), Some(&Transform::Saturation(v))) => {
                c.set_saturation(v);
                c.set_defer(true);
            }
            (Command::Volume(c), Some(&Transform::Volume(v))) => {
                c.set_volume(v);
                c.set_defer(true);
            }
            _ => {}
        }
        // Rows made here are new: no signal has anyone to reach yet.
        command.take_signals();
        Some(command)
    }
}
