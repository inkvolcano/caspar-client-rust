//! How a row is laid out: which labels each item type's form has, the
//! second line's fixed columns (`setupBottomRow`), the status icons at the
//! right, and which rows are on screen.

use crate::format;
use crate::model::{DisplaySettings, ItemId, RundownItem, RundownTab};

/// The second-line labels an item type's `.ui` form has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Form {
    /// Shows the server.
    pub device: bool,
    /// Shows the video layer.
    pub videolayer: bool,
    /// Shows the delay.
    pub delay: bool,
    /// Shows the duration.
    pub duration: bool,
    /// Shows the remote trigger id.
    pub remote_trigger: bool,
    /// Has the GPI icon.
    pub gpi_icon: bool,
    /// Has the disconnected icon.
    pub disconnected_icon: bool,
    /// Has the auto-play icon.
    pub auto_play_icon: bool,
    /// Has the loop overlay.
    pub loop_overlay: bool,
    /// Has the OSC time display.
    pub osc_time: bool,
}

/// Read off the original's forms, type by type.
pub fn form(item_type: &str) -> Form {
    let all_mixer = Form {
        device: true,
        videolayer: true,
        delay: true,
        remote_trigger: true,
        gpi_icon: true,
        disconnected_icon: true,
        ..Form::default()
    };
    let no_layer = Form {
        videolayer: false,
        ..all_mixer
    };
    let no_device = Form {
        device: false,
        ..no_layer
    };
    match item_type {
        "MOVIE" => Form {
            duration: true,
            auto_play_icon: true,
            loop_overlay: true,
            osc_time: true,
            ..all_mixer
        },
        "AUDIO" => Form {
            duration: true,
            loop_overlay: true,
            ..all_mixer
        },
        "STILL" => Form {
            duration: true,
            auto_play_icon: true,
            ..all_mixer
        },
        "TEMPLATE" => Form {
            duration: true,
            ..all_mixer
        },
        "COMMIT" | "CUSTOMCOMMAND" | "PRINT" | "RESET" => no_layer,
        "FILERECORDER" => Form {
            osc_time: true,
            ..no_layer
        },
        "GPIOUTPUT" | "HTTPGET" | "HTTPPOST" | "OSCOUTPUT" | "SHELLCOMMAND" => no_device,
        "PLAYOUTCOMMAND" => Form {
            disconnected_icon: false,
            ..no_device
        },
        "GROUP" => Form {
            remote_trigger: true,
            gpi_icon: true,
            auto_play_icon: true,
            ..Form::default()
        },
        "SEPARATOR" | "AUTOPLAYGATEWAY" | "FOCUSGATEWAY" | "COMMANDGATEWAY" | "STOPAUTOLOOPS" => {
            Form::default()
        }
        _ => all_mixer,
    }
}

/// The frame rate a row's delay label counts in. The output widgets (HTTP
/// GET/POST, GPI output, OSC output, Shell Command) call `formatDelay` with
/// no rate, which counts frames at 50 fps whatever the channel runs at.
pub fn delay_fps(item: &RundownItem) -> f64 {
    match item.item_type.as_str() {
        "HTTPGET" | "HTTPPOST" | "GPIOUTPUT" | "OSCOUTPUT" | "SHELLCOMMAND" => 0.0,
        _ => item.fps,
    }
}

/// `setupBottomRow`: five columns, device, layer, delay, duration and remote
/// trigger, so values line up down the rundown whatever the type. A label of
/// the type's own (the GPI output port) takes the first empty column. With
/// fewer than two labels there are no fixed columns and the label simply
/// starts the line.
pub fn bottom_columns(item: &RundownItem, settings: &DisplaySettings) -> Vec<Option<String>> {
    let f = form(&item.item_type);
    let mut columns: [Option<String>; 5] = Default::default();
    if f.device {
        columns[0] = Some(item.device.clone());
    }
    if f.videolayer {
        // The Clear Output form has a `labelVideolayer` its widget never
        // writes: the column is there, empty.
        columns[1] = Some(if item.item_type == "CLEAROUTPUT" {
            String::new()
        } else {
            format::videolayer_label(item.videolayer)
        });
    }
    if f.delay {
        columns[2] = Some(format::format_delay(
            item.delay,
            &settings.delay_unit,
            &settings.duration_format,
            delay_fps(item),
        ));
    }
    if f.duration {
        columns[3] = Some(duration_text(item, settings));
    }
    if f.remote_trigger {
        columns[4] = Some(format::remote_trigger_label(
            &item.remote_trigger_id,
            item.allow_remote_triggering,
        ));
    }
    if let Some(port) = item.gpi_output_port {
        if let Some(slot) = columns.iter_mut().find(|c| c.is_none()) {
            *slot = Some(format::gpi_output_port_label(port));
        }
    }
    let present = columns.iter().filter(|c| c.is_some()).count();
    if present >= 2 {
        columns.to_vec()
    } else {
        columns.into_iter().flatten().map(Some).collect()
    }
}

/// The duration column: a movie's own length (the length that plays, once
/// the server reports it), anything else its Duration setting. An audio row
/// shows its Duration too (`RundownAudioWidget::updateDurationLabel`), not
/// the clip's length, which only the timing bar counts.
pub fn duration_text(item: &RundownItem, settings: &DisplaySettings) -> String {
    if item.item_type == "MOVIE" {
        if let Some(playback) = &item.playback {
            return format::duration_label(format::format_seconds(
                playback.length_seconds,
                &settings.duration_format,
            ));
        }
        let timecode = item.clip.as_ref().map_or("", |c| c.timecode.as_str());
        return format::clip_duration_label(timecode, &settings.duration_format);
    }
    format::format_duration(
        item.duration,
        &settings.duration_unit,
        &settings.duration_format,
        item.fps,
    )
}

/// Whether the channel badge names the layer. Every row's badge reads
/// `channel-layer`, the control rows' too although they have no layer
/// column: 41 forms call `setupChannelBadge(..., getChannel(),
/// getVideolayer())`, and of the five that pass channel 0 the three
/// gateways show arrows instead. The separator and Stop auto-loops keep
/// "0": their widgets listen to no channel signal
/// (tests/golden/row_text.transcript).
pub fn badge_shows_videolayer(item_type: &str) -> bool {
    !badge_is_zero(item_type)
}

/// The rows whose badge reads "0" in channel 0's colour, whatever their
/// command's channel (`setupChannelBadge(frameItem, labelColor, 0)`).
pub fn badge_is_zero(item_type: &str) -> bool {
    matches!(item_type, "SEPARATOR" | "STOPAUTOLOOPS")
}

/// The status icons at the right of a row, left to right as the form orders
/// them. The active strip always ends the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusIcon {
    /// The clip's time display.
    OscTime,
    /// GPI.
    Gpi {
        /// Whether the GPI box is connected.
        connected: bool,
    },
    /// Auto-play.
    AutoPlay,
    /// Loop.
    Loop,
    /// The server is disconnected.
    Disconnected,
}

/// What a movie row's time display shows before the clip plays and after it
/// stops: the Library's timecode the row keeps (`OscTimeWidget::setStartTime`
/// from `RundownMovieWidget::readProperties` and `setTimecode`, and `reset`
/// going back to it). `None` when the row has none, as `setStartTime`
/// ignores an empty one and the display stays hidden.
pub fn start_time(item: &RundownItem) -> Option<&str> {
    if item.item_type != "MOVIE" {
        return None;
    }
    item.clip
        .as_ref()
        .map(|c| c.timecode.as_str())
        .filter(|t| !t.is_empty())
}

/// The status icons for `item`, in order.
pub fn status_icons(item: &RundownItem) -> Vec<StatusIcon> {
    let f = form(&item.item_type);
    let mut icons = Vec::new();
    if f.osc_time && (item.playback.is_some() || start_time(item).is_some()) {
        icons.push(StatusIcon::OscTime);
    }
    if f.gpi_icon && item.allow_gpi {
        icons.push(StatusIcon::Gpi {
            connected: item.gpi_connected,
        });
    }
    if f.auto_play_icon && item.auto_play {
        icons.push(StatusIcon::AutoPlay);
    }
    if item.is_group() && item.looping {
        icons.push(StatusIcon::Loop);
    }
    if f.disconnected_icon && !item.device_connected {
        icons.push(StatusIcon::Disconnected);
    }
    icons
}

/// What a screen reader reads for a row: its label, type, where it plays
/// and the states the row's colours and icons show.
pub fn accessible_text(item: &RundownItem) -> String {
    let mut text = label_text(item);
    if !item.item_type.is_empty() {
        text.push_str(&format!(", {}", item.item_type.to_lowercase()));
    }
    if !item.device.is_empty() {
        text.push_str(&format!(", {}", item.device));
    }
    if item.channel > 0 {
        text.push_str(&format!(", channel {}", item.channel));
    }
    if item.videolayer > 0 {
        text.push_str(&format!(", layer {}", item.videolayer));
    }
    for (on, state) in [
        (item.active, "on air"),
        (item.disabled, "disabled"),
        (item.used, "used"),
        (item.auto_play, "autoplay"),
        (item.looping, "loop"),
    ] {
        if on {
            text.push_str(", ");
            text.push_str(state);
        }
    }
    text
}

/// The row's main label: a movie shows the last part of its Library path, a
/// gateway exit names its exit ("Exit" when it has no label).
pub fn label_text(item: &RundownItem) -> String {
    if let Some(gateway) = &item.gateway {
        if gateway.is_exit {
            let exit = if gateway.exit_label.is_empty() {
                "Exit"
            } else {
                gateway.exit_label.as_str()
            };
            return format!("{}: {}", exit, item.label);
        }
    }
    if item.item_type == "MOVIE" {
        return format::movie_label(&item.label);
    }
    item.label.clone()
}

/// `RundownShellCommandWidget::updateCommandLabel`: a Shell Command row shows
/// its command line (its label when that is empty), after a no-entry sign
/// when shell commands are off, and a tooltip saying so. `None` for any other
/// type.
pub fn shell_command_label(item: &RundownItem, allowed: bool) -> Option<(String, String)> {
    if item.item_type != "SHELLCOMMAND" {
        return None;
    }
    let mut text = item.command_line.trim().to_string();
    if text.is_empty() {
        text = item.label.clone();
    }
    if !allowed {
        text = format!("\u{1f6ab} {text}");
    }
    let tooltip = if allowed {
        item.command_line.clone()
    } else {
        format!(
            "Shell commands are turned off. Settings \u{2192} General \u{2192} Rundown to allow them.\n\n{}",
            item.command_line
        )
    };
    Some((text, tooltip))
}

/// One of the buttons under a gateway row's label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitButton {
    /// On an entrance: pick this exit. `selected` is the one it takes now.
    Exit {
        /// The exit's label.
        label: String,
        /// Whether the entrance takes this exit now.
        selected: bool,
    },
    /// On an exit: "\u{2190} Return" to the entrance.
    Return,
}

/// Exit button height; the original's sizes (`rebuildExitButtons`).
pub const EXIT_BUTTON_HEIGHT: f32 = 18.0;
/// Space between exit buttons.
pub const EXIT_BUTTON_SPACING: f32 = 2.0;
/// Where the exit buttons start in the row: x 62 in `frameItem`, under the
/// icon (`buttonContainer->setGeometry(62, ...)`), not moved with the badge.
pub const EXIT_BUTTONS_X: f32 = 62.0;
/// What the buttons' box leaves of the row's width (`frameItem->width() - 70`).
pub const EXIT_BUTTONS_RIGHT: f32 = 70.0;
/// The buttons' width when the row is made: the form's 678 less 70.
pub const EXIT_BUTTONS_FIRST_WIDTH: f32 = 678.0 - EXIT_BUTTONS_RIGHT;

/// `rebuildExitButtons`: one button per exit on an entrance, Return on an
/// exit, nothing on any other row.
pub fn exit_buttons(item: &RundownItem) -> Vec<ExitButton> {
    match &item.gateway {
        None => Vec::new(),
        Some(g) if g.is_exit => vec![ExitButton::Return],
        Some(g) => g
            .exits
            .iter()
            .map(|label| ExitButton::Exit {
                label: label.clone(),
                selected: *label == g.selected_exit,
            })
            .collect(),
    }
}

/// The colours of a gateway type's buttons: (selected, normal, return), as
/// the three widgets' style sheets have them.
pub fn exit_button_colors(item_type: &str) -> ([u8; 4], [u8; 4], [u8; 4]) {
    const NORMAL: [u8; 4] = [60, 60, 60, 200];
    match item_type {
        "AUTOPLAYGATEWAY" => ([0, 180, 150, 200], NORMAL, [80, 60, 120, 200]),
        "COMMANDGATEWAY" => ([180, 100, 40, 200], NORMAL, [120, 70, 30, 200]),
        _ => ([100, 80, 200, 220], NORMAL, [80, 60, 120, 200]),
    }
}

/// A row on screen: the item, how deep it sits, and whether it is inside a
/// group (the original's `inGroup`, which draws the group stripe).
#[derive(Debug, Clone, Copy)]
pub struct VisibleRow<'a> {
    /// The item.
    pub item: &'a RundownItem,
    /// How deep it is; 0 at the top.
    pub depth: usize,
    /// The group it is in.
    pub parent: Option<ItemId>,
}

/// The rows a closed group hides are not drawn.
pub fn visible_rows(tab: &RundownTab) -> Vec<VisibleRow<'_>> {
    fn go<'a>(
        items: &'a [RundownItem],
        depth: usize,
        parent: Option<ItemId>,
        out: &mut Vec<VisibleRow<'a>>,
    ) {
        for item in items {
            out.push(VisibleRow {
                item,
                depth,
                parent,
            });
            if item.is_expanded() {
                go(item.children(), depth + 1, Some(item.id), out);
            }
        }
    }
    let mut out = Vec::new();
    go(&tab.items, 0, None, &mut out);
    out
}

/// `selectItemAbove` and `selectItemBelow`: from a group, the next top-level
/// row; from anything else, the next row on screen. With nothing selected,
/// Up picks the first row and Down the last.
pub fn neighbour(tab: &RundownTab, below: bool) -> Option<ItemId> {
    let Some(current) = tab.current else {
        return if below {
            tab.items.last().map(|i| i.id)
        } else {
            tab.items.first().map(|i| i.id)
        };
    };
    let (item, depth) = tab.find(current)?;
    if item.is_group() {
        // `invisibleRootItem()->child(currentIndex().row() ± 1)`: the row
        // number is within the group's own parent, but the lookup is at the
        // top level.
        let row = if depth == 0 {
            tab.items.iter().position(|i| i.id == current)?
        } else {
            let parent = *tab.ancestors(current).last()?;
            let (parent_item, _) = tab.find(parent)?;
            parent_item
                .children()
                .iter()
                .position(|i| i.id == current)?
        };
        let target = if below {
            row.checked_add(1)?
        } else {
            row.checked_sub(1)?
        };
        return tab.items.get(target).map(|i| i.id);
    }
    let rows = visible_rows(tab);
    let at = rows.iter().position(|r| r.item.id == current)?;
    let target = if below {
        at.checked_add(1)?
    } else {
        at.checked_sub(1)?
    };
    rows.get(target).map(|r| r.item.id)
}

/// How far outside the rundown's visible area rows are still drawn, so a
/// row scrolled into view is complete on its first frame.
pub const OFFSCREEN_MARGIN: f32 = 200.0;

/// Up and Down pressed in the tree (`QTreeView::moveCursor` with `MoveUp`
/// and `MoveDown`; `RundownTreeBaseWidget::keyPressEvent` passes them on):
/// the row above or below on screen, into an open group as into any other
/// rows. With nothing current, the first row. `None` past either end.
/// [`neighbour`] is the different rule of the OSC up and down controls.
pub fn cursor_step(tab: &RundownTab, below: bool) -> Option<ItemId> {
    cursor_step_from(tab, tab.current, below)
}

/// [`cursor_step`] from `current` rather than the tab's current row: for a
/// second arrow key in the same frame, which moves on from where the first
/// one went, as Qt's key events each see the move before.
pub fn cursor_step_from(tab: &RundownTab, current: Option<ItemId>, below: bool) -> Option<ItemId> {
    let rows = visible_rows(tab);
    let Some(at) = current.and_then(|current| rows.iter().position(|r| r.item.id == current))
    else {
        return rows.first().map(|r| r.item.id);
    };
    let target = if below {
        at.checked_add(1)?
    } else {
        at.checked_sub(1)?
    };
    rows.get(target).map(|r| r.item.id)
}

/// The row's height, from the compact setting and, for a group, its type list.
pub fn row_height(item: &RundownItem, compact_view: bool) -> f32 {
    use crate::palette::{COMPACT_ITEM_HEIGHT, DEFAULT_ITEM_HEIGHT};
    // A gateway row is as tall as its buttons need, compact view or not
    // (`rebuildExitButtons` fixes the height after `setCompactView`).
    if item.gateway.is_some() {
        let buttons = exit_buttons(item).len().max(1) as f32;
        return DEFAULT_ITEM_HEIGHT + buttons * (EXIT_BUTTON_HEIGHT + EXIT_BUTTON_SPACING);
    }
    if let Some(group) = &item.group {
        let mut counts = format::GroupTypeCounts::default();
        for child in &group.children {
            counts.add(&child.item_type);
        }
        return format::group_row_height(counts.line_count(), compact_view);
    }
    if compact_view {
        COMPACT_ITEM_HEIGHT
    } else {
        DEFAULT_ITEM_HEIGHT
    }
}

/// `ReferenceImage::isImageFile`: a picture the rundown takes as a row's
/// reference image.
pub use caspar_common::reference_image::is_image_file;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ClipTiming, Gateway, Group};

    /// `RundownAudioWidget::updateDurationLabel`: an audio row shows its
    /// Duration setting, not the clip's length (which only the timing bar
    /// counts); a movie row shows the clip's length.
    #[test]
    fn audio_rows_show_their_duration_movie_rows_their_clip() {
        let settings = DisplaySettings::default();
        let clip = ClipTiming {
            timecode: "00:00:12:00".into(),
            ..ClipTiming::default()
        };
        let mut audio = RundownItem::new(1, "AUDIO", "a");
        audio.clip = Some(clip.clone());
        assert_eq!(duration_text(&audio, &settings), "\u{23f1} -");
        audio.duration = 1500;
        assert_eq!(
            duration_text(&audio, &settings),
            format::format_duration(
                1500,
                &settings.duration_unit,
                &settings.duration_format,
                audio.fps
            )
        );
        let mut movie = RundownItem::new(2, "MOVIE", "m");
        movie.duration = 1500;
        movie.clip = Some(clip);
        assert_eq!(
            duration_text(&movie, &settings),
            format::clip_duration_label("00:00:12:00", &settings.duration_format)
        );
        assert_ne!(duration_text(&movie, &settings), "\u{23f1} -");
    }

    #[test]
    fn columns_line_up_across_types() {
        let settings = DisplaySettings::default();
        let mut movie = RundownItem::new(1, "MOVIE", "m");
        movie.device = "Server".into();
        let cols = bottom_columns(&movie, &settings);
        assert_eq!(cols.len(), 5);
        assert_eq!(cols[0].as_deref(), Some("Server"));
        assert_eq!(cols[1].as_deref(), Some("⧉ 10"));
        assert_eq!(cols[2].as_deref(), Some("⏳ 0"));
        assert_eq!(cols[3].as_deref(), Some("⏱ -"));

        let mut gpo = RundownItem::new(2, "GPIOUTPUT", "g");
        gpo.gpi_output_port = Some(1);
        let cols = bottom_columns(&gpo, &settings);
        assert_eq!(
            cols[0].as_deref(),
            Some("🔌 2"),
            "the port takes the first free column"
        );
        assert_eq!(cols[1], None);
        assert_eq!(cols[2].as_deref(), Some("⏳ 0"));

        let group = RundownItem::new(3, "GROUP", "g");
        assert_eq!(
            bottom_columns(&group, &settings),
            vec![Some(String::new())],
            "one label, no columns"
        );
    }

    #[test]
    fn status_icons_follow_the_form() {
        let mut movie = RundownItem::new(1, "MOVIE", "m");
        movie.allow_gpi = true;
        movie.auto_play = true;
        movie.device_connected = false;
        assert_eq!(
            status_icons(&movie),
            [
                StatusIcon::Gpi { connected: false },
                StatusIcon::AutoPlay,
                StatusIcon::Disconnected
            ]
        );
        let mut separator = RundownItem::new(2, "SEPARATOR", "s");
        separator.device_connected = false;
        assert!(status_icons(&separator).is_empty());
    }

    #[test]
    fn labels() {
        let movie = RundownItem::new(1, "MOVIE", "folder/clip");
        assert_eq!(label_text(&movie), "clip");
        let mut exit = RundownItem::new(2, "AUTOPLAYGATEWAY", "Exit");
        exit.gateway = Some(Gateway {
            is_exit: true,
            badge_color: "#336699".into(),
            exit_label: "Block A".into(),
            ..Gateway::default()
        });
        assert_eq!(label_text(&exit), "Block A: Exit");
        // An exit with no label of its own reads "Exit: ...".
        exit.gateway.as_mut().unwrap().exit_label.clear();
        assert_eq!(label_text(&exit), "Exit: Exit");
    }

    #[test]
    fn shell_command_rows_show_their_command_line() {
        let mut row = RundownItem::new(1, "SHELLCOMMAND", "Shell Command");
        assert_eq!(
            shell_command_label(&row, true),
            Some(("Shell Command".to_string(), String::new()))
        );
        row.command_line = "  backup.cmd --now ".into();
        let (text, tip) = shell_command_label(&row, true).unwrap();
        assert_eq!(text, "backup.cmd --now");
        assert_eq!(tip, "  backup.cmd --now ");
        let (text, tip) = shell_command_label(&row, false).unwrap();
        assert_eq!(text, "\u{1f6ab} backup.cmd --now");
        assert!(tip.starts_with("Shell commands are turned off. Settings \u{2192} General"));
        assert!(tip.ends_with("\n\n  backup.cmd --now "));
        assert_eq!(
            shell_command_label(&RundownItem::new(2, "MOVIE", "x"), false),
            None
        );
    }

    // difference: panel-rundown/gateway-exit-buttons-drawn-from-row
    #[test]
    fn gateway_rows_have_their_buttons_and_grow_with_them() {
        use crate::palette::DEFAULT_ITEM_HEIGHT;
        let mut entrance = RundownItem::new(1, "FOCUSGATEWAY", "Gate");
        entrance.gateway = Some(Gateway {
            gateway_id: "1".into(),
            exits: vec!["Exit A".into(), "Exit B".into(), "Exit C".into()],
            selected_exit: "Exit B".into(),
            ..Gateway::default()
        });
        assert_eq!(
            exit_buttons(&entrance),
            [
                ExitButton::Exit {
                    label: "Exit A".into(),
                    selected: false
                },
                ExitButton::Exit {
                    label: "Exit B".into(),
                    selected: true
                },
                ExitButton::Exit {
                    label: "Exit C".into(),
                    selected: false
                },
            ]
        );
        // 36 + 3 x 20, in compact view too.
        assert_eq!(row_height(&entrance, false), DEFAULT_ITEM_HEIGHT + 60.0);
        assert_eq!(row_height(&entrance, true), DEFAULT_ITEM_HEIGHT + 60.0);

        let mut exit = RundownItem::new(2, "FOCUSGATEWAY", "Gate");
        exit.gateway = Some(Gateway {
            is_exit: true,
            ..Gateway::default()
        });
        assert_eq!(exit_buttons(&exit), [ExitButton::Return]);
        assert_eq!(row_height(&exit, false), DEFAULT_ITEM_HEIGHT + 20.0);
        assert!(exit_buttons(&RundownItem::new(3, "MOVIE", "x")).is_empty());
    }

    fn tab() -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        let mut g = RundownItem::new(10, "GROUP", "g");
        g.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children: vec![
                RundownItem::new(11, "STILL", "a"),
                RundownItem::new(12, "STILL", "b"),
            ],
        });
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "m"),
            g,
            RundownItem::new(2, "MOVIE", "n"),
        ];
        tab
    }

    #[test]
    fn closed_groups_hide_their_rows() {
        let mut t = tab();
        assert_eq!(visible_rows(&t).len(), 5);
        t.items[1].group.as_mut().unwrap().expanded = false;
        assert_eq!(visible_rows(&t).len(), 3);
    }

    #[test]
    fn up_and_down() {
        let mut t = tab();
        assert_eq!(
            neighbour(&t, true),
            Some(ItemId(2)),
            "nothing selected: Down picks the last"
        );
        assert_eq!(neighbour(&t, false), Some(ItemId(1)));
        t.current = Some(ItemId(10));
        assert_eq!(
            neighbour(&t, true),
            Some(ItemId(2)),
            "a group steps over its rows"
        );
        t.current = Some(ItemId(1));
        assert_eq!(neighbour(&t, true), Some(ItemId(10)));
        t.current = Some(ItemId(12));
        assert_eq!(neighbour(&t, true), Some(ItemId(2)));
        assert_eq!(neighbour(&t, false), Some(ItemId(11)));
        t.current = Some(ItemId(2));
        assert_eq!(neighbour(&t, true), None);
    }

    #[test]
    fn keyboard_up_and_down_walk_the_rows_on_screen() {
        let mut t = tab();
        assert_eq!(cursor_step(&t, true), Some(ItemId(1)), "nothing current");
        assert_eq!(cursor_step(&t, false), Some(ItemId(1)));
        t.current = Some(ItemId(10));
        assert_eq!(
            cursor_step(&t, true),
            Some(ItemId(11)),
            "into an open group, as the C++ tree does"
        );
        t.current = Some(ItemId(2));
        assert_eq!(cursor_step(&t, false), Some(ItemId(12)));
        assert_eq!(cursor_step(&t, true), None);
        t.items[1].group.as_mut().unwrap().expanded = false;
        assert_eq!(cursor_step(&t, false), Some(ItemId(10)));
    }

    #[test]
    fn heights() {
        let t = tab();
        assert_eq!(row_height(&t.items[0], false), 36.0);
        assert_eq!(row_height(&t.items[0], true), 21.0);
        assert_eq!(row_height(&t.items[1], false), 41.0, "one type line");
    }

    #[test]
    fn image_files() {
        assert!(is_image_file("C:\\pics\\Cue.JPG"));
        assert!(is_image_file("/tmp/a.png"));
        assert!(!is_image_file("/tmp/a.webp"));
        assert!(!is_image_file("/tmp/png"));
    }
}
