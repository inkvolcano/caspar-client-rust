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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

/// One row of one open rundown tab: the key of anything the panel keeps
/// about a row between frames (work item 337).
///
/// An [`ItemId`] names a row of *one* rundown: every tab counts its rows
/// from 1, so the same number names a row in each open tab. State kept by a
/// bare id (a flash, the last play count seen) leaked into another tab's
/// row of the same number after a tab switch, where each C++
/// `RundownTreeWidget` keeps its own. This is the panel's counterpart of
/// caspar-ui's `TabItem` (item 322), over the panel's own id types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabRow {
    /// The tab the row is in.
    pub tab: TabId,
    /// The row, within that tab's rundown.
    pub item: ItemId,
}

impl TabRow {
    /// The row `item` of tab `tab`.
    pub fn new(tab: TabId, item: ItemId) -> Self {
        TabRow { tab, item }
    }

    /// The row, when it is in `tab`; `None` for a row of another tab.
    pub fn in_tab(self, tab: TabId) -> Option<ItemId> {
        (self.tab == tab).then_some(self.item)
    }
}

/// Where the row draws attention to itself, beyond being selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Highlight {
    #[default]
    /// Nothing.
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
    /// Length in frames; zero when not set.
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
    /// Whether it is paused.
    pub paused: bool,
    /// Whether it loops.
    pub looping: bool,
    /// The length that plays, which replaces the Library's in the label.
    pub length_seconds: f64,
    /// The in point (`labelOscInTime`); empty when hidden by Settings >
    /// Disable in and out points in video progress.
    pub in_text: String,
    /// The out point (`labelOscOutTime`); empty when hidden.
    pub out_text: String,
    /// A File Recorder's display (`setRecordOnly(true)`): the time alone,
    /// no bar and no in and out points. It is not a clip playing.
    pub record_only: bool,
    /// A File Recorder that records now: its time is red
    /// (`setRecording(true)`).
    pub recording: bool,
}

/// An audio row's clip as its server reports it while the row plays
/// (`RundownAudioWidget::clipTime`). The row shows no time of its own; the
/// live run sheet counts the clip down from it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioTime {
    /// Seconds into the file (`file/time`).
    pub elapsed: f64,
    /// The file's length in seconds.
    pub total: f64,
    /// Whether the row is paused.
    pub paused: bool,
}

/// The badge of a row with a "Fire at" time (`TimeTriggers::tick`): the
/// time and how long is left, on the row's second line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FireAt {
    /// "⏰ HH:mm:ss  in ..." and "(disabled)" or "(not armed)".
    pub text: String,
    /// "Fires at HH:mm:ss every day ...".
    pub tooltip: String,
    /// Armed and not disabled: the warm, bold style; otherwise grey.
    pub lit: bool,
}

/// A gateway or its exit: the badge shows arrows instead of a channel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gateway {
    /// Whether this is an exit.
    pub is_exit: bool,
    /// The badge's colour.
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
    /// Whether the group is open.
    pub expanded: bool,
    /// The group's notes.
    pub notes: String,
    /// The items in it.
    pub children: Vec<RundownItem>,
}

/// One row of the rundown: what its widget showed.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownItem {
    /// The item's id.
    pub id: ItemId,
    /// The `Rundown::` type constant: "MOVIE", "STILL", "GROUP", ...
    pub item_type: String,
    /// The label.
    pub label: String,
    /// The media, template or file name the item points at.
    pub name: String,
    /// The server's name.
    pub device: String,
    /// The channel.
    pub channel: i32,
    /// The video layer.
    pub videolayer: i32,
    /// Delay and Duration, in the units the DelayType and DurationUnit
    /// settings name.
    pub delay: i32,
    /// See `delay`.
    pub duration: i32,
    /// The channel's frame rate, 0 when not known.
    pub fps: f64,
    /// The row colour as saved: "rgba(...)" or "Transparent".
    pub color: String,
    /// Disabled: skipped by playout.
    pub disabled: bool,
    /// Marked as used.
    pub used: bool,
    /// Playing now: the active strip shows.
    pub active: bool,
    /// Plays the next item when it ends.
    pub auto_play: bool,
    /// Loops.
    pub looping: bool,
    /// Can be triggered by GPI.
    pub allow_gpi: bool,
    /// The GPI box is connected.
    pub gpi_connected: bool,
    /// Its server is connected.
    pub device_connected: bool,
    /// Can be triggered remotely (OSC).
    pub allow_remote_triggering: bool,
    /// The remote trigger's id.
    pub remote_trigger_id: String,
    /// The trigger bank.
    pub trigger_bank: i32,
    /// The linked-clone group, empty for none.
    pub clone_group_id: String,
    /// Shown in simple mode.
    pub show_in_simple_mode: bool,
    /// The reference picture, as a `data:` URI or empty.
    pub reference_image: String,
    /// The note, empty for none.
    pub note: String,
    /// GPI output rows: the port index, shown in the first free column.
    pub gpi_output_port: Option<i32>,
    /// The clip's timing, for media items.
    pub clip: Option<ClipTiming>,
    /// What is playing, while it plays.
    pub playback: Option<Playback>,
    /// An audio row's clip time, while it plays.
    pub audio_time: Option<AudioTime>,
    /// A movie row's in and out point texts from its last play, kept once
    /// the display goes back to the start time (`OscTimeWidget::reset`
    /// leaves the two labels as `setInOutTime` wrote them).
    pub stopped_in_out: Option<(String, String)>,
    /// For a gateway or its exit.
    pub gateway: Option<Gateway>,
    /// For a group.
    pub group: Option<Group>,
    /// Extra highlight.
    pub highlight: Highlight,
    /// Set by the missing-media scan: what the warning says.
    pub missing_media: Option<String>,
    /// A playing movie whose OSC time has not moved for a while
    /// (`caspar_common::frozen_rules`): the row shows a red FROZEN badge.
    pub frozen: bool,
    /// The on-air engine dropped this item after an error in its timers:
    /// what the row's STOPPED badge says on hover. It stays until the item
    /// is played again, so a looping or auto-stepping item that stopped by
    /// itself is noticed.
    pub stopped_after_error: Option<String>,
    /// The server's preview channel (0: none). While the preview redirect is
    /// on ([`DisplaySettings::preview_redirect`]) a selected row's badge
    /// shows it instead of the row's own channel.
    pub preview_channel: i32,
    /// A Shell Command row's command line, which the row shows as its label.
    pub command_line: String,
    /// The time trigger's badge, for a row with a "Fire at" time.
    pub fire_at: Option<FireAt>,
    /// Counts the item's executions. The active strip flashes each time it
    /// goes up while the item is active, as `ActiveAnimation::start(1)` does
    /// at the end of every `executeCommand`.
    pub play_count: u64,
}

impl RundownItem {
    /// An item `id` of `item_type` labelled `label`, everything else default.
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
            audio_time: None,
            stopped_in_out: None,
            gateway: None,
            group: None,
            highlight: Highlight::None,
            missing_media: None,
            frozen: false,
            stopped_after_error: None,
            preview_channel: 0,
            command_line: String::new(),
            play_count: 0,
            fire_at: None,
        }
    }

    /// Whether it is a group.
    pub fn is_group(&self) -> bool {
        self.group.is_some()
    }

    /// A group's items; empty otherwise.
    pub fn children(&self) -> &[RundownItem] {
        self.group.as_ref().map_or(&[], |g| g.children.as_slice())
    }

    /// Whether it is an open group.
    pub fn is_expanded(&self) -> bool {
        self.group.as_ref().is_some_and(|g| g.expanded)
    }
}

/// One open rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownTab {
    /// The tab's id.
    pub id: TabId,
    /// The file or URL, or "New Rundown" for one never saved.
    pub path: String,
    /// Locked against edits.
    pub locked: bool,
    /// Opened from the repository: most edits are off.
    pub repository: bool,
    /// Compact view.
    pub compact_view: bool,
    /// Remote triggering allowed.
    pub allow_remote_triggering: bool,
    /// "HH:MM:SS" or empty, saved with the rundown.
    pub hard_out: String,
    /// The top-level items.
    pub items: Vec<RundownItem>,
    /// The current (focused) item.
    pub current: Option<ItemId>,
    /// The selected items, in the order the operator picked them
    /// (`QTreeWidget::selectedItems()`): a row drag carries them in this
    /// order and the context menu reads its first Auto-Loop row from it.
    pub selected: Vec<ItemId>,
    /// Repository changes are waiting: Insert Repository Changes is enabled.
    pub repository_changes_pending: bool,
    /// The Auto-Loop settings of the rows that have them (movie, still,
    /// template, group), for the context menu's Auto-Loop submenu. A row
    /// missing here shows the defaults (off, 5 seconds).
    pub auto_loops: std::collections::HashMap<ItemId, crate::menus::AutoLoop>,
    /// The last `scrollToItem` the rundown asked for. The tree acts on each
    /// new [`ScrollRequest::serial`] once, whether the row was current
    /// already or not.
    pub scroll_request: Option<ScrollRequest>,
}

/// `QTreeWidget::scrollToItem(item, hint)` asked of a tab's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollRequest {
    /// Counts up with each request, so a repeat of the same one still acts.
    pub serial: u64,
    /// The row.
    pub item: ItemId,
    /// Where the row goes.
    pub hint: caspar_common::scroll_to::ScrollHint,
    /// The current row when it was asked. Qt scrolls at once, also on a
    /// hidden tree; if the current row has moved since, the tree then
    /// scrolls on to that row, so the current row wins.
    pub current: Option<ItemId>,
}

impl RundownTab {
    /// An empty, unlocked rundown `id` at `path`.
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
            scroll_request: None,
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

    /// The item `id` and its depth.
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
    /// The open rundowns.
    pub tabs: Vec<RundownTab>,
    /// The tab shown.
    pub current: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// How the split view is divided.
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
    /// "Milliseconds" or "Frames".
    pub duration_unit: String,
    /// "Timecode" or anything else for readable.
    pub duration_format: String,
    /// Used items are marked.
    pub mark_used_items: bool,
    /// Timecodes use drop-frame notation.
    pub use_drop_frame_notation: bool,
    /// Channel badge colours.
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
    /// Settings > Count video progress down (`ReverseOscTime`): a playing
    /// clip's time shows what is left rather than what has played.
    pub reverse_osc_time: bool,
    /// Settings > Disable in and out points in video progress
    /// (`DisableInAndOutPoints`).
    pub disable_in_and_out_points: bool,
    /// Settings > Gateway re-check (`GatewayRecheckSeconds`), already
    /// clamped: 1 to 3600, else 30.
    pub gateway_recheck_seconds: u32,
    /// The theme's colours for the tree's rows and selection.
    pub tree: crate::palette::TreeColors,
    /// The theme's geometry for the tab row over the tree.
    pub tab_row: crate::palette::TabRowMetrics,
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
            reverse_osc_time: true,
            disable_in_and_out_points: true,
            gateway_recheck_seconds: 30,
            tree: crate::palette::TreeColors::default(),
            tab_row: crate::palette::TabRowMetrics::default(),
        }
    }
}

/// Everything the panel draws.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownView {
    /// One pane, or two in split view.
    pub panes: Vec<Pane>,
    /// How the panes are split, if they are.
    pub split: Option<SplitOrientation>,
    /// The pane with focus.
    pub focused_pane: usize,
    /// The display settings.
    pub settings: DisplaySettings,
    /// Paths for Open Recent, newest first.
    pub recent: Vec<String>,
    /// Which entries of the ≡ menu are enabled.
    pub menu: DropdownEnabled,
}

/// The entries of the ≡ menu that `RundownWidget` switches on and off
/// (`newRundownMenu`, `repositoryRundown`, `reloadRundownMenu`...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropdownEnabled {
    /// New Rundown: off at `Rundown::MAX_NUMBER_OF_RUNDONWS` tabs.
    pub new_rundown: bool,
    /// Open Rundown...: off at the tab limit.
    pub open_rundown: bool,
    /// Open Rundown from repository...: off at the tab limit.
    pub open_from_repository: bool,
    /// Save: off for a repository rundown.
    pub save: bool,
    /// Save As...: off for a repository rundown.
    pub save_as: bool,
    /// Allow Remote Triggering: off for a repository rundown.
    pub allow_remote_triggering: bool,
    /// Insert Repository Changes: on for a repository rundown.
    pub insert_repository_changes: bool,
    /// Reload Rundown (`ReloadRundownMenuEvent`).
    pub reload: bool,
}

impl Default for DropdownEnabled {
    /// As `setupMenus` leaves them.
    fn default() -> Self {
        DropdownEnabled {
            new_rundown: true,
            open_rundown: true,
            open_from_repository: true,
            save: true,
            save_as: true,
            allow_remote_triggering: true,
            insert_repository_changes: false,
            reload: true,
        }
    }
}

/// What a drag carries, as far as the view can tell.
#[derive(Debug, Clone, PartialEq)]
pub enum DragPayload {
    /// Rows from a rundown (this one or another), `application/rundown-item`.
    /// `linked_clone` is Ctrl held at the start of the drag.
    RundownItems {
        /// The tab dragged from.
        source: TabId,
        /// The items dragged.
        items: Vec<ItemId>,
        /// Ctrl was held: drop linked clones.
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
    /// Rows dragged in from another program, the C++ client or a second
    /// window: `application/rundown-item`, the rundown XML of the rows
    /// (`copySelectedItems`). Empty while the drag is only over the window;
    /// the program hands the text over at the drop. `linked_clone` is
    /// `application/rundown-clone` beside it (Ctrl held in the other
    /// program).
    OtherClientRows {
        /// The rows as rundown XML (`<items>...`).
        xml: String,
        /// Ctrl was held at the start of the drag.
        linked_clone: bool,
    },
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

    /// The drag's MIME type, as the original's log lines name it
    /// (`mimeData()->formats()`).
    pub fn formats(&self) -> &'static str {
        match self {
            DragPayload::RundownItems { .. }
            | DragPayload::OtherClientRows {
                linked_clone: false,
                ..
            } => "application/rundown-item",
            DragPayload::OtherClientRows {
                linked_clone: true, ..
            } => "application/rundown-item, application/rundown-clone",
            DragPayload::LibraryItem(_) => caspar_panel_library::drag::LIBRARY_ITEM_MIME,
            DragPayload::LibraryData(_) => caspar_panel_library::drag::LIBRARY_DATA_ITEM_MIME,
            DragPayload::ImageFile(_) => "text/uri-list",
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

/// A mouse button on the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// The left (primary) button.
    Left,
    /// The right (secondary) button.
    Right,
    /// The middle button.
    Middle,
}

/// A request from the view. The model decides what each one does.
#[derive(Debug, Clone, PartialEq)]
pub enum RundownAction {
    // Selection and playout.
    /// A mouse button went down on the tree (`mousePressEvent`; the second
    /// press of a double click is `double`). The model selects as Qt's
    /// item view does: see `caspar_rundown::mouse`.
    MousePress {
        /// In this tab.
        tab: TabId,
        /// The row under the pointer, `None` under the last row.
        item: Option<ItemId>,
        /// The button.
        button: MouseButton,
        /// Ctrl (Command on macOS) was held.
        ctrl: bool,
        /// Shift was held.
        shift: bool,
        /// The second press of a double click.
        double: bool,
    },
    /// A mouse button came up over the tree (`mouseReleaseEvent`).
    MouseRelease {
        /// In this tab.
        tab: TabId,
        /// The row under the pointer, `None` under the last row.
        item: Option<ItemId>,
        /// The button.
        button: MouseButton,
        /// Ctrl (Command on macOS) was held.
        ctrl: bool,
        /// Shift was held.
        shift: bool,
    },
    /// Click a row.
    Select {
        /// In this tab.
        tab: TabId,
        /// This item.
        item: ItemId,
        /// Ctrl: toggle. Shift: extend from the current item.
        toggle: bool,
        /// Shift was held.
        extend: bool,
    },
    /// Open or close a group.
    SetExpanded {
        /// In this tab.
        tab: TabId,
        /// This group.
        item: ItemId,
        /// Open (true) or closed.
        expanded: bool,
    },
    /// A key the tree handles.
    Key {
        /// In this tab.
        tab: TabId,
        /// What it asks for.
        command: crate::keys::KeyCommand,
        /// The modifiers the key event carried. Qt's selection model reads
        /// `keyboardModifiers()` while the key is handled, so the row the
        /// command makes current is selected with these held, not with what
        /// is held at the end of the frame (Ctrl released in the same frame
        /// as Ctrl+Up). `None`: what the host holds now.
        held: Option<crate::keys::Modifiers>,
    },
    /// Go to the first or last row.
    GoToEdge {
        /// In this tab.
        tab: TabId,
        /// The last row (true) or the first.
        bottom: bool,
    },

    // Drag and drop.
    /// Something was dropped on the tab.
    Drop {
        /// On this tab.
        tab: TabId,
        /// What was dropped.
        payload: DragPayload,
        /// The row the drop anchors on and which side of it; `None` with
        /// [`Place::End`] past the last row.
        anchor: Option<ItemId>,
        /// Before, after or into the anchor.
        place: Place,
    },
    /// A picture was dropped on a row.
    SetReferenceImage {
        /// In this tab.
        tab: TabId,
        /// On this item.
        item: ItemId,
        /// The picture file.
        path: String,
    },

    // The row's context menu.
    /// A context menu command.
    ContextMenu {
        /// In this tab.
        tab: TabId,
        /// What was chosen.
        command: crate::menus::ContextCommand,
    },

    // The rundown dropdown menu and the tab bar.
    /// A dropdown menu command.
    Rundown(crate::menus::RundownCommand),
    /// Show a tab.
    SelectTab {
        /// In this pane.
        pane: usize,
        /// This tab.
        index: usize,
    },
    /// Close a tab.
    CloseTab {
        /// In this pane.
        pane: usize,
        /// This tab.
        index: usize,
    },
    /// Move a tab along the bar.
    MoveTab {
        /// In this pane.
        pane: usize,
        /// From this index.
        from: usize,
        /// To this index.
        to: usize,
    },
    /// Move a tab to the other pane.
    MoveTabToOtherPane {
        /// From this pane.
        pane: usize,
        /// This tab.
        index: usize,
    },
    /// A tab dragged out of its bar and dropped on the other pane
    /// (`application/rundown-tab`): the tab moves and the focus follows it.
    DropTabOnOtherPane {
        /// From this pane.
        pane: usize,
        /// This tab.
        index: usize,
    },
    /// Give a pane focus.
    FocusPane(usize),

    // The timing bar.
    /// Set the hard out.
    SetHardOut {
        /// Of this tab.
        tab: TabId,
        /// "HH:MM:SS", or empty for none.
        hard_out: String,
    },

    // Gateway rows' buttons.
    /// An exit button on a gateway entrance: the entrance takes that exit
    /// from now on (`Rundown::select_gateway_exit`).
    SelectGatewayExit {
        /// The tab.
        tab: TabId,
        /// The gateway entrance.
        item: ItemId,
        /// The exit's label.
        label: String,
    },
    /// "\u{2190} Return" on a gateway exit: select its entrance
    /// (`Rundown::focus_jump_to_entrance`).
    ReturnToEntrance {
        /// The tab.
        tab: TabId,
        /// The gateway's id.
        gateway_id: String,
    },

    /// Stored data from the Library dropped on the selected template row:
    /// add it to the Inspector's template data (`AddTemplateDataEvent`, with
    /// stored data on).
    AddTemplateData {
        /// The tab.
        tab: TabId,
        /// The stored data.
        value: String,
    },

    // Search lands on a row in some tab.
    /// Show a row: switch to its tab and scroll to it.
    /// A tab that is no longer in that pane is left alone, as in the
    /// original's `navigateToSearchResult`.
    Reveal {
        /// In this pane.
        pane: usize,
        /// This tab.
        tab: TabId,
        /// This item.
        item: ItemId,
        /// How the selection changes, by the modifiers held.
        select: RevealSelect,
    },
}

/// How landing on a search match changes the selection. The original's
/// `setCurrentItem` reads the modifiers held at that moment, so Enter or a
/// click on an arrow with Shift or Ctrl held selects like a Shift- or
/// Ctrl-click (`QAbstractItemView::selectionCommand`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RevealSelect {
    /// No modifier: only the match is selected.
    #[default]
    Only,
    /// Ctrl (Command on macOS): the match's selection flips.
    Toggle,
    /// Shift: the last landing's change is replaced by the match.
    Current,
}

impl RevealSelect {
    /// From the modifiers held: Shift wins over Ctrl, as in Qt.
    pub fn from_modifiers(modifiers: egui::Modifiers) -> Self {
        if modifiers.shift {
            Self::Current
        } else if modifiers.command {
            Self::Toggle
        } else {
            Self::Only
        }
    }
}

/// The model behind the panel.
pub trait RundownViewModel {
    /// What to draw.
    fn view(&self) -> &RundownView;
    /// Does what the view asked.
    fn apply(&mut self, action: RundownAction);
    /// Seconds since local midnight, for the hard-out clock.
    fn now_seconds(&self) -> i32;
}
