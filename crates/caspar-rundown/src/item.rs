//! What a rundown row is, without its widget.
//!
//! In the C++ client a row is a `QTreeWidgetItem`, the widget set on it (an
//! `AbstractRundownWidget`), that widget's `LibraryModel` and its command. Here
//! it is an [`Item`]: the four `LibraryModel` fields the rundown reads, and the
//! command. The command type is a parameter, so this crate does not depend on
//! the crate that ports `Core/Commands`; it asks for [`RundownCommand`].

/// The `Rundown::` item type names of `Common/Global.h` that rundown logic
/// tells apart.
pub mod types {
    /// Group.
    pub const GROUP: &str = "GROUP";
    /// Movie.
    pub const MOVIE: &str = "MOVIE";
    /// Still.
    pub const STILL: &str = "STILL";
    /// Template.
    pub const TEMPLATE: &str = "TEMPLATE";
    /// Audio.
    pub const AUDIO: &str = "AUDIO";
    /// Imagescroller.
    pub const IMAGESCROLLER: &str = "IMAGESCROLLER";
    /// Autoplaygateway.
    pub const AUTOPLAYGATEWAY: &str = "AUTOPLAYGATEWAY";
    /// Focusgateway.
    pub const FOCUSGATEWAY: &str = "FOCUSGATEWAY";
    /// Commandgateway.
    pub const COMMANDGATEWAY: &str = "COMMANDGATEWAY";

    /// The mixer rows that connect `EventManager::preview` (the Inspector
    /// fires it on every mixer value it changes) to their `preview` slot:
    /// `Rundown{Anchor,BlendMode,Brightness,Chroma,Clip,Contrast,Crop,Fill,
    /// Grid,Levels,Opacity,Perspective,Rotation,Saturation,Volume}Widget`.
    /// Commit, Keyer and Reset do not listen.
    pub const ANSWER_PREVIEW_EVENT: [&str; 15] = [
        "ANCHOR",
        "BLENDMODE",
        "BRIGHTNESS",
        "CHROMAKEY",
        "CLIP",
        "CONTRAST",
        "CROP",
        "FILL",
        "GRID",
        "LEVELS",
        "OPACITY",
        "PERSPECTIVE",
        "ROTATION",
        "SATURATION",
        "VOLUME",
    ];
}

/// The item types rundown logic treats differently. Everything else is
/// [`ItemKind::Other`]: a row that is executed and nothing more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// A group of items.
    Group,
    /// A movie (video clip).
    Movie,
    /// A still (image).
    Still,
    /// A template.
    Template,
    /// An audio clip.
    Audio,
    /// An image scroller.
    ImageScroller,
    /// A gateway autoplay passes through.
    AutoPlayGateway,
    /// A gateway that moves the focus.
    FocusGateway,
    /// A gateway that runs a command.
    CommandGateway,
    /// Any other item: executed and nothing more.
    Other,
}

impl ItemKind {
    /// Builds it from type.
    pub fn from_type(type_name: &str) -> ItemKind {
        match type_name {
            types::GROUP => ItemKind::Group,
            types::MOVIE => ItemKind::Movie,
            types::STILL => ItemKind::Still,
            types::TEMPLATE => ItemKind::Template,
            types::AUDIO => ItemKind::Audio,
            types::IMAGESCROLLER => ItemKind::ImageScroller,
            types::AUTOPLAYGATEWAY => ItemKind::AutoPlayGateway,
            types::FOCUSGATEWAY => ItemKind::FocusGateway,
            types::COMMANDGATEWAY => ItemKind::CommandGateway,
            _ => ItemKind::Other,
        }
    }

    /// Whether it is gateway.
    pub fn is_gateway(self) -> bool {
        matches!(
            self,
            ItemKind::AutoPlayGateway | ItemKind::FocusGateway | ItemKind::CommandGateway
        )
    }

    /// The types whose activity is only reported when the file is in the
    /// library (`fireActivityEvent` in `RundownTreeWidget::executeCommand`).
    pub fn is_library_media(self) -> bool {
        matches!(
            self,
            ItemKind::Movie
                | ItemKind::Still
                | ItemKind::Audio
                | ItemKind::ImageScroller
                | ItemKind::Template
        )
    }
}

/// The gateway fields of `GatewayCommand`, as the rundown reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatewayProps {
    /// Gateway id.
    pub gateway_id: String,
    /// Whether this gateway is an exit.
    pub is_exit: bool,
    /// Label of the exit.
    pub exit_label: String,
    /// Label of the exit currently selected.
    pub selected_exit_label: String,
    /// Whether the time condition is on.
    pub condition_enabled: bool,
    /// 0 after, 1 before, 2 at or after, 3 at or before, 4 equals.
    pub condition_operator: i32,
    /// Hour of the time condition.
    pub condition_hour: i32,
    /// Minute of the time condition.
    pub condition_minute: i32,
    /// Second of the time condition.
    pub condition_second: i32,
    /// Exit taken when the time condition holds.
    pub condition_exit_label: String,
}

impl Default for GatewayProps {
    fn default() -> Self {
        GatewayProps {
            gateway_id: String::new(),
            is_exit: false,
            exit_label: "Exit A".to_string(),
            selected_exit_label: "Exit A".to_string(),
            condition_enabled: false,
            condition_operator: 0,
            condition_hour: 0,
            condition_minute: 0,
            condition_second: 0,
            condition_exit_label: String::new(),
        }
    }
}

impl GatewayProps {
    /// `GatewayCommand::getEffectiveExitLabel`, with the clock handed in:
    /// `now_ms` is milliseconds since local midnight, as `QTime` counts them.
    ///
    /// The condition's exit when the condition is enabled, names an exit and
    /// holds; otherwise the selected exit. A condition time that is not a time
    /// of day (25:00:00) never holds. "Equals" compares hour, minute and
    /// second; the other four compare instants, so "after 12:00:00" holds from
    /// one millisecond past noon.
    pub fn effective_exit_label(&self, now_ms: u32) -> &str {
        if !self.condition_enabled || self.condition_exit_label.is_empty() {
            return &self.selected_exit_label;
        }
        let valid = (0..24).contains(&self.condition_hour)
            && (0..60).contains(&self.condition_minute)
            && (0..60).contains(&self.condition_second);
        if !valid {
            return &self.selected_exit_label;
        }
        let at_seconds = (self.condition_hour * 3600
            + self.condition_minute * 60
            + self.condition_second) as u32;
        let at_ms = at_seconds * 1000;
        let holds = match self.condition_operator {
            0 => now_ms > at_ms,
            1 => now_ms < at_ms,
            2 => now_ms >= at_ms,
            3 => now_ms <= at_ms,
            4 => now_ms / 1000 == at_seconds,
            _ => false,
        };
        if holds {
            &self.condition_exit_label
        } else {
            &self.selected_exit_label
        }
    }
}

/// What rundown logic reads and writes on a command.
///
/// The crate that ports `Core/Commands` implements this for its command type.
/// `Clone` is how an item is duplicated; `PartialEq` is how undo knows whether
/// an operation changed anything (the original compared two serialisations of
/// the rundown).
pub trait RundownCommand: Clone + PartialEq {
    /// `AbstractCommand::getChannel`: the preview override when one is set,
    /// the configured channel otherwise.
    fn channel(&self) -> i32;
    /// Sets the channel that overrides the item's own.
    fn set_channel_override(&mut self, channel: i32);
    /// Clear channel override.
    fn clear_channel_override(&mut self);
    /// The video layer on the channel.
    fn videolayer(&self) -> i32;
    /// The duration of the item.
    fn duration(&self) -> i32;
    /// Whether GPI inputs may trigger it.
    fn allow_gpi(&self) -> bool;

    /// Whether the item is skipped when the rundown plays.
    fn disabled(&self) -> bool;
    /// Sets whether the item is skipped when the rundown plays.
    fn set_disabled(&mut self, disabled: bool);

    /// The clone group the item belongs to.
    fn clone_group_id(&self) -> &str;
    /// Sets the clone group the item belongs to.
    fn set_clone_group_id(&mut self, id: &str);

    /// The bank the trigger fires.
    fn trigger_bank(&self) -> i32;
    /// Sets the bank the trigger fires.
    fn set_trigger_bank(&mut self, bank: i32);

    /// The story id.
    fn story_id(&self) -> &str;

    /// `AbstractCommand::getAllowRemoteTriggering`: the row answers its own
    /// `/control/<id>/...` OSC addresses.
    fn allow_remote_triggering(&self) -> bool {
        false
    }
    /// `AbstractCommand::getRemoteTriggerId`: the `<id>` in those addresses.
    fn remote_trigger_id(&self) -> &str {
        ""
    }

    /// AutoPlay of a movie, still, template or group. False for every other
    /// command, which also ignores the setter.
    fn auto_play(&self) -> bool {
        false
    }
    /// Sets whether the next item plays when this one ends.
    fn set_auto_play(&mut self, _auto_play: bool) {}

    /// `GroupCommand::getLoop`.
    fn group_loop(&self) -> bool {
        false
    }
    /// `GroupCommand::getTreatAsDropdown`.
    fn treat_as_dropdown(&self) -> bool {
        false
    }
    /// `GroupCommand::getDropdownIndex`.
    fn dropdown_index(&self) -> i32 {
        0
    }

    /// The gateway fields, for the three gateway types.
    fn gateway(&self) -> Option<&GatewayProps> {
        None
    }
    /// The gateway, for changing.
    fn gateway_mut(&mut self) -> Option<&mut GatewayProps> {
        None
    }

    /// Paste Item Properties: this command takes the settings of a copied
    /// command of the same type (`readProperties` over the copied item's
    /// XML). With `keep_data` a template keeps its own data rows (Paste Item
    /// Properties, No Data). The default takes everything.
    fn paste_properties_from(&mut self, source: &Self, _keep_data: bool) {
        *self = source.clone();
    }

    /// `AbstractRundownWidget::cloneItem` for a copy that is to stand beside
    /// the original (a linked clone, a Ctrl+drag): the copy does not take the
    /// original's Simple Mode slot or trigger bank. The default clears the
    /// bank and leaves the rest to `Clone`.
    fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.set_trigger_bank(0);
        copy
    }
}

/// One rundown row: the `LibraryModel` fields the rundown reads and writes
/// with every item, and its command.
#[derive(Clone, Debug, PartialEq)]
pub struct Item<C> {
    /// `LibraryModel::getType`: "MOVIE", "GROUP" and so on.
    pub type_name: String,
    /// Label shown in the rundown.
    pub label: String,
    /// Name.
    pub name: String,
    /// Server (device) name.
    pub device_name: String,
    /// The item's command: the settings it plays with.
    pub command: C,
}

impl<C> Item<C> {
    /// Creates an `Item` from the given parts.
    pub fn new(type_name: &str, label: &str, name: &str, device_name: &str, command: C) -> Self {
        Item {
            type_name: type_name.to_string(),
            label: label.to_string(),
            name: name.to_string(),
            device_name: device_name.to_string(),
            command,
        }
    }

    /// The kind.
    pub fn kind(&self) -> ItemKind {
        ItemKind::from_type(&self.type_name)
    }

    /// Whether it is group.
    pub fn is_group(&self) -> bool {
        self.type_name == types::GROUP
    }

    /// The name shown for the item in the activity panel: its label, else its
    /// name, else its type.
    pub fn display_label(&self) -> &str {
        if !self.label.is_empty() {
            &self.label
        } else if !self.name.is_empty() {
            &self.name
        } else {
            &self.type_name
        }
    }
}

/// An item with everything under it, detached from any rundown: what is on
/// the clipboard, in a file, or in an undo step. It mirrors the `<item>`
/// element `RundownTreeBaseWidget::writeProperties` writes.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemData<C> {
    /// The item itself.
    pub item: Item<C>,
    /// Written for groups only; false for everything else.
    pub expanded: bool,
    /// Child items.
    pub children: Vec<ItemData<C>>,
}

impl<C> ItemData<C> {
    /// An item with no children.
    pub fn leaf(item: Item<C>) -> Self {
        ItemData {
            item,
            expanded: false,
            children: Vec::new(),
        }
    }

    /// A group with its children.
    pub fn group(item: Item<C>, expanded: bool, children: Vec<ItemData<C>>) -> Self {
        ItemData {
            item,
            expanded,
            children,
        }
    }

    /// Whether any direct child is a group.
    pub fn has_inner_groups(&self) -> bool {
        self.children.iter().any(|child| child.item.is_group())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gateway(op: i32, h: i32, m: i32, s: i32) -> GatewayProps {
        GatewayProps {
            selected_exit_label: "Exit A".into(),
            condition_enabled: true,
            condition_operator: op,
            condition_hour: h,
            condition_minute: m,
            condition_second: s,
            condition_exit_label: "Exit B".into(),
            ..GatewayProps::default()
        }
    }

    const NOON: u32 = 12 * 3600 * 1000;

    #[test]
    fn kinds_come_from_the_type_name() {
        assert_eq!(ItemKind::from_type("MOVIE"), ItemKind::Movie);
        assert_eq!(ItemKind::from_type("GROUP"), ItemKind::Group);
        assert_eq!(ItemKind::from_type("OPACITY"), ItemKind::Other);
        assert!(ItemKind::from_type("FOCUSGATEWAY").is_gateway());
        assert!(!ItemKind::Movie.is_gateway());
    }

    #[test]
    fn a_disabled_condition_uses_the_selected_exit() {
        let mut g = gateway(0, 11, 0, 0);
        g.condition_enabled = false;
        assert_eq!(g.effective_exit_label(NOON), "Exit A");
    }

    #[test]
    fn a_condition_with_no_exit_uses_the_selected_exit() {
        let mut g = gateway(0, 11, 0, 0);
        g.condition_exit_label.clear();
        assert_eq!(g.effective_exit_label(NOON), "Exit A");
    }

    #[test]
    fn the_five_operators() {
        assert_eq!(gateway(0, 11, 0, 0).effective_exit_label(NOON), "Exit B");
        assert_eq!(gateway(0, 12, 0, 0).effective_exit_label(NOON), "Exit A");
        assert_eq!(gateway(1, 13, 0, 0).effective_exit_label(NOON), "Exit B");
        assert_eq!(gateway(1, 12, 0, 0).effective_exit_label(NOON), "Exit A");
        assert_eq!(gateway(2, 12, 0, 0).effective_exit_label(NOON), "Exit B");
        assert_eq!(gateway(3, 12, 0, 0).effective_exit_label(NOON), "Exit B");
        assert_eq!(gateway(3, 11, 59, 59).effective_exit_label(NOON), "Exit A");
        assert_eq!(gateway(4, 12, 0, 0).effective_exit_label(NOON), "Exit B");
        assert_eq!(gateway(4, 12, 0, 1).effective_exit_label(NOON), "Exit A");
    }

    #[test]
    fn after_holds_a_millisecond_past_and_equals_holds_for_the_whole_second() {
        assert_eq!(
            gateway(0, 12, 0, 0).effective_exit_label(NOON + 1),
            "Exit B"
        );
        assert_eq!(
            gateway(4, 12, 0, 0).effective_exit_label(NOON + 999),
            "Exit B"
        );
        assert_eq!(
            gateway(4, 12, 0, 0).effective_exit_label(NOON + 1000),
            "Exit A"
        );
    }

    #[test]
    fn an_unknown_operator_or_an_invalid_time_never_holds() {
        assert_eq!(gateway(9, 11, 0, 0).effective_exit_label(NOON), "Exit A");
        assert_eq!(gateway(0, 25, 0, 0).effective_exit_label(NOON), "Exit A");
        assert_eq!(gateway(1, 23, 60, 0).effective_exit_label(NOON), "Exit A");
    }

    #[test]
    fn display_label_falls_back_to_name_then_type() {
        assert_eq!(
            Item::new("MOVIE", "Opener", "AMB", "", ()).display_label(),
            "Opener"
        );
        assert_eq!(Item::new("MOVIE", "", "AMB", "", ()).display_label(), "AMB");
        assert_eq!(Item::new("MOVIE", "", "", "", ()).display_label(), "MOVIE");
    }
}
