//! `Core/Commands/AbstractCommand.{h,cpp}`: what every rundown item has.

use crate::defaults::output;
use crate::ptree::{Ptree, PtreeError};
use crate::qt;
use crate::signals::Signals;
use crate::xml_writer::XmlWriter;

/// The properties every command shares, with the original's defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandBase {
    story_id: String,
    remote_trigger_id: String,
    channel: i32,
    channel_override_value: i32,
    videolayer: i32,
    delay: i32,
    duration: i32,
    allow_gpi: bool,
    allow_remote_triggering: bool,
    trigger_bank: i32,
    clone_group_id: String,
    disabled: bool,
    show_in_simple_mode: bool,
    /// -1 = auto (next free slot in rundown order).
    simple_mode_slot: i32,
    simple_mode_next_button: bool,
    /// Surface this item's invokes on its group's button.
    simple_mode_group_invokes: bool,
    /// Key width in grid slots.
    simple_mode_width: i32,
    /// Key height in slots; 0 = auto-fit to content.
    simple_mode_height: i32,
    /// 0 = default size.
    simple_mode_label_size: i32,
    /// Glyph or emoji shown on the button, empty = none.
    simple_mode_icon: String,
    /// A data URI, empty = none.
    reference_image: String,
    /// An operator note, empty = none.
    note: String,
    /// `HH:mm:ss`, empty = none.
    fire_at: String,
    /// The change signals the command emits.
    pub signals: Signals,
}

impl Default for CommandBase {
    fn default() -> Self {
        CommandBase {
            story_id: String::new(),
            remote_trigger_id: output::DEFAULT_REMOTE_TRIGGER_ID.to_string(),
            channel: output::DEFAULT_CHANNEL,
            channel_override_value: 0,
            videolayer: output::DEFAULT_VIDEOLAYER,
            delay: output::DEFAULT_DELAY,
            duration: output::DEFAULT_DURATION,
            allow_gpi: output::DEFAULT_ALLOW_GPI,
            allow_remote_triggering: output::DEFAULT_ALLOW_REMOTE_TRIGGERING,
            trigger_bank: 0,
            clone_group_id: String::new(),
            disabled: false,
            show_in_simple_mode: false,
            simple_mode_slot: -1,
            simple_mode_next_button: false,
            simple_mode_group_invokes: false,
            simple_mode_width: 1,
            simple_mode_height: 0,
            simple_mode_label_size: 0,
            simple_mode_icon: String::new(),
            reference_image: String::new(),
            note: String::new(),
            fire_at: String::new(),
            signals: Signals::default(),
        }
    }
}

macro_rules! plain {
    ($get:ident, $set:ident, $field:ident: $ty:ty $(, $signal:literal)*) => {
        #[doc = concat!("The `", stringify!($field), "` property.")]
        pub fn $get(&self) -> $ty {
            self.$field
        }

        #[doc = concat!("Sets the `", stringify!($field), "` property and emits its change signals.")]
        pub fn $set(&mut self, value: $ty) {
            self.$field = value;
            $(self.signals.emit($signal);)*
        }
    };
}

macro_rules! text {
    ($get:ident, $set:ident, $field:ident $(, $signal:literal)*) => {
        #[doc = concat!("The `", stringify!($field), "` property.")]
        pub fn $get(&self) -> &str {
            &self.$field
        }

        #[doc = concat!("Sets the `", stringify!($field), "` property and emits its change signals.")]
        pub fn $set(&mut self, value: &str) {
            self.$field = value.to_string();
            $(self.signals.emit($signal);)*
        }
    };
}

/// A setter that does nothing, and emits nothing, when the value is the same.
macro_rules! text_if_changed {
    ($get:ident, $set:ident, $field:ident, $signal:literal) => {
        #[doc = concat!("The `", stringify!($field), "` property.")]
        pub fn $get(&self) -> &str {
            &self.$field
        }

        #[doc = concat!("Sets the `", stringify!($field), "` property and emits its change signals.")]
        pub fn $set(&mut self, value: &str) {
            if self.$field == value {
                return;
            }
            self.$field = value.to_string();
            self.signals.emit($signal);
            self.signals.emit("propertyChanged");
        }
    };
}

impl CommandBase {
    /// The base of a command whose constructor starts on another layer than
    /// `Output::DEFAULT_VIDEOLAYER`: `AudioCommand` and `VolumeCommand`
    /// (30), `TemplateCommand` and `FadeToBlackCommand` (20). Only a new row
    /// keeps it; reading a row without a `<videolayer>` still gives 10.
    pub(crate) fn on_videolayer(videolayer: i32) -> Self {
        CommandBase {
            videolayer,
            ..CommandBase::default()
        }
    }

    /// The channel the item plays on: the preview override when one is set.
    pub fn channel(&self) -> i32 {
        if self.channel_override_value > 0 {
            self.channel_override_value
        } else {
            self.channel
        }
    }

    /// Setting the channel clears a preview override.
    pub fn set_channel(&mut self, channel: i32) {
        self.channel = channel;
        self.channel_override_value = 0;
        self.signals.emit("channelChanged");
        self.signals.emit("propertyChanged");
    }

    /// A temporary channel for preview mode. Emits nothing.
    pub fn set_channel_override(&mut self, channel: i32) {
        self.channel_override_value = channel;
    }

    /// Drops the channel override, so the configured channel applies again.
    pub fn clear_channel_override(&mut self) {
        self.channel_override_value = 0;
    }

    /// The configured channel, whatever the override (what the Inspector shows).
    pub fn base_channel(&self) -> i32 {
        self.channel
    }

    plain!(videolayer, set_videolayer, videolayer: i32, "videolayerChanged", "propertyChanged");
    plain!(delay, set_delay, delay: i32, "delayChanged", "propertyChanged");
    plain!(duration, set_duration, duration: i32, "durationChanged", "propertyChanged");
    plain!(allow_gpi, set_allow_gpi, allow_gpi: bool, "allowGpiChanged", "propertyChanged");
    plain!(
        allow_remote_triggering,
        set_allow_remote_triggering,
        allow_remote_triggering: bool,
        "allowRemoteTriggeringChanged",
        "propertyChanged"
    );
    text!(
        remote_trigger_id,
        set_remote_trigger_id,
        remote_trigger_id,
        "remoteTriggerIdChanged",
        "propertyChanged"
    );
    text!(
        story_id,
        set_story_id,
        story_id,
        "storyIdChanged",
        "propertyChanged"
    );
    plain!(trigger_bank, set_trigger_bank, trigger_bank: i32, "triggerBankChanged", "propertyChanged");
    plain!(disabled, set_disabled, disabled: bool, "disabledChanged", "propertyChanged");
    plain!(
        show_in_simple_mode,
        set_show_in_simple_mode,
        show_in_simple_mode: bool,
        "showInSimpleModeChanged",
        "propertyChanged"
    );
    plain!(simple_mode_slot, set_simple_mode_slot, simple_mode_slot: i32, "propertyChanged");
    plain!(
        simple_mode_next_button,
        set_simple_mode_next_button,
        simple_mode_next_button: bool,
        "propertyChanged"
    );
    plain!(simple_mode_group_invokes, set_simple_mode_group_invokes, simple_mode_group_invokes: bool);
    plain!(simple_mode_width, set_simple_mode_width, simple_mode_width: i32);
    plain!(simple_mode_height, set_simple_mode_height, simple_mode_height: i32);
    plain!(simple_mode_label_size, set_simple_mode_label_size, simple_mode_label_size: i32, "propertyChanged");
    text!(
        simple_mode_icon,
        set_simple_mode_icon,
        simple_mode_icon,
        "propertyChanged"
    );
    text_if_changed!(
        reference_image,
        set_reference_image,
        reference_image,
        "referenceImageChanged"
    );
    text_if_changed!(note, set_note, note, "noteChanged");
    text_if_changed!(fire_at, set_fire_at, fire_at, "fireAtChanged");

    /// The clone group the item belongs to.
    pub fn clone_group_id(&self) -> &str {
        &self.clone_group_id
    }

    /// Sets the id only. The original also registers the command with the
    /// global `CloneGroupRegistry` here; in the port whoever owns the commands
    /// keeps the registry and calls it (see `clone_group`), since a command
    /// cannot point at its owner.
    pub fn set_clone_group_id(&mut self, clone_group_id: &str) {
        self.clone_group_id = clone_group_id.to_string();
        self.signals
            .emit_linked("cloneGroupIdChanged", !clone_group_id.is_empty());
    }

    /// `AbstractCommand::readProperties`.
    pub fn read_properties(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_channel(pt.get_i32("channel", output::DEFAULT_CHANNEL));
        self.set_videolayer(pt.get_i32("videolayer", output::DEFAULT_VIDEOLAYER));
        self.set_delay(pt.get_i32("delay", output::DEFAULT_DELAY));
        self.set_duration(pt.get_i32("duration", output::DEFAULT_DURATION));
        self.set_allow_gpi(pt.get_bool("allowgpi", output::DEFAULT_ALLOW_GPI));
        self.set_allow_remote_triggering(pt.get_bool(
            "allowremotetriggering",
            output::DEFAULT_ALLOW_REMOTE_TRIGGERING,
        ));
        self.set_remote_trigger_id(
            &pt.get_str("remotetriggerid", output::DEFAULT_REMOTE_TRIGGER_ID),
        );
        self.set_story_id(&pt.get_str("storyid", ""));
        self.set_trigger_bank(pt.get_i32("triggerbank", 0));
        self.set_clone_group_id(&pt.get_str("clonegroupid", ""));
        self.set_disabled(pt.get_bool("disabled", false));
        self.set_show_in_simple_mode(pt.get_bool("showinsimplemode", false));
        self.set_simple_mode_slot(pt.get_i32("simplemodeslot", -1));
        self.set_simple_mode_next_button(pt.get_bool("simplemodenextbutton", false));
        self.set_simple_mode_group_invokes(pt.get_bool("simplemodegroupinvokes", false));
        self.set_simple_mode_width(pt.get_i32("simplemodewidth", 1));
        self.set_simple_mode_height(pt.get_i32("simplemodeheight", 0));
        self.set_simple_mode_label_size(pt.get_i32("simplemodelabelsize", 0));
        self.set_simple_mode_icon(&pt.get_str("simplemodeicon", ""));
        self.set_reference_image(&pt.get_str("referenceimage", ""));
        self.set_note(&pt.get_str("note", ""));
        self.set_fire_at(&pt.get_str("fireat", ""));
        Ok(())
    }

    /// `AbstractCommand::writeProperties`.
    pub fn write_properties(&self, writer: &mut XmlWriter) {
        writer.write_text_element("channel", &qt::number_i32(self.base_channel()));
        writer.write_text_element("videolayer", &qt::number_i32(self.videolayer));
        writer.write_text_element("delay", &qt::number_i32(self.delay));
        writer.write_text_element("duration", &qt::number_i32(self.duration));
        writer.write_text_element("allowgpi", qt::bool_text(self.allow_gpi));
        writer.write_text_element(
            "allowremotetriggering",
            qt::bool_text(self.allow_remote_triggering),
        );
        writer.write_text_element("remotetriggerid", &self.remote_trigger_id);
        writer.write_text_element("storyid", &self.story_id);
        writer.write_text_element("triggerbank", &qt::number_i32(self.trigger_bank));
        if !self.clone_group_id.is_empty() {
            writer.write_text_element("clonegroupid", &self.clone_group_id);
        }
        if self.disabled {
            writer.write_text_element("disabled", "true");
        }
        if self.show_in_simple_mode {
            writer.write_text_element("showinsimplemode", "true");
        }
        if self.simple_mode_slot >= 0 {
            writer.write_text_element("simplemodeslot", &qt::number_i32(self.simple_mode_slot));
        }
        if self.simple_mode_next_button {
            writer.write_text_element("simplemodenextbutton", "true");
        }
        if self.simple_mode_group_invokes {
            writer.write_text_element("simplemodegroupinvokes", "true");
        }
        if self.simple_mode_width > 1 {
            writer.write_text_element("simplemodewidth", &qt::number_i32(self.simple_mode_width));
        }
        if self.simple_mode_height > 0 {
            writer.write_text_element("simplemodeheight", &qt::number_i32(self.simple_mode_height));
        }
        if self.simple_mode_label_size > 0 {
            writer.write_text_element(
                "simplemodelabelsize",
                &qt::number_i32(self.simple_mode_label_size),
            );
        }
        if !self.simple_mode_icon.is_empty() {
            writer.write_text_element("simplemodeicon", &self.simple_mode_icon);
        }
        // Only when there is one, so a rundown without pictures saves exactly as before.
        if !self.reference_image.is_empty() {
            writer.write_text_element("referenceimage", &self.reference_image);
        }
        if !self.note.is_empty() {
            writer.write_text_element("note", &self.note);
        }
        if !self.fire_at.is_empty() {
            writer.write_text_element("fireat", &self.fire_at);
        }
    }
}
