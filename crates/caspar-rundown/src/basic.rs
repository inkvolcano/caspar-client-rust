//! A plain command that implements [`RundownCommand`]: the reference
//! implementation the crate's own tests run on, and something to fill a
//! rundown with before the real command types are joined on.

use crate::item::{types, GatewayProps, Item, RundownCommand, Share};
use crate::transforms::{self, Transform, TransformCommand};

/// A plain rundown command: the fields rundown logic reads, and nothing else.
#[derive(Clone, Debug, PartialEq)]
pub struct BasicCommand {
    /// Channel on the server.
    pub channel: i32,
    /// Channel that overrides the item's own.
    pub channel_override: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Duration of the item.
    pub duration: i32,
    /// Whether GPI inputs may trigger it.
    pub allow_gpi: bool,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// Clone group the item belongs to.
    pub clone_group_id: String,
    /// Bank the trigger fires.
    pub trigger_bank: i32,
    /// Story id.
    pub story_id: String,
    /// Whether the next item plays when this one ends.
    pub auto_play: bool,
    /// Whether a group loops when its last item ends.
    pub group_loop: bool,
    /// Whether the value is shown as a drop-down.
    pub treat_as_dropdown: bool,
    /// Index selected in the drop-down.
    pub dropdown_index: i32,
    /// Gateway settings, for a gateway item.
    pub gateway: Option<GatewayProps>,
    /// Whether the item may be fired over OSC.
    pub allow_remote_triggering: bool,
    /// The id OSC fires it by.
    pub remote_trigger_id: String,
    /// The transforms the row carries: a transform row's own value (none
    /// means the type's default), a media item's embedded ones.
    pub transforms: Vec<Transform>,
    /// Stands in for everything a real command carries besides.
    pub note: String,
    /// The row's reference picture (`setReferenceImage`), a `data:` URI or
    /// empty.
    pub reference_image: String,
}

impl Default for BasicCommand {
    fn default() -> Self {
        BasicCommand {
            channel: 1,
            channel_override: 0,
            videolayer: 10,
            duration: 0,
            allow_gpi: false,
            disabled: false,
            clone_group_id: String::new(),
            trigger_bank: 0,
            story_id: String::new(),
            auto_play: false,
            group_loop: false,
            treat_as_dropdown: false,
            dropdown_index: 0,
            gateway: None,
            allow_remote_triggering: false,
            remote_trigger_id: String::new(),
            transforms: Vec::new(),
            note: String::new(),
            reference_image: String::new(),
        }
    }
}

impl Share for BasicCommand {}

impl RundownCommand for BasicCommand {
    fn channel(&self) -> i32 {
        if self.channel_override > 0 {
            self.channel_override
        } else {
            self.channel
        }
    }
    fn set_channel_override(&mut self, channel: i32) {
        self.channel_override = channel;
    }
    fn clear_channel_override(&mut self) {
        self.channel_override = 0;
    }
    fn videolayer(&self) -> i32 {
        self.videolayer
    }
    fn duration(&self) -> i32 {
        self.duration
    }
    fn allow_gpi(&self) -> bool {
        self.allow_gpi
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }
    fn clone_group_id(&self) -> &str {
        &self.clone_group_id
    }
    fn set_clone_group_id(&mut self, id: &str) {
        self.clone_group_id = id.to_string();
    }
    fn trigger_bank(&self) -> i32 {
        self.trigger_bank
    }
    fn set_trigger_bank(&mut self, bank: i32) {
        self.trigger_bank = bank;
    }
    fn story_id(&self) -> &str {
        &self.story_id
    }
    fn allow_remote_triggering(&self) -> bool {
        self.allow_remote_triggering
    }
    fn remote_trigger_id(&self) -> &str {
        &self.remote_trigger_id
    }
    fn auto_play(&self) -> bool {
        self.auto_play
    }
    fn set_auto_play(&mut self, auto_play: bool) {
        self.auto_play = auto_play;
    }
    fn group_loop(&self) -> bool {
        self.group_loop
    }
    fn treat_as_dropdown(&self) -> bool {
        self.treat_as_dropdown
    }
    fn dropdown_index(&self) -> i32 {
        self.dropdown_index
    }
    fn gateway(&self) -> Option<&GatewayProps> {
        self.gateway.as_ref()
    }
    fn gateway_mut(&mut self) -> Option<&mut GatewayProps> {
        self.gateway.as_mut()
    }
}

impl TransformCommand for BasicCommand {
    fn transform_value(&self, item_type: &str) -> Option<Transform> {
        let default = transforms::default_transform(item_type)?;
        Some(
            self.transforms
                .iter()
                .find(|t| t.same_kind(&default))
                .copied()
                .unwrap_or(default),
        )
    }

    fn has_embedded_transforms(&self, item_type: &str) -> bool {
        transforms::types::CONTENT.contains(&item_type)
    }

    fn has_any_transform(&self) -> bool {
        !self.transforms.is_empty()
    }

    fn absorb_transform(&mut self, value: &Transform) {
        match self.transforms.iter_mut().find(|t| t.same_kind(value)) {
            Some(slot) => *slot = *value,
            None => self.transforms.push(*value),
        }
    }

    fn take_extractable_transforms(&mut self) -> Vec<Transform> {
        let (taken, kept) = self
            .transforms
            .drain(..)
            .partition(|t: &Transform| t.is_extractable());
        self.transforms = kept;
        taken
    }

    fn transform_row(
        _item_type: &str,
        value: Option<&Transform>,
        channel: i32,
        videolayer: i32,
    ) -> Option<Self> {
        Some(BasicCommand {
            channel,
            videolayer,
            transforms: value.copied().into_iter().collect(),
            ..BasicCommand::default()
        })
    }
}

/// Short ways to make items on [`BasicCommand`].
pub mod make {
    use super::*;

    /// An item of type `type_name`, labelled `label`, on server `srv`.
    pub fn item(type_name: &str, label: &str) -> Item<BasicCommand> {
        Item::new(type_name, label, label, "srv", BasicCommand::default())
    }

    /// An empty group.
    pub fn group(label: &str) -> Item<BasicCommand> {
        Item::new(types::GROUP, label, "", "", BasicCommand::default())
    }

    /// A movie.
    pub fn movie(label: &str) -> Item<BasicCommand> {
        item(types::MOVIE, label)
    }

    /// A movie with autoplay on.
    pub fn auto_movie(label: &str) -> Item<BasicCommand> {
        let mut movie = movie(label);
        movie.command.auto_play = true;
        movie
    }

    /// A still with `duration` and `auto_play`.
    pub fn still(label: &str, duration: i32, auto_play: bool) -> Item<BasicCommand> {
        let mut still = item(types::STILL, label);
        still.command.duration = duration;
        still.command.auto_play = auto_play;
        still
    }

    /// A template with `duration` and `auto_play`.
    pub fn template(label: &str, duration: i32, auto_play: bool) -> Item<BasicCommand> {
        let mut template = item(types::TEMPLATE, label);
        template.command.duration = duration;
        template.command.auto_play = auto_play;
        template
    }

    /// A gateway of type `type_name` with id `gateway_id`; with `exit`, an exit
    /// with that label.
    pub fn gateway(
        type_name: &str,
        label: &str,
        gateway_id: &str,
        exit: Option<&str>,
    ) -> Item<BasicCommand> {
        let mut gateway = Item::new(type_name, label, "", "", BasicCommand::default());
        let mut props = GatewayProps {
            gateway_id: gateway_id.to_string(),
            ..GatewayProps::default()
        };
        if let Some(label) = exit {
            props.is_exit = true;
            props.exit_label = label.to_string();
        }
        gateway.command.gateway = Some(props);
        gateway
    }
}
