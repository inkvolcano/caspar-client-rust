//! Absorb Transforms and Extract Transforms, from the rundown context menu
//! (`RundownTreeWidget::absorbTransforms` / `extractTransforms`).
//!
//! A media item (movie, still, template, audio, HTML, image scroller) carries
//! MIXER settings of its own (`TransformData`), applied when it goes to air.
//! The same settings can also be separate rows in its group: a Fill, an
//! Opacity and so on, on the same channel and layer.
//!
//! * **Absorb** takes the item's siblings that set a transform on its channel
//!   and layer, copies each value into the item and removes the rows.
//! * **Extract** turns the same ten back into deferred rows, followed by a
//!   Commit, placed just above the item.
//!
//! The command type is a parameter here as everywhere in this crate: it
//! implements [`TransformCommand`]. `caspar-commands`' `Command` does so
//! here; [`crate::BasicCommand`] does so for tests and for the shell before
//! the real commands are joined on.
//!
//! `oracle/rundown_transforms` runs the original two functions, unmodified,
//! on real C++ commands; `tests/transforms_golden.rs` replays its cases.
//! Where the port departs from it is in `DIFFERENCES.md`.

use crate::effect::Effect;
use crate::item::{Item, RundownCommand};
use crate::rundown::Rundown;

/// Item type names of the rows these two operations read and write.
pub mod types {
    /// Fill.
    pub const FILL: &str = "FILL";
    /// Opacity.
    pub const OPACITY: &str = "OPACITY";
    /// Rotation.
    pub const ROTATION: &str = "ROTATION";
    /// Clip.
    pub const CLIP: &str = "CLIP";
    /// Crop.
    pub const CROP: &str = "CROP";
    /// Anchor.
    pub const ANCHOR: &str = "ANCHOR";
    /// Brightness.
    pub const BRIGHTNESS: &str = "BRIGHTNESS";
    /// Contrast.
    pub const CONTRAST: &str = "CONTRAST";
    /// Saturation.
    pub const SATURATION: &str = "SATURATION";
    /// Volume.
    pub const VOLUME: &str = "VOLUME";
    /// Commit.
    pub const COMMIT: &str = "COMMIT";

    /// The types whose command carries a `TransformData`
    /// (`getTransformFromCommand`).
    pub const CONTENT: [&str; 6] = [
        "TEMPLATE",
        "MOVIE",
        "STILL",
        "AUDIO",
        "HTML",
        "IMAGESCROLLER",
    ];
}

/// One transform as a row sets it and as a media item embeds it. These are
/// the ten Absorb understands; the fields are `TransformData`'s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    /// `MIXER FILL`.
    Fill {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Horizontal scale.
        scale_x: f32,
        /// Vertical scale.
        scale_y: f32,
        /// Whether mipmapping is on.
        mipmap: bool,
    },
    /// `MIXER OPACITY`.
    Opacity(f32),
    /// `MIXER ROTATION`.
    Rotation(f32),
    /// `MIXER CLIP`.
    Clip {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Width.
        width: f32,
        /// Height.
        height: f32,
    },
    /// `MIXER CROP`.
    Crop {
        /// Left edge.
        left: f32,
        /// Top edge.
        top: f32,
        /// Right edge.
        right: f32,
        /// Bottom edge.
        bottom: f32,
    },
    /// `MIXER ANCHOR`.
    Anchor {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// `MIXER BRIGHTNESS`.
    Brightness(f32),
    /// `MIXER CONTRAST`.
    Contrast(f32),
    /// `MIXER SATURATION`.
    Saturation(f32),
    /// `MIXER VOLUME`.
    Volume(f32),
}

impl Transform {
    /// The item type of the row that sets this transform.
    pub fn item_type(&self) -> &'static str {
        match self {
            Transform::Fill { .. } => types::FILL,
            Transform::Opacity(_) => types::OPACITY,
            Transform::Rotation(_) => types::ROTATION,
            Transform::Clip { .. } => types::CLIP,
            Transform::Crop { .. } => types::CROP,
            Transform::Anchor { .. } => types::ANCHOR,
            Transform::Brightness(_) => types::BRIGHTNESS,
            Transform::Contrast(_) => types::CONTRAST,
            Transform::Saturation(_) => types::SATURATION,
            Transform::Volume(_) => types::VOLUME,
        }
    }

    /// The order Extract handles transforms in (`extractTransforms`' `if`
    /// chain): fill, opacity, rotation, brightness, contrast, saturation,
    /// volume, then the three the original made no rows for. Each is inserted at the same row, so the rows end up in the
    /// reverse of this order.
    pub fn extract_rank(&self) -> usize {
        match self {
            Transform::Fill { .. } => 0,
            Transform::Opacity(_) => 1,
            Transform::Rotation(_) => 2,
            Transform::Brightness(_) => 3,
            Transform::Contrast(_) => 4,
            Transform::Saturation(_) => 5,
            Transform::Volume(_) => 6,
            Transform::Clip { .. } => 7,
            Transform::Crop { .. } => 8,
            Transform::Anchor { .. } => 9,
        }
    }

    /// Whether two transforms set the same `TransformData` field.
    pub fn same_kind(&self, other: &Transform) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// What Absorb and Extract read and write on a command.
///
/// `item_type` is the row's type name (`LibraryModel::getType`). The
/// original looked at the command's class instead; a command type that knows
/// its class can ignore the argument.
pub trait TransformCommand: Sized {
    /// The transform this row sets, when it is one of the ten transform rows
    /// (`dynamic_cast<FillCommand*>` and so on in `absorbTransforms`).
    fn transform_value(&self, item_type: &str) -> Option<Transform>;

    /// Whether the command embeds transforms (`getTransformFromCommand` is
    /// not null): a template, movie, still, audio, HTML or image scroller.
    fn has_embedded_transforms(&self, item_type: &str) -> bool;

    /// `TransformData::hasAnyTransform`: any embedded transform is set,
    /// including those Extract does not turn into rows (perspective, levels,
    /// blend mode, keyer). The entrance animation does not count.
    fn has_any_transform(&self) -> bool;

    /// Sets the embedded field `value` belongs to.
    fn absorb_transform(&mut self, value: &Transform);

    /// Removes the embedded transforms Extract turns into rows (the ten of
    /// [`Transform`]) and returns them, in any order. Everything else stays
    /// set. An item that turns or has an anchor also gives the fill and
    /// anchor that hold it in place on air ([`hold_in_place`]).
    fn take_extractable_transforms(&mut self) -> Vec<Transform>;

    /// A new row's command, as `RundownItemFactory::createWidget` makes it
    /// for `item_type`, on `channel` and `videolayer`. With a value (a
    /// transform row) the value is set and the row is deferred; without one
    /// (the Commit) the type's defaults stand.
    fn transform_row(
        item_type: &str,
        value: Option<&Transform>,
        channel: i32,
        videolayer: i32,
    ) -> Option<Self>;
}

impl<C: RundownCommand + TransformCommand> Rundown<C> {
    /// The current item, when it is a media item inside a group: the only
    /// place either operation does anything.
    fn transform_target(&self) -> Option<(crate::ItemId, crate::ItemId)> {
        let current = self.current?;
        let item = self.tree.item(current);
        if !item.command.has_embedded_transforms(&item.type_name) {
            return None;
        }
        let parent = self.tree.parent(current)?;
        Some((current, parent))
    }

    /// `absorbTransforms`: Absorb Transforms on the current item.
    ///
    /// Every other row of the item's group (only the direct children of the
    /// group) that is a transform row on the same channel and layer is copied
    /// into the item and removed, in row order, so a later row of a kind wins
    /// over an earlier one. Disabled rows count. Returns how many were
    /// absorbed, or `None` when the current item is not a media item in a
    /// group.
    pub fn absorb_transforms(&mut self) -> Option<usize> {
        let (current, parent) = self.transform_target()?;
        let channel = self.tree.command(current).channel();
        let videolayer = self.tree.command(current).videolayer();

        let mut absorbed = Vec::new();
        for &sibling in self.tree.children(Some(parent)) {
            if sibling == current {
                continue;
            }
            let item = self.tree.item(sibling);
            if item.command.channel() != channel || item.command.videolayer() != videolayer {
                continue;
            }
            if let Some(value) = item.command.transform_value(&item.type_name) {
                absorbed.push((sibling, value));
            }
        }
        if absorbed.is_empty() {
            return Some(0);
        }

        self.begin_undo("Absorb Transforms");
        for (_, value) in &absorbed {
            self.tree.command_mut(current).absorb_transform(value);
        }
        for &(sibling, _) in absorbed.iter().rev() {
            self.destroy(sibling);
        }
        self.effects.push(Effect::StructureChanged);
        self.effects.push(Effect::status(format!(
            "Absorbed {} transform(s) into item",
            absorbed.len()
        )));
        self.end_undo();
        Some(absorbed.len())
    }

    /// `extractTransforms`: Extract Transforms on the current item.
    ///
    /// The item's fill, opacity, rotation, clip, crop, anchor, brightness,
    /// contrast, saturation and volume become deferred rows on its channel and layer, with a
    /// Commit after them, all just above the item; the extracted values are
    /// cleared from it. Returns how many transform rows were made, not
    /// counting the Commit (the status line does count it), or `None` when
    /// the current item is not a media item in a group or has no transform
    /// set.
    pub fn extract_transforms(&mut self) -> Option<usize> {
        let (current, parent) = self.transform_target()?;
        if !self.tree.command(current).has_any_transform() {
            return None;
        }

        let item = self.tree.item(current);
        let device_name = item.device_name.clone();
        let channel = item.command.channel();
        let videolayer = item.command.videolayer();

        self.begin_undo("Extract Transforms");
        let mut values = self.tree.command_mut(current).take_extractable_transforms();
        values.sort_by_key(Transform::extract_rank);

        // Each row goes in at the item's original row, so each new row lands
        // above the ones before it: the first extracted ends up last.
        let insert_row = self.tree.row(current).unwrap_or(0);
        let mut extracted = 0;
        for value in &values {
            let type_name = value.item_type();
            if let Some(command) = C::transform_row(type_name, Some(value), channel, videolayer) {
                let row = Item::new(type_name, type_name, type_name, &device_name, command);
                self.tree.insert(Some(parent), insert_row, row);
                extracted += 1;
            }
        }

        // The Commit goes directly above the item.
        let mut inserted = extracted;
        if extracted > 0 {
            if let Some(command) = C::transform_row(types::COMMIT, None, channel, videolayer) {
                let insert_row = self.tree.row(current).unwrap_or(0);
                let row = Item::new(
                    types::COMMIT,
                    types::COMMIT,
                    types::COMMIT,
                    &device_name,
                    command,
                );
                self.tree.insert(Some(parent), insert_row, row);
                inserted += 1;
            }
            self.effects.push(Effect::StructureChanged);
        }

        // The original counts every row it inserted, the Commit too: one
        // opacity reads "Extracted 2 transform(s)".
        self.effects.push(Effect::status(format!(
            "Extracted {inserted} transform(s) from item"
        )));
        self.end_undo();
        Some(extracted)
    }
}

/// Adds the fill and anchor an item with a rotation or an anchor plays with
/// when it has none of its own (`TransformData::placement` in
/// `caspar-playout`), so its rows look on air as the item did.
pub fn hold_in_place(values: &mut Vec<Transform>) {
    let has = |values: &[Transform], item_type| values.iter().any(|t| t.item_type() == item_type);
    if has(values, types::ROTATION) && !has(values, types::ANCHOR) {
        values.push(Transform::Anchor { x: 0.5, y: 0.5 });
    }
    if has(values, types::FILL) {
        return;
    }
    let anchor = values.iter().find_map(|t| match *t {
        Transform::Anchor { x, y } => Some((x, y)),
        _ => None,
    });
    if let Some((x, y)) = anchor {
        values.push(Transform::Fill {
            x,
            y,
            scale_x: 1.0,
            scale_y: 1.0,
            mipmap: false,
        });
    }
}

/// The default value a transform row of `item_type` starts with
/// (`Global.h`'s `Mixer::DEFAULT_*`), for command types that keep no value of
/// their own.
pub fn default_transform(item_type: &str) -> Option<Transform> {
    Some(match item_type {
        types::FILL => Transform::Fill {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            mipmap: false,
        },
        types::OPACITY => Transform::Opacity(1.0),
        types::ROTATION => Transform::Rotation(0.0),
        types::CLIP => Transform::Clip {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        },
        types::CROP => Transform::Crop {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        },
        types::ANCHOR => Transform::Anchor { x: 0.0, y: 0.0 },
        types::BRIGHTNESS => Transform::Brightness(1.0),
        types::CONTRAST => Transform::Contrast(1.0),
        types::SATURATION => Transform::Saturation(1.0),
        types::VOLUME => Transform::Volume(1.0),
        _ => return None,
    })
}

mod commands_impl;

#[cfg(test)]
#[path = "transforms_tests.rs"]
mod tests;
