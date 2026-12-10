//! `Widgets/PanelHelper.h`'s shared panel menu entries: `createSizeModeMenu`,
//! `createAnchorMenu` and `addMoveActions`. Every side panel's ≡ menu starts
//! with them (Size Mode, Anchor, Move, then Span Left / Span Right / Unspan or
//! Span Less / Span More) and a separator, then the panel's own entries.
//!
//! The rules (which entries show, which are enabled, what each writes) read
//! the configuration through a `get` function, the way the C++ reads
//! `DatabaseManager::getConfigurationByName(..).getValue()`, and come back as
//! configuration rows to write. Every write is followed by a layout rebuild
//! (`EventManager::fireRebuildLayout`).
//!
//! Like the C++, these rules read the normal layout (`LayoutColumnOrder`,
//! `LayoutPanel1`..`4`) even in Simple Mode.
//!
//! With the `egui` feature, [`ui`] draws the entries inside a panel's menu.
//! The panel crates do not hold the configuration, so the window hands the
//! rows to the egui context each frame ([`ui::provide`]) and collects the
//! chosen entries after the panels ran ([`ui::take_requests`]).

/// `createSizeModeMenu`'s title.
pub const SIZE_MODE: &str = "Size Mode";
/// `createSizeModeMenu`'s choices: (label, stored value).
pub const SIZE_MODES: [(&str, &str); 3] = [
    ("Fixed", "fixed"),
    ("Resizable", "resizable"),
    ("Expanding", "expanding"),
];
/// The disabled line at the end of the Size Mode submenu.
pub const SETTINGS_HINT: &str = "Also in Settings > Panels > Layout";
/// `createAnchorMenu`'s title.
pub const ANCHOR: &str = "Anchor";
/// `createAnchorMenu`'s choices: (label, stored value).
pub const ANCHORS: [(&str, &str); 2] = [("Up", "up"), ("Down", "down")];
/// The Move submenu's title.
pub const MOVE: &str = "Move";
/// Move > Up.
pub const MOVE_UP: &str = "Up";
/// Move > Down.
pub const MOVE_DOWN: &str = "Down";
/// Move > Left.
pub const MOVE_LEFT: &str = "Left";
/// Move > Right.
pub const MOVE_RIGHT: &str = "Right";
/// Start spanning into the column on the left.
pub const SPAN_LEFT: &str = "Span Left";
/// Start spanning into the column on the right.
pub const SPAN_RIGHT: &str = "Span Right";
/// The span-less entry while the panel spans one column.
pub const UNSPAN: &str = "Unspan";
/// The span-less entry while the panel spans more than one column.
pub const SPAN_LESS: &str = "Span Less";
/// Span one more column.
pub const SPAN_MORE: &str = "Span More";

/// `PanelHelper::panelMode`: `fixed` when unset.
pub fn panel_mode(get: &dyn Fn(&str) -> String, panel_id: &str) -> String {
    let mode = get(&format!("PanelSizeMode_{panel_id}"));
    if mode.is_empty() {
        "fixed".to_string()
    } else {
        mode
    }
}

/// `PanelHelper::panelAnchor`: `up` when unset.
pub fn panel_anchor(get: &dyn Fn(&str) -> String, panel_id: &str) -> String {
    let anchor = get(&format!("PanelAnchor_{panel_id}"));
    if anchor.is_empty() {
        "up".to_string()
    } else {
        anchor
    }
}

/// `QString::split(",", Qt::SkipEmptyParts)`.
fn split_skip_empty(value: &str) -> Vec<String> {
    value
        .split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// `PanelHelper::columnOrder`.
fn column_order(get: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut order = get("LayoutColumnOrder");
    if order.is_empty() {
        order = "panel1,mainwindow,panel2".to_string();
    }
    split_skip_empty(&order)
}

/// `PanelHelper::columnDbKey`: the row holding a side column's panels.
pub fn column_db_key(col: &str) -> Option<&'static str> {
    match col {
        "panel1" => Some("LayoutPanel1"),
        "panel2" => Some("LayoutPanel2"),
        "panel3" => Some("LayoutPanel3"),
        "panel4" => Some("LayoutPanel4"),
        _ => None,
    }
}

/// `PanelHelper::columnWidgets`.
fn column_widgets(get: &dyn Fn(&str) -> String, col: &str) -> Vec<String> {
    column_db_key(col).map_or_else(Vec::new, |key| split_skip_empty(&get(key)))
}

/// Not the main column, and a side column the layout knows.
fn is_side(col: &str) -> bool {
    col != "mainwindow" && column_db_key(col).is_some()
}

/// `PanelHelper::findPanelColumn`: the side column holding the panel and its
/// place in it.
pub fn find_panel_column(get: &dyn Fn(&str) -> String, panel_id: &str) -> Option<(String, usize)> {
    column_order(get)
        .into_iter()
        .filter(|col| col != "mainwindow")
        .find_map(|col| {
            let idx = column_widgets(get, &col)
                .iter()
                .position(|w| w == panel_id)?;
            Some((col, idx))
        })
}

/// `PanelHelper::adjacentSidePanel`: the next side column that way
/// (-1 left, +1 right), past the main column.
fn adjacent_side_panel(cols: &[String], current: &str, direction: isize) -> Option<String> {
    let idx = cols.iter().position(|c| c == current)? as isize;
    let mut i = idx + direction;
    while i >= 0 && (i as usize) < cols.len() {
        let col = &cols[i as usize];
        if is_side(col) {
            return Some(col.clone());
        }
        i += direction;
    }
    None
}

/// `PanelHelper::directlyAdjacentSidePanel`: the column right next to it,
/// when that is a side column.
fn directly_adjacent_side_panel(
    cols: &[String],
    current: &str,
    direction: isize,
) -> Option<String> {
    let idx = cols.iter().position(|c| c == current)? as isize;
    let next = idx + direction;
    if next < 0 || next as usize >= cols.len() {
        return None;
    }
    let col = &cols[next as usize];
    is_side(col).then(|| col.clone())
}

/// `PanelHelper::panelSpanCount`: 0 for no span; `right` is an old way of
/// writing 1.
pub fn panel_span_count(get: &dyn Fn(&str) -> String, panel_id: &str) -> i32 {
    let value = get(&format!("PanelSpan_{panel_id}"));
    if value.is_empty() {
        return 0;
    }
    if value == "right" {
        return 1;
    }
    match qtcompat::to_int(&value) {
        Some(count) if count > 0 => count,
        _ => 0,
    }
}

/// `PanelHelper::panelSpanDirection`: `left`, or `right` for anything else.
pub fn panel_span_direction(get: &dyn Fn(&str) -> String, panel_id: &str) -> &'static str {
    if get(&format!("PanelSpanDir_{panel_id}")) == "left" {
        "left"
    } else {
        "right"
    }
}

/// `PanelHelper::maxSpanInDirection`: side columns next to `col` that way,
/// up to the main column.
fn max_span_in_direction(cols: &[String], col: &str, direction: &str) -> i32 {
    let Some(idx) = cols.iter().position(|c| c == col) else {
        return 0;
    };
    let count = if direction == "left" {
        cols[..idx].iter().rev().take_while(|c| is_side(c)).count()
    } else {
        cols[idx + 1..].iter().take_while(|c| is_side(c)).count()
    };
    count as i32
}

/// What the entries look like when the menu opens (`aboutToShow`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuState {
    /// The ticked Size Mode value.
    pub size_mode: String,
    /// The ticked Anchor value.
    pub anchor: String,
    /// Move > Up is enabled.
    pub move_up: bool,
    /// Move > Down is enabled.
    pub move_down: bool,
    /// Move > Left is enabled.
    pub move_left: bool,
    /// Move > Right is enabled.
    pub move_right: bool,
    /// Span Left is shown.
    pub span_left: bool,
    /// Span Right is shown.
    pub span_right: bool,
    /// The span-less entry's text when it is shown: Unspan or Span Less.
    pub span_less: Option<&'static str>,
    /// Span More is shown.
    pub span_more: bool,
}

impl MenuState {
    /// The `aboutToShow` handler and the submenus' ticks.
    pub fn read(get: &dyn Fn(&str) -> String, panel_id: &str) -> Self {
        let cols = column_order(get);
        let found = find_panel_column(get, panel_id);
        let (col, idx) = match &found {
            Some((col, idx)) => (col.as_str(), *idx),
            None => ("", 0),
        };
        let placed = found.is_some();
        let widgets = column_widgets(get, col);
        let span_count = panel_span_count(get, panel_id);
        let has_span = span_count > 0;

        let left_col = adjacent_side_panel(&cols, col, -1);
        let right_col = adjacent_side_panel(&cols, col, 1);
        let has_left = placed && directly_adjacent_side_panel(&cols, col, -1).is_some();
        let has_right = placed && directly_adjacent_side_panel(&cols, col, 1).is_some();
        let direction = panel_span_direction(get, panel_id);
        let max_dir = if placed {
            max_span_in_direction(&cols, col, direction)
        } else {
            0
        };

        Self {
            size_mode: panel_mode(get, panel_id),
            anchor: panel_anchor(get, panel_id),
            move_up: placed && idx > 0,
            move_down: placed && idx + 1 < widgets.len(),
            move_left: placed && left_col.is_some() && !has_span,
            move_right: placed && right_col.is_some() && !has_span,
            span_left: !has_span && has_left,
            span_right: !has_span && has_right,
            span_less: has_span.then_some(if span_count == 1 { UNSPAN } else { SPAN_LESS }),
            span_more: has_span && span_count < max_dir,
        }
    }
}

/// An entry the operator chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Size Mode > Fixed / Resizable / Expanding (the stored value).
    SizeMode(&'static str),
    /// Anchor > Up / Down (the stored value).
    Anchor(&'static str),
    /// Move > Up.
    MoveUp,
    /// Move > Down.
    MoveDown,
    /// Move > Left.
    MoveLeft,
    /// Move > Right.
    MoveRight,
    /// Span Left.
    SpanLeft,
    /// Span Right.
    SpanRight,
    /// Span More.
    SpanMore,
    /// Unspan / Span Less.
    SpanLess,
}

/// What `action` does: the configuration rows to write, in the C++'s order,
/// each batch followed by a layout rebuild. `None` when the C++ handler
/// returns early (nothing is written and the layout is not rebuilt).
pub fn writes(
    get: &dyn Fn(&str) -> String,
    panel_id: &str,
    action: Action,
) -> Option<Vec<(String, String)>> {
    let row = |name: String, value: String| (name, value);
    match action {
        Action::SizeMode(value) => Some(vec![row(
            format!("PanelSizeMode_{panel_id}"),
            value.to_string(),
        )]),
        Action::Anchor(value) => Some(vec![row(
            format!("PanelAnchor_{panel_id}"),
            value.to_string(),
        )]),
        Action::MoveUp => {
            let (col, idx) = find_panel_column(get, panel_id)?;
            if idx == 0 {
                return None;
            }
            let mut widgets = column_widgets(get, &col);
            widgets.swap(idx, idx - 1);
            Some(vec![row(
                column_db_key(&col)?.to_string(),
                widgets.join(","),
            )])
        }
        Action::MoveDown => {
            let (col, idx) = find_panel_column(get, panel_id)?;
            let mut widgets = column_widgets(get, &col);
            if idx + 1 >= widgets.len() {
                return None;
            }
            widgets.swap(idx, idx + 1);
            Some(vec![row(
                column_db_key(&col)?.to_string(),
                widgets.join(","),
            )])
        }
        Action::MoveLeft | Action::MoveRight => {
            let direction = if action == Action::MoveLeft { -1 } else { 1 };
            let (col, idx) = find_panel_column(get, panel_id)?;
            let target = adjacent_side_panel(&column_order(get), &col, direction)?;
            let mut source = column_widgets(get, &col);
            source.remove(idx);
            let mut destination = column_widgets(get, &target);
            destination.push(panel_id.to_string());
            Some(vec![
                row(column_db_key(&col)?.to_string(), source.join(",")),
                row(column_db_key(&target)?.to_string(), destination.join(",")),
            ])
        }
        Action::SpanLeft | Action::SpanRight => Some(vec![
            row(
                format!("PanelSpanDir_{panel_id}"),
                if action == Action::SpanLeft {
                    "left"
                } else {
                    "right"
                }
                .to_string(),
            ),
            row(format!("PanelSpan_{panel_id}"), "1".to_string()),
        ]),
        Action::SpanMore => Some(vec![row(
            format!("PanelSpan_{panel_id}"),
            (panel_span_count(get, panel_id) + 1).to_string(),
        )]),
        Action::SpanLess => {
            let next = panel_span_count(get, panel_id) - 1;
            let mut rows = vec![row(
                format!("PanelSpan_{panel_id}"),
                if next > 0 {
                    next.to_string()
                } else {
                    String::new()
                },
            )];
            if next <= 0 {
                rows.push(row(format!("PanelSpanDir_{panel_id}"), String::new()));
            }
            Some(rows)
        }
    }
}

/// Whether a configuration row is one these rules read: the shell hands
/// only these to [`ui::provide`].
pub fn reads_row(name: &str) -> bool {
    name == "LayoutColumnOrder"
        || name.starts_with("LayoutPanel")
        || name.starts_with("PanelSizeMode_")
        || name.starts_with("PanelAnchor_")
        || name.starts_with("PanelSpan_")
        || name.starts_with("PanelSpanDir_")
}

/// Drawing the entries inside a panel's ≡ menu.
#[cfg(feature = "egui")]
pub mod ui {
    use super::{
        Action, MenuState, ANCHOR, ANCHORS, MOVE, MOVE_DOWN, MOVE_LEFT, MOVE_RIGHT, MOVE_UP,
        SETTINGS_HINT, SIZE_MODE, SIZE_MODES, SPAN_LEFT, SPAN_MORE, SPAN_RIGHT,
    };
    use std::collections::BTreeMap;
    use std::sync::Arc;

    /// The configuration rows the entries read, as the window last provided them.
    pub type Rows = Arc<BTreeMap<String, String>>;

    fn source_id() -> egui::Id {
        egui::Id::unique("caspar_common::panel_layout_menu::source")
    }

    fn requests_id() -> egui::Id {
        egui::Id::unique("caspar_common::panel_layout_menu::requests")
    }

    /// The window: the rows [`super::reads_row`] accepts, for this frame's
    /// menus. Without it (a panel's own example) the entries are not drawn.
    pub fn provide(ctx: &egui::Context, rows: Rows) {
        ctx.data_mut(|d| d.insert_temp(source_id(), rows));
    }

    /// The window, after the panels ran: the entries chosen this frame, as
    /// (panel id, action).
    pub fn take_requests(ctx: &egui::Context) -> Vec<(String, Action)> {
        ctx.data_mut(|d| d.remove_temp::<Vec<(String, Action)>>(requests_id()))
            .unwrap_or_default()
    }

    fn push(ui: &egui::Ui, panel_id: &str, action: Action) {
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<(String, Action)>>(requests_id())
                .push((panel_id.to_string(), action));
        });
        ui.close();
    }

    /// `PanelHelper::addMoveActions` and the separator after it, at the top
    /// of the panel `panel_id`'s ≡ menu. Draws nothing when the window has
    /// not provided its configuration.
    pub fn entries(ui: &mut egui::Ui, panel_id: &str) {
        let Some(rows) = ui.ctx().data(|d| d.get_temp::<Rows>(source_id())) else {
            return;
        };
        let get = |name: &str| rows.get(name).cloned().unwrap_or_default();
        let state = MenuState::read(&get, panel_id);

        crate::menu::menu_button(ui, SIZE_MODE, |ui| {
            for (label, value) in SIZE_MODES {
                if crate::menu::radio_entry(ui, state.size_mode == value, label).clicked() {
                    push(ui, panel_id, Action::SizeMode(value));
                }
            }
            crate::menu::separator(ui);
            crate::menu::Item::new(SETTINGS_HINT).enabled(false).ui(ui);
        });
        crate::menu::menu_button(ui, ANCHOR, |ui| {
            for (label, value) in ANCHORS {
                if crate::menu::radio_entry(ui, state.anchor == value, label).clicked() {
                    push(ui, panel_id, Action::Anchor(value));
                }
            }
        });
        crate::menu::menu_button(ui, MOVE, |ui| {
            for (enabled, label, action) in [
                (state.move_up, MOVE_UP, Action::MoveUp),
                (state.move_down, MOVE_DOWN, Action::MoveDown),
            ] {
                if crate::menu::Item::new(label)
                    .enabled(enabled)
                    .ui(ui)
                    .clicked()
                {
                    push(ui, panel_id, action);
                }
            }
            crate::menu::separator(ui);
            for (enabled, label, action) in [
                (state.move_left, MOVE_LEFT, Action::MoveLeft),
                (state.move_right, MOVE_RIGHT, Action::MoveRight),
            ] {
                if crate::menu::Item::new(label)
                    .enabled(enabled)
                    .ui(ui)
                    .clicked()
                {
                    push(ui, panel_id, action);
                }
            }
        });

        crate::menu::separator(ui);
        // Hidden actions take no room in a QMenu, so only the shown ones are drawn.
        let span_less = state.span_less.map(|label| (label, Action::SpanLess));
        for (label, action) in [
            state.span_left.then_some((SPAN_LEFT, Action::SpanLeft)),
            state.span_right.then_some((SPAN_RIGHT, Action::SpanRight)),
            span_less,
            state.span_more.then_some((SPAN_MORE, Action::SpanMore)),
        ]
        .into_iter()
        .flatten()
        {
            if crate::menu::entry(ui, label).clicked() {
                push(ui, panel_id, action);
            }
        }
        // The panel's own `addSeparator()` after `addMoveActions`.
        crate::menu::separator(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn config(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn state(rows: &[(&str, &str)], id: &str) -> MenuState {
        let c = config(rows);
        MenuState::read(&|k| c.get(k).cloned().unwrap_or_default(), id)
    }

    fn act(rows: &[(&str, &str)], id: &str, action: Action) -> Option<Vec<(String, String)>> {
        let c = config(rows);
        writes(&|k| c.get(k).cloned().unwrap_or_default(), id, action)
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    const THREE_SIDES: &[(&str, &str)] = &[
        ("LayoutColumnOrder", "panel1,panel3,mainwindow,panel2"),
        ("LayoutPanel1", "Library,Preview"),
        ("LayoutPanel3", "Inspector"),
        ("LayoutPanel2", "Clock,Activity"),
    ];

    #[test]
    fn the_size_mode_and_anchor_ticks_default_to_fixed_and_up() {
        let s = state(THREE_SIDES, "Library");
        assert_eq!(s.size_mode, "fixed");
        assert_eq!(s.anchor, "up");
        let s = state(
            &[
                ("PanelSizeMode_Library", "expanding"),
                ("PanelAnchor_Library", "down"),
            ],
            "Library",
        );
        assert_eq!(
            (s.size_mode.as_str(), s.anchor.as_str()),
            ("expanding", "down")
        );
    }

    #[test]
    fn move_is_enabled_by_the_panels_place() {
        let s = state(THREE_SIDES, "Library");
        assert!(!s.move_up && s.move_down, "first of two");
        assert!(!s.move_left, "nothing left of panel1");
        assert!(s.move_right, "panel3 is to the right");
        let s = state(THREE_SIDES, "Activity");
        assert!(s.move_up && !s.move_down);
        assert!(s.move_left, "past the main column to panel3");
        assert!(!s.move_right);
    }

    #[test]
    fn a_panel_in_no_column_has_everything_off() {
        let s = state(THREE_SIDES, "Shotbox");
        assert!(!s.move_up && !s.move_down && !s.move_left && !s.move_right);
        assert!(!s.span_left && !s.span_right && !s.span_more);
        assert_eq!(s.span_less, None);
    }

    #[test]
    fn span_left_and_right_need_a_side_column_right_next_to_it() {
        let s = state(THREE_SIDES, "Library");
        assert!(!s.span_left);
        assert!(s.span_right, "panel3 is next to panel1");
        let s = state(THREE_SIDES, "Inspector");
        assert!(s.span_left);
        assert!(!s.span_right, "the main column is in the way");
        let s = state(THREE_SIDES, "Clock");
        assert!(!s.span_left && !s.span_right, "panel2 is alone on its side");
    }

    #[test]
    fn a_span_of_one_shows_unspan_and_more_shows_span_less() {
        let mut rows = THREE_SIDES.to_vec();
        rows.push(("PanelSpan_Library", "1"));
        let s = state(&rows, "Library");
        assert_eq!(s.span_less, Some("Unspan"));
        assert!(
            !s.span_left && !s.span_right,
            "no Span Left/Right while spanning"
        );
        assert!(
            !s.move_left && !s.move_right,
            "a spanned panel does not move sideways"
        );
        assert!(!s.span_more, "only one column to the right");

        let rows = [
            (
                "LayoutColumnOrder",
                "panel1,panel3,panel4,mainwindow,panel2",
            ),
            ("LayoutPanel1", "Library"),
            ("PanelSpan_Library", "1"),
        ];
        assert!(state(&rows, "Library").span_more, "panel4 is free to take");
        let rows = [
            (
                "LayoutColumnOrder",
                "panel1,panel3,panel4,mainwindow,panel2",
            ),
            ("LayoutPanel1", "Library"),
            ("PanelSpan_Library", "2"),
        ];
        let s = state(&rows, "Library");
        assert_eq!(s.span_less, Some("Span Less"));
        assert!(!s.span_more, "no third column on that side");
    }

    #[test]
    fn span_more_counts_in_the_spans_own_direction() {
        let rows = [
            (
                "LayoutColumnOrder",
                "panel1,panel3,panel4,mainwindow,panel2",
            ),
            ("LayoutPanel4", "Library"),
            ("PanelSpan_Library", "1"),
            ("PanelSpanDir_Library", "left"),
        ];
        assert!(state(&rows, "Library").span_more, "two columns to the left");
        let rows = [
            (
                "LayoutColumnOrder",
                "panel1,panel3,panel4,mainwindow,panel2",
            ),
            ("LayoutPanel4", "Library"),
            ("PanelSpan_Library", "1"),
        ];
        assert!(
            !state(&rows, "Library").span_more,
            "right is the main column"
        );
    }

    #[test]
    fn an_old_right_value_is_a_span_of_one_and_junk_is_none() {
        let mut rows = THREE_SIDES.to_vec();
        rows.push(("PanelSpan_Library", "right"));
        assert_eq!(state(&rows, "Library").span_less, Some("Unspan"));
        let mut rows = THREE_SIDES.to_vec();
        rows.push(("PanelSpan_Library", "x"));
        assert_eq!(state(&rows, "Library").span_less, None);
        let mut rows = THREE_SIDES.to_vec();
        rows.push(("PanelSpan_Library", " 2 "));
        assert_eq!(
            state(&rows, "Library").span_less,
            Some("Span Less"),
            "QString::toInt skips the spaces"
        );
    }

    #[test]
    fn the_default_column_order_is_panel1_main_panel2() {
        let rows = [("LayoutPanel1", "Library"), ("LayoutPanel2", "Clock")];
        let s = state(&rows, "Library");
        assert!(s.move_right, "panel2, past the main column");
        assert!(!s.span_right);
    }

    #[test]
    fn size_mode_and_anchor_write_their_row() {
        assert_eq!(
            act(&[], "Clock", Action::SizeMode("resizable")),
            Some(pairs(&[("PanelSizeMode_Clock", "resizable")]))
        );
        assert_eq!(
            act(&[], "Clock", Action::Anchor("down")),
            Some(pairs(&[("PanelAnchor_Clock", "down")]))
        );
    }

    #[test]
    fn move_up_and_down_swap_in_the_column() {
        assert_eq!(
            act(THREE_SIDES, "Preview", Action::MoveUp),
            Some(pairs(&[("LayoutPanel1", "Preview,Library")]))
        );
        assert_eq!(
            act(THREE_SIDES, "Clock", Action::MoveDown),
            Some(pairs(&[("LayoutPanel2", "Activity,Clock")]))
        );
        assert_eq!(act(THREE_SIDES, "Library", Action::MoveUp), None);
        assert_eq!(act(THREE_SIDES, "Activity", Action::MoveDown), None);
        assert_eq!(act(THREE_SIDES, "Shotbox", Action::MoveUp), None);
    }

    #[test]
    fn move_left_and_right_go_to_the_end_of_the_next_side_column() {
        assert_eq!(
            act(THREE_SIDES, "Library", Action::MoveRight),
            Some(pairs(&[
                ("LayoutPanel1", "Preview"),
                ("LayoutPanel3", "Inspector,Library"),
            ]))
        );
        assert_eq!(
            act(THREE_SIDES, "Clock", Action::MoveLeft),
            Some(pairs(&[
                ("LayoutPanel2", "Activity"),
                ("LayoutPanel3", "Inspector,Clock"),
            ]))
        );
        assert_eq!(act(THREE_SIDES, "Library", Action::MoveLeft), None);
    }

    #[test]
    fn span_actions_write_count_and_direction() {
        assert_eq!(
            act(THREE_SIDES, "Library", Action::SpanRight),
            Some(pairs(&[
                ("PanelSpanDir_Library", "right"),
                ("PanelSpan_Library", "1")
            ]))
        );
        assert_eq!(
            act(THREE_SIDES, "Inspector", Action::SpanLeft),
            Some(pairs(&[
                ("PanelSpanDir_Inspector", "left"),
                ("PanelSpan_Inspector", "1")
            ]))
        );
        let rows = [("PanelSpan_Library", "1"), ("PanelSpanDir_Library", "left")];
        assert_eq!(
            act(&rows, "Library", Action::SpanMore),
            Some(pairs(&[("PanelSpan_Library", "2")]))
        );
        assert_eq!(
            act(&rows, "Library", Action::SpanLess),
            Some(pairs(&[
                ("PanelSpan_Library", ""),
                ("PanelSpanDir_Library", "")
            ])),
            "Unspan clears the direction too"
        );
        let rows = [("PanelSpan_Library", "2")];
        assert_eq!(
            act(&rows, "Library", Action::SpanLess),
            Some(pairs(&[("PanelSpan_Library", "1")]))
        );
    }

    #[test]
    fn the_rows_handed_to_the_menus() {
        for name in [
            "LayoutColumnOrder",
            "LayoutPanel3",
            "PanelSizeMode_Clock",
            "PanelAnchor_Clock",
            "PanelSpan_Clock",
            "PanelSpanDir_Clock",
        ] {
            assert!(reads_row(name), "{name}");
        }
        for name in [
            "SimpleLayoutPanel1",
            "ClockPanelHeight",
            "PanelCollapsed_Clock",
        ] {
            assert!(!reads_row(name), "{name}");
        }
    }
}
