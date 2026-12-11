//! The rundown's two menus: the row context menu (`RundownTreeWidget`'s
//! `setupMenus` and `customContextMenuRequested`) and the panel's dropdown
//! (`RundownWidget::setupMenus`). What is on them, in order, and what is
//! enabled for a selection.

use crate::model::{ItemId, RundownTab};

/// The Tools menu: Library, Mixer and Other, each entry with the item type it
/// adds and its icon (a file of `caspar_common::images`). Labels, order and
/// icons are the original's, including its reuse of `SeparatorSmall.png` for
/// the gateways, `SolidColorSmall.png` for Fade Out and `HttpGetSmall.png`
/// for HTTP POST.
pub const TOOLS_LIBRARY: &[(&str, &str, &str)] = &[
    ("Audio", "AUDIO", "AudioSmall.png"),
    ("Image", "STILL", "StillSmall.png"),
    ("Image Scroller", "IMAGESCROLLER", "ImageScrollerSmall.png"),
    ("Template", "TEMPLATE", "TemplateSmall.png"),
    ("Video", "MOVIE", "MovieSmall.png"),
];

/// The Tools > Mixer submenu: label, item type and icon.
pub const TOOLS_MIXER: &[(&str, &str, &str)] = &[
    ("Anchor Point", "ANCHOR", "AnchorSmall.png"),
    ("Blend Mode", "BLENDMODE", "BlendModeSmall.png"),
    ("Brightness", "BRIGHTNESS", "BrightnessSmall.png"),
    ("Chroma Key", "CHROMAKEY", "ChromaSmall.png"),
    ("Clipping", "CLIP", "ClipSmall.png"),
    ("Commit", "COMMIT", "CommitSmall.png"),
    ("Contrast", "CONTRAST", "ContrastSmall.png"),
    ("Crop", "CROP", "CropSmall.png"),
    ("Distort", "PERSPECTIVE", "PerspectiveSmall.png"),
    ("Grid", "GRID", "GridSmall.png"),
    ("Levels", "LEVELS", "LevelsSmall.png"),
    ("Mask", "KEYER", "KeyerSmall.png"),
    ("Opacity", "OPACITY", "OpacitySmall.png"),
    ("Reset", "RESET", "ResetSmall.png"),
    ("Rotation", "ROTATION", "RotationSmall.png"),
    ("Saturation", "SATURATION", "SaturationSmall.png"),
    ("Transform", "FILL", "FillSmall.png"),
    ("Volume", "VOLUME", "VolumeSmall.png"),
];

/// Gateway exits are not types of their own: they are the gateway type with
/// an exit flag, named here with an `_EXIT` suffix.
pub const TOOLS_OTHER: &[(&str, &str, &str)] = &[
    ("Autoplay Gateway", "AUTOPLAYGATEWAY", "SeparatorSmall.png"),
    (
        "Autoplay Gateway Exit",
        "AUTOPLAYGATEWAY_EXIT",
        "SeparatorSmall.png",
    ),
    ("Command Gateway", "COMMANDGATEWAY", "SeparatorSmall.png"),
    (
        "Command Gateway Exit",
        "COMMANDGATEWAY_EXIT",
        "SeparatorSmall.png",
    ),
    ("Gateway", "FOCUSGATEWAY", "SeparatorSmall.png"),
    ("Gateway Exit", "FOCUSGATEWAY_EXIT", "SeparatorSmall.png"),
    ("Channel Snapshot", "PRINT", "SnapshotSmall.png"),
    ("Clear Output", "CLEAROUTPUT", "ClearSmall.png"),
    ("Custom Command", "CUSTOMCOMMAND", "CustomCommandSmall.png"),
    (
        "DeckLink Input",
        "DECKLINKINPUT",
        "DeckLinkProducerSmall.png",
    ),
    ("NDI Input", "NDIINPUT", "NdiInputSmall.png"),
    ("Fade Out", "FADETOBLACK", "SolidColorSmall.png"),
    ("File Recorder", "FILERECORDER", "FileRecorderSmall.png"),
    ("GPI Output", "GPIOUTPUT", "GpiOutputSmall.png"),
    ("HTML Page", "HTML", "HtmlSmall.png"),
    ("HTTP GET Request", "HTTPGET", "HttpGetSmall.png"),
    ("HTTP POST Request", "HTTPPOST", "HttpGetSmall.png"),
    ("Shell Command", "SHELLCOMMAND", "CustomCommandSmall.png"),
    ("OSC Output", "OSCOUTPUT", "OscOutputSmall.png"),
    (
        "Playout Command",
        "PLAYOUTCOMMAND",
        "PlayoutCommandSmall.png",
    ),
    ("Route Channel", "ROUTECHANNEL", "RouteChannelSmall.png"),
    (
        "Route Video Layer",
        "ROUTEVIDEOLAYER",
        "RouteVideolayerSmall.png",
    ),
    ("Separator", "SEPARATOR", "SeparatorSmall.png"),
    ("Stop All Auto-Loops", "STOPAUTOLOOPS", "ClearSmall.png"),
    ("Solid Color", "SOLIDCOLOR", "SolidColorSmall.png"),
];

/// What the row context menu asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum ContextCommand {
    /// Tools > add an item of this type.
    AddItem(&'static str),
    /// Group.
    Group,
    /// Ungroup.
    Ungroup,
    /// Mark as Used.
    MarkAsUsed,
    /// Mark as Unused.
    MarkAsUnused,
    /// Mark All as Used.
    MarkAllAsUsed,
    /// Mark All as Unused.
    MarkAllAsUnused,
    /// Copy Item Properties.
    CopyProperties,
    /// Paste Item Properties.
    PasteProperties,
    /// Paste Item Properties Without Data.
    PastePropertiesNoData,
    /// Create Linked Clone.
    CreateLinkedClone,
    /// Unlink Clone.
    UnlinkClone,
    /// Absorb Transforms.
    AbsorbTransforms,
    /// Extract Transforms.
    ExtractTransforms,
    /// Add Gateway Exit.
    AddGatewayExit,
    /// The colour to set; empty is Reset.
    Colorize(&'static str),
    /// Auto-Loop on or off.
    SetAutoLoop(bool),
    /// 5, 10, 30 or 60 seconds, or the Custom Delay... dialog's number
    /// (the panel asks for it itself, as `QInputDialog::getInt`).
    SetAutoLoopDelay(i32),
    /// Save as Preset.
    SaveAsPreset,
    /// Remove.
    Remove,
}

/// The state of the context menu for the selection it opens on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuState {
    /// Tools is enabled.
    pub tools: bool,
    /// Group is enabled.
    pub group: bool,
    /// Ungroup is enabled.
    pub ungroup: bool,
    /// The mark entries are enabled.
    pub mark: bool,
    /// Copy Item Properties is enabled.
    pub copy_properties: bool,
    /// Paste Item Properties is enabled.
    pub paste_properties: bool,
    /// Paste Item Properties Without Data is enabled.
    pub paste_properties_no_data: bool,
    /// Create Linked Clone is enabled.
    pub create_linked_clone: bool,
    /// Unlink Clone is enabled.
    pub unlink_clone: bool,
    /// Clone entries are hidden, not just disabled, on a gateway.
    pub clone_entries_visible: bool,
    /// Add Gateway Exit is shown.
    pub add_gateway_exit_visible: bool,
    /// Colorize is enabled.
    pub colorize: bool,
    /// The colour ticked on the Colorize menu: the single selected row's.
    pub checked_color: Option<&'static str>,
    /// The Auto-Loop submenu is shown.
    pub auto_loop_visible: bool,
    /// Auto-Loop is ticked.
    pub auto_loop_enabled: bool,
    /// The delay ticked, in seconds.
    pub auto_loop_delay: i32,
    /// Save as Preset is enabled.
    pub save_as_preset: bool,
    /// Remove is enabled.
    pub remove: bool,
}

/// The types the Auto-Loop submenu applies to
/// (`forEachSelectedAutoLoopCommand`: movie, still, template and group
/// commands).
pub fn has_auto_loop(item_type: &str) -> bool {
    matches!(item_type, "MOVIE" | "STILL" | "TEMPLATE" | "GROUP")
}

/// The Auto-Loop submenu's delay entries (`actionAutoLoopDelay5` ..
/// `actionAutoLoopDelay60`): seconds and text. The one matching the first
/// selected row's delay is ticked.
pub const AUTO_LOOP_DELAYS: [(i32, &str); 4] = [
    (5, "Every 5 seconds"),
    (10, "Every 10 seconds"),
    (30, "Every 30 seconds"),
    (60, "Every 60 seconds"),
];

/// The Custom Delay... dialog: `QInputDialog::getInt(this, "Auto-Loop
/// Delay", "Seconds between fires:", seed, 1, 3600, 1)`.
pub mod custom_delay {
    /// The window title.
    pub const TITLE: &str = "Auto-Loop Delay";
    /// The label over the number.
    pub const LABEL: &str = "Seconds between fires:";
    /// The smallest number the dialog takes.
    pub const MIN: i32 = 1;
    /// The largest.
    pub const MAX: i32 = 3600;

    /// The number the dialog starts at: the seed, held to the range as
    /// QSpinBox holds it.
    pub fn start(seed: i32) -> i32 {
        seed.clamp(MIN, MAX)
    }
}

/// What the original reads off a row for its menu; the model supplies the
/// auto-loop settings, which the view does not otherwise need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoLoop {
    /// Whether the item auto-loops.
    pub enabled: bool,
    /// The delay between loops, in seconds.
    pub delay: i32,
}

/// `customContextMenuRequested`'s enable rules, applied to the tab's selection
/// in the order the original applies them.
pub fn context_menu_state(
    tab: &RundownTab,
    auto_loop: impl Fn(ItemId) -> Option<AutoLoop>,
) -> ContextMenuState {
    let mut s = ContextMenuState {
        tools: true,
        group: true,
        ungroup: true,
        mark: true,
        copy_properties: true,
        paste_properties: true,
        paste_properties_no_data: true,
        create_linked_clone: true,
        unlink_clone: true,
        clone_entries_visible: true,
        add_gateway_exit_visible: false,
        colorize: true,
        checked_color: None,
        auto_loop_visible: false,
        auto_loop_enabled: false,
        auto_loop_delay: 5,
        save_as_preset: true,
        remove: true,
    };

    let selected: Vec<_> = tab.selected.iter().filter_map(|id| tab.find(*id)).collect();

    let (mut is_group, mut is_top_item, mut is_group_item) = (false, false, false);
    let (mut has_depth2, mut has_group_at_depth1, mut mixed_depth) = (false, false, false);
    let mut first_depth: Option<usize> = None;

    for (item, depth) in &selected {
        match first_depth {
            None => first_depth = Some(*depth),
            Some(d) if d != *depth => mixed_depth = true,
            _ => {}
        }
        if *depth >= 2 {
            has_depth2 = true;
        }
        if item.is_group() && *depth >= 1 {
            has_group_at_depth1 = true;
        }
        if *depth > 0 {
            is_group_item = true;
        } else if item.is_group() {
            is_group = true;
        } else {
            is_top_item = true;
        }
    }

    let can_group = !has_depth2
        && !mixed_depth
        && !has_group_at_depth1
        && (is_top_item || is_group || is_group_item);
    if !can_group {
        s.group = false;
    }

    let can_ungroup = (is_group && !is_top_item && !is_group_item)
        || (is_group_item && !is_top_item && !is_group);
    if !can_ungroup {
        s.ungroup = false;
    }

    if !is_top_item && !is_group && !is_group_item {
        s.group = false;
        s.ungroup = false;
        s.mark = false;
        s.copy_properties = false;
        s.paste_properties = false;
        s.paste_properties_no_data = false;
        s.create_linked_clone = false;
        s.unlink_clone = false;
        s.colorize = false;
        s.save_as_preset = false;
        s.remove = false;
    }

    if tab.repository {
        s.tools = false;
        s.group = false;
        s.ungroup = false;
        s.paste_properties = false;
        s.paste_properties_no_data = false;
        s.create_linked_clone = false;
        s.unlink_clone = false;
        s.colorize = false;
        s.save_as_preset = false;
        s.remove = false;
    }

    // The single-selection rules read the current item, as the original does.
    let current = tab
        .current
        .and_then(|id| tab.find(id))
        .map(|(item, _)| item);
    if selected.len() == 1 {
        if let Some(item) = current {
            if item.is_group() {
                s.create_linked_clone = false;
            }
            if item.clone_group_id.is_empty() {
                s.unlink_clone = false;
            }
        }
    } else {
        s.create_linked_clone = false;
        s.unlink_clone = false;
    }

    if selected.len() == 1 {
        if let Some(item) = current {
            let name = crate::palette::color_name(&item.color);
            s.checked_color = (!name.is_empty()).then_some(name);
        }
    }

    let mut is_gateway = false;
    if selected.len() == 1 {
        if let Some(item) = current {
            is_gateway = matches!(
                item.item_type.as_str(),
                "AUTOPLAYGATEWAY" | "FOCUSGATEWAY" | "COMMANDGATEWAY"
            );
        }
    }
    s.add_gateway_exit_visible = is_gateway;
    s.clone_entries_visible = !is_gateway;

    let mut took_first = false;
    for (item, _) in &selected {
        if !has_auto_loop(&item.item_type) {
            continue;
        }
        s.auto_loop_visible = true;
        if !took_first {
            let settings = auto_loop(item.id).unwrap_or(AutoLoop {
                enabled: false,
                delay: 5,
            });
            s.auto_loop_enabled = settings.enabled;
            s.auto_loop_delay = settings.delay;
            took_first = true;
        }
    }

    s
}

/// What the panel's dropdown menu asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum RundownCommand {
    /// New.
    New,
    /// Open.
    Open,
    /// Open from Repository.
    OpenFromRepository,
    /// Open Recent > this path.
    OpenRecent(String),
    /// Open Recent > Clear.
    ClearRecent,
    /// The Open Recent submenu opened (`refreshOpenRecent` on
    /// `aboutToShow`): the list is read from the database again.
    RecentShown,
    /// Save.
    Save,
    /// Save As.
    SaveAs,
    /// Mark as Used.
    MarkAsUsed,
    /// Mark as Unused.
    MarkAsUnused,
    /// Mark All as Used.
    MarkAllAsUsed,
    /// Mark All as Unused.
    MarkAllAsUnused,
    /// Copy Item Properties.
    CopyItemProperties,
    /// Paste Item Properties.
    PasteItemProperties,
    /// Paste Item Properties Without Data.
    PasteItemPropertiesNoData,
    /// Compact View on or off.
    CompactView(bool),
    /// Allow Remote Triggering on or off.
    AllowRemoteTriggering(bool),
    /// Lock on or off.
    Lock(bool),
    /// Insert Repository Changes.
    InsertRepositoryChanges,
    /// Reload.
    Reload,
    /// Close.
    Close,
    /// Split Horizontally.
    SplitHorizontal,
    /// Split Vertically.
    SplitVertical,
    /// Close Split.
    CloseSplit,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Group, RundownItem};

    fn item(id: u64, t: &str) -> RundownItem {
        RundownItem::new(id, t, "x")
    }

    fn group(id: u64, children: Vec<RundownItem>) -> RundownItem {
        let mut g = item(id, "GROUP");
        g.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children,
        });
        g
    }

    fn tab_with(selected: &[u64]) -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            item(1, "MOVIE"),
            group(
                10,
                vec![item(11, "STILL"), group(12, vec![item(13, "TEMPLATE")])],
            ),
            item(2, "AUTOPLAYGATEWAY"),
        ];
        tab.selected = selected.iter().map(|i| ItemId(*i)).collect();
        tab.current = selected.first().map(|i| ItemId(*i));
        tab
    }

    fn state(selected: &[u64]) -> ContextMenuState {
        context_menu_state(&tab_with(selected), |_| None)
    }

    #[test]
    fn top_level_items_group_but_do_not_ungroup() {
        let s = state(&[1]);
        assert!(s.group);
        assert!(!s.ungroup);
        assert!(s.create_linked_clone);
        assert!(!s.unlink_clone, "nothing to unlink");
        assert!(s.auto_loop_visible);
    }

    #[test]
    fn groups_and_group_items_ungroup() {
        let s = state(&[10]);
        assert!(s.ungroup);
        assert!(!s.create_linked_clone, "no cloning groups");
        assert!(state(&[11]).ungroup);
        assert!(!state(&[1, 11]).group, "mixed depths");
        assert!(!state(&[1, 11]).ungroup);
        assert!(!state(&[12]).group, "a group at depth one");
        assert!(!state(&[13]).group, "depth two");
    }

    // difference: panel-rundown/colorize-item-save-preset-remove-follow
    #[test]
    fn nothing_selected_disables_the_item_entries() {
        let s = state(&[]);
        assert!(s.tools);
        assert!(!s.mark && !s.remove && !s.colorize && !s.save_as_preset);
        assert!(!s.auto_loop_visible);
    }

    #[test]
    fn a_repository_rundown_takes_edits_away() {
        let mut tab = tab_with(&[1]);
        tab.repository = true;
        let s = context_menu_state(&tab, |_| None);
        assert!(!s.tools && !s.remove && !s.paste_properties);
        assert!(!s.colorize && !s.save_as_preset);
        assert!(s.mark && s.copy_properties, "reading is still allowed");
    }

    #[test]
    fn gateways_and_colours() {
        let s = state(&[2]);
        assert!(s.add_gateway_exit_visible);
        assert!(!s.clone_entries_visible);

        let mut tab = tab_with(&[1]);
        tab.items[0].color = "rgba(30, 110, 30, 150)".into();
        let s = context_menu_state(&tab, |_| None);
        assert_eq!(s.checked_color, Some("Dark Green"));
        assert!(!state(&[1, 2]).create_linked_clone, "multiple selection");
    }

    #[test]
    fn groups_have_the_auto_loop_submenu_and_gateways_do_not() {
        assert!(state(&[10]).auto_loop_visible);
        assert!(!state(&[2]).auto_loop_visible);
        let s = state(&[11]);
        assert!(s.auto_loop_visible);
        assert!(!s.auto_loop_enabled);
        assert_eq!(s.auto_loop_delay, 5);
    }

    #[test]
    fn the_custom_delay_starts_inside_its_range() {
        assert_eq!(custom_delay::start(0), 1);
        assert_eq!(custom_delay::start(30), 30);
        assert_eq!(custom_delay::start(99_999), 3600);
    }

    #[test]
    fn auto_loop_reads_the_first_eligible_item() {
        let s = context_menu_state(&tab_with(&[2, 1, 11]), |id| {
            Some(AutoLoop {
                enabled: id == ItemId(1),
                delay: if id == ItemId(1) { 30 } else { 60 },
            })
        });
        assert!(s.auto_loop_visible);
        assert!(s.auto_loop_enabled);
        assert_eq!(s.auto_loop_delay, 30);
    }

    #[test]
    fn every_tools_entry_has_its_original_icon_embedded() {
        for (label, _, icon) in TOOLS_LIBRARY.iter().chain(TOOLS_MIXER).chain(TOOLS_OTHER) {
            assert!(
                caspar_common::images::bytes(icon).is_some(),
                "{label}: {icon}"
            );
        }
        // The original's reuses, kept.
        let icon = |l: &str| {
            TOOLS_OTHER
                .iter()
                .find(|(label, ..)| *label == l)
                .map(|e| e.2)
        };
        assert_eq!(icon("Gateway Exit"), Some("SeparatorSmall.png"));
        assert_eq!(icon("Fade Out"), Some("SolidColorSmall.png"));
        assert_eq!(icon("HTTP POST Request"), Some("HttpGetSmall.png"));
    }

    #[test]
    fn colour_lookup_both_ways() {
        use crate::palette::{color_for_name, color_name};
        assert_eq!(color_name("rgba(220, 50, 50, 128)"), "Bright Red");
        assert_eq!(color_name("Transparent"), "");
        assert_eq!(color_for_name("Charcoal"), "rgba(60, 60, 75, 160)");
        assert_eq!(color_for_name("Reset"), "");
    }
}
