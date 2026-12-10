//! What the view reads and what it asks for.
//!
//! The rundown's state belongs to `caspar-rundown` (wave-1 item 10) and the
//! shell. The view reads it through [`RundownViewModel`] as plain data and
//! answers with [`RundownAction`]s; it never changes a rundown itself.

use crate::palette::channel_color::ChannelColorSettings;
use caspar_common::drop_rules::Place;

/// A rundown row's identity, stable for the life of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub u64);

/// A rundown tab's identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// Where the row draws attention to itself, beyond being selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Highlight {
    #[default]
    None,
    /// The next item an autoplay queue will play: a faint blue fill.
    AutoPlay,
    /// Where global autostep will go next: purple, or the Settings colour.
    Autostep,
}

/// A clip's own length and the settings that trim it, for the timing bar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipTiming {
    /// The Library's length, "hh:mm:ss:ff".
    pub timecode: String,
    /// Seek and Length, in frames; zero when not set.
    pub seek_frames: i32,
    pub length_frames: i32,
}

/// A clip that is playing, from the server's OSC: what the row's time display
/// shows (the original's `OscTimeWidget`, item 18's to port in full).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playback {
    /// What the time display reads: elapsed, or remaining with ReverseOscTime.
    pub time_text: String,
    /// 0 to 1 through the clip.
    pub progress: f32,
    pub paused: bool,
    pub looping: bool,
    /// The length that plays, which replaces the Library's in the label.
    pub length_seconds: f64,
}

/// A gateway or its exit: the badge shows arrows instead of a channel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gateway {
    pub is_exit: bool,
    pub badge_color: String,
    /// For an exit, the label of the gateway it belongs to; the row reads
    /// "exit: label".
    pub exit_label: String,
    /// The gateway's id, which "\u{2190} Return" on an exit asks for.
    pub gateway_id: String,
    /// An entrance's exit buttons, in order
    /// (`caspar_rundown::Rundown::gateway_exit_buttons`). Empty on an exit.
    pub exits: Vec<String>,
    /// The exit the entrance takes now, drawn highlighted.
    pub selected_exit: String,
}

/// A group's own parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    pub expanded: bool,
    pub notes: String,
    pub children: Vec<RundownItem>,
}

/// One row of the rundown: what its widget showed.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownItem {
    pub id: ItemId,
    /// The `Rundown::` type constant: "MOVIE", "STILL", "GROUP", ...
    pub item_type: String,
    pub label: String,
    /// The media, template or file name the item points at.
    pub name: String,
    pub device: String,
    pub channel: i32,
    pub videolayer: i32,
    /// Delay and Duration, in the units the DelayType and DurationUnit
    /// settings name.
    pub delay: i32,
    pub duration: i32,
    /// The channel's frame rate, 0 when not known.
    pub fps: f64,
    /// The row colour as saved: "rgba(...)" or "Transparent".
    pub color: String,
    pub disabled: bool,
    pub used: bool,
    pub active: bool,
    pub auto_play: bool,
    pub looping: bool,
    pub allow_gpi: bool,
    pub gpi_connected: bool,
    pub device_connected: bool,
    pub allow_remote_triggering: bool,
    pub remote_trigger_id: String,
    pub trigger_bank: i32,
    pub clone_group_id: String,
    pub show_in_simple_mode: bool,
    pub reference_image: String,
    pub note: String,
    /// GPI output rows: the port index, shown in the first free column.
    pub gpi_output_port: Option<i32>,
    pub clip: Option<ClipTiming>,
    pub playback: Option<Playback>,
    pub gateway: Option<Gateway>,
    pub group: Option<Group>,
    pub highlight: Highlight,
    /// Set by the missing-media scan: what the warning says.
    pub missing_media: Option<String>,
    /// A playing movie whose OSC time has not moved for a while
    /// (`caspar_common::frozen_rules`): the row shows a red FROZEN badge.
    pub frozen: bool,
    /// The server's preview channel (0: none). While the preview redirect is
    /// on ([`DisplaySettings::preview_redirect`]) a selected row's badge
    /// shows it instead of the row's own channel.
    pub preview_channel: i32,
    /// A Shell Command row's command line, which the row shows as its label.
    pub command_line: String,
    /// Counts the item's executions. The active strip flashes each time it
    /// goes up while the item is active, as `ActiveAnimation::start(1)` does
    /// at the end of every `executeCommand`.
    pub play_count: u64,
}

impl RundownItem {
    pub fn new(id: u64, item_type: &str, label: &str) -> Self {
        Self {
            id: ItemId(id),
            item_type: item_type.to_string(),
            label: label.to_string(),
            name: label.to_string(),
            device: String::new(),
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            fps: 0.0,
            color: crate::palette::DEFAULT_TRANSPARENT_COLOR.to_string(),
            disabled: false,
            used: false,
            active: false,
            auto_play: false,
            looping: false,
            allow_gpi: false,
            gpi_connected: false,
            device_connected: true,
            allow_remote_triggering: false,
            remote_trigger_id: String::new(),
            trigger_bank: 0,
            clone_group_id: String::new(),
            show_in_simple_mode: false,
            reference_image: String::new(),
            note: String::new(),
            gpi_output_port: None,
            clip: None,
            playback: None,
            gateway: None,
            group: None,
            highlight: Highlight::None,
            missing_media: None,
            frozen: false,
            preview_channel: 0,
            command_line: String::new(),
            play_count: 0,
        }
    }

    pub fn is_group(&self) -> bool {
        self.group.is_some()
    }

    pub fn children(&self) -> &[RundownItem] {
        self.group.as_ref().map_or(&[], |g| g.children.as_slice())
    }

    pub fn is_expanded(&self) -> bool {
        self.group.as_ref().is_some_and(|g| g.expanded)
    }
}

/// One open rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownTab {
    pub id: TabId,
    /// The file or URL, or "New Rundown" for one never saved.
    pub path: String,
    pub locked: bool,
    /// Opened from the repository: most edits are off.
    pub repository: bool,
    pub compact_view: bool,
    pub allow_remote_triggering: bool,
    /// "HH:MM:SS" or empty, saved with the rundown.
    pub hard_out: String,
    pub items: Vec<RundownItem>,
    pub current: Option<ItemId>,
    pub selected: Vec<ItemId>,
    /// Repository changes are waiting: Insert Repository Changes is enabled.
    pub repository_changes_pending: bool,
    /// The Auto-Loop settings of the rows that have them (movie, still,
    /// template, group), for the context menu's Auto-Loop submenu. A row
    /// missing here shows the defaults (off, 5 seconds).
    pub auto_loops: std::collections::HashMap<ItemId, crate::menus::AutoLoop>,
}

impl RundownTab {
    pub fn new(id: u64, path: &str) -> Self {
        Self {
            id: TabId(id),
            path: path.to_string(),
            locked: false,
            repository: false,
            compact_view: false,
            allow_remote_triggering: false,
            hard_out: String::new(),
            items: Vec::new(),
            current: None,
            selected: Vec::new(),
            repository_changes_pending: false,
            auto_loops: std::collections::HashMap::new(),
        }
    }

    /// Every row, depth first, with its depth (0 at the top).
    pub fn walk(&self) -> Vec<(&RundownItem, usize)> {
        fn go<'a>(items: &'a [RundownItem], depth: usize, out: &mut Vec<(&'a RundownItem, usize)>) {
            for item in items {
                out.push((item, depth));
                go(item.children(), depth + 1, out);
            }
        }
        let mut out = Vec::new();
        go(&self.items, 0, &mut out);
        out
    }

    pub fn find(&self, id: ItemId) -> Option<(&RundownItem, usize)> {
        self.walk().into_iter().find(|(item, _)| item.id == id)
    }

    /// The chain of groups that hold an item, outermost first.
    pub fn ancestors(&self, id: ItemId) -> Vec<ItemId> {
        fn go(items: &[RundownItem], id: ItemId, path: &mut Vec<ItemId>) -> bool {
            for item in items {
                if item.id == id {
                    return true;
                }
                path.push(item.id);
                if go(item.children(), id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut path = Vec::new();
        go(&self.items, id, &mut path);
        path
    }
}

/// A side of the split view.
#[derive(Debug, Clone, PartialEq)]
pub struct Pane {
    pub tabs: Vec<RundownTab>,
    pub current: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitOrientation {
    /// Side by side.
    Horizontal,
    /// One above the other.
    Vertical,
}

/// The settings the rows read, cached in the original's `ConfigCache` and
/// `ColorCache`.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplaySettings {
    /// "Milliseconds" or "Frames".
    pub delay_unit: String,
    pub duration_unit: String,
    /// "Timecode" or anything else for readable.
    pub duration_format: String,
    pub mark_used_items: bool,
    pub use_drop_frame_notation: bool,
    pub channel_colors: ChannelColorSettings,
    /// Settings > Active indicator; empty for the channel's own colour.
    pub active_indicator: String,
    /// Settings > Autostep highlight; empty for the default purple.
    pub autostep_highlight: String,
    /// Plays go to the preview channel now: Preview mode is on, or the
    /// Preview Modifier key is held (`shouldPreviewRedirect`).
    pub preview_redirect: bool,
    /// Settings > Allow Shell Command items to run (`AllowShellCommands`).
    pub allow_shell_commands: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            delay_unit: crate::format::MILLISECONDS.to_string(),
            duration_unit: crate::format::MILLISECONDS.to_string(),
            duration_format: String::new(),
            mark_used_items: false,
            use_drop_frame_notation: false,
            channel_colors: ChannelColorSettings::default(),
            active_indicator: String::new(),
            autostep_highlight: String::new(),
            preview_redirect: false,
            allow_shell_commands: false,
        }
    }
}

/// Everything the panel draws.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownView {
    /// One pane, or two in split view.
    pub panes: Vec<Pane>,
    pub split: Option<SplitOrientation>,
    pub focused_pane: usize,
    pub settings: DisplaySettings,
    /// Paths for Open Recent, newest first.
    pub recent: Vec<String>,
}

/// What a drag carries, as far as the view can tell.
#[derive(Debug, Clone, PartialEq)]
pub enum DragPayload {
    /// Rows from a rundown (this one or another), `application/rundown-item`.
    /// `linked_clone` is Ctrl held at the start of the drag.
    RundownItems {
        source: TabId,
        items: Vec<ItemId>,
        linked_clone: bool,
    },
    /// A Library entry, `application/library-item`; the Library panel defines
    /// what it carries.
    LibraryItem(String),
    /// One picture file from outside: a row's reference image.
    ImageFile(String),
    /// Stored data from the Library (`application/library-dataitem`,
    /// `<treeWidgetData>,,name`). Only a selected template row takes it.
    LibraryData(String),
}

impl DragPayload {
    /// What a drag that egui carries means to the rundown: its own rows, or
    /// a Library drag (`caspar_panel_library::drag::LibraryDrag`).
    pub fn from_dnd(ctx: &egui::Context) -> Option<DragPayload> {
        if let Some(own) = egui::DragAndDrop::payload::<DragPayload>(ctx) {
            return Some((*own).clone());
        }
        egui::DragAndDrop::payload::<caspar_panel_library::drag::LibraryDrag>(ctx)
            .and_then(|drag| Self::from_library(&drag))
    }

    /// A Library drag as the rundown takes it.
    pub fn from_library(drag: &caspar_panel_library::drag::LibraryDrag) -> Option<DragPayload> {
        use caspar_panel_library::drag::{LIBRARY_DATA_ITEM_MIME, LIBRARY_ITEM_MIME};
        if drag.mime == LIBRARY_ITEM_MIME {
            Some(DragPayload::LibraryItem(drag.data.clone()))
        } else if drag.mime == LIBRARY_DATA_ITEM_MIME {
            Some(DragPayload::LibraryData(drag.data.clone()))
        } else {
            None
        }
    }

    /// `RundownTemplateWidget::dropEvent`: the stored data's name, when the
    /// payload is stored data.
    pub fn template_data(&self) -> Option<String> {
        match self {
            DragPayload::LibraryData(data) if data.starts_with("<treeWidgetData>") => {
                data.split(",,").nth(1).map(str::to_string)
            }
            _ => None,
        }
    }
}

/// Which item of the Tools menu was picked: the `Rundown::` type to add.
pub type NewItemType = &'static str;

/// A request from the view. The model decides what each one does.
#[derive(Debug, Clone, PartialEq)]
pub enum RundownAction {
    // Selection and playout.
    Select {
        tab: TabId,
        item: ItemId,
        /// Ctrl: toggle. Shift: extend from the current item.
        toggle: bool,
        extend: bool,
    },
    SetExpanded {
        tab: TabId,
        item: ItemId,
        expanded: bool,
    },
    Key {
        tab: TabId,
        command: crate::keys::KeyCommand,
    },
    GoToEdge {
        tab: TabId,
        bottom: bool,
    },

    // Drag and drop.
    Drop {
        tab: TabId,
        payload: DragPayload,
        /// The row the drop anchors on and which side of it; `None` with
        /// [`Place::End`] past the last row.
        anchor: Option<ItemId>,
        place: Place,
    },
    SetReferenceImage {
        tab: TabId,
        item: ItemId,
        path: String,
    },

    // The row's context menu.
    ContextMenu {
        tab: TabId,
        command: crate::menus::ContextCommand,
    },

    // The rundown dropdown menu and the tab bar.
    Rundown(crate::menus::RundownCommand),
    SelectTab {
        pane: usize,
        index: usize,
    },
    CloseTab {
        pane: usize,
        index: usize,
    },
    MoveTab {
        pane: usize,
        from: usize,
        to: usize,
    },
    MoveTabToOtherPane {
        pane: usize,
        index: usize,
    },
    FocusPane(usize),

    // The timing bar.
    SetHardOut {
        tab: TabId,
        hard_out: String,
    },

    // Gateway rows' buttons.
    /// An exit button on a gateway entrance: the entrance takes that exit
    /// from now on (`Rundown::select_gateway_exit`).
    SelectGatewayExit {
        tab: TabId,
        item: ItemId,
        label: String,
    },
    /// "\u{2190} Return" on a gateway exit: select its entrance
    /// (`Rundown::focus_jump_to_entrance`).
    ReturnToEntrance {
        tab: TabId,
        gateway_id: String,
    },

    /// Stored data from the Library dropped on the selected template row:
    /// add it to the Inspector's template data (`AddTemplateDataEvent`, with
    /// stored data on).
    AddTemplateData {
        tab: TabId,
        value: String,
    },

    // Search lands on a row in some tab.
    Reveal {
        pane: usize,
        tab_index: usize,
        item: ItemId,
    },
}

/// The model behind the panel.
pub trait RundownViewModel {
    fn view(&self) -> &RundownView;
    fn apply(&mut self, action: RundownAction);
    /// Seconds since local midnight, for the hard-out clock.
    fn now_seconds(&self) -> i32;
}
