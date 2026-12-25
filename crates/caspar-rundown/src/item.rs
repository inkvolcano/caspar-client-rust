//! What a rundown row is, without its widget.
//!
//! In the C++ client a row is a `QTreeWidgetItem`, the widget set on it (an
//! `AbstractRundownWidget`), that widget's `LibraryModel` and its command. Here
//! it is an [`Item`]: the four `LibraryModel` fields the rundown reads, the
//! two things the widget itself saves (colour, a movie's timecode) and the
//! command. Rundown logic is written against [`RundownCommand`], so its tests
//! run on a small double ([`crate::BasicCommand`]); the client's rows hold
//! `caspar_commands::Command`, which implements the trait in
//! [`crate::command_impl`].

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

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

/// The gateway fields of `GatewayCommand`, as the rundown reads them: the one
/// definition, in the commands crate.
pub use caspar_commands::GatewayProps;

/// What rundown logic reads and writes on a command.
///
/// Implemented for `caspar_commands::Command` in [`crate::command_impl`].
/// `Clone` is how an item is duplicated; `PartialEq` is how undo knows whether
/// an operation changed anything (the original compared two serialisations of
/// the rundown).
pub trait RundownCommand: Share + PartialEq {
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

    /// Auto-Loop (enabled, delay in seconds) of a movie, still, template or
    /// group: the commands `forEachSelectedAutoLoopCommand` reaches. `None`
    /// for every other command, which also ignores the setters.
    fn auto_loop(&self) -> Option<(bool, i32)> {
        None
    }
    /// `setAutoLoop`.
    fn set_auto_loop(&mut self, _auto_loop: bool) {}
    /// `setAutoLoopDelay`, in seconds.
    fn set_auto_loop_delay(&mut self, _seconds: i32) {}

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
    /// The row's colour as the widget saves it (a stylesheet colour). Empty
    /// until set: [`Item::new`] leaves it to the caller, since the colour a
    /// new row starts with depends on its type
    /// (`caspar_commands::item_types::default_color`).
    pub color: String,
    /// A movie's `<timecode>`, kept by the movie widget; empty for the rest.
    pub timecode: String,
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
            color: String::new(),
            timecode: String::new(),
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

/// What [`Shared`] asks of a value before it holds it for more than one.
pub trait Share: Clone {
    /// Whether a copy is not all that the value is, because `Clone` leaves
    /// something of it behind: a command's signals that nobody has taken
    /// yet stay with the row that emitted them. Such a value is copied at
    /// once: shared, the copy would have the signals too, and the row would
    /// lose them when it is next changed.
    fn copy_differs(&self) -> bool {
        false
    }
}

impl Share for () {}

impl<C: Share> Share for Item<C> {
    fn copy_differs(&self) -> bool {
        self.command.copy_differs()
    }
}

/// A value held once by everything that has the same one, and copied when
/// one of them changes it. An undo step holds the whole rundown before and
/// after (`serializeTree`), and so does each autosave: at 2,000 rows a copy
/// of every row took milliseconds and megabytes per edit, where most rows
/// are the same in every step.
///
/// It reads and writes as the value itself.
pub struct Shared<T>(Arc<T>);

impl<T: Clone> Shared<T> {
    /// The value, copied only while something else holds it too.
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }
}

#[cfg(test)]
impl<T> Shared<T> {
    /// Whether both are the one copy, not only equal.
    pub(crate) fn is_same_copy(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: Share> Clone for Shared<T> {
    fn clone(&self) -> Self {
        if self.0.copy_differs() {
            return Shared(Arc::new(T::clone(&self.0)));
        }
        Shared(Arc::clone(&self.0))
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Shared(Arc::new(value))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// An item with everything under it, detached from any rundown: what is on
/// the clipboard, in a file, or in an undo step. It mirrors the `<item>`
/// element `RundownTreeBaseWidget::writeProperties` writes.
#[derive(Debug, PartialEq)]
pub struct ItemData<C> {
    /// The item itself, shared with the rundown it was taken from until one
    /// of the two changes.
    pub item: Shared<Item<C>>,
    /// Written for groups only; false for everything else.
    pub expanded: bool,
    /// Child items.
    pub children: Vec<ItemData<C>>,
}

impl<C: Share> Clone for ItemData<C> {
    fn clone(&self) -> Self {
        ItemData {
            item: self.item.clone(),
            expanded: self.expanded,
            children: self.children.clone(),
        }
    }
}

impl<C> ItemData<C> {
    /// An item with no children.
    pub fn leaf(item: impl Into<Shared<Item<C>>>) -> Self {
        ItemData {
            item: item.into(),
            expanded: false,
            children: Vec::new(),
        }
    }

    /// A group with its children.
    pub fn group(item: Item<C>, expanded: bool, children: Vec<ItemData<C>>) -> Self {
        ItemData {
            item: item.into(),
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
