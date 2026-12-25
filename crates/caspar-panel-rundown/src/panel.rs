//! The egui panel: search bar, one or two panes of rundown tabs, each with its
//! tree of rows and its timing bar.
//!
//! Geometry follows the original's forms: a 55 px channel badge, the label at
//! x 99 on the first line, five fixed columns from x 99 on the second, status
//! icons floating at the right and an 8 px active strip at the edge.

use caspar_common::cursor::QtCursor;
use caspar_common::tool_tip::QtToolTip;
use std::collections::{HashMap, HashSet};

use caspar_common::contrast::readable_text_egui;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::animation::{active_color, autostep_color, Flash, AUTOPLAY_HIGHLIGHT};
use crate::colours::parse_style_color;
use crate::format::{self, GroupBadge, GroupTypeCounts};
use crate::icons;
use crate::keys::{self, Key, KeyCommand, Modifiers};
use crate::markers::{self, BADGE_WIDTH};
use crate::menus::{self, ContextCommand, RundownCommand};
use crate::model::{
    DisplaySettings, DragPayload, Highlight, ItemId, MouseButton, Pane, RevealSelect,
    RundownAction, RundownItem, RundownTab, RundownView, RundownViewModel, SplitOrientation, TabId,
    TabRow,
};
use crate::palette::{COLORIZE_MENU, DEFAULT_GROUP_COLOR};
use crate::rows::{self, StatusIcon, VisibleRow};
use crate::search::SearchState;
use crate::tabs::{self, CloseEffect};
use crate::timing::{self, Timing};
use caspar_common::drag_look::{self, AutoScroll, ScrollBar, ScrollView};
use caspar_common::drop_rules::{self, Place};
use caspar_common::id_hash::IdMap;
use caspar_common::page_keys;
use qtcompat::color::Rgba;

/// The badge's old width in the forms; everything right of it moved by the
/// difference when the badge grew.
const BADGE_SHIFT: f32 = BADGE_WIDTH - 18.0;
const LABEL_X: f32 = 62.0 + BADGE_SHIFT;
const ICON_X: f32 = 22.0 + BADGE_SHIFT;
const BOTTOM_Y: f32 = 19.0;
const ACTIVE_STRIP: f32 = 8.0;
const INDENTATION: f32 = 20.0;
const TIMING_BAR_HEIGHT: f32 = 24.0;

const DROP_LINE: Color32 = Color32::from_rgb(45, 140, 255);

/// Per-panel state that is the view's own: what is typed, what is flashing.
#[derive(Default)]
struct ViewState {
    search: SearchState,
    hard_out_text: HashMap<TabId, String>,
    /// Rows flashing, by tab and row: row numbers repeat in every tab.
    flashes: IdMap<TabRow, Flash>,
    /// The play count each row had when last drawn, by tab and row.
    play_counts: IdMap<TabRow, u64>,
    /// Each gateway row's exit buttons as last built: the exits and the
    /// buttons' width, which `rebuildExitButtons` fixes when it builds them
    /// (see [`exit_buttons_width`]).
    exit_buttons: HashMap<TabRow, (crate::model::Gateway, String, f32)>,
    /// The tab each pane drew last frame: a tab coming into view starts
    /// from what its rows are now, as a hidden `RundownTreeWidget` ran its
    /// own flashes out of sight.
    shown: HashMap<usize, TabId>,
    /// The open tabs, to forget the rows of a closed one.
    open_tabs: Vec<TabId>,
    /// How high each tab's tree showed last frame: what Page Up/Down move by.
    viewports: HashMap<TabId, f32>,
    /// See [`RundownPanel::set_release_outline`].
    release_outline: Option<Color32>,
    double_tap: keys::DoubleTap,
    /// The current row last drawn, by tab: a new one is scrolled into view.
    last_current: HashMap<TabId, Option<ItemId>>,
    /// The last mouse press on a row, waiting for Qt's delayed scroll.
    pressed: Option<Pressed>,
    /// The last [`ScrollRequest::serial`](crate::model::ScrollRequest) each
    /// tab's tree acted on.
    scroll_serials: HashMap<TabId, u64>,
    /// The Custom Delay... dialog while it is open: the tab it was opened
    /// on and the number in it.
    auto_loop_dialog: Option<(TabId, i32)>,
    /// Each pane's timing, worked out again every frame into the same
    /// buffers.
    timings: [Timing; 2],
    /// The trees a drag is over now: entering one is logged once, as the
    /// original's `dragEnterEvent` is.
    drags_inside: HashSet<TabId>,
    /// The panes a tab drag is over now (`QEvent::DragEnter` on a pane).
    tab_drags_over: HashSet<usize>,
    /// The mouse on the trees: presses held and the last press, for
    /// double clicks.
    mouse: TreeMouse,
    /// Each tree's scroll area as last drawn: content height, view height
    /// and offset, for the Qt scroll bar beside it.
    scroll: HashMap<TabId, (f32, f32, f32)>,
    /// An offset the scroll bar asked for, put on the area next frame.
    scroll_to: HashMap<TabId, f32>,
    /// The split as last drawn: its orientation and the first pane's share
    /// of the room beside the handle (`QSplitter::sizes`), half when the
    /// split opens, then where the handle was dragged.
    split_share: Option<(SplitOrientation, f32)>,
    /// Each tree's auto-scroll and drop line under a drag.
    drag_scroll: HashMap<TabId, DragScroll>,
    /// Each tree's viewport, content height and offset last frame.
    scroll_geometry: HashMap<TabId, ScrollGeometry>,
    /// Each pane's tab bar slide (`QTabBar::setMovable`).
    tab_slides: HashMap<usize, drag_look::TabSlide<TabId>>,
}

/// A tree under a drag: Qt's auto-scroll, and the drop line where the last
/// drag move put it.
#[derive(Default)]
struct DragScroll {
    auto: AutoScroll,
    /// Where the last drag move was, in the viewport (whole pixels, as
    /// Qt's): a frame with the pointer elsewhere is a drag move.
    last_pos: Option<(i32, i32)>,
    /// The drop line, from the viewport's top. `RundownTreeBaseWidget`
    /// works its rectangle out in `dragMoveEvent` only, so while the tree
    /// auto-scrolls under a still cursor the line stays where it was on the
    /// screen and the rows move past it.
    line: Option<f32>,
}

#[derive(Clone, Copy)]
struct ScrollGeometry {
    viewport: Rect,
    content_height: f32,
    offset: f32,
}

/// A mouse press on a row (`QAbstractItemView::mousePressEvent`): the row it
/// makes current is not scrolled to then, but [`delayed_auto_scroll_ms`]
/// later, if it is still current and no key was pressed in between.
///
/// [`delayed_auto_scroll_ms`]: caspar_common::scroll_to::delayed_auto_scroll_ms
#[derive(Debug, Clone, Copy)]
struct Pressed {
    tab: TabId,
    item: ItemId,
    /// `egui::InputState::time` of the press.
    at: f64,
}

/// What the trees remember of the mouse between frames.
#[derive(Default)]
struct TreeMouse {
    /// Buttons pressed on a tree and not yet released: the tree has the
    /// mouse until they come up (Qt's implicit grab).
    held: HashMap<MouseButton, TabId>,
    /// A row drag started since the press: `QDrag::exec` takes the release.
    dragging: bool,
    /// The last press on a tree (time, button, where, tab, whether it was
    /// already the second of a double click).
    last_press: Option<(f64, egui::PointerButton, Pos2, TabId, bool)>,
}

/// How wide the outline over a row a held release hotkey will fire is
/// (`border: 3px solid` in `MainWindow::updateReleaseHint`).
pub const RELEASE_OUTLINE_WIDTH: f32 = 3.0;

/// Whether a row carries the release outline: the selected rows of the
/// rundown in front, while a release hotkey is held.
pub fn has_release_outline(outline: Option<Color32>, selected: bool, focused: bool) -> bool {
    outline.is_some() && selected && focused
}

/// The rundown panel over a model.
pub struct RundownPanel<M: RundownViewModel> {
    /// The model.
    pub model: M,
    state: ViewState,
}

impl<M: RundownViewModel> RundownPanel<M> {
    /// A panel over `model`.
    pub fn new(model: M) -> Self {
        Self {
            model,
            state: ViewState::default(),
        }
    }

    /// While a release hotkey is held (`MainWindow::updateReleaseHint`): the
    /// colour of the outline over each row it will fire, which are the
    /// selected rows of the rundown in front. `None` takes the outlines
    /// away (`clearReleaseHint`).
    pub fn set_release_outline(&mut self, colour: Option<Color32>) {
        self.state.release_outline = colour;
    }

    /// Whether the Custom Delay... box is up.
    pub fn custom_delay_open(&self) -> bool {
        self.state.auto_loop_dialog.is_some()
    }

    /// Opens the Custom Delay... box on `tab` at `seconds`, as its menu
    /// entry does (for tests that need the box without the menu).
    pub fn open_custom_delay(&mut self, tab: TabId, seconds: i32) {
        self.state.auto_loop_dialog = Some((tab, seconds));
    }

    /// Takes the Custom Delay... box down as Cancel does.
    pub fn close_custom_delay(&mut self) {
        self.state.auto_loop_dialog = None;
    }

    /// `RundownWidget::hideSearch` (Esc in the search field): the search is
    /// emptied and the focus goes back to the tree of the focused pane's
    /// current tab.
    pub fn hide_search(&mut self, ctx: &egui::Context) {
        self.state.search.clear();
        let view = self.model.view();
        if let Some(tab) = view
            .panes
            .get(view.focused_pane)
            .and_then(|pane| pane.tabs.get(pane.current))
        {
            focus_tree(ctx, tab.id);
        }
    }

    /// The text in the search field.
    pub fn search_text(&self) -> &str {
        &self.state.search.text
    }

    /// The matches of the search field's text, in order.
    pub fn search_hits(&self) -> &[crate::search::SearchHit] {
        &self.state.search.hits
    }

    /// The label beside the search arrows: "2 of 5", "0 of 0" or nothing.
    pub fn search_count_label(&self) -> String {
        self.state.search.count_label()
    }

    /// Draws the panel for one frame and passes what was done to the model.
    pub fn ui(&mut self, ui: &mut Ui) {
        let Self { model, state } = self;
        let mut actions = Vec::new();
        {
            let view = model.view();
            let now = model.now_seconds();
            forget_closed_tabs(view, state);
            if view.split.is_some() && view.panes.len() > 1 {
                double_tap(ui, view, state, &mut actions);
            }
            // RundownWidget.ui's `verticalLayout`: spacing 0, top margin 1;
            // the search bar, the tab row, its line and the first row follow
            // each other with no gap (item 406: the first row at the C++
            // client's pixel).
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(SEARCH_BAR_TOP_MARGIN);
            search_bar(ui, view, state, &mut actions);
            match view.split {
                Some(orientation) if view.panes.len() > 1 => {
                    split_ui(ui, view, orientation, state, &mut actions, now);
                }
                _ => {
                    state.split_share = None;
                    pane_ui(ui, view, 0, state, &mut actions, now);
                }
            }
        }
        custom_delay_dialog(ui.ctx(), &mut state.auto_loop_dialog, &mut actions);
        for action in actions {
            model.apply(action);
        }
    }
}

/// `autoLoopDelayCustomTriggered`'s `QInputDialog::getInt`: OK sets the
/// number on the selected rows (as Every N seconds does), Cancel or Esc
/// does nothing.
fn custom_delay_dialog(
    ctx: &egui::Context,
    dialog: &mut Option<(TabId, i32)>,
    actions: &mut Vec<RundownAction>,
) {
    use menus::custom_delay;
    let Some((tab, value)) = dialog.as_mut() else {
        return;
    };
    let tab = *tab;
    // QInputDialog::getInt: the spin box has focus, Enter is OK, Esc cancels.
    let answer = caspar_common::dialog::input_box(
        ctx,
        egui::Id::unique("rundown_auto_loop_custom_delay"),
        custom_delay::TITLE,
        custom_delay::LABEL,
        |ui| {
            let width = ui.available_width();
            ui.add(
                caspar_widgets::SpinBox::new(value)
                    .range(custom_delay::MIN..=custom_delay::MAX)
                    .step(1.0)
                    .width(width),
            )
        },
    );
    if let Some(ok) = answer {
        if ok {
            actions.push(RundownAction::ContextMenu {
                tab,
                command: ContextCommand::SetAutoLoopDelay(*value),
            });
        }
        *dialog = None;
    }
}

/// `RundownWidget::eventFilter`: in split view a double tap of Left or Right,
/// anywhere in the window, moves to the other pane; the second tap is eaten.
fn double_tap(
    ui: &mut Ui,
    view: &RundownView,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
) {
    let (events, now) = ui.input(|i| (i.events.clone(), i.time));
    for event in events {
        let egui::Event::Key {
            key, pressed: true, ..
        } = event
        else {
            continue;
        };
        let arrow = match key {
            egui::Key::ArrowLeft => Some(false),
            egui::Key::ArrowRight => Some(true),
            _ => None,
        };
        if keys::double_tap_pane(&mut state.double_tap, arrow, now) {
            let other = if view.focused_pane == 0 { 1 } else { 0 };
            actions.push(RundownAction::FocusPane(other));
            ui.input_mut(|i| {
                i.events.retain(
                    |e| !matches!(e, egui::Event::Key { key: k, pressed: true, .. } if *k == key),
                )
            });
        }
    }
}

/// The "Find in all rundowns..." field. The window's Ctrl+F
/// (`QKeySequence::Find`, `RundownWidget::showSearch`) gives it the focus.
pub fn search_field_id() -> Id {
    stable_id("rundown-search")
}

/// `RundownWidget::showSearch` (Ctrl+F): the search field takes the focus
/// with all its text selected, so typing starts a new search.
pub fn show_search(ctx: &egui::Context) {
    ctx.memory_mut(|m| m.request_focus(search_field_id()));
    ctx.data_mut(|d| d.insert_temp(select_all_key(), ()));
}

fn select_all_key() -> Id {
    stable_id("rundown-search-select-all")
}

/// The ids of the search bar's ▲ and ▼ (`searchPrevButton`,
/// `searchNextButton`) as last drawn, for telling where the focus is.
pub fn search_button_ids(ctx: &egui::Context) -> Option<(Id, Id)> {
    ctx.data(|d| d.get_temp::<(Id, Id)>(stable_id("rundown-search-buttons")))
}

fn search_bar(
    ui: &mut Ui,
    view: &RundownView,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| d.insert_temp(search_bar_key(), pass));
    let field_id = search_field_id();
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        show_search(ui.ctx());
    }
    // showSearch's selectAll: the next key typed replaces the text.
    let select_all = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<()>(select_all_key()))
        .is_some();
    // setupSearchBar: a fixed 26 px row, margins 4,2,4,2, spacing 4; field
    // (stretch 1), ▲, ▼, count label, added left to right so Tab goes
    // field → ▲ → ▼. Measured on the C++ client, the field's 22 px frame
    // sits 3 px under the row's top and 1 px over its bottom (item 406).
    let (bar, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), SEARCH_BAR_HEIGHT),
        Sense::hover(),
    );
    let inside = Rect::from_min_max(bar.min + vec2(4.0, 3.0), bar.max - vec2(4.0, 1.0));
    // A child that does not move the panel's cursor: the row is exactly
    // 26 px whatever the field's own height comes out at.
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inside)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let ui = &mut row;
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut reveal = None;
    let fixed = 28.0 + 28.0 + 70.0 + 3.0 * 4.0;
    let width = (ui.available_width() - fixed).max(40.0);
    let edit = caspar_common::line_edit::line_edit_with_clear(ui, &mut state.search.text, |edit| {
        edit.id(field_id)
            .select_all(select_all)
            .hint_text("Find in all rundowns...")
            .desired_width(width)
            .configure(|e| e.min_size(vec2(0.0, 20.0)))
    });
    let response = &edit.response;
    // The placeholder is the field's only text (Qt reads it too).
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_label("Find in all rundowns");
    });
    if edit.changed() {
        reveal = state.search.update(&view.panes);
    } else if let Some(first) = state.search.panes_changed(&view.panes) {
        reveal = first;
    }
    if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.search.clear();
        response.surrender_focus();
    }
    // returnPressed (the field keeps the focus, as in Qt).
    if edit.return_pressed {
        reveal = state.search.next();
    }
    // QPushButtons: a click (or Space on the focused button)
    // takes the focus, then landing on a match gives it back to
    // the field (navigateToSearchResult's setFocus). With no
    // match the button keeps it.
    // A match whose tab has left its pane is not shown, and the clicked
    // button keeps the focus then too.
    //
    // Return or Enter on a focused arrow does nothing: a QPushButton outside
    // a dialog is not autoDefault, so only Space clicks it (egui clicks a
    // focused button on Enter as well).
    if let Some((p, n)) = search_button_ids(ui.ctx()) {
        if ui.memory(|m| m.has_focus(p) || m.has_focus(n)) {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Enter,
                            ..
                        }
                    )
                })
            });
        }
    }
    let panes = &view.panes;
    let mut pressed =
        |button: egui::Response, step: fn(&mut SearchState) -> Option<crate::search::SearchHit>| {
            if button.clicked() {
                let hit = step(&mut state.search);
                match hit {
                    Some(hit) if SearchState::shown_in(panes, &hit) => {
                        response.request_focus();
                        reveal = Some(hit);
                    }
                    _ => button.request_focus(),
                }
            }
            button.id
        };
    let prev = pressed(
        ui.add_sized([28.0, 20.0], egui::Button::new("\u{25b2}"))
            .accessible_name("Find previous"),
        SearchState::prev,
    );
    let next = pressed(
        ui.add_sized([28.0, 20.0], egui::Button::new("\u{25bc}"))
            .accessible_name("Find next"),
        SearchState::next,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(stable_id("rundown-search-buttons"), (prev, next)));
    if let Some(hit) = reveal.filter(|hit| SearchState::shown_in(&view.panes, hit)) {
        state.search.landed();
        // navigateToSearchResult ends every landing with
        // searchLineEdit->setFocus(): after typing, Return, an arrow, and the
        // search again when the split opens or closes.
        response.request_focus();
        actions.push(RundownAction::Reveal {
            pane: hit.pane,
            tab: hit.tab,
            item: hit.item,
            select: RevealSelect::from_modifiers(ui.input(|i| i.modifiers)),
        });
    }
    ui.add_sized([70.0, 20.0], egui::Label::new(state.search.count_label()));
}

/// `setupSearchBar`'s row: `setFixedHeight(26)`.
const SEARCH_BAR_HEIGHT: f32 = 26.0;

/// `RundownWidget.ui`'s `verticalLayout` top margin, over the search bar.
const SEARCH_BAR_TOP_MARGIN: f32 = 1.0;

fn pane_ui(
    ui: &mut Ui,
    view: &RundownView,
    pane_index: usize,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
    now: i32,
) {
    let Some(pane) = view.panes.get(pane_index) else {
        return;
    };
    let total_tabs: usize = view.panes.iter().map(|p| p.tabs.len()).sum();
    // A tab from the other pane may land anywhere on this one, not only on
    // its bar (`setAcceptDrops` on the pane and its bar).
    let pane_rect = ui.available_rect_before_wrap();
    // Read before the bar: a tab let go on the bar is taken there.
    let tab_drag = egui::DragAndDrop::payload::<TabDrag>(ui.ctx()).map(|d| *d);
    tab_bar(ui, view, pane, pane_index, total_tabs, state, actions);
    // The tree starts right under the line the tabs stand on.
    let released = ui.input(|i| i.pointer.any_released());
    let over = ui
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| pane_rect.contains(p));
    if let Some(drag) = tab_drag.filter(|_| over) {
        if tab_drop(drag, pane_index, None, view.split.is_some()).is_some() {
            caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragMove);
        }
    }
    match tab_drag.filter(|_| over) {
        Some(drag) => {
            if released {
                state.tab_drags_over.remove(&pane_index);
                log_tab_drag(true, pane_index, drag);
            } else if state.tab_drags_over.insert(pane_index) {
                log_tab_drag(false, pane_index, drag);
            }
        }
        None => {
            state.tab_drags_over.remove(&pane_index);
        }
    }
    if released && over {
        if let Some(drag) = egui::DragAndDrop::payload::<TabDrag>(ui.ctx()) {
            if let Some(action) = tab_drop(*drag, pane_index, None, view.split.is_some()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                actions.push(action);
            }
        }
    }

    let Some(tab) = pane.tabs.get(pane.current) else {
        return;
    };
    let focused = view.focused_pane == pane_index;

    let tree_height = (ui.available_height() - TIMING_BAR_HEIGHT).max(0.0);
    let mut timing = std::mem::take(&mut state.timings[pane_index.min(1)]);
    timing::compute_into(tab, &view.settings, &mut timing);
    let (tree_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), tree_height), Sense::hover());
    // Curve's box round the tree takes a pixel off its left, right and
    // bottom (the tab row's line is its top).
    let frame = view.settings.tree.frame.map(rgba);
    let inside = match frame {
        Some(_) => Rect::from_min_max(
            tree_rect.min + vec2(1.0, 0.0),
            tree_rect.max - vec2(1.0, 1.0),
        ),
        None => tree_rect,
    };
    let mut tree = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(*ui.layout()));
    tree.set_min_size(inside.size());
    tree_ui(
        &mut tree, view, tab, &timing, state, actions, focused, pane_index,
    );
    if let Some(border) = frame {
        let window = caspar_common::panel_tabs::colors(ui.ctx()).window;
        caspar_common::panel_tabs::open_top_border(ui.painter(), tree_rect, border, window);
    }
    if let Some(color) = tree_frame_color(tab) {
        ui.painter().rect_stroke(
            tree_rect.shrink(0.5),
            0.0,
            egui::Stroke::new(1.0, color),
            egui::StrokeKind::Middle,
        );
    }
    timing_bar(ui, tab, &timing, state, actions, now);
    state.timings[pane_index.min(1)] = timing;
}

/// The 1 px frame round the tree that `RundownTreeBaseWidget` sets in its
/// style sheet: firebrick while the rundown has no rows
/// (`checkEmptyRundown`, so an empty New Rundown and an emptied rundown are
/// framed red), dark orange while repository changes wait to be applied
/// (`checRepositoryChanges`, sic). `None`: no coloured frame.
pub fn tree_frame_color(tab: &RundownTab) -> Option<Color32> {
    if tab.repository_changes_pending {
        // Qt's `darkorange`.
        Some(Color32::from_rgb(255, 140, 0))
    } else if tab.items.is_empty() {
        // Qt's `firebrick`.
        Some(Color32::from_rgb(178, 34, 34))
    } else {
        None
    }
}

/// `QSplitter::handleWidth` of the rundown's split (Fusion's default): 5 px.
pub const SPLIT_HANDLE: f32 = 5.0;

/// Where the two panes and the handle of a split go in `rect`: `share` of
/// the room beside the handle to the first pane, the rest to the second
/// (`RundownWidget::toggleSplitView` opens it at half each). Side by side
/// for [`SplitOrientation::Horizontal`] (`Qt::Horizontal`), one above the
/// other for `Vertical`. Pixel edges are whole, as Qt's are.
pub fn split_rects(rect: Rect, orientation: SplitOrientation, share: f32) -> [Rect; 3] {
    let horizontal = orientation == SplitOrientation::Horizontal;
    let (start, length) = if horizontal {
        (rect.left(), rect.width())
    } else {
        (rect.top(), rect.height())
    };
    let room = (length - SPLIT_HANDLE).max(0.0);
    let first = (room * share.clamp(0.0, 1.0)).round();
    let a = start + first;
    let b = a + SPLIT_HANDLE;
    let end = start + length;
    if horizontal {
        [
            Rect::from_x_y_ranges(start..=a, rect.y_range()),
            Rect::from_x_y_ranges(a..=b, rect.y_range()),
            Rect::from_x_y_ranges(b..=end, rect.y_range()),
        ]
    } else {
        [
            Rect::from_x_y_ranges(rect.x_range(), start..=a),
            Rect::from_x_y_ranges(rect.x_range(), a..=b),
            Rect::from_x_y_ranges(rect.x_range(), b..=end),
        ]
    }
}

/// The grip the three style sheets put on a splitter handle
/// (`QSplitter::handle { image: url(SplitterHorizontal.png) }` and
/// `SplitterVertical.png`): 64 one-pixel lines across the handle, centred,
/// grey (100, 100, 100, 197) and black (0, 0, 0, 92) in turn, the last line
/// of the horizontal one and the first of the vertical one black at 37.
fn paint_split_grip(painter: &egui::Painter, handle: Rect, orientation: SplitOrientation) {
    const LINES: usize = 64;
    let grey = Color32::from_rgba_unmultiplied(100, 100, 100, 197);
    let dark = Color32::from_rgba_unmultiplied(0, 0, 0, 92);
    let faint = Color32::from_rgba_unmultiplied(0, 0, 0, 37);
    let horizontal = orientation == SplitOrientation::Horizontal;
    let (along_start, across) = if horizontal {
        (
            (handle.center().y - LINES as f32 / 2.0).round(),
            handle.x_range(),
        )
    } else {
        (
            (handle.center().x - LINES as f32 / 2.0).round(),
            handle.y_range(),
        )
    };
    for i in 0..LINES {
        let color = if horizontal {
            match i {
                63 => faint,
                i if i % 2 == 0 => grey,
                _ => dark,
            }
        } else {
            match i {
                0 => faint,
                i if i % 2 == 1 => grey,
                _ => dark,
            }
        };
        let at = along_start + i as f32;
        let line = if horizontal {
            Rect::from_x_y_ranges(across, at..=at + 1.0)
        } else {
            Rect::from_x_y_ranges(at..=at + 1.0, across)
        };
        painter.rect_filled(line, 0.0, color);
    }
}

/// The two panes of a split with the `QSplitter` handle between them: 5 px,
/// the grip in its middle, dragged to share the room out again.
fn split_ui(
    ui: &mut Ui,
    view: &RundownView,
    orientation: SplitOrientation,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
    now: i32,
) {
    let share = match state.split_share {
        Some((o, share)) if o == orientation => share,
        _ => 0.5,
    };
    let rect = ui.available_rect_before_wrap();
    let [first, handle, second] = split_rects(rect, orientation, share);
    let drag = ui.interact(
        handle,
        stable_id("rundown-split-handle"),
        Sense::click_and_drag(),
    );
    let horizontal = orientation == SplitOrientation::Horizontal;
    if drag.hovered() || drag.dragged() {
        ui.ctx().set_cursor_icon(if horizontal {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        });
    }
    let mut share = share;
    if drag.dragged() {
        if let Some(pointer) = drag.interact_pointer_pos() {
            let (start, length, at) = if horizontal {
                (rect.left(), rect.width(), pointer.x)
            } else {
                (rect.top(), rect.height(), pointer.y)
            };
            let room = (length - SPLIT_HANDLE).max(1.0);
            share = ((at - start - SPLIT_HANDLE / 2.0) / room).clamp(0.0, 1.0);
        }
    }
    state.split_share = Some((orientation, share));
    paint_split_grip(ui.painter(), handle, orientation);
    for (index, pane) in [first, second].into_iter().enumerate() {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(pane)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(pane.intersect(ui.clip_rect()));
        pane_ui(&mut child, view, index, state, actions, now);
    }
    ui.allocate_rect(rect, Sense::hover());
}

/// A rundown tab being dragged (`application/rundown-tab`, "pane:index").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabDrag {
    /// The pane it came from.
    pub pane: usize,
    /// Its index there when the drag started.
    pub index: usize,
}

/// What letting go of a dragged tab does over pane `pane`, on the tab at
/// `onto` (`None`: elsewhere on the pane). Over the other pane in split view
/// the tab moves there (`RundownWidget::eventFilter`). Over its own pane
/// nothing: along its own bar it has moved live already, as `QTabBar`
/// slides it (`slide_tabs`).
pub fn tab_drop(
    drag: TabDrag,
    pane: usize,
    onto: Option<usize>,
    split: bool,
) -> Option<RundownAction> {
    // Along its own bar the tab has moved already, live (`slide_tabs`);
    // a tab drag over its own pane is refused.
    if drag.pane == pane {
        let _ = onto;
        return None;
    }
    split.then_some(RundownAction::DropTabOnOtherPane {
        pane: drag.pane,
        index: drag.index,
    })
}

/// `QTabBar::setMovable(true)` on the drawn bar ([`drag_look::TabSlide`]):
/// the pressed tab slides with the cursor and changes places live, the tabs
/// it passes slide over, and let go it slides home. In split view a drag out
/// of the bar instead lets the bar go (`RundownWidget::eventFilter` sends it
/// a release) and becomes a tab drag to the other pane.
#[allow(clippy::too_many_arguments)]
fn slide_tabs(
    ui: &Ui,
    pane_index: usize,
    split: bool,
    bar: Rect,
    drawn: &[(TabId, Rect, (usize, usize))],
    pressed_now: Option<(TabId, Pos2)>,
    now_ms: u64,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
) {
    let ctx = ui.ctx();
    let slide = state.tab_slides.entry(pane_index).or_default();
    let tabs_rect = tabs_extent(bar, drawn);
    let slots: Vec<(TabId, f32, f32)> = drawn
        .iter()
        .map(|(id, r, _)| (*id, r.left(), r.right()))
        .collect();
    // Offsets to draw this frame instead of the slide's own (see below).
    let mut held: Vec<(TabId, f32)> = Vec::new();
    if let Some((id, at)) = pressed_now {
        slide.press(id, (at.x, at.y));
    }
    if slide.pressed().is_some() {
        let (down, pointer, origin) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.latest_pos(),
                i.pointer.press_origin(),
            )
        });
        match (down, pointer) {
            (true, Some(at)) => {
                let out_of_bar = split
                    && !tabs_rect.is_some_and(|r| r.contains(at))
                    && origin.is_some_and(|o| {
                        drag_look::drag_distance_reached((o.x, o.y), (at.x, at.y))
                    });
                if out_of_bar {
                    let key = slide.pressed();
                    slide.release(&slots, now_ms);
                    if let Some(index) = key.and_then(|k| slots.iter().position(|s| s.0 == k)) {
                        egui::DragAndDrop::set_payload(
                            ctx,
                            TabDrag {
                                pane: pane_index,
                                index,
                            },
                        );
                    }
                } else {
                    let before: Vec<f32> = slots
                        .iter()
                        .map(|(id, _, _)| slide.offset(*id, now_ms))
                        .collect();
                    let moves = slide.drag((at.x, at.y), &slots, now_ms);
                    if !moves.is_empty() {
                        // `MoveTab` reorders the bar only after this frame,
                        // so the shapes are still in the old order: the
                        // passed neighbours stay where they were drawn
                        // (`QTabBarPrivate::slide` moves a tab and sets its
                        // offset in the same layout).
                        let sliding = slide.sliding();
                        held = slots
                            .iter()
                            .zip(before)
                            .filter(|((id, _, _), _)| Some(*id) != sliding)
                            .map(|((id, _, _), o)| (*id, o))
                            .collect();
                        if let (Some(id), Some(o)) = (sliding, slide.drawn_offset()) {
                            held.push((id, o));
                        }
                    }
                    for (from, to) in moves {
                        actions.push(RundownAction::MoveTab {
                            pane: pane_index,
                            from,
                            to,
                        });
                    }
                }
            }
            _ => slide.release(&slots, now_ms),
        }
    }
    // The bar clips the tabs drawn off their places (the moving tab is the
    // bar's child widget).
    let Some(clip) = tabs_rect else {
        return;
    };
    let sliding = slide.sliding();
    for (id, _, painted) in drawn {
        let offset = held
            .iter()
            .find(|(k, _)| k == id)
            .map_or_else(|| slide.offset(*id, now_ms), |(_, o)| *o);
        let raise = sliding == Some(*id);
        if offset != 0.0 || raise {
            drag_look::shift_painted(ctx, ui.layer_id(), *painted, vec2(offset, 0.0), clip, raise);
        }
    }
    if slide.animating(now_ms) {
        ctx.request_repaint();
    }
}

/// The tab bar itself, as wide as its tabs: the ≡ button beside it
/// is a corner widget, not part of the `QTabBar`.
fn tabs_extent(bar: Rect, drawn: &[(TabId, Rect, (usize, usize))]) -> Option<Rect> {
    let (first, last) = (drawn.first()?, drawn.last()?);
    Some(Rect::from_x_y_ranges(
        first.1.left()..=last.1.right(),
        bar.y_range(),
    ))
}

/// The tab icon of a rundown that allows remote triggering.
pub const REMOTE_TRIGGERING_ICON: &str = "RemoteTriggeringSmall.png";

/// The close button's box (`QTabBar::close-button`, Close.png).
const TAB_CLOSE: f32 = 16.0;
/// The tab icon's box (RemoteTriggeringSmall.png).
const TAB_ICON: f32 = 16.0;

/// How the theme lays and paints the rundown's tabs, measured on the C++
/// client: Flat's `QTabBar::tab` is 22 px high with 10 px padding and no
/// border; Curve's and Light's are boxed, 27 px high with a 1 px border,
/// 20 px padding and overlapping neighbours (`margin-left: -1px`). In both
/// the title starts after the padding (and the icon's box and 8 px), the
/// close button's box comes 9 px after the title (16 with an icon), and
/// the tab ends the padding after the close box in Flat, 7 px after it in
/// the boxed themes.
struct TabLook {
    height: f32,
    border: f32,
    pad: f32,
    close_right: f32,
    overlap: f32,
    line: Color32,
    /// The current tab's fill where the Rundown header colour sets it.
    selected: Option<Color32>,
    boxed: Option<caspar_common::panel_tabs::BoxedTabs>,
}

impl TabLook {
    fn of(colors: &caspar_common::panel_tabs::TabBarColors, header: &HeaderColors) -> Self {
        // Settings > Appearance's Rundown header colours: the current tab's
        // fill and the line under the row.
        let mut look = Self::of_theme(colors);
        if let Some(block) = header.block {
            look.selected = Some(block);
        }
        if let Some(line) = header.line {
            look.line = line;
        }
        look
    }

    fn of_theme(colors: &caspar_common::panel_tabs::TabBarColors) -> Self {
        match colors.boxed {
            Some(boxed) => Self {
                height: 27.0,
                border: 1.0,
                pad: boxed.pad_x,
                close_right: 7.0,
                overlap: 1.0,
                line: boxed.pane_border,
                selected: None,
                boxed: Some(boxed),
            },
            None => Self {
                height: 22.0,
                border: 0.0,
                pad: 10.0,
                close_right: 10.0,
                overlap: 0.0,
                line: colors.pane_line,
                selected: None,
                boxed: None,
            },
        }
    }

    /// Where the title starts in its tab.
    fn text_left(&self, icon: bool) -> f32 {
        self.border + self.pad + if icon { TAB_ICON + 8.0 } else { 0.0 }
    }

    /// A tab's width, borders included, for a title `title_width` wide.
    fn width(&self, title_width: f32, icon: bool) -> f32 {
        let after = if icon { 16.0 } else { 9.0 };
        self.text_left(icon) + title_width + after + TAB_CLOSE + self.pad + self.border
    }

    /// The rows Qt centres the title in: inside the top border and the
    /// 2 px padding, above the bottom padding (4 px, 3 on the current tab
    /// with the rundown's own rule) in the boxed themes.
    fn text_rows(&self, rect: Rect, selected: bool) -> (f32, f32) {
        if self.boxed.is_some() {
            let below = if selected { 3.0 } else { 4.0 };
            (rect.top() + 3.0, rect.bottom() - below)
        } else {
            (rect.top(), rect.bottom())
        }
    }

    fn paint_tab(
        &self,
        painter: &egui::Painter,
        colors: &caspar_common::panel_tabs::TabBarColors,
        rect: Rect,
        selected: bool,
        hovered: bool,
    ) {
        match &self.boxed {
            Some(boxed) => {
                let fill = if selected {
                    self.selected
                        .map_or(boxed.selected, caspar_common::panel_tabs::Gradient::solid)
                } else if hovered {
                    boxed.hover
                } else {
                    boxed.tab
                };
                // `#tabWidgetRundown QTabBar::tab { border-bottom-width: 0 }`.
                caspar_common::panel_tabs::paint_boxed_tab(
                    painter,
                    rect,
                    fill,
                    boxed,
                    colors.window,
                    false,
                );
            }
            None => {
                if selected {
                    painter.rect_filled(rect, 0.0, self.selected.unwrap_or(colors.tab_selected));
                }
            }
        }
    }
}

/// The tab bar's context menu for the tab at `index`.
fn tab_menu_ui(
    ui: &mut Ui,
    menu: tabs::TabMenu,
    index: usize,
    pane_index: usize,
    actions: &mut Vec<RundownAction>,
) {
    if menu.move_left && caspar_common::menu::entry(ui, "Move Left").clicked() {
        actions.push(RundownAction::MoveTab {
            pane: pane_index,
            from: index,
            to: index - 1,
        });
        ui.close();
    }
    if menu.move_right && caspar_common::menu::entry(ui, "Move Right").clicked() {
        actions.push(RundownAction::MoveTab {
            pane: pane_index,
            from: index,
            to: index + 1,
        });
        ui.close();
    }
    if menu.move_to_other_pane {
        if menu.move_left || menu.move_right {
            caspar_common::menu::separator(ui);
        }
        if caspar_common::menu::entry(ui, "Move to Other Pane").clicked() {
            actions.push(RundownAction::MoveTabToOtherPane {
                pane: pane_index,
                index,
            });
            ui.close();
        }
    }
}

/// Settings > Appearance's Rundown header colours (`WidgetHeaderCSS` for
/// `tabWidgetRundown`): the current tab's fill and text, and the line under
/// the tab row. `None` keeps the theme's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeaderColors {
    /// `#tabWidgetRundown QTabBar::tab:selected { background-color }`.
    pub block: Option<Color32>,
    /// `#tabWidgetRundown QTabBar::tab:selected { color }`.
    pub text: Option<Color32>,
    /// `#treeWidgetRundown { border-top-color }`.
    pub line: Option<Color32>,
}

fn header_colors_id() -> Id {
    Id::unique("caspar-panel-rundown/header-colors")
}

/// Stores the Rundown header colours for the tab rows to draw with; the
/// window sets them every frame.
pub fn set_header_colors(ctx: &egui::Context, colors: HeaderColors) {
    ctx.data_mut(|d| d.insert_temp(header_colors_id(), colors));
}

fn header_colors(ctx: &egui::Context) -> HeaderColors {
    ctx.data(|d| d.get_temp(header_colors_id()))
        .unwrap_or_default()
}

fn tab_bar(
    ui: &mut Ui,
    view: &RundownView,
    pane: &Pane,
    pane_index: usize,
    total_tabs: usize,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
) {
    let split = view.split.is_some();
    let now_ms = (ui.input(|i| i.time) * 1000.0) as u64;
    // Each tab as drawn: its key, its slot and what it painted.
    let mut drawn: Vec<(TabId, Rect, (usize, usize))> = Vec::new();
    let mut pressed_now: Option<(TabId, Pos2)> = None;
    let dragged = egui::DragAndDrop::payload::<TabDrag>(ui.ctx())
        .filter(|d| d.pane == pane_index)
        .map(|d| d.index);
    // What the dragged tab painted, for its picture (see below).
    let mut picture: Option<(TabId, (usize, usize), Rect)> = None;
    // The theme's tab colours (and the Rundown header colours of Settings >
    // Appearance, which the window puts there): in Flat, Qt tabs standing
    // on the pane's line with the current one filled; in Curve and Light,
    // boxed tabs (`QTabBar::tab` with its border and gradient).
    let colors = caspar_common::panel_tabs::colors(ui.ctx());
    let header = header_colors(ui.ctx());
    let mut look = TabLook::of(&colors, &header);
    // As tall as the theme's style sheets make the rundown's QTabBar on this
    // platform (item 406's `tab_row`).
    look.height = view.settings.tab_row.height;
    let (bar, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), look.height + 1.0),
        Sense::hover(),
    );
    let painter = ui.painter_at(bar);
    // The tabs are drawn in place: the current one last, over its
    // neighbours' borders where they overlap (`margin-left: -1px`).
    let mut x = bar.left();
    let mut places = Vec::new();
    let mut tab_spans: Vec<(f32, f32)> = Vec::new();
    let mut focused_tab: Option<Id> = None;
    for (index, tab) in pane.tabs.iter().enumerate() {
        let title = format::tab_title(&tab.path, tab.locked);
        // QTabBar reads the title's `&` as a mnemonic: a rundown named
        // "A&B Show.xml" shows "AB Show" with B underlined, and Alt+B
        // selects it (caspar_common::mnemonic).
        let galley = caspar_common::mnemonic::text(
            ui,
            &title,
            egui::TextStyle::Body,
            caspar_common::mnemonic::Place::Widget,
        )
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        let icon = tab.allow_remote_triggering;
        let width = look.width(galley.size().x, icon);
        if index > 0 {
            x -= look.overlap;
        }
        let rect = Rect::from_min_size(pos2(x, bar.top()), vec2(width, look.height));
        x = rect.right();
        places.push((index, tab, title, galley, rect));
    }
    places.sort_by_key(|(index, ..)| *index == pane.current);
    for (index, tab, title, galley, rect) in places {
        let painted_from = drag_look::mark(ui.ctx(), ui.layer_id());
        let selected = index == pane.current;
        let icon = tab.allow_remote_triggering;
        // A screen reader reads the title and the icon's meaning
        // (item 327); without the mnemonic's `&`, as Qt's accessible tab
        // text (qt_accStripAmp).
        let plain = caspar_common::mnemonic::strip(&title);
        let name = if icon {
            format!("{plain}, remote triggering on")
        } else {
            plain
        };
        // `setMovable(true)`: a tab is dragged along its bar, and in split
        // view out of it onto the other pane. Keyed by the tab, not by its
        // place in the bar: a press stays on the tab it was made on while
        // live moves reorder the bar (Qt keeps `pressedIndex` with the tab
        // through `moveTab`).
        let id = stable_id(("rundown-tab", pane_index, tab.id.0));
        let response = ui
            .interact(rect, id, Sense::click_and_drag())
            .qt_tooltip(&tab.path);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, &name));
        let response = response.accessible_name(name);
        // Over the × too: the tab keeps its hover look under its close button.
        let hovered = response.contains_pointer();
        look.paint_tab(&painter, &colors, rect, selected, hovered);
        if icon {
            // `setTabIcon(RemoteTriggeringSmall.png)`: QIcon draws the
            // 12 x 13 image at its own size, centred in the 16 px icon box.
            let at = pos2(
                rect.left() + look.text_left(false) + TAB_ICON / 2.0,
                rect.center().y,
            );
            paint_icon(
                &painter,
                "RemoteTriggeringSmall",
                Rect::from_center_size(at, vec2(12.0, 13.0)),
                1.0,
            );
        }
        let text_color = if selected {
            header.text.unwrap_or(colors.selected_text)
        } else if hovered {
            // `QTabBar::tab:!selected:hover { color }`.
            colors.selected_text
        } else {
            colors.text_dim
        };
        let (top, bottom) = look.text_rows(rect, selected);
        painter.galley(
            pos2(
                rect.left() + look.text_left(icon),
                ((top + bottom) / 2.0 - galley.size().y / 2.0).round(),
            ),
            galley,
            text_color,
        );
        // QTabBar's close button reads "Close Tab":
        // `QTabBar::close-button { image: Close.png }`, CloseHover.png under
        // the mouse, in every theme.
        let close_rect = Rect::from_center_size(
            pos2(
                rect.right() - look.close_right - TAB_CLOSE / 2.0,
                rect.center().y,
            ),
            vec2(TAB_CLOSE, TAB_CLOSE),
        );
        // It takes drags too, so a press on it that moves does not drag the
        // tab (Qt's CloseButton is a child widget that keeps its press).
        let close = ui
            .interact(close_rect, id.with("close"), Sense::CLICK | Sense::DRAG)
            .qt_tooltip("Close Tab");
        close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close Tab"));
        paint_icon(
            &painter,
            if close.hovered() {
                "CloseHover"
            } else {
                "Close"
            },
            close_rect,
            1.0,
        );
        let painted = (painted_from, drag_look::mark(ui.ctx(), ui.layer_id()));
        // `QTabBar` selects a tab on the press (`SH_TabBar_SelectMouseType`),
        // and a press is where a slide along the bar starts.
        let pressed = ui.input(|i| i.pointer.primary_pressed())
            && response.is_pointer_button_down_on()
            && !close.hovered();
        if pressed {
            pressed_now = ui
                .input(|i| i.pointer.press_origin())
                .map(|at| (tab.id, at));
            if view.focused_pane != pane_index {
                actions.push(RundownAction::FocusPane(pane_index));
            }
            if index != pane.current {
                actions.push(RundownAction::SelectTab {
                    pane: pane_index,
                    index,
                });
            }
        }
        if let Some(drag) = response.dnd_release_payload::<TabDrag>() {
            if let Some(action) = tab_drop(*drag, pane_index, Some(index), split) {
                actions.push(action);
            }
        } else if let Some(drag) = response.dnd_hover_payload::<TabDrag>() {
            // Over its own pane only another place on the bar takes it; over
            // the other pane, any tab does. QDrag::exec(Qt::MoveAction): the
            // move cursor where it is taken, Qt's forbidden cursor elsewhere
            // (shell's drag_feedback).
            if tab_drop(*drag, pane_index, Some(index), split).is_some() {
                caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragMove);
            }
        }
        // From the keyboard (Space/Enter on the tab): a mouse press has
        // selected it already.
        if response.clicked() && !pressed && !close.clicked() && index != pane.current {
            if view.focused_pane != pane_index {
                actions.push(RundownAction::FocusPane(pane_index));
            }
            actions.push(RundownAction::SelectTab {
                pane: pane_index,
                index,
            });
        } else if caspar_common::mnemonic::tab(ui, response.id, &title) {
            actions.push(RundownAction::SelectTab {
                pane: pane_index,
                index,
            });
        }
        let menu = tabs::tab_menu(index, pane.tabs.len(), split);
        if menu != tabs::TabMenu::default() {
            // Qt's CloseButton ignores a right press: the bar's menu opens
            // for the tab under it.
            caspar_common::menu::context_menu(&response.union(close.clone()), |ui| {
                tab_menu_ui(ui, menu, index, pane_index, actions)
            });
        }
        if response.has_focus() {
            focused_tab = Some(response.id);
        }
        // The tab's rect in the bar (its close button is inside it).
        tab_spans.push((rect.left(), rect.right()));
        drawn.push((tab.id, rect, painted));
        if dragged == Some(index) {
            picture = Some((tab.id, painted, rect));
        }
        if close.clicked() {
            match tabs::close_effect(split, pane.tabs.len(), total_tabs) {
                CloseEffect::CloseSplit => {
                    actions.push(RundownAction::Rundown(RundownCommand::CloseSplit))
                }
                CloseEffect::Nothing => {}
                CloseEffect::CloseTab => actions.push(RundownAction::CloseTab {
                    pane: pane_index,
                    index,
                }),
            }
        }
    }
    // Back into the bar's order (the current tab was drawn last).
    drawn.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    tab_spans.sort_by(|a, b| a.0.total_cmp(&b.0));

    // The Menu key on a focused tab: Qt asks the tab bar for its menu at
    // the bar's centre (`QWidget::inputMethodQuery`), and the C++ client
    // shows the menu of the tab there (`tabAt`), which need not be the
    // current tab (work item 423).
    let bar_id = stable_id(("rundown-tab-bar", pane_index));
    let state_id = bar_id.with("menu-tab");
    let open = focused_tab.is_some()
        && ui.is_enabled()
        && caspar_common::context_key::pressed(ui.ctx())
        && !tab_spans.is_empty();
    let mut at = pos2(0.0, 0.0);
    if open {
        let left = tab_spans[0].0;
        let right = tab_spans[tab_spans.len() - 1].1;
        let centre = pos2(
            ((left + right) / 2.0).floor(),
            ((bar.top() + bar.top() + look.height) / 2.0).floor(),
        );
        // Qt's tab rectangles touch: each tab reaches to the next one's
        // left edge (overlapping tabs share their border).
        let index = (0..tab_spans.len()).find(|&i| {
            let end = tab_spans.get(i + 1).map_or(tab_spans[i].1, |next| next.0);
            centre.x >= tab_spans[i].0 && centre.x < end
        });
        let menu = index.map(|i| (i, tabs::tab_menu(i, pane.tabs.len(), split)));
        match menu.filter(|(_, m)| *m != tabs::TabMenu::default()) {
            Some((index, _)) => {
                ui.data_mut(|d| d.insert_temp(state_id, index));
                at = centre;
            }
            None => ui.data_mut(|d| d.remove::<usize>(state_id)),
        }
    }
    if let Some(index) = ui.data(|d| d.get_temp::<usize>(state_id)) {
        let opens = open && at != pos2(0.0, 0.0);
        let menu = tabs::tab_menu(index, pane.tabs.len(), split);
        // The tab that has the keys gets them back when the menu closes.
        let focus = focused_tab.unwrap_or(bar_id);
        if index < pane.tabs.len() {
            caspar_common::context_key::show_for(ui, bar_id, focus, opens, at, |ui| {
                tab_menu_ui(ui, menu, index, pane_index, actions)
            });
        }
    }
    // The line the tabs stand on, across the pane: Flat's
    // `#treeWidgetRundown { border-top: 1px }` in the tab colour, the
    // boxed themes' pane border.
    painter.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, look.line),
    );
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                bar.min,
                pos2(bar.right(), bar.bottom() - 1.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    caspar_common::menu::menu_button(&mut corner, "\u{2261}", |ui| {
        if view.focused_pane != pane_index {
            actions.push(RundownAction::FocusPane(pane_index));
        }
        dropdown_menu(ui, view, pane, actions);
    })
    .response
    .accessible_name("Menu");
    slide_tabs(
        ui,
        pane_index,
        split,
        bar,
        &drawn,
        pressed_now,
        now_ms,
        state,
        actions,
    );
    // In split view a tab dragged out of its bar takes its picture along,
    // centred on the cursor (`RundownWidget::startTabDrag`: the tab's grab,
    // hot spot in its middle), until the drop, over its own bar too (where
    // the drop is refused). The picture is one still grab: the slide home
    // the hand-off started moves the tab's shapes, not the picture.
    if let (true, Some((id, (from, to), rect)), Some(pointer)) =
        (split, picture, ui.ctx().pointer_latest_pos())
    {
        let sliding_home = state
            .tab_slides
            .get(&pane_index)
            .map_or(0.0, |s| s.offset(id, now_ms));
        drag_look::show_picture(
            ui.ctx(),
            ui.scope_id().with(("rundown-tab-picture", pane_index)),
            ui.layer_id(),
            (from, to),
            rect.min + vec2(sliding_home, 0.0),
            pointer,
            rect.size() / 2.0,
        );
    }
}

/// The panel's ≡ menu, `RundownWidget::setupMenus`.
fn dropdown_menu(ui: &mut Ui, view: &RundownView, pane: &Pane, actions: &mut Vec<RundownAction>) {
    let tab = pane.tabs.get(pane.current);
    pick_rundown(
        ui,
        actions,
        view.menu.new_rundown,
        "New Rundown",
        RundownCommand::New,
    );
    pick_rundown(
        ui,
        actions,
        view.menu.open_rundown,
        "Open Rundown...",
        RundownCommand::Open,
    );
    pick_rundown(
        ui,
        actions,
        view.menu.open_from_repository,
        "Open Rundown from repository...",
        RundownCommand::OpenFromRepository,
    );
    caspar_common::menu::separator(ui);
    // `aboutToShow` -> `refreshOpenRecent`: once each time it opens.
    let shown_id = ui.scope_id().with("open_recent_shown");
    let recent = caspar_common::menu::menu_button(ui, "Open Recent Rundown", |ui| {
        if !ui
            .ctx()
            .data(|d| d.get_temp::<bool>(shown_id).unwrap_or(false))
        {
            ui.ctx().data_mut(|d| d.insert_temp(shown_id, true));
            actions.push(RundownAction::Rundown(RundownCommand::RecentShown));
        }
        for path in &view.recent {
            pick_rundown(
                ui,
                actions,
                true,
                path,
                RundownCommand::OpenRecent(path.clone()),
            );
        }
        if !view.recent.is_empty() {
            caspar_common::menu::separator(ui);
            pick_rundown(ui, actions, true, "Clear Menu", RundownCommand::ClearRecent);
        }
    });
    if recent.inner.is_none() {
        ui.ctx().data_mut(|d| d.insert_temp(shown_id, false));
    }
    caspar_common::menu::separator(ui);
    pick_rundown(ui, actions, view.menu.save, "Save", RundownCommand::Save);
    pick_rundown(
        ui,
        actions,
        view.menu.save_as,
        "Save As...",
        RundownCommand::SaveAs,
    );
    caspar_common::menu::separator(ui);
    caspar_common::menu::menu_button(ui, "Mark Item", |ui| {
        pick_rundown(ui, actions, true, "As Used", RundownCommand::MarkAsUsed);
        pick_rundown(ui, actions, true, "As Unused", RundownCommand::MarkAsUnused);
        pick_rundown(
            ui,
            actions,
            true,
            "All as Used",
            RundownCommand::MarkAllAsUsed,
        );
        pick_rundown(
            ui,
            actions,
            true,
            "All as Unused",
            RundownCommand::MarkAllAsUnused,
        );
    });
    caspar_common::menu::separator(ui);
    pick_rundown(
        ui,
        actions,
        true,
        "Copy Item Properties",
        RundownCommand::CopyItemProperties,
    );
    pick_rundown(
        ui,
        actions,
        true,
        "Paste Item Properties",
        RundownCommand::PasteItemProperties,
    );
    pick_rundown(
        ui,
        actions,
        true,
        "Paste Item Properties (No Data)",
        RundownCommand::PasteItemPropertiesNoData,
    );
    caspar_common::menu::separator(ui);
    let compact = tab.is_some_and(|t| t.compact_view);
    let remote = tab.is_some_and(|t| t.allow_remote_triggering);
    let locked = tab.is_some_and(|t| t.locked);
    // Checkable QActions: a tick in the check column, as QMenu draws them.
    if caspar_common::menu::check_entry(ui, true, compact, "Compact View").clicked() {
        actions.push(RundownAction::Rundown(RundownCommand::CompactView(
            !compact,
        )));
    }
    if caspar_common::menu::check_entry(
        ui,
        view.menu.allow_remote_triggering,
        remote,
        "Allow Remote Triggering",
    )
    .clicked()
    {
        actions.push(RundownAction::Rundown(
            RundownCommand::AllowRemoteTriggering(!remote),
        ));
    }
    if caspar_common::menu::check_entry(ui, true, locked, "Lock Rundown").clicked() {
        actions.push(RundownAction::Rundown(RundownCommand::Lock(!locked)));
    }
    caspar_common::menu::separator(ui);
    pick_rundown(
        ui,
        actions,
        view.menu.insert_repository_changes,
        "Insert Repository Changes",
        RundownCommand::InsertRepositoryChanges,
    );
    caspar_common::menu::separator(ui);
    pick_rundown(
        ui,
        actions,
        view.menu.reload,
        "Reload Rundown",
        RundownCommand::Reload,
    );
    caspar_common::menu::separator(ui);
    pick_rundown(ui, actions, true, "Close Rundown", RundownCommand::Close);
    caspar_common::menu::separator(ui);
    if view.split.is_none() {
        pick_rundown(
            ui,
            actions,
            true,
            "Split Horizontal",
            RundownCommand::SplitHorizontal,
        );
        pick_rundown(
            ui,
            actions,
            true,
            "Split Vertical",
            RundownCommand::SplitVertical,
        );
    } else {
        pick_rundown(ui, actions, true, "Close Split", RundownCommand::CloseSplit);
    }
}

fn pick_rundown(
    ui: &mut Ui,
    actions: &mut Vec<RundownAction>,
    enabled: bool,
    text: &str,
    command: RundownCommand,
) {
    if caspar_common::menu::Item::new(text)
        .enabled(enabled)
        .ui(ui)
        .clicked()
    {
        actions.push(RundownAction::Rundown(command));
    }
}

/// Gives `tab`'s tree the keyboard focus (`treeWidgetRundown->setFocus()`),
/// as opening a rundown or switching panes does.
pub fn focus_tree(ctx: &egui::Context, tab: TabId) {
    ctx.memory_mut(|m| m.request_focus(tree_focus_id(tab)));
}

/// The id that has the keyboard focus while a tab's tree has it.
pub fn tree_focus_id(tab: TabId) -> Id {
    stable_id(("rundown-tree", tab.0))
}

/// An id that is the same every frame, for focus and memory.
fn stable_id(salt: impl std::hash::Hash + std::fmt::Debug) -> Id {
    Id::NULL.with(salt)
}

/// Where a drop lands, after the original's one correction: an empty group
/// dragged onto itself is a move after itself, or the move's delete would
/// take the group with everything just pasted into it (`aimAtDropSpot`).
pub fn resolve_drop(
    tab: &RundownTab,
    row: Option<(&RundownItem, Place)>,
    payload: &DragPayload,
) -> (Option<ItemId>, Place) {
    let Some((item, mut place)) = row else {
        return (None, Place::End);
    };
    if place == Place::IntoEmpty {
        if let DragPayload::RundownItems { source, items, .. } = payload {
            if *source == tab.id && items.contains(&item.id) {
                place = Place::After;
            }
        }
    }
    let anchor = if place == Place::Into {
        item.children().first().map_or(item.id, |c| c.id)
    } else {
        item.id
    };
    (Some(anchor), place)
}

/// egui's keys as the rundown tree's.
fn tree_key(key: egui::Key) -> Option<Key> {
    Some(match key {
        egui::Key::Insert => Key::Insert,
        egui::Key::Delete => Key::Delete,
        egui::Key::C => Key::C,
        egui::Key::D => Key::D,
        egui::Key::G => Key::G,
        egui::Key::U => Key::U,
        egui::Key::V => Key::V,
        egui::Key::X => Key::X,
        egui::Key::ArrowUp => Key::Up,
        egui::Key::ArrowDown => Key::Down,
        egui::Key::ArrowLeft => Key::Left,
        egui::Key::ArrowRight => Key::Right,
        egui::Key::Home => Key::Home,
        egui::Key::End => Key::End,
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn tree_ui(
    ui: &mut Ui,
    view: &RundownView,
    tab: &RundownTab,
    timing: &Timing,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
    focused: bool,
    pane_index: usize,
) {
    let tree_id = tree_focus_id(tab.id);
    let settings = &view.settings;
    tab_shown(tab, pane_index, state);
    // The tree's single Tab stop: rows are not Tab stops of their own (a
    // QTreeWidget is one), so Tab passes the rundown in one press and the
    // arrow keys move the selection while it has focus. Registered every
    // frame (egui drops the focus of an id no widget used) and before the
    // rows: a click on a row or under them asks for the focus after this,
    // and a focusable widget that is not hovered gives its focus up on a
    // press, which would undo that request in the same frame.
    // Before the stop is registered: a press on the scroll bar beside the
    // rows takes the focus from it there (given back after the bar).
    let had_focus = ui.memory(|m| m.has_focus(tree_id));
    let stop = ui.interact(ui.available_rect_before_wrap(), tree_id, Sense::FOCUSABLE);
    stop.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Tree, true, "Rundown"));
    note_drag_enter(ui, stop.rect, tab, state);
    // The memory's focus, not `stop.has_focus()`: that is false while the
    // window itself is not focused, and then the arrows kept egui's default
    // filter, so the first Down after the window came back (Alt+Tab, a click
    // on its title bar) moved the keyboard focus out of the tree, to the
    // timing bar's Hard out field, and the arrows stopped moving the rows.
    if ui.memory(|m| m.has_focus(tree_id)) {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                tree_id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    tab: false,
                    // A QTreeView keeps the focus on Esc (the panic clear's
                    // key, a cancelled drag); egui's default gives it up,
                    // and the arrows stopped moving the rows until a click.
                    escape: true,
                },
            )
        });
    }

    let has_focus = ui.memory(|m| m.has_focus(tree_id));
    // The Menu key (Shift+F10 on Windows) on the tree: a keyboard
    // QContextMenuEvent, which `customContextMenuRequested` answers with the
    // row menu at the centre of the current row (work item 423).
    let menu_key = caspar_common::context_key::opens(ui, tree_id);

    if has_focus {
        let events = ui.input(|i| i.events.clone());
        // Where the keys of this frame have moved the current row so far:
        // several presses can arrive in one frame, and each moves on from
        // the last (Qt handles them one event at a time).
        let mut cursor = tab.current;
        for event in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                // `QTreeView::moveCursor(MovePageUp/MovePageDown)`: the row a
                // viewport height away becomes current, the only one
                // selected, or with Shift the selection reaches it.
                if matches!(key, egui::Key::PageUp | egui::Key::PageDown)
                    && !(modifiers.ctrl || modifiers.command || modifiers.alt)
                {
                    let rows = rows::visible_rows(tab);
                    let heights: Vec<f32> = rows
                        .iter()
                        .map(|r| rows::row_height(r.item, tab.compact_view))
                        .collect();
                    let at = cursor.and_then(|c| rows.iter().position(|r| r.item.id == c));
                    let viewport = state
                        .viewports
                        .get(&tab.id)
                        .copied()
                        .unwrap_or_else(|| ui.available_height());
                    let down = key == egui::Key::PageDown;
                    if let Some(to) =
                        page_keys::target(page_keys::View::Tree, &heights, at, viewport, down)
                    {
                        let item = rows[to].item.id;
                        cursor = Some(item);
                        actions.push(RundownAction::Select {
                            tab: tab.id,
                            item,
                            toggle: false,
                            extend: modifiers.shift,
                        });
                    }
                    continue;
                }
                let Some(key) = tree_key(key) else { continue };
                let m = Modifiers {
                    ctrl: modifiers.command || modifiers.ctrl,
                    shift: modifiers.shift,
                    alt: modifiers.alt,
                    keypad: false,
                };
                if let Some(command) = keys::key_command(tab.locked, key, m) {
                    actions.push(RundownAction::Key {
                        tab: tab.id,
                        command,
                        // Ctrl for the selection is Cmd on macOS, as the
                        // window samples it: Qt reports the physical
                        // Control key there as Meta.
                        held: Some(Modifiers {
                            ctrl: modifiers.command,
                            ..m
                        }),
                    });
                    // Go to Top and Go to Bottom make the first or last
                    // top-level row current (`select_edge_item`): a later
                    // arrow key of this frame moves on from there.
                    if matches!(command, KeyCommand::GoToTop | KeyCommand::GoToBottom) {
                        let top = rows::visible_rows(tab).into_iter().filter(|r| r.depth == 0);
                        let edge = if command == KeyCommand::GoToTop {
                            top.map(|r| r.item.id).next()
                        } else {
                            top.map(|r| r.item.id).next_back()
                        };
                        if edge.is_some() {
                            cursor = edge;
                        }
                    }
                    // Left and Right also move the selection, as the tree's
                    // own handling runs after.
                    if !matches!(command, KeyCommand::Collapse | KeyCommand::Expand) {
                        continue;
                    }
                }
                // `QAbstractItemView::MoveHome`/`MoveEnd`: the first or the
                // last visible row becomes the current one, and the only
                // one selected.
                if matches!(key, Key::Home | Key::End) && !m.ctrl {
                    let rows = rows::visible_rows(tab);
                    let edge = if key == Key::Home {
                        rows.first()
                    } else {
                        rows.last()
                    };
                    if let Some(row) = edge {
                        cursor = Some(row.item.id);
                        actions.push(RundownAction::Select {
                            tab: tab.id,
                            item: row.item.id,
                            toggle: false,
                            extend: m.shift,
                        });
                    }
                    continue;
                }
                if keys::is_navigation(key, m) {
                    if let Some(next) = rows::cursor_step_from(tab, cursor, key == Key::Down) {
                        cursor = Some(next);
                        actions.push(RundownAction::Select {
                            tab: tab.id,
                            item: next,
                            toggle: false,
                            extend: m.shift,
                        });
                    }
                }
            }
        }
    }

    // A picture file from outside, over the rundown.
    let hovered_image = ui.input(|i| {
        (i.raw.hovered_files.len() == 1)
            .then(|| i.raw.hovered_files[0].path.clone())
            .flatten()
            .map(|p| p.to_string_lossy().to_string())
            .filter(|p| rows::is_image_file(p))
    });
    let dropped_image = ui.input(|i| {
        (i.raw.dropped_files.len() == 1)
            .then(|| i.raw.dropped_files[0].path().to_string_lossy().to_string())
            .filter(|p| rows::is_image_file(p))
    });

    let mut drop_line: Option<f32> = None;
    let mut last_row_bottom: Option<f32> = None;
    // `visualRect` of the current row and of the first: the row past the
    // tree's 20 px indentation per level (`rootIsDecorated` false).
    let mut current_rect: Option<Rect> = None;
    let mut first_rect: Option<Rect> = None;
    let mut note_rect = |row: &rows::VisibleRow, rect: Rect| {
        let qt = Rect::from_min_max(
            pos2(rect.left() + 20.0 * row.depth as f32, rect.top()),
            rect.max,
        );
        if first_rect.is_none() {
            first_rect = Some(qt);
        }
        if tab.current == Some(row.item.id) {
            current_rect = Some(qt);
        }
    };

    // `#treeWidgetRundown { background-color }` fills the tree to its
    // bottom, under the last row too, as the QTreeWidget's viewport does.
    ui.painter().rect_filled(
        ui.available_rect_before_wrap(),
        0.0,
        rgba(settings.tree.base),
    );

    // The Qt scroll bar (`scroll_bar`): a strip at the right while the rows
    // do not fit, egui's own bars hidden.
    let full = ui.available_rect_before_wrap();
    let bar_style = settings.tree.scroll_bar;
    let rows = rows::visible_rows(tab);
    let heights: Vec<f32> = rows
        .iter()
        .map(|row| rows::row_height(row.item, tab.compact_view))
        .collect();
    let rows_height: f32 = heights.iter().sum();
    let strip_width = if rows_height > full.height() {
        bar_style.strip_width()
    } else {
        0.0
    };
    let list_rect = Rect::from_min_max(full.min, pos2(full.right() - strip_width, full.bottom()));

    // Item 282: a wheel notch moves three of Qt's steps for this tab's rows.
    let row = if tab.compact_view {
        crate::palette::COMPACT_ITEM_HEIGHT
    } else {
        crate::palette::DEFAULT_ITEM_HEIGHT
    };
    let (scroll_to, drag_moved) = drag_auto_scroll(ui, tab, state);
    // The drag's auto-scroll, or where the scroll bar was dragged.
    let scroll_to = scroll_to.or(state.scroll_to.remove(&tab.id));
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    // Where `QTreeView::scrollTo` moves the tree (item 424), worked out
    // before the rows are drawn so it shows in the same paint as the new
    // current row: a new current row, the delayed scroll after a press and
    // the rundown's own `scrollToItem` requests. Worked out every frame, as
    // it keeps track of the current row; the drag's auto-scroll and the
    // scroll bar come first.
    let scroll_salt = egui::IdSalt::new(("rundown-scroll", tab.id.0));
    let target = scroll_target(&list_ui, tab, state, has_focus, scroll_salt);
    let scroll_to = scroll_to.or(target);
    let wheel = caspar_common::wheel::multiplier(ui.ctx(), caspar_common::wheel::list_factor(row));
    let scrolled = with_offset(
        egui::ScrollArea::vertical()
            .id_salt(scroll_salt)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .wheel_scroll_multiplier(wheel),
        scroll_to,
    )
    .show(&mut list_ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // Only the rows in view are drawn: the others take their height,
        // as a QTreeWidget paints only what is on screen. With a
        // 2,000-item rundown drawing every row cost most of the frame
        // and with it the time from F2 to the server (work item 190).
        let view = ui.clip_rect().expand(rows::OFFSCREEN_MARGIN);
        let mut hits: Vec<RowHit> = Vec::new();
        let mut index = 0;
        while index < rows.len() {
            let start = ui.cursor().top();
            let out_of_view =
                |top: f32, height: f32| top > view.bottom() || top + height < view.top();
            let mut bottom = start;
            let hidden = heights[index..]
                .iter()
                .take_while(|&&height| {
                    let out = out_of_view(bottom, height);
                    if out {
                        bottom += height;
                    }
                    out
                })
                .count();
            if hidden > 0 {
                // One space for the whole run of rows out of view, which
                // takes as many automatic ids as the rows would.
                let size = vec2(ui.available_width(), bottom - start);
                let (_, run) = ui.allocate_space(size);
                ui.skip_ahead_auto_ids(hidden - 1);
                let mut top = run.top();
                for (row, &height) in rows[index..].iter().zip(&heights[index..]).take(hidden) {
                    let rect = Rect::from_min_size(pos2(run.left(), top), vec2(size.x, height));
                    top += height;
                    // What drawing the row keeps up to date: a play seen
                    // off screen does not flash later.
                    let key = TabRow::new(tab.id, row.item.id);
                    state.play_counts.insert(key, row.item.play_count);
                    if !state.flashes.is_empty() {
                        state.flashes.remove(&key);
                    }
                    note_rect(row, rect);
                }
                last_row_bottom = Some(top);
                index += hidden;
                continue;
            }
            let row = &rows[index];
            let (rect, hovered) = row_ui(
                ui,
                RowContext {
                    tab,
                    settings,
                    timing,
                    row,
                    index,
                    tree_id,
                    focused,
                },
                state,
                actions,
                &mut drop_line,
                hovered_image.as_deref(),
                dropped_image.as_deref(),
            );
            last_row_bottom = Some(rect.bottom());
            note_rect(row, rect);
            hits.push(RowHit {
                item: Some(row.item.id),
                rect: rect.intersect(ui.clip_rect()),
                hovered,
            });
            index += 1;
        }

        // The space under the last row: past the end of the rundown. Only
        // what is left of the view, as a QTreeView scrolls no further than
        // its last row (`scroll_to`'s maximum is the rows' height).
        let rest = ui.available_size().max(vec2(0.0, 0.0));
        // Not a Tab stop: the tree is (as one QTreeWidget).
        let (rect, response) = ui.allocate_exact_size(rest, Sense::CLICK);
        let clip = ui.clip_rect();
        hits.push(RowHit {
            item: None,
            rect: rect.intersect(clip),
            hovered: response.hovered() || response.is_pointer_button_down_on(),
        });
        mouse(ui, tab, tree_id, clip, &hits, state, actions);
        // `customContextMenuRequested` is the whole tree's: under the
        // rows too.
        let dialog = &mut state.auto_loop_dialog;
        response.context_menu(|ui| context_menu(ui, tab, actions, dialog));
        if let Some(payload) = dnd_hover(ui, &response) {
            if accepts(tab, &payload) {
                // RundownTreeBaseWidget: setDropAction(Qt::CopyAction).
                caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragCopy);
                // Under the last row (`visualItemRect(last).bottom()`,
                // its last pixel); an empty rundown takes the drop but
                // shows no line.
                drop_line = last_row_bottom.map(|bottom| bottom - 1.0);
            }
        }
        if let Some(payload) = dnd_release(ui, &response) {
            if accepts(tab, &payload) {
                actions.push(RundownAction::Drop {
                    tab: tab.id,
                    payload: payload.clone(),
                    anchor: None,
                    place: Place::End,
                });
            }
        }

        // Worked out on a drag move only (see `DragScroll::line`).
        let top = ui.clip_rect().top();
        if let Some(scroll) = state.drag_scroll.get_mut(&tab.id) {
            if drag_moved || drop_line.is_none() {
                scroll.line = drop_line.map(|y| y - top);
            } else if let Some(line) = scroll.line {
                drop_line = Some(line + top);
            }
        }
        if let Some(y) = drop_line {
            let width = ui.clip_rect().width();
            let left = ui.clip_rect().left();
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(left, y), vec2(width, 2.0)),
                0.0,
                DROP_LINE,
            );
        }
    });

    state.viewports.insert(tab.id, scrolled.inner_rect.height());
    state.scroll_geometry.insert(
        tab.id,
        ScrollGeometry {
            viewport: scrolled.inner_rect,
            content_height: scrolled.content_size.y,
            offset: scrolled.state.clamped_offset().y,
        },
    );
    let (content, viewport, offset) = (
        scrolled.content_size.y,
        scrolled.inner_rect.height(),
        scrolled.state.clamped_offset().y,
    );
    state.scroll.insert(tab.id, (content, viewport, offset));
    if strip_width > 0.0 {
        let strip = Rect::from_min_max(pos2(list_rect.right(), full.top()), full.max);
        // A press on the bar leaves the keyboard focus in the tree, as
        // QAbstractScrollArea's scroll bars and the go-to tool buttons take
        // none; egui takes it from the tree on any press elsewhere.
        let pressed_on_bar = ui.input(|i| {
            (i.pointer.any_pressed() || i.pointer.any_click())
                && i.pointer.interact_pos().is_some_and(|p| strip.contains(p))
        });
        let input = crate::scroll_bar::show(
            ui,
            stable_id(("rundown-scroll-bar", tab.id.0)),
            strip,
            &bar_style,
            content,
            viewport,
            offset,
            row,
        );
        if pressed_on_bar && had_focus {
            ui.memory_mut(|m| m.request_focus(tree_id));
        }
        if let Some(offset) = input.offset {
            state.scroll_to.insert(tab.id, offset);
            ui.ctx().request_repaint();
        }
        for (clicked, bottom) in [(input.go_top, false), (input.go_bottom, true)] {
            if clicked {
                actions.push(RundownAction::GoToEdge {
                    tab: tab.id,
                    bottom,
                });
            }
        }
    }

    let at = caspar_common::context_key::row_point(current_rect, first_rect, scrolled.inner_rect);
    let dialog = &mut state.auto_loop_dialog;
    caspar_common::context_key::show(ui, tree_id, menu_key, at, |ui| {
        context_menu(ui, tab, actions, dialog)
    });

    if pane_index == view.focused_pane && state.flashes.keys().any(|k| k.tab == tab.id) {
        ui.ctx().request_repaint();
    }
}

/// `area` scrolled to `offset` this frame, if there is one.
fn with_offset(area: egui::ScrollArea, offset: Option<f32>) -> egui::ScrollArea {
    match offset {
        Some(offset) => area.vertical_scroll_offset(offset),
        None => area,
    }
}

/// Qt's auto-scroll of the tree under a drag ([`AutoScroll`]): the offset to
/// scroll to this frame, if it scrolls, and whether this frame is a drag move
/// (the pointer is on another pixel of the viewport than last frame).
///
/// `RundownTreeBaseWidget::dragMoveEvent` hands every drag over an unlocked
/// tree to `QTreeWidget::dragMoveEvent`, which auto-scrolls, except one
/// picture file from outside; a drag the tree then refuses scrolls it too.
fn drag_auto_scroll(ui: &Ui, tab: &RundownTab, state: &mut ViewState) -> (Option<f32>, bool) {
    let ctx = ui.ctx();
    let geometry = state.scroll_geometry.get(&tab.id).copied();
    let dragging = !tab.locked
        && match DragPayload::from_dnd(ctx) {
            Some(DragPayload::ImageFile(_)) => false,
            Some(_) => true,
            None => ui.input(|i| {
                let files = &i.raw.hovered_files;
                !files.is_empty()
                    && !(files.len() == 1
                        && files[0]
                            .path
                            .as_ref()
                            .is_some_and(|p| rows::is_image_file(&p.to_string_lossy())))
            }),
        };
    let over = geometry
        .zip(ctx.pointer_latest_pos())
        .filter(|(g, p)| dragging && g.viewport.contains(*p));
    let Some((geometry, pointer)) = over else {
        if let Some(scroll) = state.drag_scroll.get_mut(&tab.id) {
            // `dragLeaveEvent` / `dropEvent`: stopAutoScroll.
            *scroll = DragScroll::default();
        }
        return (None, false);
    };
    // `dropEvent`: stopAutoScroll before the drop spot is read, so no tick
    // moves the rows under the pointer in the frame the drop lands.
    if ui.input(|i| i.pointer.any_released() || !i.raw.dropped_files.is_empty()) {
        state.drag_scroll.insert(tab.id, DragScroll::default());
        return (None, false);
    }
    let scroll = state.drag_scroll.entry(tab.id).or_default();
    let viewport = geometry.viewport;
    let height = viewport.height().round() as i32;
    let width = viewport.width().round() as i32;
    let mut view = ScrollView {
        width,
        height,
        vertical: ScrollBar {
            value: geometry.offset.round() as i32,
            max: (geometry.content_height - viewport.height())
                .max(0.0)
                .round() as i32,
            page_step: height,
        },
        // The tree does not scroll sideways; its bar's page is the width.
        horizontal: ScrollBar {
            value: 0,
            max: 0,
            page_step: width,
        },
    };
    let now_ms = (ui.input(|i| i.time) * 1000.0) as u64;
    let local = pointer - viewport.min;
    let pos = (local.x.round() as i32, local.y.round() as i32);
    let moved = scroll.last_pos != Some(pos);
    if moved {
        scroll.last_pos = Some(pos);
        scroll.auto.drag_move(now_ms, pos, &view);
    }
    let scrolled = scroll.auto.advance(now_ms, &mut view);
    if let Some(next) = scroll.auto.next_tick() {
        ctx.request_repaint_after(std::time::Duration::from_millis(
            next.saturating_sub(now_ms),
        ));
    }
    (scrolled.then_some(view.vertical.value as f32), moved)
}

/// `RundownTreeBaseWidget::dragEnterEvent`'s log line for a drag that has
/// just come over the tree: refused on a locked rundown, entered otherwise.
fn note_drag_enter(ui: &Ui, area: egui::Rect, tab: &RundownTab, state: &mut ViewState) {
    let over = ui
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| area.contains(p));
    let formats = if over {
        DragPayload::from_dnd(ui.ctx())
            .map(|payload| payload.formats())
            .or_else(|| {
                ui.input(|i| !i.raw.hovered_files.is_empty())
                    .then_some("text/uri-list")
            })
    } else {
        None
    };
    match formats {
        Some(formats) => {
            if state.drags_inside.insert(tab.id) {
                log_drag_enter(tab.locked, formats);
            }
        }
        None => {
            state.drags_inside.remove(&tab.id);
        }
    }
}

/// The line itself.
pub(crate) fn log_drag_enter(locked: bool, formats: &str) {
    if locked {
        log::debug!("Drag refused: this rundown is locked (formats: {formats})");
    } else {
        log::debug!("Drag entered a rundown (formats: {formats})");
    }
}

/// `RundownWidget::eventFilter`'s line for a tab drag that enters or is
/// dropped on a pane. The original names the widget under the cursor; the
/// port names the pane's tab widget, which is where that widget sits.
pub(crate) fn log_tab_drag(dropped: bool, pane: usize, drag: TabDrag) {
    let (name, source) = (
        pane_name(pane),
        if drag.pane == 1 {
            "secondary"
        } else {
            "primary"
        },
    );
    let what = if dropped { "dropped" } else { "entered" };
    let target = if drag.pane == pane {
        "its own pane"
    } else {
        "the other pane"
    };
    log::debug!("Tab drag {what} over {name} (QTabWidget): source {source}, target {target}");
}

fn pane_name(pane: usize) -> &'static str {
    if pane == 1 {
        "tabWidgetRundownSecondary"
    } else {
        "tabWidgetRundown"
    }
}

/// A tab coming into view in a pane (a tab switch, a split, a tab dragged
/// over): its rows start from their play counts as they are now, and none of
/// its flashes from before carry on. Each C++ `RundownTreeWidget` keeps its
/// own animations and runs them while hidden, so a row played out of sight
/// does not flash when its tab comes back, and a row of another tab with the
/// same number never flashes for it.
fn tab_shown(tab: &RundownTab, pane_index: usize, state: &mut ViewState) {
    if state.shown.insert(pane_index, tab.id) == Some(tab.id) {
        return;
    }
    state.flashes.retain(|key, _| key.tab != tab.id);
    for (item, _) in tab.walk() {
        state
            .play_counts
            .insert(TabRow::new(tab.id, item.id), item.play_count);
    }
}

/// Drops what the panel kept about the rows of tabs that were closed (and
/// which tab a pane showed, for a pane that is gone). Runs the sweep only
/// when the set of open tabs changed.
fn forget_closed_tabs(view: &RundownView, state: &mut ViewState) {
    let open = view.panes.iter().flat_map(|p| p.tabs.iter().map(|t| t.id));
    if open.clone().eq(state.open_tabs.iter().copied()) {
        return;
    }
    state.open_tabs = open.collect();
    let tabs = &state.open_tabs;
    state.flashes.retain(|key, _| tabs.contains(&key.tab));
    state.play_counts.retain(|key, _| tabs.contains(&key.tab));
    state.exit_buttons.retain(|key, _| tabs.contains(&key.tab));
    state.viewports.retain(|tab, _| tabs.contains(tab));
    state.drag_scroll.retain(|tab, _| tabs.contains(tab));
    state.scroll_geometry.retain(|tab, _| tabs.contains(tab));
    state
        .shown
        .retain(|pane, tab| *pane < view.panes.len() && tabs.contains(tab));
}

/// The drag over this response, ours or the Library's (`Response::dnd_hover_payload`
/// for both payload types).
fn dnd_hover(ui: &Ui, response: &egui::Response) -> Option<DragPayload> {
    if response.contains_pointer() {
        DragPayload::from_dnd(ui.ctx())
    } else {
        None
    }
}

/// The drag released on this response (`Response::dnd_release_payload`), ours
/// or the Library's; the drag ends here.
fn dnd_release(ui: &Ui, response: &egui::Response) -> Option<DragPayload> {
    if response.contains_pointer() && ui.input(|i| i.pointer.any_released()) {
        let payload = DragPayload::from_dnd(ui.ctx());
        if payload.is_some() {
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
        payload
    } else {
        None
    }
}

fn accepts(tab: &RundownTab, payload: &DragPayload) -> bool {
    let (library, rundown) = match payload {
        DragPayload::LibraryItem(_) => (true, false),
        DragPayload::RundownItems { .. } | DragPayload::OtherClientRows { .. } => (false, true),
        // The tree takes no stored data; a selected template row does.
        DragPayload::ImageFile(_) | DragPayload::LibraryData(_) => (false, false),
    };
    drop_rules::accepts(tab.locked, library, rundown)
}

struct RowContext<'a> {
    tab: &'a RundownTab,
    settings: &'a DisplaySettings,
    timing: &'a Timing,
    row: &'a VisibleRow<'a>,
    index: usize,
    tree_id: Id,
    focused: bool,
}

/// The channel a plain row's badge shows. While plays go to preview, a
/// selected row of the active rundown shows the server's preview channel
/// (`updatePreviewChannelBadgeForSelection`); drawn from the selection every
/// frame, so a row that leaves it goes back at once.
fn badge_channel(item: &RundownItem, selected: bool, settings: &DisplaySettings) -> i32 {
    if rows::badge_is_zero(&item.item_type) {
        // `setupChannelBadge(frameItem, labelColor, 0)`, and no channel
        // signal sets it again.
        0
    } else if selected && item.active && settings.preview_redirect && item.preview_channel > 0 {
        item.preview_channel
    } else {
        item.channel
    }
}

/// A colour faded by the row's opacity effects.
fn faded(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity)
}

/// `top` painted over the opaque `under`.
fn blend(top: Color32, under: Color32) -> Color32 {
    let [r, g, b, _] =
        caspar_common::contrast::over(top.to_srgba_unmultiplied(), under.to_srgba_unmultiplied());
    Color32::from_rgb(r, g, b)
}

fn rgba(c: Rgba) -> Color32 {
    crate::colours::to_egui(c)
}

/// How wide a gateway row's exit buttons are. `rebuildExitButtons` sets
/// their box to `frameItem->width() - 70` when it builds them: first while
/// the widget is made, when the frame still has the form's width (678, so
/// 608), then each time the exits change or one is clicked, at the row's
/// width then, and when the gateway is renamed (`labelChanged` ->
/// `updateVisuals` -> `rebuildExitButtons`). The buttons keep that width
/// when the row is resized later.
fn exit_buttons_width(
    state: &mut ViewState,
    key: TabRow,
    item: &RundownItem,
    row_width: f32,
) -> f32 {
    let Some(gateway) = &item.gateway else {
        return rows::EXIT_BUTTONS_FIRST_WIDTH;
    };
    match state.exit_buttons.get(&key) {
        None => {
            let width = rows::EXIT_BUTTONS_FIRST_WIDTH;
            state
                .exit_buttons
                .insert(key, (gateway.clone(), item.label.clone(), width));
            width
        }
        // The same exits, selection, exit label and name: not built again.
        Some((built, label, width)) if built == gateway && *label == item.label => *width,
        Some(_) => {
            let width = (row_width - rows::EXIT_BUTTONS_RIGHT).max(0.0);
            state
                .exit_buttons
                .insert(key, (gateway.clone(), item.label.clone(), width));
            width
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn row_ui(
    ui: &mut Ui,
    cx: RowContext<'_>,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
    drop_line: &mut Option<f32>,
    hovered_image: Option<&str>,
    dropped_image: Option<&str>,
) -> (Rect, bool) {
    let RowContext {
        tab,
        settings,
        timing,
        row,
        index,
        tree_id,
        focused,
    } = cx;
    let item = row.item;
    let compact = tab.compact_view;
    let height = rows::row_height(item, compact);
    let width = ui.available_width();
    // Not a Tab stop: the tree is (see the end of the tree's drawing).
    let (full, response) = ui.allocate_exact_size(vec2(width, height), Sense::CLICK | Sense::DRAG);
    let indent = row.depth as f32 * INDENTATION;
    let rect = Rect::from_min_max(pos2(full.left() + indent, full.top()), full.max);
    let at = |x: f32, y: f32| rect.min + vec2(x, y);
    let painter = ui.painter_at(full);

    // Flash on each execution of an active item.
    let key = TabRow::new(tab.id, item.id);
    let previous = state.play_counts.insert(key, item.play_count);
    if previous.is_some_and(|p| p != item.play_count) && item.active {
        state.flashes.insert(
            key,
            Flash {
                started: ui.input(|i| i.time),
                channel: item.channel,
            },
        );
    }

    let selected = tab.selected.contains(&item.id);
    // The row is painted: tell a screen reader what it shows (a
    // QTreeWidgetItem's text).
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::accesskit::Role::TreeItem,
            true,
            selected,
            rows::accessible_text(item),
        )
    });
    // A tree item is selected, not toggled.
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.clear_toggled();
        node.set_selected(selected);
    });
    // The tree has the focus, not its rows; the current row is its active
    // descendant, so a screen reader reads the row the arrows moved to, as
    // a QTreeView reports its current index.
    if tab.current == Some(item.id) {
        ui.ctx().accesskit_node_builder(tree_id, |node| {
            node.set_active_descendant(response.id.accesskit_id());
        });
    }
    let disabled_opacity = if item.disabled { 0.55 } else { 1.0 };
    let frame_opacity = disabled_opacity * if item.used { 0.25 } else { 1.0 };

    // Backgrounds: alternating rows, the selection, the row's own colour,
    // and the autoplay or autostep highlight over the whole row.
    let tree = &settings.tree;
    let row_base = rgba(if index % 2 == 1 {
        tree.alternate
    } else {
        tree.base
    });
    painter.rect_filled(full, 0.0, row_base);
    // The tree's selection (`::item:selected`, a fill and a 1 px border) is
    // the tree's own paint, under the row's widget and its colour: only the
    // focused pane shows it, as the original clears the other pane's
    // (`setActive`).
    let selection_fill = rgba(tree.selection);
    let show_selection = selected && focused;
    let mut shown = row_base;
    if show_selection {
        painter.rect_filled(full, 0.0, selection_fill);
        shown = blend(selection_fill, shown);
    }
    // The autoplay tint is the row frame's style sheet, so it takes the
    // place of the row's own colour (`setAutoPlayHighlight`).
    let item_fill = if item.highlight == Highlight::AutoPlay {
        rgba(AUTOPLAY_HIGHLIGHT)
    } else {
        rgba(parse_style_color(&item.color))
    };
    painter.rect_filled(rect, 0.0, faded(item_fill, frame_opacity));
    shown = blend(item_fill, shown);
    match item.highlight {
        Highlight::None | Highlight::AutoPlay => {}
        Highlight::Autostep => {
            painter.rect_filled(
                rect,
                0.0,
                rgba(autostep_color(&settings.autostep_highlight)),
            );
        }
    }
    if show_selection {
        painter.rect_stroke(
            full,
            0.0,
            Stroke::new(1.0, rgba(tree.selection_border)),
            StrokeKind::Inside,
        );
    }
    // Text on the row: the theme's text colour as the original's QLabel
    // has it (the fixed grey was unreadable on the Light theme), switched to
    // black or white where the row's own colour, or the selection under it,
    // would drop it below WCAG AA.
    let row_text = readable_text_egui(ui.visuals().text_color(), shown, shown);
    let dim_text = readable_text_egui(rgba(tree.detail_text), shown, shown);
    // The current row of the focused pane, when it is not playing, is
    // marked green on its strip and down the badge's left
    // (`setSelectionHighlight`).
    let current_highlight = focused && tab.current == Some(item.id) && !item.active;

    // The channel badge.
    let badge_rect = Rect::from_min_size(rect.min, vec2(BADGE_WIDTH, height));
    let colors = &settings.channel_colors;
    let (badge_fill, badge_text, badge_size) = if let Some(gateway) = &item.gateway {
        (
            rgba(parse_style_color(&gateway.badge_color)),
            format::gateway_badge_text(gateway.is_exit),
            12.0,
        )
    } else if let Some(group) = &item.group {
        let badge = GroupBadge::from_channels(group.children.iter().map(|c| c.channel));
        let fill = match badge {
            GroupBadge::Empty => rgba(colors.channel_color(0)),
            GroupBadge::Channel(c) => rgba(colors.channel_color(c)),
            GroupBadge::Mixed => Color32::from_rgb(0x44, 0x44, 0x44),
        };
        (fill, badge.text(), badge.font_size())
    } else {
        let channel = badge_channel(item, selected, settings);
        (
            rgba(colors.channel_color(channel)),
            format::badge_text(
                channel,
                if rows::badge_shows_videolayer(&item.item_type) {
                    item.videolayer
                } else {
                    0
                },
            ),
            12.0,
        )
    };
    painter.rect_filled(badge_rect, 0.0, faded(badge_fill, frame_opacity));
    painter.rect_stroke(
        badge_rect,
        0.0,
        Stroke::new(2.0, Color32::from_rgb(0x1a, 0x1a, 0x1a)),
        StrokeKind::Inside,
    );
    if current_highlight {
        painter.rect_filled(
            Rect::from_min_size(badge_rect.min, vec2(2.0, height)),
            0.0,
            rgba(crate::palette::CURRENT_HIGHLIGHT),
        );
    }
    // `font.setWeight(QFont::Black)`: Open Sans's heaviest face.
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        badge_text,
        named_font(ui, "OpenSans-ExtraBold", badge_size),
        faded(Color32::WHITE, frame_opacity),
    );

    // The group stripe: down the left of a row inside a group, along the
    // bottom of an open group's own row.
    let group_color = faded(rgba(parse_style_color(DEFAULT_GROUP_COLOR)), frame_opacity);
    if row.parent.is_some() {
        painter.rect_filled(
            Rect::from_min_size(at(0.0, 0.0), vec2(6.0, height)),
            0.0,
            group_color,
        );
    }
    if item.is_expanded() {
        painter.rect_filled(
            Rect::from_min_size(at(17.0, height - 2.0), vec2(54.0, 2.0)),
            0.0,
            group_color,
        );
    }

    // The type icon, with the loop overlay on it.
    let icon_size = if compact { 16.0 } else { 32.0 };
    let icon_rect = Rect::from_min_size(at(ICON_X, 2.0), vec2(icon_size, icon_size));
    let gateway_exit = item.gateway.as_ref().is_some_and(|g| g.is_exit);
    if let Some(name) = icons::type_icon(&item.item_type, gateway_exit) {
        paint_icon(&painter, name, icon_rect, frame_opacity);
    }
    if rows::form(&item.item_type).loop_overlay && item.looping {
        // `labelLoopOverlay`: a 32 px label at (22, 1) holding the 16 px
        // image unscaled in its centre, so the loop sits in the middle of
        // the type icon. Compact View shrinks a movie's label to 16 px (the
        // image fills it); an audio row's label keeps its size.
        let label = if compact && item.item_type != "AUDIO" {
            Rect::from_min_size(at(ICON_X, 1.0), vec2(16.0, 16.0))
        } else {
            Rect::from_min_size(at(ICON_X, 1.0), vec2(32.0, 32.0))
        };
        let r = Rect::from_center_size(label.center(), vec2(16.0, 16.0));
        paint_icon(&painter, "LoopIconOverlay", r, frame_opacity);
    }

    // The label, italic and grey when disabled.
    let label_color = if item.disabled {
        Color32::from_rgba_unmultiplied(140, 140, 140, 200)
    } else {
        row_text
    };
    let shell = rows::shell_command_label(item, settings.allow_shell_commands);
    let mut label_job = egui::text::LayoutJob::single_section(
        shell
            .as_ref()
            .map_or_else(|| rows::label_text(item), |(text, _)| text.clone()),
        egui::TextFormat {
            font_id: FontId::proportional(13.0),
            color: faded(label_color, frame_opacity),
            italics: item.disabled,
            ..Default::default()
        },
    );
    // `labelLabel` is 5000 px wide in every row's .ui file: a long label is
    // not elided, it runs on under the status icons and is cut off where
    // the row ends.
    label_job.wrap.max_rows = 1;
    label_job.wrap.max_width = f32::INFINITY;
    let galley = ui.fonts_mut(|f| f.layout_job(label_job));
    let label_rect = Rect::from_min_size(at(LABEL_X, 2.0), galley.size()).intersect(rect);
    painter
        .with_clip_rect(rect.intersect(painter.clip_rect()))
        .galley(at(LABEL_X, 2.0), galley, row_text);
    if let Some((_, tooltip)) = shell.filter(|(_, tip)| !tip.is_empty()) {
        ui.interact(
            label_rect,
            stable_id(("rundown-label", tab.id.0, item.id.0)),
            Sense::hover(),
        )
        .qt_tooltip(tooltip);
    }

    // A movie whose time has stopped while it plays (`RundownMovieWidget::setFrozen`).
    if item.frozen {
        let font = FontId::proportional(9.0);
        let text_width = ui.fonts_mut(|f| {
            f.layout_no_wrap("FROZEN".to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        });
        let r = Rect::from_min_size(at(BADGE_WIDTH + 74.0, 18.0), vec2(text_width + 8.0, 13.0));
        painter.rect_filled(r, 3.0, Color32::from_rgb(220, 40, 40));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "FROZEN",
            font,
            Color32::WHITE,
        );
        ui.interact(
            r,
            stable_id(("rundown-frozen", tab.id.0, item.id.0)),
            Sense::hover(),
        )
        .qt_tooltip(
            "The server's time for this clip has not moved for three seconds while it plays.",
        );
    }

    // Dropped by the on-air engine after an error (no C++ counterpart: the
    // original crashed). Next to FROZEN when both show.
    if let Some(detail) = &item.stopped_after_error {
        let font = FontId::proportional(9.0);
        let measure = |text: &str| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
        };
        let left = BADGE_WIDTH
            + 74.0
            + if item.frozen {
                measure("FROZEN") + 12.0
            } else {
                0.0
            };
        let r = Rect::from_min_size(at(left, 18.0), vec2(measure("STOPPED") + 8.0, 13.0));
        painter.rect_filled(r, 3.0, Color32::from_rgb(230, 120, 20));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "STOPPED",
            font,
            Color32::WHITE,
        );
        ui.interact(
            r,
            stable_id(("rundown-stopped", tab.id.0, item.id.0)),
            Sense::hover(),
        )
        .qt_tooltip(detail.as_str());
    }

    // A row with a "Fire at" time: `TimeTriggers::tick`'s badge, a QLabel
    // made in the row's frame at (BADGE_WIDTH + 128, 18), sized to its
    // text, raised over the row's other labels. Its style sheet: 9 px text,
    // 4 px padding left and right, 3 px corners; warm and bold while armed
    // and the row is enabled, grey otherwise.
    if let Some(fire_at) = &item.fire_at {
        let font = if fire_at.lit {
            named_font(ui, "OpenSans-Bold", 9.0)
        } else {
            FontId::proportional(9.0)
        };
        let (fill, text) = if fire_at.lit {
            (
                Color32::from_rgba_unmultiplied(200, 140, 30, 220),
                Color32::WHITE,
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(60, 60, 60, 200),
                Color32::from_rgb(190, 190, 190),
            )
        };
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(fire_at.text.clone(), font, text));
        let size = vec2(galley.size().x + 8.0, galley.size().y.max(13.0));
        let r = Rect::from_min_size(at(BADGE_WIDTH + 128.0, 18.0), size);
        painter.rect_filled(r, 3.0, fill);
        painter.galley(
            pos2(r.left() + 4.0, r.center().y - galley.size().y / 2.0),
            galley,
            text,
        );
        ui.interact(
            r,
            stable_id(("rundown-fire-at", tab.id.0, item.id.0)),
            Sense::hover(),
        )
        .qt_tooltip(fire_at.tooltip.as_str());
    }

    // A gateway's buttons under its label (`rebuildExitButtons`).
    let buttons = rows::exit_buttons(item);
    if !buttons.is_empty() {
        use crate::palette::DEFAULT_ITEM_HEIGHT;
        let (selected_color, normal_color, return_color) =
            rows::exit_button_colors(&item.item_type);
        let to_color = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
        let width = exit_buttons_width(state, TabRow::new(tab.id, item.id), item, rect.width());
        for (n, button) in buttons.iter().enumerate() {
            let top = DEFAULT_ITEM_HEIGHT
                + n as f32 * (rows::EXIT_BUTTON_HEIGHT + rows::EXIT_BUTTON_SPACING);
            let r = Rect::from_min_size(
                at(rows::EXIT_BUTTONS_X, top),
                vec2(width, rows::EXIT_BUTTON_HEIGHT),
            );
            let (text, fill, text_color, border) = match button {
                rows::ExitButton::Return => (
                    "\u{2190} Return".to_string(),
                    return_color,
                    Color32::from_rgba_unmultiplied(200, 200, 200, 220),
                    30,
                ),
                rows::ExitButton::Exit {
                    label,
                    selected: true,
                } => (label.clone(), selected_color, Color32::WHITE, 40),
                rows::ExitButton::Exit { label, .. } => (
                    label.clone(),
                    normal_color,
                    Color32::from_rgba_unmultiplied(200, 200, 200, 200),
                    20,
                ),
            };
            painter.rect_filled(r, 0.0, faded(to_color(fill), frame_opacity));
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, border)),
                StrokeKind::Inside,
            );
            painter.text(
                pos2(r.left() + 6.0, r.center().y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(11.0),
                faded(text_color, frame_opacity),
            );
            let clicked = ui
                .interact(
                    r,
                    stable_id(("rundown-exit", tab.id.0, item.id.0, n)),
                    Sense::click(),
                )
                .on_hover_cursor(QtCursor::PointingHand.egui())
                .clicked();
            if clicked {
                let gateway = item.gateway.as_ref().expect("buttons come from a gateway");
                actions.push(match button {
                    rows::ExitButton::Return => RundownAction::ReturnToEntrance {
                        tab: tab.id,
                        gateway_id: gateway.gateway_id.clone(),
                    },
                    rows::ExitButton::Exit { label, .. } => RundownAction::SelectGatewayExit {
                        tab: tab.id,
                        item: item.id,
                        label: label.clone(),
                    },
                });
            }
        }
    }

    // The second line: the fixed columns, or for a group its type list,
    // length and notes.
    let small = FontId::proportional(11.0);
    if !compact {
        let columns = rows::bottom_columns(item, settings);
        let available = (rect.width() - LABEL_X).max(0.0);
        let gap = 8.0;
        let count = columns.len().max(1) as f32;
        let column_width = ((available - gap * (count - 1.0)) / count).max(55.0);
        // `#labelDevice`, `#labelChannel` and the rest: `font-style: italic`
        // in the Flat theme.
        let italic = if tree.detail_italic {
            named_font(ui, "OpenSans-Italic", 11.0)
        } else {
            small.clone()
        };
        for (i, text) in columns.iter().enumerate() {
            if let Some(text) = text.as_ref().filter(|t| !t.is_empty()) {
                painter.text(
                    at(LABEL_X + i as f32 * (column_width + gap), BOTTOM_Y + 8.0),
                    Align2::LEFT_CENTER,
                    text,
                    italic.clone(),
                    faded(dim_text, frame_opacity),
                );
            }
        }
    }
    if let Some(group) = &item.group {
        let mut counts = GroupTypeCounts::default();
        for child in &group.children {
            counts.add(&child.item_type);
        }
        for (line, text) in counts.lines().iter().enumerate() {
            painter.text(
                at(80.0 + BADGE_SHIFT, BOTTOM_Y + line as f32 * 16.0),
                Align2::LEFT_TOP,
                text,
                small.clone(),
                faded(dim_text, frame_opacity),
            );
        }
        // `labelLength` is built the first time the timing bar walks the
        // group, which it never does for a disabled one.
        let length = timing
            .group_lengths
            .get(&item.id)
            .map(|&computed| format::group_length_text(computed, item.duration))
            .unwrap_or_default();
        if !length.is_empty() {
            let pos = at(320.0 + BADGE_SHIFT + 70.0 + 8.0, BOTTOM_Y);
            painter.text(
                pos,
                Align2::LEFT_TOP,
                length,
                small.clone(),
                faded(dim_text, frame_opacity),
            );
            // `labelLength` is a 120 by 16 label with its own tooltip.
            ui.interact(
                Rect::from_min_size(pos, vec2(120.0, 16.0)),
                stable_id(("rundown-group-length", item.id.0)),
                Sense::hover(),
            )
            .qt_tooltip(format::GROUP_LENGTH_TOOLTIP);
        }
        if !group.notes.is_empty() {
            painter.text(
                at(470.0 + BADGE_SHIFT, 1.0),
                Align2::LEFT_TOP,
                &group.notes,
                small.clone(),
                faded(dim_text, frame_opacity),
            );
        }
    }

    // The bank and clone badges at the badge's right edge.
    if let Some(bank) = format::bank_badge(item.trigger_bank) {
        let r = Rect::from_min_size(at(BADGE_WIDTH, 2.0), vec2(24.0, 14.0));
        painter.rect_filled(
            r,
            3.0,
            faded(
                Color32::from_rgba_unmultiplied(255, 165, 0, 200),
                frame_opacity,
            ),
        );
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            bank,
            named_font(ui, "OpenSans-Bold", 10.0),
            Color32::WHITE,
        );
    }
    // The three gateway widgets have no clone support (`setupCloneSupport`
    // is called by every other row widget), so no link badge.
    if !item.clone_group_id.is_empty() && item.gateway.is_none() {
        let r = Rect::from_min_size(at(BADGE_WIDTH, 18.0), vec2(14.0, 14.0));
        painter.rect_filled(
            r,
            3.0,
            faded(
                Color32::from_rgba_unmultiplied(100, 180, 255, 200),
                frame_opacity,
            ),
        );
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "\u{1f517}",
            FontId::proportional(10.0),
            Color32::WHITE,
        );
    }

    // The marks, each with its own tooltip.
    for (n, mark) in markers::marks(item).into_iter().enumerate() {
        let r = Rect::from_min_size(at(mark.x, markers::MARKER_Y), vec2(mark.width, 14.0));
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(90));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            mark.glyph,
            FontId::proportional(10.0),
            rgba(mark.color),
        );
        let mark_response = ui.interact(
            r,
            stable_id(("rundown-mark", tab.id.0, item.id.0, n)),
            Sense::hover(),
        );
        if mark.glyph == "\u{1f5bc}" {
            mark_response.qt_tooltip_ui(&reference_image_qt_text(item), |ui| {
                reference_image_tooltip(ui, item)
            });
        } else if !mark.tooltip.is_empty() {
            mark_response.qt_tooltip(mark.tooltip);
        }
    }

    // The status icons, right-aligned, then the active strip at the edge.
    let strip = Rect::from_min_max(pos2(rect.right() - ACTIVE_STRIP, rect.top()), rect.max);
    let now = ui.input(|i| i.time);
    let strip_color = match state.flashes.get(&key).copied() {
        Some(flash) => match flash.color_at(now, colors) {
            Some(c) => Some(rgba(c)),
            None => {
                state.flashes.remove(&key);
                item.active.then(|| {
                    rgba(active_color(
                        item.channel,
                        &settings.active_indicator,
                        colors,
                    ))
                })
            }
        },
        None => item.active.then(|| {
            rgba(active_color(
                item.channel,
                &settings.active_indicator,
                colors,
            ))
        }),
    };
    let strip_color =
        strip_color.or_else(|| current_highlight.then(|| rgba(crate::palette::CURRENT_HIGHLIGHT)));
    if let Some(color) = strip_color {
        painter.rect_filled(strip, 0.0, color);
    }

    let mut x = strip.left();
    let icon = if compact { 16.0 } else { 32.0 };
    for status in rows::status_icons(item).into_iter().rev() {
        let w = if status == StatusIcon::OscTime {
            220.0
        } else {
            icon
        };
        x -= w;
        // A group's icons sit in the middle of its taller row.
        let top = if item.is_group() {
            rect.top() + ((height - icon) / 2.0).max(2.0)
        } else {
            rect.top() + 2.0
        };
        let r = Rect::from_min_size(pos2(x, top), vec2(w, icon.min(height - 4.0)));
        match status {
            StatusIcon::OscTime => osc_time(&painter, r, item, row_text, settings, compact),
            StatusIcon::Gpi { connected } => {
                let name = if connected {
                    "GpiConnected"
                } else {
                    "GpiDisconnected"
                };
                paint_icon(&painter, name, r, frame_opacity);
            }
            StatusIcon::AutoPlay => {
                let name = if item.is_group() {
                    "AutoPlayGroup"
                } else {
                    "AutoPlayItem"
                };
                paint_icon(&painter, name, r, frame_opacity);
            }
            StatusIcon::Loop => {
                // A group's loop is the overlay image on its own (16 px).
                let size = icon / 2.0;
                let r = Rect::from_center_size(r.center(), vec2(size, size));
                paint_icon(&painter, "LoopIconOverlay", r, frame_opacity);
            }
            StatusIcon::Disconnected => paint_icon(&painter, "Disconnected", r, frame_opacity),
        }
    }

    // The outline of a held release hotkey lies over everything in the row.
    if let Some(colour) = state
        .release_outline
        .filter(|_| has_release_outline(state.release_outline, selected, focused))
    {
        painter.rect_stroke(
            full,
            0.0,
            Stroke::new(RELEASE_OUTLINE_WIDTH, colour),
            StrokeKind::Inside,
        );
    }

    // Interaction. Presses and releases are the tree's (see `mouse`); a
    // double click opens or closes a group there, and playing is the
    // shell's keys' and buttons' job.
    let mods = ui.input(|i| i.modifiers);
    let ctrl = mods.command || mods.ctrl;
    // Qt's 10 px (`startDragDistance`), not egui's 6 px or a long press:
    // a press held still keeps its release, which Qt selects on.
    if drag_look::drag_started(&response) {
        state.mouse.dragging = true;
        let items = if selected {
            tab.selected.clone()
        } else {
            vec![item.id]
        };
        egui::DragAndDrop::set_payload(
            ui.ctx(),
            DragPayload::RundownItems {
                source: tab.id,
                items,
                linked_clone: ctrl,
            },
        );
    }
    // A screen reader's click on the row (Narrator Invoke, VoiceOver
    // VO+Space) is a plain left click on it, as Qt's accessible
    // QTreeWidgetItem press is.
    if ui.input(|i| i.has_accesskit_action_request(response.id, egui::accesskit::Action::Click)) {
        actions.push(RundownAction::MousePress {
            tab: tab.id,
            item: Some(item.id),
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
            double: false,
        });
        actions.push(RundownAction::MouseRelease {
            tab: tab.id,
            item: Some(item.id),
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
        });
    }
    let row_place = |pointer: Pos2| {
        let open_group = item.is_group() && item.is_expanded() && !item.children().is_empty();
        let empty_group = item.is_group() && item.children().is_empty();
        drop_rules::place_for(
            true,
            pointer.y.round() as i32,
            rect.top().round() as i32,
            height as i32,
            open_group,
            empty_group,
        )
    };
    // Stored data dropped on the selected template row goes to the
    // Inspector's template data (`RundownTemplateWidget::dropEvent`).
    let template_target = item.item_type == "TEMPLATE" && selected;
    // Nothing shows that the row takes it, as in the original: only the
    // drag cursor says yes (`acceptProposedAction`).
    if dnd_hover(ui, &response).is_some_and(|p| template_target && p.template_data().is_some()) {
        caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragCopy);
    }
    let released = dnd_release(ui, &response);
    if let Some(value) = released
        .as_ref()
        .filter(|_| template_target)
        .and_then(|p| p.template_data())
    {
        actions.push(RundownAction::AddTemplateData { tab: tab.id, value });
    }
    if let Some(payload) = dnd_hover(ui, &response) {
        if accepts(tab, &payload) {
            caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragCopy);
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                let place = row_place(pointer);
                *drop_line = Some(drop_rules::indicator_y(
                    place,
                    rect.top() as i32,
                    rect.bottom() as i32 - 1,
                ) as f32);
            }
        }
    }
    if let Some(payload) = released {
        if accepts(tab, &payload) {
            if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                let (anchor, place) = resolve_drop(tab, Some((item, row_place(pointer))), &payload);
                actions.push(RundownAction::Drop {
                    tab: tab.id,
                    payload: payload.clone(),
                    anchor,
                    place,
                });
            }
        }
    }

    // A picture from outside goes on the row under the cursor, not between
    // rows: the row is outlined instead of a line drawn.
    let pointer_here = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| full.contains(p));
    if pointer_here && !tab.locked {
        if hovered_image.is_some() {
            painter.rect_stroke(full, 0.0, Stroke::new(2.0, DROP_LINE), StrokeKind::Inside);
        }
        if let Some(path) = dropped_image {
            actions.push(RundownAction::SetReferenceImage {
                tab: tab.id,
                item: item.id,
                path: path.to_string(),
            });
        }
    }

    // Hovering a row with a reference image or a note shows it.
    if !item.reference_image.is_empty() || !item.note.trim().is_empty() {
        response
            .clone()
            .qt_tooltip_ui(&reference_image_qt_text(item), |ui| {
                reference_image_tooltip(ui, item)
            });
    }

    let hovered = response.hovered() || response.is_pointer_button_down_on();
    let context_response = response.clone();
    let dialog = &mut state.auto_loop_dialog;
    caspar_common::menu::context_menu(&context_response, |ui| {
        context_menu(ui, tab, actions, dialog)
    });

    (full, hovered)
}

/// A row (or the space under the rows, `item: None`) where the pointer can
/// press on the tree.
struct RowHit {
    item: Option<ItemId>,
    rect: Rect,
    /// The pointer is on it and not on something drawn over it (a
    /// gateway's buttons).
    hovered: bool,
}

/// The mouse buttons on one tree, as `QAbstractItemView` gets them: each
/// press on a row or under the rows (any button) focuses the tree and goes
/// to the model with the row and modifiers, the second press of a double
/// click marked; each release of a button pressed here goes too, with the
/// row it came up on, unless a drag took it. What they select is the
/// model's (`caspar_rundown::mouse`).
fn mouse(
    ui: &Ui,
    tab: &RundownTab,
    tree_id: egui::Id,
    clip: Rect,
    hits: &[RowHit],
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
) {
    let (events, time) = ui.input(|i| (i.events.clone(), i.time));
    let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
    let distance = ui.ctx().options(|o| o.input_options.max_click_dist);
    for event in events {
        let egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        } = event
        else {
            continue;
        };
        let Some(which) = (match button {
            egui::PointerButton::Primary => Some(MouseButton::Left),
            egui::PointerButton::Secondary => Some(MouseButton::Right),
            egui::PointerButton::Middle => Some(MouseButton::Middle),
            egui::PointerButton::Extra1 | egui::PointerButton::Extra2 => None,
        }) else {
            continue;
        };
        let ctrl = modifiers.command || modifiers.ctrl;
        let shift = modifiers.shift;
        if pressed {
            if !clip.contains(pos) {
                continue;
            }
            // Rows share their edges; the lower row has the edge (egui's hover
            // and Qt's `indexAt` both give it the lower row), so the search
            // runs from the last drawn.
            let Some(hit) = hits.iter().rev().find(|h| h.rect.contains(pos)) else {
                continue;
            };
            if !hit.hovered {
                continue;
            }
            let double = state.mouse.last_press.is_some_and(|(t, b, p, t_tab, was)| {
                !was && b == button
                    && t_tab == tab.id
                    && time - t <= delay
                    && (p - pos).length() <= distance
            });
            state.mouse.last_press = Some((time, button, pos, tab.id, double));
            // A press on a row starts Qt's delayed scroll to it
            // (`delayedAutoScroll`). The second press of a double click on
            // the same row is `mouseDoubleClickEvent`, which clears
            // `pressedIndex`, so the delayed scroll then does nothing; a
            // press under the rows leaves no pressed row either.
            let same = state
                .pressed
                .is_some_and(|p| p.tab == tab.id && Some(p.item) == hit.item);
            state.pressed = match hit.item {
                Some(_) if double && same => None,
                Some(item) => Some(Pressed {
                    tab: tab.id,
                    item,
                    at: time,
                }),
                None => None,
            };
            state.mouse.held.insert(which, tab.id);
            state.mouse.dragging = false;
            ui.memory_mut(|m| m.request_focus(tree_id));
            actions.push(RundownAction::MousePress {
                tab: tab.id,
                item: hit.item,
                button: which,
                ctrl,
                shift,
                double,
            });
        } else if state.mouse.held.get(&which) == Some(&tab.id) {
            state.mouse.held.remove(&which);
            if std::mem::take(&mut state.mouse.dragging) {
                continue;
            }
            // The tree took the focus on the press; egui hands a focusable
            // widget's focus away on a click that is not on it (the rows
            // are drawn over the tree's Tab stop), so it is asked for again.
            ui.memory_mut(|m| m.request_focus(tree_id));
            let item = hits
                .iter()
                .rev()
                .find(|h| clip.contains(pos) && h.rect.contains(pos))
                .and_then(|h| h.item);
            actions.push(RundownAction::MouseRelease {
                tab: tab.id,
                item,
                button: which,
                ctrl,
                shift,
            });
        }
    }
}

/// `OscTimeWidget` on the row: what the shell's `OscTime` worked out, or,
/// before the clip plays, the start time (`setStartTime`): the Library's
/// timecode between the in and out points' zero labels, no progress bar.
/// Compact view hides the labels, so then nothing shows.
fn osc_time(
    painter: &egui::Painter,
    r: Rect,
    item: &RundownItem,
    text: Color32,
    settings: &DisplaySettings,
    compact: bool,
) {
    let start;
    let (playback, bar) = match &item.playback {
        Some(playback) => (playback, true),
        None => {
            let Some(time) = rows::start_time(item) else {
                return;
            };
            if compact {
                return;
            }
            start = start_time_display(time, item.stopped_in_out.as_ref(), settings);
            (&start, false)
        }
    };
    if playback.record_only {
        // A File Recorder: the time alone at the right, red while it
        // records (`setRecordOnly`, `setRecording`).
        let color = if playback.recording {
            Color32::RED
        } else {
            text
        };
        painter.text(
            pos2(r.right() - 4.0, r.top() + 2.0),
            Align2::RIGHT_TOP,
            &playback.time_text,
            FontId::monospace(14.0),
            color,
        );
        return;
    }
    let color = if playback.paused {
        Color32::from_rgb(255, 190, 60)
    } else {
        text
    };
    // OscTimeWidget.ui: the in point at the left, the out point at the
    // right (small, grey), the time between them - unless Settings > Disable
    // in and out points hides the two, when the time keeps the right edge.
    let in_out = !playback.in_text.is_empty() || !playback.out_text.is_empty();
    if in_out {
        let points = FontId::monospace(10.0);
        let grey = Color32::from_gray(170);
        let y = r.top() + 4.0;
        painter.text(
            pos2(r.left() + 2.0, y),
            Align2::LEFT_TOP,
            &playback.in_text,
            points.clone(),
            grey,
        );
        painter.text(
            pos2(r.right() - 2.0, y),
            Align2::RIGHT_TOP,
            &playback.out_text,
            points,
            grey,
        );
    }
    let (at, align, size) = if in_out {
        (pos2(r.center().x, r.top() + 2.0), Align2::CENTER_TOP, 13.0)
    } else {
        (
            pos2(r.right() - 4.0, r.top() + 2.0),
            Align2::RIGHT_TOP,
            14.0,
        )
    };
    painter.text(
        at,
        align,
        &playback.time_text,
        FontId::monospace(size),
        color,
    );
    if !bar {
        return;
    }
    let bar = Rect::from_min_size(
        pos2(r.left() + 4.0, r.bottom() - 5.0),
        vec2(r.width() - 8.0, 3.0),
    );
    painter.rect_filled(bar, 1.0, Color32::from_gray(70));
    let done = Rect::from_min_size(
        bar.min,
        vec2(bar.width() * playback.progress.clamp(0.0, 1.0), 3.0),
    );
    painter.rect_filled(done, 1.0, color);
    if playback.looping {
        painter.text(
            pos2(r.left() + 4.0, r.top() + 2.0),
            Align2::LEFT_TOP,
            "\u{1f501}",
            FontId::proportional(11.0),
            text,
        );
    }
}

/// The text the C++ sets as the row's tooltip (`HoverNote::attach`): its
/// length sets how long the tip stays up.
fn reference_image_qt_text(item: &RundownItem) -> String {
    caspar_common::reference_image::hover_html(&item.reference_image, &item.note)
}

/// What `OscTimeWidget` reads after `setStartTime` and before any OSC: the
/// start time, and the in and out labels as the constructor set them
/// ("00:00:00:00", or "00:00:00.00" in drop-frame notation), hidden by
/// Settings > Disable in and out points. After a play, `reset` puts the
/// start time back but leaves the in and out labels as the play set them
/// (`stopped_in_out`).
fn start_time_display(
    time: &str,
    stopped_in_out: Option<&(String, String)>,
    settings: &DisplaySettings,
) -> crate::model::Playback {
    let zero = if settings.use_drop_frame_notation {
        "00:00:00.00".to_string()
    } else {
        "00:00:00:00".to_string()
    };
    let (in_text, out_text) = if settings.disable_in_and_out_points {
        (String::new(), String::new())
    } else {
        stopped_in_out
            .cloned()
            .unwrap_or_else(|| (zero.clone(), zero))
    };
    crate::model::Playback {
        time_text: time.to_string(),
        in_text,
        out_text,
        ..crate::model::Playback::default()
    }
}

fn reference_image_tooltip(ui: &mut Ui, item: &RundownItem) {
    if let Some((mime, bytes)) = decode_data_uri(&item.reference_image) {
        let uri = reference_image_uri(&item.reference_image, &mime);
        ui.add(egui::Image::from_bytes(uri, bytes).max_size(vec2(320.0, 240.0)));
    }
    let note = item.note.trim();
    if !note.is_empty() {
        ui.label(note);
    }
}

/// The name egui keeps a decoded reference image under: the picture's own
/// hash. egui caches images by name and never lets them go, so naming by
/// row would show another tab's row 1 its picture (row ids count from 1 in
/// every rundown) or keep a row's old picture; naming by the picture also
/// lets a rundown reopened in a new tab, or two rows with the same picture,
/// share one copy instead of adding another for the rest of the session.
pub fn reference_image_uri(picture: &str, extension: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    picture.hash(&mut hasher);
    format!(
        "bytes://rundown-reference-{:016x}.{}",
        hasher.finish(),
        extension
    )
}

/// A `data:image/...;base64,` URI as (extension, bytes).
pub fn decode_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (header, data) = rest.split_once(',')?;
    let mime = header.strip_suffix(";base64")?;
    let extension = mime.strip_prefix("image/").unwrap_or("png").to_string();
    Some((extension, decode_base64(data)?))
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b' ' | b'\n' | b'\r' => continue,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The row context menu, with the enable rules for the tab's selection.
fn context_menu(
    ui: &mut Ui,
    tab: &RundownTab,
    actions: &mut Vec<RundownAction>,
    auto_loop_dialog: &mut Option<(TabId, i32)>,
) {
    // The model reports the rows' auto-loop settings; a row it leaves out
    // shows the defaults the original shows for a fresh item.
    let s = menus::context_menu_state(tab, |id| tab.auto_loops.get(&id).cloned());
    let id = tab.id;
    let pick = |ui: &mut Ui,
                actions: &mut Vec<RundownAction>,
                enabled: bool,
                text: &str,
                command: ContextCommand| {
        if caspar_common::menu::Item::new(text)
            .enabled(enabled)
            .ui(ui)
            .clicked()
        {
            actions.push(RundownAction::ContextMenu { tab: id, command });
        }
    };

    ui.add_enabled_ui(s.tools, |ui| {
        caspar_common::menu::menu_button(ui, "Tools", |ui| {
            for (title, entries) in [
                ("Library", menus::TOOLS_LIBRARY),
                ("Mixer", menus::TOOLS_MIXER),
                ("Other", menus::TOOLS_OTHER),
            ] {
                caspar_common::menu::menu_button(ui, title, |ui| {
                    for (label, item_type, icon) in entries {
                        // `addAction(QIcon(...), label)`.
                        if caspar_common::images::menu_button(ui, true, icon, label).clicked() {
                            actions.push(RundownAction::ContextMenu {
                                tab: id,
                                command: ContextCommand::AddItem(item_type),
                            });
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    caspar_common::menu::separator(ui);
    pick(ui, actions, s.group, "Group", ContextCommand::Group);
    pick(ui, actions, s.ungroup, "Ungroup", ContextCommand::Ungroup);
    caspar_common::menu::separator(ui);
    ui.add_enabled_ui(s.mark, |ui| {
        caspar_common::menu::menu_button(ui, "Mark Item", |ui| {
            pick(ui, actions, true, "As Used", ContextCommand::MarkAsUsed);
            pick(ui, actions, true, "As Unused", ContextCommand::MarkAsUnused);
            pick(
                ui,
                actions,
                true,
                "All as Used",
                ContextCommand::MarkAllAsUsed,
            );
            pick(
                ui,
                actions,
                true,
                "All as Unused",
                ContextCommand::MarkAllAsUnused,
            );
        });
    });
    caspar_common::menu::separator(ui);
    pick(
        ui,
        actions,
        s.copy_properties,
        "Copy Properties",
        ContextCommand::CopyProperties,
    );
    pick(
        ui,
        actions,
        s.paste_properties,
        "Paste Properties",
        ContextCommand::PasteProperties,
    );
    pick(
        ui,
        actions,
        s.paste_properties_no_data,
        "Paste Properties (No Data)",
        ContextCommand::PastePropertiesNoData,
    );
    if s.clone_entries_visible {
        caspar_common::menu::separator(ui);
        pick(
            ui,
            actions,
            s.create_linked_clone,
            "Create Linked Clone",
            ContextCommand::CreateLinkedClone,
        );
        pick(
            ui,
            actions,
            s.unlink_clone,
            "Unlink Clone",
            ContextCommand::UnlinkClone,
        );
    }
    caspar_common::menu::separator(ui);
    pick(
        ui,
        actions,
        true,
        "Absorb Transforms",
        ContextCommand::AbsorbTransforms,
    );
    pick(
        ui,
        actions,
        true,
        "Extract Transforms",
        ContextCommand::ExtractTransforms,
    );
    if s.add_gateway_exit_visible {
        caspar_common::menu::separator(ui);
        pick(
            ui,
            actions,
            true,
            "Add Gateway Exit",
            ContextCommand::AddGatewayExit,
        );
    }
    caspar_common::menu::separator(ui);
    ui.add_enabled_ui(s.colorize, |ui| {
        caspar_common::menu::menu_button(ui, "Colorize Item", |ui| {
            for entry in COLORIZE_MENU {
                match entry {
                    None => {
                        caspar_common::menu::separator(ui);
                    }
                    Some((name, color)) => {
                        let checked = s.checked_color == Some(*name);
                        if caspar_common::menu::check_entry(ui, true, checked, name).clicked() {
                            actions.push(RundownAction::ContextMenu {
                                tab: tab.id,
                                command: ContextCommand::Colorize(color),
                            });
                            ui.close();
                        }
                    }
                }
            }
        });
    });
    caspar_common::menu::separator(ui);
    if s.auto_loop_visible {
        caspar_common::menu::menu_button(ui, "Auto-Loop", |ui| {
            if caspar_common::menu::check_entry(ui, true, s.auto_loop_enabled, "Enable Auto-Loop")
                .clicked()
            {
                actions.push(RundownAction::ContextMenu {
                    tab: tab.id,
                    command: ContextCommand::SetAutoLoop(!s.auto_loop_enabled),
                });
                ui.close();
            }
            caspar_common::menu::separator(ui);
            for (seconds, text) in menus::AUTO_LOOP_DELAYS {
                if caspar_common::menu::check_entry(ui, true, s.auto_loop_delay == seconds, text)
                    .clicked()
                {
                    actions.push(RundownAction::ContextMenu {
                        tab: tab.id,
                        command: ContextCommand::SetAutoLoopDelay(seconds),
                    });
                    ui.close();
                }
            }
            caspar_common::menu::separator(ui);
            if caspar_common::menu::entry_in_checked_menu(ui, true, "Custom Delay...").clicked() {
                // Seeded with the first selected row's delay, as the
                // submenu's ticks are.
                *auto_loop_dialog = Some((tab.id, menus::custom_delay::start(s.auto_loop_delay)));
                ui.close();
            }
        });
        caspar_common::menu::separator(ui);
    }
    pick(
        ui,
        actions,
        s.save_as_preset,
        "Save as Preset...",
        ContextCommand::SaveAsPreset,
    );
    caspar_common::menu::separator(ui);
    pick(ui, actions, s.remove, "Remove", ContextCommand::Remove);
}

/// The bar under the rundown.
fn timing_bar(
    ui: &mut Ui,
    tab: &RundownTab,
    timing: &Timing,
    state: &mut ViewState,
    actions: &mut Vec<RundownAction>,
    now: i32,
) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), TIMING_BAR_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(30, 30, 30, 200));
    painter.hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 70, 70, 200)),
    );

    let label_color = Color32::from_rgba_unmultiplied(200, 200, 200, 220);
    let font = FontId::proportional(11.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 2.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 14.0;
    let text = |s: String| egui::RichText::new(s).font(font.clone()).color(label_color);

    ui.label(text(format::total_label(timing.total_seconds))).qt_tooltip(
        "The whole rundown: clip lengths, Duration settings, and a group's own Duration where one is typed.\n\
         Disabled items count nothing.",
    );
    ui.label(text(format::from_selected_label(timing.remaining_seconds)))
        .qt_tooltip("From the selected item to the end of the rundown.");

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let over = timing::hard_out_over(&tab.hard_out, now, timing.remaining_seconds);
        if let Some(over) = over {
            let verdict = format::over_under(over);
            ui.label(
                egui::RichText::new(verdict.text)
                    .font(font.clone())
                    .strong()
                    .color(rgba(verdict.color)),
            );
            ui.label(text(format::ends_label(now, timing.remaining_seconds)))
                .qt_tooltip("When the rundown ends if it starts from the selected item now.");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }

        let edit_id = stable_id(("rundown-hard-out", tab.id.0));
        // Its own context menu leaves the edit going (Qt's popup focus-out).
        let editing = ui.memory(|m| m.has_focus(edit_id))
            || caspar_common::text_field::menu_open(ui.ctx(), edit_id);
        let buffer = state
            .hard_out_text
            .entry(tab.id)
            .or_insert_with(|| tab.hard_out.clone());
        if !editing {
            buffer.clone_from(&tab.hard_out);
        }
        // QRegularExpressionValidator: a keystroke that would leave text the
        // pattern cannot match is refused as it is typed.
        static VALIDATOR: std::sync::OnceLock<caspar_common::text_field::ValidatorFn> =
            std::sync::OnceLock::new();
        let validator = VALIDATOR
            .get_or_init(|| {
                std::sync::Arc::new(|t: &str| {
                    if timing::hard_out_input_allowed(t) {
                        caspar_common::text_field::FieldValidity::Acceptable
                    } else {
                        caspar_common::text_field::FieldValidity::Invalid
                    }
                })
            })
            .clone();
        let edit_font = font.clone();
        let output = caspar_common::text_field::TextField::singleline(buffer)
            .id(edit_id)
            // In the bar's own font: the hint otherwise takes the body
            // font and, at a large font size, is cut off by the bar.
            .hint_text(egui::RichText::new("none").font(font.clone()))
            .desired_width(72.0)
            .validator(validator)
            .configure(move |e| e.font(edit_font))
            .show(ui);
        let finished = output.editing_finished();
        output.response.accessible_name("Hard out").qt_tooltip(
            "The time this rundown must be off air, such as 21:00 or 21:00:00.\n\
             Saved with the rundown. Clear it to turn back-timing off.",
        );
        if finished {
            let edited = timing::edited_hard_out(buffer, &tab.hard_out);
            if edited != tab.hard_out {
                actions.push(RundownAction::SetHardOut {
                    tab: tab.id,
                    hard_out: edited.clone(),
                });
            }
            *buffer = edited;
        }
        ui.label(text("Hard out".to_string()));
    });
}

/// One of the original's images (`icons`), filling `rect`.
fn paint_icon(painter: &egui::Painter, name: &'static str, rect: Rect, opacity: f32) {
    if let Some(texture) = icons::texture(painter.ctx(), name) {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            faded(Color32::WHITE, opacity),
        );
    }
}

/// A face the shell registers by name (`FontFamily::Name`, such as
/// "OpenSans-Bold"), or the plain face where it has none.
fn named_font(ui: &Ui, name: &str, size: f32) -> FontId {
    thread_local! {
        /// Families already found, so a row's font costs no new name.
        static FOUND: std::cell::RefCell<Vec<egui::FontFamily>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    let known = FOUND.with(|found| {
        found
            .borrow()
            .iter()
            .find(|f| matches!(f, egui::FontFamily::Name(n) if &**n == name))
            .cloned()
    });
    if let Some(family) = known {
        return FontId::new(size, family);
    }
    let family = egui::FontFamily::Name(name.into());
    if ui.fonts(|f| f.definitions().families.contains_key(&family)) {
        FOUND.with(|found| found.borrow_mut().push(family.clone()));
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

fn search_bar_key() -> Id {
    Id::NULL.with("caspar-rundown-search-bar-drawn")
}

/// The search bar was drawn in this pass or the one before: the rundown
/// panel is in the window (not in Simple Mode), so the search's Esc, a
/// window shortcut, is live (`RundownWidget`'s `searchBar` is visible).
pub fn search_bar_shown(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(search_bar_key()))
        .is_some_and(|drawn| drawn + 1 >= pass)
}

/// The offset that brings the current row into a view `view_height` tall,
/// scrolled to `offset`, moving as little as `QAbstractItemView::scrollTo`
/// (EnsureVisible) does; `None` when it is in view already.
/// Where the tree scrolls this frame, as the C++ tree does (work item 424,
/// `caspar_common::scroll_to`): `scrollTo(current, EnsureVisible)` when the
/// current row changed (on a tab coming into view too, as Qt scrolls a
/// hidden view when it is shown), but not straight after a mouse press,
/// which scrolls [`delayed_auto_scroll_ms`] later instead; then the
/// rundown's own `scrollToItem` with its hint. Worked out before the
/// scroll area is drawn, so the rows land in the same paint as the new
/// selection (egui's `scroll_to_rect` acts a frame late, item 388).
///
/// [`delayed_auto_scroll_ms`]: caspar_common::scroll_to::delayed_auto_scroll_ms
fn scroll_target(
    ui: &Ui,
    tab: &RundownTab,
    state: &mut ViewState,
    has_focus: bool,
    salt: egui::IdSalt,
) -> Option<f32> {
    use caspar_common::scroll_to::{delayed_auto_scroll_ms, ScrollHint};
    let now = ui.input(|i| i.time);
    let mut offset = caspar_common::scroll_to::area_offset(ui, salt);
    let viewport = ui.available_height();
    let mut target = None;
    let mut scroll = |item: ItemId, hint: ScrollHint, offset: &mut f32| {
        if let Some(y) = row_scroll(tab, item, *offset, viewport, hint) {
            *offset = y;
            target = Some(y);
        }
    };

    // A `scrollToItem` that waited while the tree was not drawn, with the
    // current row moved on since: Qt scrolled to it at once, then to the
    // new current row (`currentChanged`, or on show), so it goes first.
    let new_request = tab
        .scroll_request
        .filter(|r| state.scroll_serials.insert(tab.id, r.serial) != Some(r.serial));
    let (early, late) = match new_request {
        Some(r) if r.current != tab.current => (Some(r), None),
        other => (None, other),
    };
    if let Some(request) = early {
        scroll(request.item, request.hint, &mut offset);
    }

    let current_moved = state.last_current.insert(tab.id, tab.current) != Some(tab.current);
    if let Some(current) = tab.current.filter(|_| current_moved || early.is_some()) {
        // A press set the current row with auto-scroll off.
        let by_press = state
            .pressed
            .is_some_and(|p| p.tab == tab.id && p.item == current);
        if !by_press {
            scroll(current, ScrollHint::EnsureVisible, &mut offset);
        }
    }

    // Any key to the tree stops the delayed scroll.
    let pressed = state.pressed.filter(|p| p.tab == tab.id);
    if pressed.is_some() && has_focus && ui.input(|i| i.events.iter().any(is_key_press)) {
        state.pressed = None;
    }

    if let Some(p) = state.pressed.filter(|p| p.tab == tab.id) {
        let due = p.at + delayed_auto_scroll_ms() as f64 / 1000.0;
        if now >= due {
            state.pressed = None;
            if tab.current == Some(p.item) {
                scroll(p.item, ScrollHint::EnsureVisible, &mut offset);
            }
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(due - now));
        }
    }

    if let Some(request) = late {
        scroll(request.item, request.hint, &mut offset);
    }
    target
}

fn is_key_press(event: &egui::Event) -> bool {
    matches!(event, egui::Event::Key { pressed: true, .. })
}

/// `QTreeView::scrollTo(item, hint)` over the tab's shown rows: the offset
/// to scroll to, or `None` when the view stays (or the row is not shown).
fn row_scroll(
    tab: &RundownTab,
    item: ItemId,
    offset: f32,
    viewport: f32,
    hint: caspar_common::scroll_to::ScrollHint,
) -> Option<f32> {
    let rows = rows::visible_rows(tab);
    let heights: Vec<f32> = rows
        .iter()
        .map(|row| rows::row_height(row.item, tab.compact_view))
        .collect();
    let at = rows.iter().position(|row| row.item.id == item)?;
    let top: f32 = heights[..at].iter().sum();
    let total: f32 = heights.iter().sum();
    caspar_common::scroll_to::tree_offset(top, heights[at], offset, viewport, total, hint)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_split_opens_at_half_with_a_five_pixel_handle_like_the_cpp() {
        use egui::{pos2, Rect};
        // The C++ rundown at 1460x950: 975 px wide from x 209, split side by
        // side into 485 + 5 + 485 (measured with tests/visual/layouts).
        let rect = Rect::from_min_size(pos2(209.0, 75.0), egui::vec2(975.0, 871.0));
        let [a, h, b] = super::split_rects(rect, super::SplitOrientation::Horizontal, 0.5);
        assert_eq!((a.left(), a.width()), (209.0, 485.0));
        assert_eq!((h.left(), h.width()), (694.0, 5.0));
        assert_eq!((b.left(), b.right()), (699.0, 1184.0));
        let [a, h, b] = super::split_rects(rect, super::SplitOrientation::Vertical, 0.5);
        assert_eq!(a.height() + h.height() + b.height(), 871.0);
        assert_eq!(h.height(), 5.0);
    }

    #[test]
    fn an_empty_rundown_is_framed_firebrick_and_pending_changes_darkorange() {
        use egui::Color32;
        let mut tab = super::RundownTab::new(1, "New Rundown");
        assert_eq!(
            super::tree_frame_color(&tab),
            Some(Color32::from_rgb(178, 34, 34))
        );
        tab.items.push(super::RundownItem::new(1, "MOVIE", "clip"));
        assert_eq!(super::tree_frame_color(&tab), None);
        tab.repository_changes_pending = true;
        assert_eq!(
            super::tree_frame_color(&tab),
            Some(Color32::from_rgb(255, 140, 0))
        );
    }

    // difference: panel-rundown/preview-channel-badge-goes-back-soon
    #[test]
    fn the_preview_badge_follows_the_selection_each_frame() {
        let mut item = super::RundownItem::new(1, "MOVIE", "clip");
        item.channel = 1;
        item.preview_channel = 2;
        item.active = true;
        let mut settings = super::DisplaySettings {
            preview_redirect: true,
            ..Default::default()
        };
        assert_eq!(super::badge_channel(&item, true, &settings), 2);
        // Deselected while the Preview Modifier is still held: back at once.
        assert_eq!(super::badge_channel(&item, false, &settings), 1);
        settings.preview_redirect = false;
        assert_eq!(super::badge_channel(&item, true, &settings), 1);
        let separator = super::RundownItem::new(2, "SEPARATOR", "");
        assert_eq!(super::badge_channel(&separator, true, &settings), 0);
    }

    // difference: panel-rundown/library-drags-reach-rundown
    #[test]
    fn a_library_drag_is_read_by_the_rundown() {
        use caspar_panel_library::drag::{LibraryDrag, LIBRARY_DATA_ITEM_MIME, LIBRARY_ITEM_MIME};
        let ctx = egui::Context::default();
        assert_eq!(super::DragPayload::from_dnd(&ctx), None);
        egui::DragAndDrop::set_payload(
            &ctx,
            LibraryDrag {
                mime: LIBRARY_ITEM_MIME,
                data: "<treeWidgetVideo>,,1,,AMB".into(),
            },
        );
        assert_eq!(
            super::DragPayload::from_dnd(&ctx),
            Some(super::DragPayload::LibraryItem(
                "<treeWidgetVideo>,,1,,AMB".into()
            ))
        );
        egui::DragAndDrop::set_payload(
            &ctx,
            LibraryDrag {
                mime: LIBRARY_DATA_ITEM_MIME,
                data: "<treeWidgetData>,,scores".into(),
            },
        );
        let data = super::DragPayload::from_dnd(&ctx).unwrap();
        assert_eq!(data.template_data().as_deref(), Some("scores"));
    }

    // difference: panel-rundown/row-text-follows-theme-contrast
    #[test]
    fn row_text_keeps_the_theme_colour_unless_it_is_unreadable() {
        use caspar_common::contrast::readable_text_egui;
        use egui::Color32;
        let light_text = Color32::from_rgb(34, 34, 34);
        let white_row = Color32::from_rgb(255, 255, 255);
        // Readable on its own row: the theme's colour as it is.
        assert_eq!(
            readable_text_egui(light_text, white_row, white_row),
            light_text
        );
        // On a dark item colour it switches to white.
        let dark_row = Color32::from_rgb(20, 30, 90);
        assert_eq!(
            readable_text_egui(light_text, dark_row, dark_row),
            Color32::WHITE
        );
        // And the old fixed light grey on Light switches to black.
        let grey = Color32::from_rgb(200, 200, 200);
        assert_eq!(
            readable_text_egui(grey, white_row, white_row),
            Color32::BLACK
        );
    }

    // difference: panel-rundown/drag-and-timing-log-lines
    #[test]
    fn drags_are_logged_as_the_original() {
        use super::{log_drag_enter, log_tab_drag, TabDrag};
        caspar_log::capture::start();
        log_drag_enter(false, "application/library-item");
        log_drag_enter(true, "application/rundown-item");
        log_tab_drag(false, 1, TabDrag { pane: 0, index: 2 });
        log_tab_drag(true, 0, TabDrag { pane: 0, index: 2 });
        assert_eq!(
            caspar_log::capture::taken(),
            [
                "[D] Drag entered a rundown (formats: application/library-item)",
                "[D] Drag refused: this rundown is locked (formats: application/rundown-item)",
                "[D] Tab drag entered over tabWidgetRundownSecondary (QTabWidget): source primary, target the other pane",
                "[D] Tab drag dropped over tabWidgetRundown (QTabWidget): source primary, target its own pane",
            ]
        );
    }

    #[test]
    fn the_release_outline_is_on_the_selected_rows_of_the_rundown_in_front() {
        let red = Some(egui::Color32::from_rgb(230, 70, 55));
        assert!(super::has_release_outline(red, true, true));
        // Not on rows that will not fire, nor in a pane that is not in front.
        assert!(!super::has_release_outline(red, false, true));
        assert!(!super::has_release_outline(red, true, false));
        // And only while the key is held.
        assert!(!super::has_release_outline(None, true, true));
        assert_eq!(super::RELEASE_OUTLINE_WIDTH, 3.0);
    }

    use super::*;

    /// Deep reviews of #148 and #251: egui keeps decoded reference images
    /// by name for good, so the name is the picture's: row 1 of two tabs
    /// with different pictures, or a row given a new picture, get names of
    /// their own, and the same picture (a reopened rundown) one name only.
    #[test]
    fn reference_images_are_cached_by_picture() {
        let a = reference_image_uri("data:image/png;base64,AAAA", "png");
        assert_eq!(a, reference_image_uri("data:image/png;base64,AAAA", "png"));
        assert_ne!(a, reference_image_uri("data:image/png;base64,BBBB", "png"));
        assert!(!a.contains("rundown-reference-1"), "no row id in it: {a}");
    }

    /// What `osc_time` paints for `item`: the texts and how many filled
    /// rectangles (the progress bar's).
    fn osc_time_paint(
        item: &RundownItem,
        settings: &DisplaySettings,
        compact: bool,
    ) -> (Vec<String>, usize) {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(220.0, 31.0));
            osc_time(ui.painter(), r, item, Color32::WHITE, settings, compact);
        });
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut rects = 0;
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                egui::Shape::Rect(_) => rects += 1,
                _ => {}
            }
        }
        (texts, rects)
    }

    // difference: panel-rundown/playing-clip-s-time-display
    #[test]
    fn before_playing_a_movie_row_shows_its_library_timecode() {
        let mut movie = RundownItem::new(1, "MOVIE", "clip");
        movie.clip = Some(crate::model::ClipTiming {
            timecode: "00:00:12:10".into(),
            ..Default::default()
        });
        assert_eq!(rows::status_icons(&movie)[0], StatusIcon::OscTime);
        // `setStartTime`: the time label, the constructor's zero in and
        // out points, no progress bar (it shows from the first OSC).
        let shown = DisplaySettings {
            disable_in_and_out_points: false,
            ..DisplaySettings::default()
        };
        let (texts, bars) = osc_time_paint(&movie, &shown, false);
        assert_eq!(texts, ["00:00:00:00", "00:00:00:00", "00:00:12:10"]);
        assert_eq!(bars, 0);
        let drop_frame = DisplaySettings {
            use_drop_frame_notation: true,
            ..shown.clone()
        };
        let (texts, _) = osc_time_paint(&movie, &drop_frame, false);
        assert_eq!(texts, ["00:00:00.00", "00:00:00.00", "00:00:12:10"]);
        // Disable in and out points hides the two.
        let (texts, _) = osc_time_paint(&movie, &DisplaySettings::default(), false);
        assert_eq!(texts, ["00:00:12:10"]);
        // Compact view hides the labels; the bar is not up yet.
        assert_eq!(osc_time_paint(&movie, &shown, true), (Vec::new(), 0));
        // No timecode: `setStartTime("")` leaves the display hidden.
        movie.clip = None;
        assert!(!rows::status_icons(&movie).contains(&StatusIcon::OscTime));
        // Only a movie has a start time.
        let mut recorder = RundownItem::new(2, "FILERECORDER", "rec");
        recorder.clip = Some(crate::model::ClipTiming {
            timecode: "00:00:12:10".into(),
            ..Default::default()
        });
        assert!(!rows::status_icons(&recorder).contains(&StatusIcon::OscTime));
        // After a play stops, `reset` puts the start time back and leaves the
        // in and out labels as the play set them.
        movie.clip = Some(crate::model::ClipTiming {
            timecode: "00:00:12:10".into(),
            ..Default::default()
        });
        movie.stopped_in_out = Some(("00:00:02:00".into(), "00:00:12:00".into()));
        let (texts, bars) = osc_time_paint(&movie, &shown, false);
        assert_eq!(texts, ["00:00:02:00", "00:00:12:00", "00:00:12:10"]);
        assert_eq!(bars, 0);
        let (texts, _) = osc_time_paint(&movie, &DisplaySettings::default(), false);
        assert_eq!(texts, ["00:00:12:10"], "still hidden by the setting");
    }

    /// Once the clip plays, the OSC display replaces the start time.
    #[test]
    fn a_playing_movie_shows_its_osc_time_over_the_start_time() {
        let mut movie = RundownItem::new(1, "MOVIE", "clip");
        movie.clip = Some(crate::model::ClipTiming {
            timecode: "00:00:12:10".into(),
            ..Default::default()
        });
        movie.playback = Some(crate::model::Playback {
            time_text: "00:00:03:00".into(),
            progress: 0.25,
            ..Default::default()
        });
        let (texts, bars) = osc_time_paint(&movie, &DisplaySettings::default(), false);
        assert_eq!(texts, ["00:00:03:00"]);
        assert_eq!(bars, 2, "the bar and its filled part");
    }

    #[test]
    fn a_tab_dragged_out_of_its_bar_moves_only_to_the_other_pane() {
        let drag = TabDrag { pane: 0, index: 2 };
        assert_eq!(tab_drop(drag, 0, Some(0), false), None, "slid live instead");
        assert_eq!(tab_drop(drag, 0, Some(2), true), None, "on itself");
        assert_eq!(tab_drop(drag, 0, None, true), None, "its own pane");
        assert_eq!(
            tab_drop(drag, 1, None, true),
            Some(RundownAction::DropTabOnOtherPane { pane: 0, index: 2 })
        );
        assert_eq!(
            tab_drop(drag, 1, Some(0), true),
            Some(RundownAction::DropTabOnOtherPane { pane: 0, index: 2 })
        );
        assert_eq!(tab_drop(drag, 1, None, false), None, "no split");
    }
    use crate::model::Group;

    /// Runs the search bar for one frame with `events`, returning the
    /// focused widget's rect.
    fn search_frame(
        ctx: &egui::Context,
        state: &mut ViewState,
        events: Vec<egui::Event>,
    ) -> Option<egui::Rect> {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(600.0, 200.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut actions = Vec::new();
            search_bar(ui, &view, state, &mut actions);
        });
        output.textures_delta.clear();
        let focused = ctx.memory(|m| m.focused())?;
        ctx.read_response(focused).map(|r| r.rect)
    }

    fn tab_key() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn search_bar_tabs_left_to_right_and_skips_the_clear_button() {
        // RundownWidget::setupSearchBar adds field, ▲, ▼, count label left
        // to right; Tab follows that order and the clear button (NoFocus in
        // Qt) is not in it.
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        search_frame(&ctx, &mut state, Vec::new());
        ctx.memory_mut(|m| m.request_focus(stable_id("rundown-search")));
        let field = search_frame(&ctx, &mut state, vec![egui::Event::Text("x".into())])
            .expect("field focused");
        assert_eq!(state.search.text, "x");
        let up = search_frame(&ctx, &mut state, vec![tab_key()]).expect("▲ focused");
        assert!(up.left() >= field.right(), "{up:?} after {field:?}");
        assert_eq!(up.size(), vec2(28.0, 20.0));
        let down = search_frame(&ctx, &mut state, vec![tab_key()]).expect("▼ focused");
        assert!(down.left() >= up.right(), "{down:?} after {up:?}");
        assert_eq!(down.size(), vec2(28.0, 20.0));
    }

    /// One frame of the first pane with `events`; the actions it made.
    fn pane_frame(
        ctx: &egui::Context,
        view: &RundownView,
        state: &mut ViewState,
        events: Vec<egui::Event>,
    ) -> Vec<RundownAction> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(800.0, 400.0),
            )),
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            pane_ui(ui, view, 0, state, &mut actions, 0);
        });
        output.textures_delta.clear();
        actions
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn several_arrow_keys_in_one_frame_each_move_on_from_the_last() {
        // Qt handles one key event at a time, each from where the last one
        // left the current row; egui can hand over several in one frame.
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(10, "MOVIE", "a"),
            RundownItem::new(11, "STILL", "b"),
            RundownItem::new(12, "STILL", "c"),
        ];
        tab.current = Some(ItemId(10));
        let mut view = RundownView {
            panes: vec![Pane {
                tabs: vec![tab],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        pane_frame(&ctx, &view, &mut state, Vec::new());
        focus_tree(&ctx, TabId(1));
        pane_frame(&ctx, &view, &mut state, Vec::new());
        let last = |actions: &[RundownAction]| match actions.last() {
            Some(RundownAction::Select { item, .. }) => Some(*item),
            _ => None,
        };
        let down = vec![key(egui::Key::ArrowDown), key(egui::Key::ArrowDown)];
        let two = pane_frame(&ctx, &view, &mut state, down);
        assert_eq!(last(&two), Some(ItemId(12)), "{two:?}");
        let burst = vec![
            key(egui::Key::End),
            key(egui::Key::Home),
            key(egui::Key::ArrowDown),
        ];
        let home_down = pane_frame(&ctx, &view, &mut state, burst);
        assert_eq!(last(&home_down), Some(ItemId(11)), "{home_down:?}");
        // Ctrl+Home (Go to Top) then Down with the last row current: Down
        // moves on from the top row, not from the last.
        view.panes[0].tabs[0].current = Some(ItemId(12));
        let ctrl_home = egui::Event::Key {
            key: egui::Key::Home,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
        };
        let top_down = pane_frame(
            &ctx,
            &view,
            &mut state,
            vec![ctrl_home, key(egui::Key::ArrowDown)],
        );
        assert_eq!(last(&top_down), Some(ItemId(11)), "{top_down:?}");
    }

    /// One frame of a tab's tree in a 600x400 window; the labels painted.
    fn tree_frame(ctx: &egui::Context, tab: &RundownTab, state: &mut ViewState) -> Vec<String> {
        tree_frame_with(ctx, tab, state, Vec::new()).0
    }

    /// [`tree_frame`] with input events; also returns the actions.
    fn tree_frame_with(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        events: Vec<egui::Event>,
    ) -> (Vec<String>, Vec<RundownAction>) {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(600.0, 400.0),
            )),
            events,
            ..Default::default()
        };
        let timing = Timing::default();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            // Another focusable widget for egui's arrow-key focus moves to
            // go to.
            let _ = ui.button("elsewhere");
            tree_ui(ui, &view, tab, &timing, state, &mut actions, true, 0);
        });
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .filter(|text| text.starts_with("row "))
            .collect();
        (texts, actions)
    }

    fn long_tab(rows: u64) -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        tab.items = (0..rows)
            .map(|i| RundownItem::new(i + 1, "MOVIE", &format!("row {i}")))
            .collect();
        tab.current = Some(ItemId(1));
        tab
    }

    #[test]
    fn the_tree_keeps_keyboard_focus_after_a_click() {
        // A click on a row gives the tree the focus (QTreeWidget is a focus
        // widget); the arrow keys of the next frames must still reach it.
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let tab = long_tab(50);
        tree_frame(&ctx, &tab, &mut state);
        let tree_id = stable_id(("rundown-tree", tab.id.0));
        ctx.memory_mut(|m| m.request_focus(tree_id));
        for _ in 0..3 {
            tree_frame(&ctx, &tab, &mut state);
        }
        assert!(ctx.memory(|m| m.has_focus(tree_id)));
        // Each Down reaches the tree, and the focus stays on it.
        let down = |pressed| egui::Event::Key {
            key: egui::Key::ArrowDown,
            physical_key: Some(egui::Key::ArrowDown),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for _ in 0..3 {
            let (_, actions) =
                tree_frame_with(&ctx, &tab, &mut state, vec![down(true), down(false)]);
            assert!(
                actions
                    .iter()
                    .any(|a| matches!(a, RundownAction::Select { .. })),
                "{actions:?}"
            );
            assert!(ctx.memory(|m| m.has_focus(tree_id)));
        }
    }

    #[test]
    fn only_the_rows_on_screen_are_drawn() {
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let tab = long_tab(2_000);
        let mut drawn = Vec::new();
        for _ in 0..3 {
            drawn = tree_frame(&ctx, &tab, &mut state);
        }
        assert!(drawn.contains(&"row 0".to_string()), "{drawn:?}");
        assert!(
            (5..40).contains(&drawn.len()),
            "{} rows drawn: {drawn:?}",
            drawn.len()
        );
    }

    #[test]
    fn the_current_row_is_scrolled_into_view_when_it_moves() {
        // QTreeWidget::setCurrentItem scrolls to the item (autoScroll), so a
        // Down arrow past the bottom of the window follows the selection.
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut tab = long_tab(2_000);
        tree_frame(&ctx, &tab, &mut state);
        tab.current = Some(ItemId(1_501));
        let mut drawn = Vec::new();
        for _ in 0..3 {
            drawn = tree_frame(&ctx, &tab, &mut state);
        }
        assert!(drawn.contains(&"row 1500".to_string()), "{drawn:?}");
        assert!(!drawn.contains(&"row 0".to_string()), "{drawn:?}");
        // A tab drawn for the first time shows its current row in its first
        // paint: Qt scrolls a view to its current row when it is shown
        // (`shouldScrollToCurrentOnShow`, item 424).
        let ctx2 = egui::Context::default();
        let mut state2 = ViewState::default();
        let mut tab2 = long_tab(2_000);
        tab2.current = Some(ItemId(1_501));
        let first = tree_frame(&ctx2, &tab2, &mut state2);
        assert!(first.contains(&"row 1500".to_string()), "{first:?}");
        assert!(!first.contains(&"row 0".to_string()), "{first:?}");
    }

    // Qt: scrollTo(EnsureVisible) leaves a row that is in view where it is.
    #[test]
    fn a_new_current_row_already_in_the_scrolled_view_does_not_scroll() {
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut tab = long_tab(2_000);
        tree_frame(&ctx, &tab, &mut state);
        tab.current = Some(ItemId(1_501));
        for _ in 0..3 {
            tree_frame(&ctx, &tab, &mut state);
        }
        let offset = |state: &ViewState| state.scroll_geometry[&tab.id].offset;
        let scrolled = offset(&state);
        assert!(scrolled > 0.0);
        // A few rows up, still in view.
        tab.current = Some(ItemId(1_498));
        for _ in 0..3 {
            tree_frame(&ctx, &tab, &mut state);
        }
        assert_eq!(offset(&state), scrolled, "a row in view moves nothing");
    }

    #[test]
    fn a_current_row_in_the_margin_below_the_view_is_scrolled_into_view() {
        // Rows just past the bottom edge are drawn (the off-screen margin)
        // but not visible: moving the current row there scrolls too.
        fn last(drawn: &[String]) -> usize {
            drawn
                .iter()
                .filter_map(|l| l.strip_prefix("row ")?.parse().ok())
                .max()
                .expect("rows drawn")
        }
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut tab = long_tab(2_000);
        let before = last(&tree_frame(&ctx, &tab, &mut state));
        // The last row drawn is in the margin, under the view.
        tab.current = Some(ItemId(before as u64 + 1));
        let mut drawn = Vec::new();
        for _ in 0..3 {
            drawn = tree_frame(&ctx, &tab, &mut state);
        }
        assert!(last(&drawn) > before, "the view did not follow: {drawn:?}");
    }

    fn tab() -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        let mut empty = RundownItem::new(10, "GROUP", "g");
        empty.group = Some(Group::default());
        let mut full = RundownItem::new(20, "GROUP", "h");
        full.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children: vec![RundownItem::new(21, "MOVIE", "m")],
        });
        tab.items = vec![empty, full];
        tab
    }

    // Qt: QTreeView::scrollTo, items 388 and 424
    #[test]
    fn the_current_row_comes_into_view_like_qt_moving_least() {
        use caspar_common::scroll_to::ScrollHint::*;
        let mut t = RundownTab::new(1, "");
        t.items = (0..20).map(|i| RundownItem::new(i, "MOVIE", "m")).collect();
        let h = rows::row_height(&t.items[0], false);
        let view = h * 5.0;
        assert_eq!(row_scroll(&t, ItemId(2), 0.0, view, EnsureVisible), None);
        // Just past the bottom: scrolls one row less a pixel, as Qt's
        // `QRect::bottom()` is a pixel inside the row.
        assert_eq!(
            row_scroll(&t, ItemId(5), 0.0, view, EnsureVisible),
            Some(h - 1.0)
        );
        // Above the top: the row at the top.
        assert_eq!(
            row_scroll(&t, ItemId(1), 3.0 * h, view, EnsureVisible),
            Some(h)
        );
        // The hints of `selectEdgeItem`.
        assert_eq!(
            row_scroll(&t, ItemId(19), 0.0, view, PositionAtBottom),
            Some(15.0 * h - 1.0)
        );
        assert_eq!(
            row_scroll(&t, ItemId(0), 7.0 * h, view, PositionAtTop),
            Some(0.0)
        );
        // A row that is not shown does not move the view.
        assert_eq!(row_scroll(&t, ItemId(99), 0.0, view, EnsureVisible), None);
    }

    /// [`scroll_target`] in one frame at `time` seconds, with `events`.
    fn scroll_frame(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        time: f64,
        events: Vec<egui::Event>,
        has_focus: bool,
    ) -> (Option<f32>, f32) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(400.0, 300.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = (None, 0.0);
        let mut output = ctx.run_ui(input, |ui| {
            let salt = egui::IdSalt::new(("scroll-test", tab.id.0));
            out = (
                scroll_target(ui, tab, state, has_focus, salt),
                ui.available_height(),
            );
            // The tree's scroll area, so the next frame starts from where
            // this one left it, as in the panel.
            let content: f32 = rows::visible_rows(tab)
                .iter()
                .map(|row| rows::row_height(row.item, tab.compact_view))
                .sum();
            let mut area = egui::ScrollArea::vertical()
                .id_salt(salt)
                .auto_shrink([false, false]);
            if let Some(y) = out.0 {
                area = area.vertical_scroll_offset(y);
            }
            area.show(ui, |ui| {
                ui.allocate_space(vec2(100.0, content));
            });
        });
        output.textures_delta.clear();
        out
    }

    /// The tree works from where its scroll area really stands: after a
    /// scroll down, a new current row already in view does not move it.
    #[test]
    fn a_row_in_view_after_scrolling_down_does_not_move_the_tree() {
        use crate::model::ScrollRequest;
        use caspar_common::scroll_to::ScrollHint;
        let mut tab = RundownTab::new(1, "");
        tab.items = (0..60).map(|i| RundownItem::new(i, "MOVIE", "m")).collect();
        tab.current = Some(ItemId(20));
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        tab.scroll_request = Some(ScrollRequest {
            serial: 1,
            item: ItemId(20),
            hint: ScrollHint::PositionAtTop,
            current: Some(ItemId(20)),
        });
        let (top, _) = scroll_frame(&ctx, &tab, &mut state, 0.0, Vec::new(), true);
        assert!(top.is_some_and(|y| y > 0.0));
        scroll_frame(&ctx, &tab, &mut state, 0.1, Vec::new(), true);
        tab.current = Some(ItemId(21));
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.2, Vec::new(), true).0,
            None,
            "row 21 is in view"
        );
        tab.current = Some(ItemId(0));
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.3, Vec::new(), true).0,
            Some(0.0),
            "row 0 comes back into view"
        );
    }

    // Qt: QAbstractItemView::mousePressEvent/delayedAutoScroll, item 424
    #[test]
    fn a_pressed_row_scrolls_into_view_only_after_qts_delay() {
        use caspar_common::scroll_to::{delayed_auto_scroll_ms, ScrollHint};
        let delay = delayed_auto_scroll_ms() as f64 / 1000.0;
        let mut tab = RundownTab::new(1, "");
        tab.items = (0..30).map(|i| RundownItem::new(i, "MOVIE", "m")).collect();
        tab.current = Some(ItemId(0));
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let (first, viewport) = scroll_frame(&ctx, &tab, &mut state, 0.0, Vec::new(), true);
        assert_eq!(first, None);
        let h = rows::row_height(&tab.items[0], false);
        // The row cut by the bottom edge.
        let cut = ItemId((viewport / h).floor() as u64);
        let expected = row_scroll(&tab, cut, 0.0, viewport, ScrollHint::EnsureVisible);
        assert!(expected.is_some());

        // Pressed: current at once, but no scroll until the delay is over.
        state.pressed = Some(Pressed {
            tab: tab.id,
            item: cut,
            at: 1.0,
        });
        tab.current = Some(cut);
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 1.05, Vec::new(), true).0,
            None
        );
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 1.0 + delay - 0.01, Vec::new(), true).0,
            None
        );
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 1.0 + delay, Vec::new(), true).0,
            expected
        );
        assert!(state.pressed.is_none());

        // A key press in between stops it.
        let mut state = ViewState::default();
        tab.current = Some(ItemId(0));
        scroll_frame(&ctx, &tab, &mut state, 2.0, Vec::new(), true);
        state.pressed = Some(Pressed {
            tab: tab.id,
            item: cut,
            at: 2.0,
        });
        tab.current = Some(cut);
        assert_eq!(
            scroll_frame(
                &ctx,
                &tab,
                &mut state,
                2.1,
                vec![key(egui::Key::Space)],
                true
            )
            .0,
            None
        );
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 2.0 + delay, Vec::new(), true).0,
            None
        );

        // Moved some other way (keys, the rundown): at once.
        let mut state = ViewState::default();
        tab.current = Some(ItemId(0));
        scroll_frame(&ctx, &tab, &mut state, 3.0, Vec::new(), true);
        tab.current = Some(cut);
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 3.01, Vec::new(), true).0,
            expected
        );
    }

    // Qt: QTreeWidget::scrollToItem from the rundown, item 424
    #[test]
    fn the_rundowns_scroll_requests_act_once_each_with_their_hint() {
        use crate::model::ScrollRequest;
        use caspar_common::scroll_to::ScrollHint;
        let mut tab = RundownTab::new(1, "");
        tab.items = (0..30).map(|i| RundownItem::new(i, "MOVIE", "m")).collect();
        tab.current = Some(ItemId(29));
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let (_, viewport) = scroll_frame(&ctx, &tab, &mut state, 0.0, Vec::new(), true);
        // Back to the top, by a request for row 0.
        tab.scroll_request = Some(ScrollRequest {
            serial: 1,
            item: ItemId(0),
            hint: ScrollHint::PositionAtTop,
            current: Some(ItemId(29)),
        });
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.05, Vec::new(), true).0,
            Some(0.0)
        );
        // The current row is scrolled to even when already current.
        tab.scroll_request = Some(ScrollRequest {
            serial: 3,
            item: ItemId(29),
            hint: ScrollHint::PositionAtBottom,
            current: Some(ItemId(29)),
        });
        let expected = row_scroll(
            &tab,
            ItemId(29),
            0.0,
            viewport,
            ScrollHint::PositionAtBottom,
        );
        assert!(expected.is_some());
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.1, Vec::new(), true).0,
            expected
        );
        // Seen: not again.
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.2, Vec::new(), true).0,
            None
        );

        // Asked while the tree was not drawn, and the current row moved on
        // after it (a gateway jump to row 2, then autostep to row 27): the
        // request first, then the current row, which ends in view as in Qt.
        let at_bottom = expected.unwrap();
        tab.scroll_request = Some(ScrollRequest {
            serial: 2,
            item: ItemId(2),
            hint: ScrollHint::EnsureVisible,
            current: Some(ItemId(2)),
        });
        tab.current = Some(ItemId(27));
        let jumped = row_scroll(
            &tab,
            ItemId(2),
            at_bottom,
            viewport,
            ScrollHint::EnsureVisible,
        )
        .expect("row 2 is out of view");
        let expected = row_scroll(
            &tab,
            ItemId(27),
            jumped,
            viewport,
            ScrollHint::EnsureVisible,
        );
        assert!(expected.is_some());
        assert_eq!(
            scroll_frame(&ctx, &tab, &mut state, 0.3, Vec::new(), true).0,
            expected
        );
    }

    #[test]
    fn an_empty_group_dropped_on_itself_lands_after_itself() {
        let t = tab();
        let own = DragPayload::RundownItems {
            source: t.id,
            items: vec![ItemId(10)],
            linked_clone: false,
        };
        assert_eq!(
            resolve_drop(&t, Some((&t.items[0], Place::IntoEmpty)), &own),
            (Some(ItemId(10)), Place::After)
        );
        let other = DragPayload::LibraryItem("x".into());
        assert_eq!(
            resolve_drop(&t, Some((&t.items[0], Place::IntoEmpty)), &other),
            (Some(ItemId(10)), Place::IntoEmpty)
        );
    }

    #[test]
    fn into_an_open_group_anchors_on_its_first_row() {
        let t = tab();
        let other = DragPayload::LibraryItem("x".into());
        assert_eq!(
            resolve_drop(&t, Some((&t.items[1], Place::Into)), &other),
            (Some(ItemId(21)), Place::Into)
        );
        assert_eq!(resolve_drop(&t, None, &other), (None, Place::End));
    }

    #[test]
    fn a_locked_rundown_refuses_drops() {
        let mut t = tab();
        let payload = DragPayload::LibraryItem("x".into());
        assert!(accepts(&t, &payload));
        t.locked = true;
        assert!(!accepts(&t, &payload));
    }

    #[test]
    fn data_uris() {
        let (ext, bytes) = decode_data_uri("data:image/png;base64,aGVsbG8=").unwrap();
        assert_eq!(ext, "png");
        assert_eq!(bytes, b"hello");
        assert!(decode_data_uri("http://x").is_none());
    }
}

#[cfg(test)]
mod tree_keys {
    use super::*;
    use crate::model::{RundownItem, RundownTab};

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// One frame of the tree with `events`; what it asked for.
    fn frame(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        events: Vec<egui::Event>,
    ) -> Vec<RundownAction> {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tree_ui(
                ui,
                &view,
                tab,
                &Timing::default(),
                state,
                &mut actions,
                true,
                0,
            );
        });
        output.textures_delta.clear();
        actions
    }

    fn pressed(actions: &[RundownAction]) -> Vec<Option<ItemId>> {
        actions
            .iter()
            .filter_map(|a| match a {
                RundownAction::MousePress { item, .. } => Some(*item),
                _ => None,
            })
            .collect()
    }

    fn released(actions: &[RundownAction]) -> Vec<Option<ItemId>> {
        actions
            .iter()
            .filter_map(|a| match a {
                RundownAction::MouseRelease { item, .. } => Some(*item),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_button_goes_to_the_model_and_a_second_press_is_a_double() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![RundownItem::new(1, "MOVIE", "a")];
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        let row = pos2(200.0, 20.0);
        let under = pos2(200.0, 300.0);
        frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(row)]);
        let event = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::SHIFT,
        };
        for button in [egui::PointerButton::Secondary, egui::PointerButton::Middle] {
            let press = frame(&ctx, &tab, &mut state, vec![event(row, button, true)]);
            assert!(press.iter().any(|a| matches!(
                a,
                RundownAction::MousePress {
                    item: Some(ItemId(1)),
                    shift: true,
                    double: false,
                    ..
                }
            )));
            frame(&ctx, &tab, &mut state, vec![event(row, button, false)]);
            let again = frame(&ctx, &tab, &mut state, vec![event(row, button, true)]);
            assert!(again
                .iter()
                .any(|a| matches!(a, RundownAction::MousePress { double: true, .. })));
            frame(&ctx, &tab, &mut state, vec![event(row, button, false)]);
            // Apart from the last double click.
            for _ in 0..40 {
                frame(&ctx, &tab, &mut state, Vec::new());
            }
        }
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(under)],
        );
        let press = frame(
            &ctx,
            &tab,
            &mut state,
            vec![event(under, egui::PointerButton::Primary, true)],
        );
        assert_eq!(pressed(&press), [None], "under the rows");
    }

    /// Rows share their edges, and a press on an edge is the lower row's
    /// (Qt's `indexAt`): no point of the tree is no row's.
    #[test]
    fn a_press_on_the_line_between_rows_is_the_lower_rows() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
        ];
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut seen = Vec::new();
        let mut y = 0.0;
        while y < 150.0 {
            let at = pos2(200.0, y);
            frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(at)]);
            let press = frame(&ctx, &tab, &mut state, vec![button(at, true)]);
            let release = frame(&ctx, &tab, &mut state, vec![button(at, false)]);
            let press = pressed(&press);
            if !seen.is_empty() {
                assert_eq!(press.len(), 1, "a press at y {y} went nowhere");
                assert_eq!(released(&release), press, "released elsewhere at y {y}");
            }
            if let Some(&item) = press.first() {
                if seen.last() != Some(&item) {
                    seen.push(item);
                }
            }
            y += 0.5;
        }
        assert_eq!(seen, [Some(ItemId(1)), Some(ItemId(2)), None]);
    }

    /// A press held still is a click, however long: Qt starts a row drag
    /// only after the pointer moves `startDragDistance`, so the release
    /// still reaches the model (it selects there).
    #[test]
    fn a_long_still_press_keeps_its_release_and_a_move_drags() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![RundownItem::new(1, "MOVIE", "a")];
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        let row = pos2(200.0, 20.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(row)]);
        frame(&ctx, &tab, &mut state, vec![button(row, true)]);
        // 1.2 s at 60 frames a second, and a move short of the distance.
        for step in 0..72 {
            let at = row + vec2((step % 5) as f32, 0.0);
            frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(at)]);
        }
        assert!(!state.mouse.dragging);
        let release = frame(&ctx, &tab, &mut state, vec![button(row, false)]);
        assert_eq!(released(&release), [Some(ItemId(1))]);

        // Past the distance it is a drag, which takes the release.
        frame(&ctx, &tab, &mut state, vec![button(row, true)]);
        let away = row + vec2(6.0, 5.0);
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(away)],
        );
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(away)],
        );
        assert!(state.mouse.dragging);
        let release = frame(&ctx, &tab, &mut state, vec![button(away, false)]);
        assert!(released(&release).is_empty());
    }

    /// A screen reader's click on a row is a left click on it.
    #[test]
    fn a_screen_reader_click_on_a_row_is_a_click() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![RundownItem::new(1, "MOVIE", "a")];
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut state = ViewState::default();
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let mut run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                tree_ui(
                    ui,
                    &view,
                    &tab,
                    &Timing::default(),
                    &mut state,
                    &mut actions,
                    true,
                    0,
                );
            });
            output.textures_delta.clear();
            (actions, output.platform_output.accesskit_update)
        };
        let (_, update) = run(Vec::new());
        let row = update
            .expect("an AccessKit update")
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == egui::accesskit::Role::TreeItem)
            .map(|(id, _)| id)
            .expect("the row's node");
        let (actions, _) = run(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: row,
                data: None,
            },
        )]);
        assert_eq!(pressed(&actions), [Some(ItemId(1))]);
        assert_eq!(released(&actions), [Some(ItemId(1))]);
    }

    fn selected(actions: &[RundownAction]) -> Vec<ItemId> {
        actions
            .iter()
            .filter_map(|a| match a {
                RundownAction::Select { item, .. } => Some(*item),
                _ => None,
            })
            .collect()
    }

    /// [`frame`] in a window `height` pixels high.
    fn frame_at(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        events: Vec<egui::Event>,
        height: f32,
    ) -> Vec<RundownAction> {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, height))),
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tree_ui(
                ui,
                &view,
                tab,
                &Timing::default(),
                state,
                &mut actions,
                true,
                0,
            );
        });
        output.textures_delta.clear();
        actions
    }

    fn with_shift(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        }
    }

    /// Page Up/Down move by the tree's visible height, as
    /// `QTreeView::moveCursor` does, in a short and in a tall window; Shift
    /// extends the selection (the rundown has extended selection).
    #[test]
    fn page_keys_move_by_the_visible_height() {
        let row = crate::palette::DEFAULT_ITEM_HEIGHT;
        for height in [300.0, 700.0] {
            let mut tab = RundownTab::new(1, "");
            tab.items = (1..=60)
                .map(|n| RundownItem::new(n, "MOVIE", &format!("row {n}")))
                .collect();
            tab.current = Some(ItemId(1));
            let ctx = egui::Context::default();
            let mut state = ViewState::default();
            frame_at(&ctx, &tab, &mut state, Vec::new(), height);
            let viewport = state.viewports[&TabId(1)];
            assert!(viewport > height - 20.0 && viewport <= height, "{viewport}");
            // Give the tree the keyboard.
            ctx.memory_mut(|m| m.request_focus(stable_id(("rundown-tree", 1u64))));
            frame_at(&ctx, &tab, &mut state, Vec::new(), height);
            // The row under the point one viewport below row 1's top.
            let rows_per_page = (viewport.round() / row.round()).floor() as u64;
            let down = frame_at(
                &ctx,
                &tab,
                &mut state,
                vec![key(egui::Key::PageDown)],
                height,
            );
            assert_eq!(selected(&down), [ItemId(1 + rows_per_page)], "{height}");
            assert!(rows_per_page >= 3, "{rows_per_page}");
            tab.current = Some(ItemId(1 + rows_per_page));
            // Two pages in one frame move on from each other.
            let two = frame_at(
                &ctx,
                &tab,
                &mut state,
                vec![key(egui::Key::PageDown), key(egui::Key::PageDown)],
                height,
            );
            assert_eq!(
                selected(&two),
                [ItemId(1 + 2 * rows_per_page), ItemId(1 + 3 * rows_per_page)]
            );
            // Page Up from the last row goes back by the same; at the top it
            // stops on the first row.
            tab.current = Some(ItemId(60));
            let up = frame_at(
                &ctx,
                &tab,
                &mut state,
                vec![with_shift(egui::Key::PageUp)],
                height,
            );
            let expected = 60 - (viewport.round() / row.round()).ceil() as u64;
            assert_eq!(up.len(), 1);
            assert!(matches!(
                up[0],
                RundownAction::Select { item, extend: true, toggle: false, .. } if item == ItemId(expected)
            ));
            tab.current = Some(ItemId(2));
            let top = frame_at(&ctx, &tab, &mut state, vec![key(egui::Key::PageUp)], height);
            assert!(matches!(
                top[..],
                [RundownAction::Select {
                    item: ItemId(1),
                    extend: false,
                    ..
                }]
            ));
            tab.current = Some(ItemId(58));
            let bottom = frame_at(
                &ctx,
                &tab,
                &mut state,
                vec![key(egui::Key::PageDown)],
                height,
            );
            assert_eq!(selected(&bottom), [ItemId(60)]);
        }
    }

    // difference: panel-rundown/tree-one-tab-stop-rows-not
    #[test]
    fn the_tree_keeps_the_keyboard_and_walks_rows_like_qt() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
            RundownItem::new(3, "MOVIE", "c"),
        ];
        tab.current = Some(ItemId(3));
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        // A click under the rows gives the tree the keyboard.
        let at = Pos2::new(300.0, 350.0);
        frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(at)]);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &tab, &mut state, vec![button(true), button(false)]);
        // Frames with nothing pressed: egui drops the focus of a widget it
        // does not see, which is how the keys used to go nowhere.
        for _ in 0..3 {
            frame(&ctx, &tab, &mut state, Vec::new());
        }
        let home = frame(&ctx, &tab, &mut state, vec![key(egui::Key::Home)]);
        assert_eq!(selected(&home), [ItemId(1)], "Home: the first row");
        tab.current = Some(ItemId(1));
        let down = frame(&ctx, &tab, &mut state, vec![key(egui::Key::ArrowDown)]);
        assert_eq!(selected(&down), [ItemId(2)]);
        tab.current = Some(ItemId(2));
        let down = frame(&ctx, &tab, &mut state, vec![key(egui::Key::ArrowDown)]);
        assert_eq!(selected(&down), [ItemId(3)], "the arrows stay in the tree");
        let end = frame(&ctx, &tab, &mut state, vec![key(egui::Key::End)]);
        assert_eq!(selected(&end), [ItemId(3)], "End: the last row");
    }

    // Qt: QTreeView::mouseDoubleClickEvent clears pressedIndex, item 424
    #[test]
    fn a_double_click_cancels_the_delayed_scroll_a_click_starts() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
        ];
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        let row = pos2(200.0, 20.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(row)]);
        frame(&ctx, &tab, &mut state, vec![button(true)]);
        frame(&ctx, &tab, &mut state, vec![button(false)]);
        assert!(
            matches!(
                state.pressed,
                Some(Pressed {
                    item: ItemId(1),
                    ..
                })
            ),
            "a click starts it"
        );
        frame(&ctx, &tab, &mut state, vec![button(true)]);
        frame(&ctx, &tab, &mut state, vec![button(false)]);
        assert!(state.pressed.is_none(), "the double click's press stops it");
        // A third press is an ordinary press again.
        frame(&ctx, &tab, &mut state, vec![button(true)]);
        assert!(state.pressed.is_some());
    }

    #[test]
    fn the_tree_keeps_the_keys_after_esc() {
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
        ];
        tab.current = Some(ItemId(1));
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                focused: true,
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                tree_ui(
                    ui,
                    &view,
                    &tab,
                    &Timing::default(),
                    &mut state,
                    &mut actions,
                    true,
                    0,
                );
            });
            output.textures_delta.clear();
            actions
        };
        run(Vec::new());
        focus_tree(&ctx, tab.id);
        run(Vec::new());
        run(Vec::new());
        run(vec![key(egui::Key::Escape)]);
        assert!(ctx.memory(|m| m.has_focus(stable_id(("rundown-tree", tab.id.0)))));
        let down = run(vec![key(egui::Key::ArrowDown)]);
        assert_eq!(selected(&down), [ItemId(2)]);
    }

    #[test]
    fn the_arrows_stay_in_the_tree_after_the_window_was_away() {
        // The window loses the system focus (Alt+Tab) with the tree focused,
        // and comes back with a Down press. egui's Response::has_focus is
        // false while the window is unfocused, and the tree used to set its
        // arrow filter only then: the Down moved the keyboard to the next
        // widget below it (the timing bar's Hard out field) and every later
        // arrow went there. Found by the item 377 shots.
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
            RundownItem::new(3, "MOVIE", "c"),
        ];
        tab.current = Some(ItemId(1));
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut text = String::new();
        let mut run = |tab: &RundownTab, focused: bool, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                focused,
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                ui.allocate_ui(vec2(600.0, 300.0), |ui| {
                    tree_ui(
                        ui,
                        &view,
                        tab,
                        &Timing::default(),
                        &mut state,
                        &mut actions,
                        true,
                        0,
                    );
                });
                ui.add(egui::TextEdit::singleline(&mut text).id(stable_id("below")));
            });
            output.textures_delta.clear();
            actions
        };
        run(&tab, false, Vec::new());
        focus_tree(&ctx, tab.id);
        for _ in 0..3 {
            run(&tab, false, Vec::new());
        }
        let down = run(
            &tab,
            true,
            vec![egui::Event::WindowFocused(true), key(egui::Key::ArrowDown)],
        );
        assert_eq!(selected(&down), [ItemId(2)]);
        tab.current = Some(ItemId(2));
        run(&tab, true, Vec::new());
        assert!(ctx.memory(|m| m.has_focus(stable_id(("rundown-tree", tab.id.0)))));
        let down = run(&tab, true, vec![key(egui::Key::ArrowDown)]);
        assert_eq!(
            selected(&down),
            [ItemId(3)],
            "the second Down still moves the rows"
        );
    }

    #[test]
    fn a_click_on_a_row_gives_the_tree_the_keyboard() {
        // A click on a row itself, not under the rows: egui used to take the
        // focus back in the same frame, so Ctrl+G, Delete and the other tree
        // keys did nothing after a click (also caught by caspar-client's
        // tests/e2e/group_autoplay.rs).
        let mut tab = RundownTab::new(1, "");
        tab.items = vec![
            RundownItem::new(1, "MOVIE", "a"),
            RundownItem::new(2, "MOVIE", "b"),
        ];
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new());
        let row = pos2(200.0, 20.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &tab, &mut state, vec![egui::Event::PointerMoved(row)]);
        // The row is the press's, as Qt selects on the press; the release
        // goes to the model too.
        let press = frame(&ctx, &tab, &mut state, vec![button(true)]);
        assert_eq!(pressed(&press), [Some(ItemId(1))]);
        let release = frame(&ctx, &tab, &mut state, vec![button(false)]);
        assert_eq!(released(&release), [Some(ItemId(1))]);
        frame(&ctx, &tab, &mut state, Vec::new());
        assert!(ctx.memory(|m| m.has_focus(stable_id(("rundown-tree", tab.id.0)))));
        let group = frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::Key {
                key: egui::Key::G,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert!(group.iter().any(|a| matches!(
            a,
            RundownAction::Key {
                command: KeyCommand::Group,
                ..
            }
        )));
    }

    /// The texts the tab bar of a two-tab pane paints, with their centres.
    fn tab_bar_images() -> Vec<Rect> {
        let mut first = RundownTab::new(1, "/shows/a.xml");
        first.allow_remote_triggering = true;
        let pane = Pane {
            tabs: vec![first, RundownTab::new(2, "/shows/b.xml")],
            current: 0,
        };
        let view = RundownView {
            panes: vec![pane.clone()],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 100.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut actions = Vec::new();
            tab_bar(
                ui,
                &view,
                &pane,
                0,
                2,
                &mut ViewState::default(),
                &mut actions,
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some(m.calc_bounds())
                }
                egui::Shape::Rect(r) if r.fill_texture_id() != egui::TextureId::default() => {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_rundown_header_colours_paint_the_tab_row() {
        // WidgetHeaderCSS: `#tabWidgetRundown QTabBar::tab:selected {
        // background-color; color }` and `#treeWidgetRundown {
        // border-top-color }`.
        let pane = Pane {
            tabs: vec![
                RundownTab::new(1, "/shows/a.xml"),
                RundownTab::new(2, "/shows/b.xml"),
            ],
            current: 0,
        };
        let view = RundownView {
            panes: vec![pane.clone()],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let block = Color32::from_rgb(178, 34, 34);
        let line = Color32::from_rgb(255, 0, 0);
        let ctx = egui::Context::default();
        set_header_colors(
            &ctx,
            HeaderColors {
                block: Some(block),
                text: Some(Color32::WHITE),
                line: Some(line),
            },
        );
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 100.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut actions = Vec::new();
            tab_bar(
                ui,
                &view,
                &pane,
                0,
                2,
                &mut ViewState::default(),
                &mut actions,
            );
        });
        output.textures_delta.clear();
        let fills = output.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Rect(r) => r.fill == block,
            _ => false,
        });
        assert!(fills, "the current tab is filled with the block colour");
        let lines = output.shapes.iter().any(|c| match &c.shape {
            egui::Shape::LineSegment { stroke, .. } => stroke.color == line,
            _ => false,
        });
        assert!(lines, "the line under the tab row takes the line colour");
    }

    fn tab_bar_texts() -> Vec<(String, Pos2)> {
        let mut first = RundownTab::new(1, "/shows/a.xml");
        first.allow_remote_triggering = true;
        let pane = Pane {
            tabs: vec![first, RundownTab::new(2, "/shows/b.xml")],
            current: 0,
        };
        let view = RundownView {
            panes: vec![pane.clone()],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 100.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut actions = Vec::new();
            tab_bar(
                ui,
                &view,
                &pane,
                0,
                2,
                &mut ViewState::default(),
                &mut actions,
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.pos + t.galley.rect.center().to_vec2(),
                )),
                _ => None,
            })
            .collect()
    }

    struct OneTab(RundownView);

    impl RundownViewModel for OneTab {
        fn view(&self) -> &RundownView {
            &self.0
        }
        fn apply(&mut self, _action: RundownAction) {}
        fn now_seconds(&self) -> i32 {
            0
        }
    }

    /// The panel drawn once with `items` in its one tab: every text painted.
    fn row_texts(items: Vec<RundownItem>) -> Vec<String> {
        let mut tab = RundownTab::new(1, "/shows/a.xml");
        tab.items = items;
        let view = RundownView {
            panes: vec![Pane {
                tabs: vec![tab],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let mut panel = RundownPanel::new(OneTab(view));
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 400.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    /// Where the line under the rundown tabs (the tree's top border) is
    /// drawn with the theme's `tab_row`.
    fn tab_row_line(tab_row: crate::palette::TabRowMetrics) -> f32 {
        let view = RundownView {
            panes: vec![Pane {
                tabs: vec![RundownTab::new(1, "/shows/a.xml")],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings {
                tab_row,
                ..DisplaySettings::default()
            },
            recent: Vec::new(),
            menu: Default::default(),
        };
        let mut panel = RundownPanel::new(OneTab(view));
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 400.0))),
            ..Default::default()
        };
        let mut top = 0.0;
        let mut output = ctx.run_ui(input, |ui| {
            top = ui.max_rect().top();
            panel.ui(ui)
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, .. }
                    if points[0].y == points[1].y && points[1].x - points[0].x > 1000.0 =>
                {
                    Some(points[0].y - top)
                }
                _ => None,
            })
            .expect("the line under the tabs")
    }

    /// Item 406: RundownWidget's 1 px top margin, the 26 px search bar, the
    /// theme's tab row, then the tree's 1 px top border, where the C++
    /// client draws them (the sweep measures the first row at the same
    /// pixel in Flat, Curve and Light).
    #[test]
    fn the_tab_row_is_the_themes_height_under_the_search_bar() {
        let flat = crate::palette::TabRowMetrics::default();
        assert_eq!(tab_row_line(flat), 1.0 + 26.0 + 22.0 + 0.5);
        let curve = crate::palette::TabRowMetrics {
            height: 27.0,
            ..flat
        };
        assert_eq!(tab_row_line(curve), 1.0 + 26.0 + 27.0 + 0.5);
    }

    /// `TimeTriggers::tick`'s `labelFireAt` on the row's second line.
    #[test]
    fn a_row_with_a_fire_at_time_draws_its_badge() {
        let mut row = RundownItem::new(1, "STILL", "Opening");
        row.fire_at = Some(crate::model::FireAt {
            text: "\u{23f0} 19:00:00  in 3:12  (not armed)".into(),
            tooltip: "Fires at 19:00:00 every day".into(),
            lit: false,
        });
        let texts = row_texts(vec![row, RundownItem::new(2, "STILL", "Plain")]);
        let badges: Vec<&String> = texts.iter().filter(|t| t.starts_with('\u{23f0}')).collect();
        assert_eq!(
            badges,
            ["\u{23f0} 19:00:00  in 3:12  (not armed)"],
            "{texts:?}"
        );
    }

    /// `buttonContainer->setGeometry(62, ...)`: the exit buttons start at x
    /// 62 of the row, under the icon, where the label moved right with the
    /// wider badge.
    #[test]
    fn exit_buttons_start_under_the_icon() {
        let mut tab = RundownTab::new(1, "/shows/a.xml");
        let mut row = RundownItem::new(1, "AUTOPLAYGATEWAY", "Gate");
        row.gateway = Some(crate::model::Gateway {
            exits: vec!["Exit A".into()],
            selected_exit: "Exit A".into(),
            ..Default::default()
        });
        tab.items = vec![row];
        let view = RundownView {
            panes: vec![Pane {
                tabs: vec![tab],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let mut panel = RundownPanel::new(OneTab(view));
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 400.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
        let x_of = |text: &str| {
            output
                .shapes
                .iter()
                .find_map(|c| {
                    if let egui::Shape::Text(t) = &c.shape {
                        (t.galley.text() == text).then(|| t.pos.x + t.galley.rect.min.x)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("{text} drawn"))
        };
        let label = x_of("Gate");
        let button = x_of("Exit A");
        // The label at 62 + the badge's growth, the button's text 6 px into
        // a button at 62.
        assert!(
            (label - button - (BADGE_SHIFT - 6.0)).abs() < 1.0,
            "label {label}, button text {button}"
        );
    }

    /// `rebuildExitButtons` fixes the buttons' width when it builds them:
    /// the form's 678 less 70 at first, then the row's width less 70 each
    /// time the exits or the selection change; a resize alone keeps it.
    #[test]
    fn exit_buttons_keep_the_width_they_were_built_at() {
        let mut state = ViewState::default();
        let key = TabRow::new(TabId(1), ItemId(1));
        let mut row = RundownItem::new(1, "FOCUSGATEWAY", "Gate");
        row.gateway = Some(crate::model::Gateway {
            exits: vec!["A".into(), "B".into()],
            selected_exit: "A".into(),
            ..Default::default()
        });
        assert_eq!(exit_buttons_width(&mut state, key, &row, 1200.0), 608.0);
        assert_eq!(exit_buttons_width(&mut state, key, &row, 900.0), 608.0);
        if let Some(g) = row.gateway.as_mut() {
            g.selected_exit = "B".into();
        }
        assert_eq!(exit_buttons_width(&mut state, key, &row, 900.0), 830.0);
        assert_eq!(exit_buttons_width(&mut state, key, &row, 1400.0), 830.0);
        if let Some(g) = row.gateway.as_mut() {
            g.exits.push("C".into());
        }
        assert_eq!(exit_buttons_width(&mut state, key, &row, 1400.0), 1330.0);
        // Renaming the gateway in the Inspector builds them again
        // (`labelChanged` -> `updateVisuals` -> `rebuildExitButtons`).
        row.label = "Gate 2".into();
        assert_eq!(exit_buttons_width(&mut state, key, &row, 1000.0), 930.0);
    }

    /// `checkEmptyRundown`: an empty rundown's tree is framed firebrick in
    /// the window (review batch 15: the frame had gone).
    #[test]
    fn an_empty_rundown_shows_its_firebrick_frame() {
        let tab = RundownTab::new(1, "");
        let view = RundownView {
            panes: vec![Pane {
                tabs: vec![tab],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let mut panel = RundownPanel::new(OneTab(view));
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))),
            ..Default::default()
        };
        ctx.run_ui(input.clone(), |ui| panel.ui(ui))
            .textures_delta
            .clear();
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
        let firebrick = Color32::from_rgb(178, 34, 34);
        fn has(shape: &egui::Shape, c: Color32) -> bool {
            match shape {
                // Round the whole tree, not round what an empty tree drew
                // (the frame once went round a 0 px wide rect).
                egui::Shape::Rect(r) => r.stroke.color == c && r.rect.width() > 700.0,
                egui::Shape::Vec(v) => v.iter().any(|s| has(s, c)),
                egui::Shape::Noop
                | egui::Shape::Path(_)
                | egui::Shape::LineSegment { .. }
                | egui::Shape::Circle(_)
                | egui::Shape::Ellipse(_)
                | egui::Shape::Text(_)
                | egui::Shape::Mesh(_)
                | egui::Shape::QuadraticBezier(_)
                | egui::Shape::CubicBezier(_)
                | egui::Shape::Callback(_)
                | egui::Shape::Band(_)
                | egui::Shape::Clear(_) => false,
            }
        }
        let painted = output.shapes.iter().any(|c| has(&c.shape, firebrick));
        assert!(painted, "no firebrick frame");
    }

    /// Gateways have no clone support in the original: no 🔗, even with a
    /// clone group id read from a file.
    #[test]
    fn a_gateway_shows_no_clone_badge() {
        let mut row = RundownItem::new(1, "AUTOPLAYGATEWAY", "Gate");
        row.clone_group_id = "group".into();
        row.gateway = Some(crate::model::Gateway::default());
        let texts = row_texts(vec![row]);
        assert!(!texts.iter().any(|t| t.contains('\u{1f517}')), "{texts:?}");
    }

    /// Runs the tab bar of `tab_bar_texts`' two-tab pane once per event
    /// list and returns the last frame's shapes and every action.
    fn tab_bar_frames(frames: Vec<Vec<egui::Event>>) -> (Vec<egui::Shape>, Vec<RundownAction>) {
        let pane = Pane {
            tabs: vec![
                RundownTab::new(1, "/shows/a.xml"),
                RundownTab::new(2, "/shows/b.xml"),
            ],
            current: 0,
        };
        let view = RundownView {
            panes: vec![pane.clone()],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut shapes = Vec::new();
        let mut state = ViewState::default();
        for events in frames {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 100.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                tab_bar(ui, &view, &pane, 0, 2, &mut state, &mut actions);
            });
            output.textures_delta.clear();
            shapes = output.shapes.into_iter().map(|c| c.shape).collect();
        }
        (shapes, actions)
    }

    /// The 16 x 16 pictures (Close.png / CloseHover.png) among `shapes`.
    fn close_pictures(shapes: &[egui::Shape]) -> Vec<Rect> {
        let mut closes = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some(m.calc_bounds())
                }
                egui::Shape::Rect(r) if r.fill_texture_id() != egui::TextureId::default() => {
                    Some(r.rect)
                }
                _ => None,
            })
            .filter(|r| (r.width() - 16.0).abs() < 0.5 && (r.height() - 16.0).abs() < 0.5)
            .collect::<Vec<_>>();
        // Left to right: the current tab is painted last.
        closes.sort_by(|a, b| a.left().total_cmp(&b.left()));
        closes
    }

    #[test]
    fn each_tab_has_its_close_button_inside_at_its_right_edge() {
        let (shapes, _) = tab_bar_frames(vec![Vec::new(), Vec::new()]);
        let texts: Vec<(String, egui::Rect)> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        let rect_of = |text: &str| texts.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
        let closes = close_pictures(&shapes);
        assert_eq!(closes.len(), 2, "{texts:?}");
        let (a, b) = (rect_of("a").unwrap(), rect_of("b").unwrap());
        assert!(a.right() < closes[0].left() && closes[0].right() < b.left());
        assert!(b.right() < closes[1].left(), "{texts:?}");
        // The selected tab's background holds its title and its ×, as in
        // QTabBar, where the button sits inside the tab.
        let selected_bg = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r.rect),
                _ => None,
            })
            .find(|r| r.contains(a.center()))
            .expect("the selected tab's background");
        assert!(
            selected_bg.contains(closes[0].center()),
            "{selected_bg:?} {closes:?}"
        );
        assert!(!selected_bg.contains(b.center()));
        assert!(
            selected_bg.right() - closes[0].right() < 16.0,
            "the × sits at the tab's right edge: {selected_bg:?} {closes:?}"
        );
    }

    #[test]
    fn clicking_the_x_inside_a_tab_closes_it_without_selecting_it() {
        let (shapes, _) = tab_bar_frames(vec![Vec::new(), Vec::new()]);
        let second_close = close_pictures(&shapes)
            .get(1)
            .expect("the second tab's ×")
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos: second_close,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, actions) = tab_bar_frames(vec![
            Vec::new(),
            vec![egui::Event::PointerMoved(second_close)],
            vec![press(true)],
            vec![press(false)],
            Vec::new(),
        ]);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, RundownAction::CloseTab { pane: 0, index: 1 })),
            "{actions:?}"
        );
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, RundownAction::SelectTab { .. })),
            "{actions:?}"
        );
        // Qt's CloseButton takes the press: one that moves off the × does
        // not slide, select or close the tab.
        let away = second_close + vec2(-60.0, 0.0);
        let (_, actions) = tab_bar_frames(vec![
            Vec::new(),
            vec![egui::Event::PointerMoved(second_close)],
            vec![press(true)],
            vec![egui::Event::PointerMoved(second_close + vec2(-20.0, 0.0))],
            vec![egui::Event::PointerMoved(away)],
            vec![egui::Event::PointerButton {
                pos: away,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            Vec::new(),
        ]);
        assert!(actions.is_empty(), "{actions:?}");
        // The × takes its 16 x 16 slot only: a click just left of it, at the
        // end of the title, selects the tab.
        let beside = second_close + vec2(-11.0, 0.0);
        let at = |pressed| egui::Event::PointerButton {
            pos: beside,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, actions) = tab_bar_frames(vec![
            Vec::new(),
            vec![egui::Event::PointerMoved(beside)],
            vec![at(true)],
            vec![at(false)],
            Vec::new(),
        ]);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, RundownAction::SelectTab { pane: 0, index: 1 })),
            "{actions:?}"
        );
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, RundownAction::CloseTab { .. })),
            "{actions:?}"
        );
    }

    #[test]
    fn a_right_click_on_the_x_opens_the_tab_s_menu() {
        // Qt's CloseButton ignores a right press; the bar's context menu
        // opens for the tab under it.
        let (shapes, _) = tab_bar_frames(vec![Vec::new(), Vec::new()]);
        let second_close = close_pictures(&shapes)[1].center();
        let right = |pressed| egui::Event::PointerButton {
            pos: second_close,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (shapes, actions) = tab_bar_frames(vec![
            Vec::new(),
            vec![egui::Event::PointerMoved(second_close)],
            vec![right(true)],
            vec![right(false)],
            Vec::new(),
            Vec::new(),
        ]);
        assert!(actions.is_empty(), "{actions:?}");
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Move Left")),
            "the second tab's menu"
        );
    }

    #[test]
    fn the_x_is_a_close_tab_button_for_screen_readers() {
        let pane = Pane {
            tabs: vec![RundownTab::new(1, "/shows/a.xml")],
            current: 0,
        };
        let view = RundownView {
            panes: vec![pane.clone()],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            tab_bar(
                ui,
                &view,
                &pane,
                0,
                1,
                &mut ViewState::default(),
                &mut Vec::new(),
            );
        });
        output.textures_delta.clear();
        let update = output.platform_output.accesskit_update.expect("a tree");
        let close = update
            .nodes
            .iter()
            .map(|(_, n)| n)
            .find(|n| n.label() == Some("Close Tab"))
            .expect("a Close Tab node");
        assert_eq!(close.role(), egui::accesskit::Role::Button);
        assert!(close.supports_action(egui::accesskit::Action::Click));
        assert!(
            !close.supports_action(egui::accesskit::Action::Focus),
            "Qt::NoFocus"
        );
        assert!(close.bounds().is_some());
    }

    #[test]
    fn each_tab_has_the_close_picture_after_its_title() {
        // `QTabBar::close-button { image: Close.png }`: a 16 px picture in
        // the close box of each tab, after its title (item 377: this was a
        // × glyph).
        let (texts, images) = (tab_bar_texts(), tab_bar_images());
        let x_of = |text: &str| {
            texts
                .iter()
                .find(|(t, _)| t.contains(text))
                .map(|(_, p)| p.x)
        };
        let mut closes: Vec<f32> = images
            .iter()
            .filter(|r| r.width() == 16.0 && r.height() == 16.0)
            .map(|r| r.center().x)
            .collect();
        // The current tab is painted last, over its neighbours.
        closes.sort_by(f32::total_cmp);
        assert_eq!(closes.len(), 2, "{images:?}");
        assert!(texts.iter().all(|(t, _)| t != "\u{00d7}"), "{texts:?}");
        let (a, b) = (x_of("a").unwrap(), x_of("b").unwrap());
        assert!(
            a < closes[0] && closes[0] < b && b < closes[1],
            "{texts:?} {images:?}"
        );
    }

    #[test]
    fn a_remote_triggering_tab_has_the_original_icon_before_its_title() {
        // `setTabIcon(RemoteTriggeringSmall.png)`: 12 x 13 at its own size
        // (item 377: this was a red lightning glyph).
        let (texts, images) = (tab_bar_texts(), tab_bar_images());
        let icon = images
            .iter()
            .find(|r| r.width() == 12.0 && r.height() == 13.0)
            .expect("the remote triggering picture");
        let a = texts.iter().find(|(t, _)| t == "a").expect("a").1.x;
        assert!(icon.center().x < a, "icon before the title");
        assert!(texts.iter().all(|(t, _)| t != "\u{26a1}"), "{texts:?}");
        assert_eq!(
            images.iter().filter(|r| r.width() == 12.0).count(),
            1,
            "only the tab that allows remote triggering"
        );
    }

    /// Review of #422: the bar behaves as `QScrollBar` beside a tree. A
    /// press on it leaves the keyboard focus in the tree, the wheel over it
    /// scrolls, and a press on the handle grabs it (it paged before).
    #[test]
    fn the_scroll_bar_keeps_the_focus_takes_the_wheel_and_drags_its_handle() {
        let mut tab = RundownTab::new(1, "");
        tab.items = (1..=40)
            .map(|i| RundownItem::new(i, "MOVIE", &format!("row {i}")))
            .collect();
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let run = |state: &mut ViewState, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                tree_ui(
                    ui,
                    &view,
                    &tab,
                    &Timing::default(),
                    state,
                    &mut actions,
                    true,
                    0,
                );
            });
            output.textures_delta.clear();
        };
        let tree_id = tree_focus_id(TabId(1));
        run(&mut state, Vec::new());
        ctx.memory_mut(|m| m.request_focus(tree_id));
        run(&mut state, Vec::new());
        let (content, viewport, _) = state.scroll[&TabId(1)];
        assert!(content > viewport * 2.0, "{content} {viewport}");
        let strip = crate::scroll_bar::ScrollBarStyle::default().strip_width();
        let x = 600.0 - strip / 2.0;
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        // A page click below the handle: a page down, the tree keeps focus.
        let page = pos2(x, 300.0);
        run(&mut state, vec![egui::Event::PointerMoved(page)]);
        run(&mut state, vec![press(page, true)]);
        // QScrollBar pages on the press (main's qt_chrome bar does too).
        let on_press = state.scroll_to.get(&TabId(1)).copied();
        assert!(
            ctx.memory(|m| m.has_focus(tree_id)),
            "focus after the press"
        );
        run(&mut state, vec![press(page, false)]);
        assert!(
            ctx.memory(|m| m.has_focus(tree_id)),
            "focus after the click"
        );
        let paged = state
            .scroll_to
            .get(&TabId(1))
            .copied()
            .or(on_press)
            .expect("a page step");
        assert!((paged - viewport).abs() < 1.0, "{paged} {viewport}");
        run(&mut state, Vec::new());
        run(&mut state, Vec::new());

        // The wheel over the bar scrolls on from there.
        run(
            &mut state,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -30.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            }],
        );
        let mut wheeled = None;
        for _ in 0..30 {
            if let Some(o) = state.scroll_to.get(&TabId(1)) {
                wheeled = Some(*o);
            }
            run(&mut state, Vec::new());
        }
        let wheeled = wheeled.expect("the wheel over the bar scrolls");
        assert!(wheeled > paged, "{wheeled} after {paged}");
        assert!(ctx.memory(|m| m.has_focus(tree_id)));

        // A press on the handle grabs it: caspar_common::qt_chrome's bar,
        // tested there.
    }

    #[test]
    fn the_go_to_buttons_are_in_the_scroll_bar_strip() {
        // `addEdgeButtons`: the go-to buttons sit at the two ends of the
        // tree's scroll bar, which shows only while the rows do not fit; a
        // click selects the first or the last row (`goToEdge`). Item 377:
        // they were at the right of the tab bar, always shown.
        let mut tab = RundownTab::new(1, "");
        tab.items = (1..=40)
            .map(|i| RundownItem::new(i, "MOVIE", &format!("row {i}")))
            .collect();
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut run = |tab: &RundownTab, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                tree_ui(
                    ui,
                    &view,
                    tab,
                    &Timing::default(),
                    &mut state,
                    &mut actions,
                    true,
                    0,
                );
            });
            output.textures_delta.clear();
            actions
        };
        run(&tab, Vec::new());
        run(&tab, Vec::new());
        let strip = crate::scroll_bar::ScrollBarStyle::default().strip_width();
        let bottom_button = pos2(600.0 - strip + 7.0, 400.0 - 7.0);
        let click = |pressed| egui::Event::PointerButton {
            pos: bottom_button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(&tab, vec![egui::Event::PointerMoved(bottom_button)]);
        run(&tab, vec![click(true)]);
        let actions = run(&tab, vec![click(false)]);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, RundownAction::GoToEdge { bottom: true, .. })),
            "{actions:?}"
        );
        // Rows that fit: no strip, the rows take the whole width.
        tab.items.truncate(3);
        let ctx = egui::Context::default();
        let mut fit = ViewState::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tree_ui(
                ui,
                &view,
                &tab,
                &Timing::default(),
                &mut fit,
                &mut actions,
                true,
                0,
            );
        });
        output.textures_delta.clear();
        assert!(
            !ctx.read_response(stable_id(("rundown-scroll-bar", 1u64)).with(("edge", true)))
                .is_some_and(|r| r.rect.is_positive()),
            "no go-to buttons while the rows fit"
        );
    }

    // difference: panel-rundown/hard-out-field-s-none-hint
    #[test]
    fn the_hard_out_hint_keeps_the_bars_font_at_a_large_font_size() {
        let tab = RundownTab::new(1, "/shows/a.xml");
        let timing = crate::timing::compute(&tab, &DisplaySettings::default());
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| {
            s.text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(30.0));
        });
        let mut state = ViewState::default();
        let mut sizes = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let mut actions = Vec::new();
                timing_bar(ui, &tab, &timing, &mut state, &mut actions, 0);
            });
            output.textures_delta.clear();
            sizes = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == "none" => {
                        Some(t.galley.job.sections[0].format.font_id.size)
                    }
                    _ => None,
                })
                .collect();
        }
        assert_eq!(sizes, [11.0]);
    }
}

#[cfg(test)]
mod tab_rows {
    //! Work item 337: what the panel keeps about a row is the row's in its
    //! own tab, as each C++ `RundownTreeWidget` keeps its own.
    use super::*;
    use crate::model::{RundownItem, RundownTab};

    /// Three movies; row 2 is on air and has played `plays` times.
    fn tab(id: u64, plays: u64) -> RundownTab {
        let mut tab = RundownTab::new(id, "");
        tab.items = (1..=3)
            .map(|n| RundownItem::new(n, "MOVIE", &format!("row {n}")))
            .collect();
        tab.items[1].active = true;
        tab.items[1].play_count = plays;
        tab
    }

    /// One frame of `tab` in pane 0 at `time` seconds; every filled
    /// rectangle drawn, with its colour.
    fn frame(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        time: f64,
    ) -> Vec<(Rect, Color32)> {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            tree_ui(
                ui,
                &view,
                tab,
                &Timing::default(),
                state,
                &mut Vec::new(),
                true,
                0,
            );
        });
        output.textures_delta.clear();
        let mut fills = Vec::new();
        for clipped in output.shapes {
            if let egui::Shape::Rect(r) = clipped.shape {
                fills.push((r.rect, r.fill));
            }
        }
        fills
    }

    fn flashing(state: &ViewState, tab: u64) -> bool {
        state.flashes.keys().any(|k| k.tab == TabId(tab))
    }

    #[test]
    fn a_flash_in_one_tab_is_not_drawn_on_another_tabs_row() {
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut a = tab(1, 1);
        frame(&ctx, &a, &mut state, 0.0);
        // Row 2 of tab A plays again: it flashes.
        a.items[1].play_count = 2;
        frame(&ctx, &a, &mut state, 1.0);
        assert!(flashing(&state, 1));

        // Tab B in front, 50 ms later (A's flash would still be running).
        // Its row 2 is on air too, with another play count: no flash.
        let b = tab(2, 7);
        let drawn = frame(&ctx, &b, &mut state, 1.05);
        assert!(!flashing(&state, 2));
        // The same picture as a panel that never saw tab A.
        let fresh_ctx = egui::Context::default();
        let mut fresh = ViewState::default();
        frame(&fresh_ctx, &b, &mut fresh, 1.0);
        assert_eq!(drawn, frame(&fresh_ctx, &b, &mut fresh, 1.05));
        // And on the next frames.
        assert!(!flashing(&state, 2));
        assert_eq!(
            frame(&ctx, &b, &mut state, 1.1),
            frame(&fresh_ctx, &b, &mut fresh, 1.1)
        );
    }

    #[test]
    fn a_row_played_out_of_sight_does_not_flash_when_its_tab_comes_back() {
        let ctx = egui::Context::default();
        let mut state = ViewState::default();
        let mut a = tab(1, 1);
        let b = tab(2, 1);
        frame(&ctx, &a, &mut state, 0.0);
        frame(&ctx, &b, &mut state, 1.0);
        // Played by a hotkey while B is in front: the C++ widget flashed
        // out of sight.
        a.items[1].play_count = 2;
        frame(&ctx, &b, &mut state, 2.0);
        frame(&ctx, &a, &mut state, 3.0);
        assert!(!flashing(&state, 1));
        // Played again with A in front: that one flashes.
        a.items[1].play_count = 3;
        frame(&ctx, &a, &mut state, 4.0);
        assert!(flashing(&state, 1));
    }

    #[test]
    fn a_closed_tabs_rows_are_forgotten() {
        let mut state = ViewState::default();
        let one = tab(1, 1);
        let two = tab(2, 1);
        let view = |tabs: Vec<RundownTab>| RundownView {
            panes: vec![Pane { tabs, current: 0 }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        forget_closed_tabs(&view(vec![one.clone(), two.clone()]), &mut state);
        tab_shown(&one, 0, &mut state);
        tab_shown(&two, 0, &mut state);
        assert_eq!(state.play_counts.len(), 6);
        forget_closed_tabs(&view(vec![two]), &mut state);
        assert!(state.play_counts.keys().all(|k| k.tab == TabId(2)));
        assert_eq!(state.play_counts.len(), 3);
    }
}

/// What a drag over the tree looks and feels like next to the C++ client
/// (work item 403): Qt's auto-scroll, the drop line, when a drag starts.
#[cfg(test)]
mod drag_look_tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        events: Vec<egui::Event>,
        time: f64,
    ) -> Vec<RundownAction> {
        let view = RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tree_ui(
                ui,
                &view,
                tab,
                &Timing::default(),
                state,
                &mut actions,
                true,
                0,
            );
        });
        output.textures_delta.clear();
        actions
    }

    fn rundown(rows: u64) -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        tab.items = (1..=rows)
            .map(|n| RundownItem::new(n, "MOVIE", &format!("row {n}")))
            .collect();
        tab
    }

    fn offset(state: &ViewState) -> f32 {
        state.scroll_geometry[&TabId(1)].offset
    }

    fn library_drag(ctx: &egui::Context) {
        egui::DragAndDrop::set_payload(
            ctx,
            DragPayload::LibraryItem("<treeWidgetVideo>,,1,,AMB".into()),
        );
    }

    /// A drag held still on the last pixel of the tree scrolls by 1, 2, 3, 4,
    /// 5 and 6 px a 50 ms tick and stops (`drag_autoscroll.golden`, case
    /// bottom-edge), and moving the mouse one pixel scrolls again.
    #[test]
    fn a_drag_at_the_bottom_edge_creeps_like_the_cpp_tree() {
        let ctx = egui::Context::default();
        let tab = rundown(60);
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        library_drag(&ctx);
        let viewport = state.scroll_geometry[&TabId(1)].viewport;
        let edge = pos2(300.0, viewport.max.y - 1.0);
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(edge)],
            1.0,
        );
        let mut seen = Vec::new();
        for tick in 1..=10 {
            frame(
                &ctx,
                &tab,
                &mut state,
                Vec::new(),
                1.0 + 0.05 * f64::from(tick),
            );
            seen.push(offset(&state));
        }
        assert_eq!(
            seen,
            [1.0, 3.0, 6.0, 10.0, 15.0, 21.0, 21.0, 21.0, 21.0, 21.0]
        );
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(edge + vec2(1.0, 0.0))],
            2.0,
        );
        frame(&ctx, &tab, &mut state, Vec::new(), 2.05);
        assert_eq!(offset(&state), 22.0);
    }

    /// The drop stops the timer before it is resolved (`dropEvent`'s
    /// stopAutoScroll): a tick due in the frame the button comes up does not
    /// move the rows under the pointer.
    #[test]
    fn a_tick_due_as_the_drag_is_dropped_does_not_scroll() {
        let ctx = egui::Context::default();
        let tab = rundown(60);
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        library_drag(&ctx);
        let viewport = state.scroll_geometry[&TabId(1)].viewport;
        let edge = pos2(300.0, viewport.max.y - 1.0);
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(edge)],
            1.0,
        );
        frame(&ctx, &tab, &mut state, Vec::new(), 1.05);
        frame(&ctx, &tab, &mut state, Vec::new(), 1.10);
        assert_eq!(offset(&state), 3.0);
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerButton {
                pos: edge,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            1.15,
        );
        assert_eq!(offset(&state), 3.0);
        assert!(!state.drag_scroll[&TabId(1)].auto.running());
    }

    /// Moving all the time inside the margin restarts the timer each move:
    /// nothing scrolls until the mouse rests 50 ms.
    #[test]
    fn a_drag_that_keeps_moving_does_not_scroll() {
        let ctx = egui::Context::default();
        let tab = rundown(60);
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        library_drag(&ctx);
        let bottom = state.scroll_geometry[&TabId(1)].viewport.max.y - 1.0;
        for step in 0..20 {
            let at = pos2(200.0 + step as f32, bottom);
            frame(
                &ctx,
                &tab,
                &mut state,
                vec![egui::Event::PointerMoved(at)],
                1.0 + 0.03 * f64::from(step),
            );
        }
        assert_eq!(offset(&state), 0.0);
    }

    /// A locked rundown refuses the drag and does not scroll
    /// (`dragMoveEvent` returns before `QTreeWidget::dragMoveEvent`).
    #[test]
    fn a_locked_rundown_does_not_scroll_under_a_drag() {
        let ctx = egui::Context::default();
        let mut tab = rundown(60);
        tab.locked = true;
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        library_drag(&ctx);
        let bottom = state.scroll_geometry[&TabId(1)].viewport.max.y - 1.0;
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(pos2(200.0, bottom))],
            1.0,
        );
        for tick in 1..=4 {
            frame(
                &ctx,
                &tab,
                &mut state,
                Vec::new(),
                1.0 + 0.05 * f64::from(tick),
            );
        }
        assert_eq!(offset(&state), 0.0);
    }

    /// The line is worked out on a drag move only: while the tree scrolls
    /// under a still cursor it stays on the same pixel of the screen.
    #[test]
    fn the_drop_line_stays_put_while_the_tree_scrolls() {
        let ctx = egui::Context::default();
        let tab = rundown(60);
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        library_drag(&ctx);
        let bottom = state.scroll_geometry[&TabId(1)].viewport.max.y - 1.0;
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(pos2(200.0, bottom))],
            1.0,
        );
        let line = state.drag_scroll[&TabId(1)].line;
        assert!(line.is_some());
        for tick in 1..=6 {
            frame(
                &ctx,
                &tab,
                &mut state,
                Vec::new(),
                1.0 + 0.05 * f64::from(tick),
            );
            assert_eq!(state.drag_scroll[&TabId(1)].line, line);
        }
        assert_eq!(offset(&state), 21.0);
    }

    /// Past the last row the line is on that row's last pixel
    /// (`visualItemRect(last).bottom()`); an empty rundown shows none.
    #[test]
    fn the_line_under_the_last_row_and_none_in_an_empty_rundown() {
        let row = crate::palette::DEFAULT_ITEM_HEIGHT;
        for (rows, want) in [(2_u64, Some(2.0 * row - 1.0)), (0, None)] {
            let ctx = egui::Context::default();
            let tab = rundown(rows);
            let mut state = ViewState::default();
            frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
            library_drag(&ctx);
            frame(
                &ctx,
                &tab,
                &mut state,
                vec![egui::Event::PointerMoved(pos2(200.0, 250.0))],
                1.0,
            );
            assert_eq!(state.drag_scroll[&TabId(1)].line, want, "{rows} rows");
        }
    }

    fn press(at: Pos2) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn dragging(ctx: &egui::Context) -> bool {
        matches!(
            DragPayload::from_dnd(ctx),
            Some(DragPayload::RundownItems { .. })
        )
    }

    /// A row drag starts at a Manhattan distance of 10 px
    /// (`startDragDistance`), not at egui's 6 px, and never from a press
    /// held still.
    #[test]
    fn a_row_drag_starts_at_ten_pixels_and_not_from_a_long_press() {
        let ctx = egui::Context::default();
        let tab = rundown(5);
        let mut state = ViewState::default();
        frame(&ctx, &tab, &mut state, Vec::new(), 0.0);
        let at = pos2(200.0, 10.0);
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(at), press(at)],
            0.1,
        );
        frame(&ctx, &tab, &mut state, Vec::new(), 2.0);
        assert!(!dragging(&ctx), "a long press is no drag");
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(at + vec2(5.0, 4.0))],
            2.1,
        );
        assert!(!dragging(&ctx), "9 px is no drag");
        frame(
            &ctx,
            &tab,
            &mut state,
            vec![egui::Event::PointerMoved(at + vec2(5.0, 5.0))],
            2.2,
        );
        assert!(dragging(&ctx), "10 px is");
    }
}

/// `QTabBar::setMovable(true)` in the rundown's tab bar (work item 403).
#[cfg(test)]
mod tab_slide_tests {
    use super::*;

    fn bar_frame(
        ctx: &egui::Context,
        view: &RundownView,
        state: &mut ViewState,
        events: Vec<egui::Event>,
        time: f64,
    ) -> (Vec<RundownAction>, Vec<Rect>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 300.0))),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tab_bar(ui, view, &view.panes[0], 0, 3, state, &mut actions);
        });
        output.textures_delta.clear();
        let tabs = output
            .platform_output
            .accesskit_update
            .iter()
            .flat_map(|u| u.nodes.iter())
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Tab)
            .filter_map(|(_, n)| n.bounds())
            .map(|b| {
                Rect::from_min_max(
                    pos2(b.x0 as f32, b.y0 as f32),
                    pos2(b.x1 as f32, b.y1 as f32),
                )
            })
            .collect();
        (actions, tabs)
    }

    fn view() -> RundownView {
        RundownView {
            panes: vec![Pane {
                tabs: vec![
                    RundownTab::new(1, "/shows/one.xml"),
                    RundownTab::new(2, "/shows/two.xml"),
                    RundownTab::new(3, "/shows/three.xml"),
                ],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        }
    }

    fn button(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Pressed, a tab becomes current at once; dragged right past half the
    /// next tab it changes places while the button is still down, and the
    /// rundown sees the move then, not on release.
    #[test]
    fn a_tab_is_selected_on_press_and_moves_live_while_dragged() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let view = view();
        let mut state = ViewState::default();
        let (_, _) = bar_frame(&ctx, &view, &mut state, Vec::new(), 0.0);
        // Second tab's slot, from the first frame's layout.
        let (_, rects) = bar_frame(&ctx, &view, &mut state, Vec::new(), 0.01);
        let mut tabs: Vec<Rect> = rects.iter().copied().filter(|r| r.width() > 30.0).collect();
        tabs.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        let tab = *tabs.get(1).expect("second tab");
        let at = tab.center();
        let (actions, _) = bar_frame(
            &ctx,
            &view,
            &mut state,
            vec![egui::Event::PointerMoved(at), button(at, true)],
            0.1,
        );
        assert!(actions.contains(&RundownAction::SelectTab { pane: 0, index: 1 }));
        let mut moved = Vec::new();
        for step in 1..=40 {
            let x = at.x + 5.0 * step as f32;
            let (actions, _) = bar_frame(
                &ctx,
                &view,
                &mut state,
                vec![egui::Event::PointerMoved(pos2(x, at.y))],
                0.1 + 0.02 * f64::from(step),
            );
            moved.extend(
                actions
                    .into_iter()
                    .filter(|a| matches!(a, RundownAction::MoveTab { .. })),
            );
            if !moved.is_empty() {
                break;
            }
        }
        assert_eq!(
            moved,
            [RundownAction::MoveTab {
                pane: 0,
                from: 1,
                to: 2
            }]
        );
        assert_eq!(state.tab_slides[&0].sliding(), Some(TabId(2)));
    }
}

#[cfg(test)]
mod context_keys {
    //! Work item 423: the rundown's context menus from the keyboard, where
    //! and for what Qt opens them.
    use super::*;
    use crate::model::{Pane, RundownItem, RundownTab};
    use caspar_common::context_key::{menu_rect, set_platform, Platform};

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn view() -> RundownView {
        RundownView {
            panes: Vec::new(),
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: Vec::new(),
            menu: Default::default(),
        }
    }

    fn input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            // Tall enough for the row menu below the row, as on a monitor.
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 1200.0))),
            events,
            ..Default::default()
        }
    }

    /// One frame of the tree; the texts painted and the actions.
    fn tree(
        ctx: &egui::Context,
        tab: &RundownTab,
        state: &mut ViewState,
        events: Vec<egui::Event>,
    ) -> (Vec<String>, Vec<RundownAction>) {
        let view = view();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input(events), |ui| {
            tree_ui(
                ui,
                &view,
                tab,
                &Timing::default(),
                state,
                &mut actions,
                true,
                0,
            );
        });
        output.textures_delta.clear();
        (texts(&output), actions)
    }

    fn texts(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    fn three_rows() -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        tab.items = (1..=3)
            .map(|n| RundownItem::new(n, "MOVIE", &format!("row {n}")))
            .collect();
        tab
    }

    /// The Menu key on the tree opens the row menu with its top left corner
    /// at the centre of the current row (`visualRect(currentIndex())`), or
    /// of the first row with none current; Esc closes it and the tree has
    /// the keys again.
    #[test]
    fn the_menu_key_opens_the_row_menu_at_the_current_row() {
        for current in [Some(ItemId(2)), None] {
            let ctx = egui::Context::default();
            set_platform(&ctx, Platform::Linux);
            let mut tab = three_rows();
            tab.current = current;
            tab.selected = current.into_iter().collect();
            let mut state = ViewState::default();
            let tree_id = stable_id(("rundown-tree", tab.id.0));
            tree(&ctx, &tab, &mut state, Vec::new());
            ctx.memory_mut(|m| m.request_focus(tree_id));
            tree(&ctx, &tab, &mut state, Vec::new());
            tree(&ctx, &tab, &mut state, vec![key(egui::Key::Menu)]);
            let (painted, _) = tree(&ctx, &tab, &mut state, Vec::new());
            assert!(painted.iter().any(|t| t == "Group"), "{painted:?}");
            let menu = menu_rect(&ctx, tree_id).expect("menu");
            let row = rows::row_height(&tab.items[0], false);
            let index = if current.is_some() { 1.0 } else { 0.0 };
            assert_eq!(menu.min.x, 300.0, "{current:?}");
            assert_eq!(menu.min.y, (row * index + row / 2.0).floor(), "{current:?}");
            assert!(
                !ctx.memory(|m| m.has_focus(tree_id)),
                "the menu has the keys"
            );
            tree(&ctx, &tab, &mut state, vec![key(egui::Key::Escape)]);
            tree(&ctx, &tab, &mut state, Vec::new());
            let (painted, _) = tree(&ctx, &tab, &mut state, Vec::new());
            assert!(!painted.iter().any(|t| t == "Group"));
            assert!(ctx.memory(|m| m.has_focus(tree_id)), "{current:?}");
        }
    }

    /// Up from nothing highlighted goes to the last entry and Return runs
    /// it, as in QMenu.
    #[test]
    fn up_then_return_runs_the_last_entry() {
        let ctx = egui::Context::default();
        set_platform(&ctx, Platform::Windows);
        let mut tab = three_rows();
        tab.current = Some(ItemId(1));
        tab.selected = vec![ItemId(1)];
        let mut state = ViewState::default();
        let tree_id = stable_id(("rundown-tree", tab.id.0));
        tree(&ctx, &tab, &mut state, Vec::new());
        ctx.memory_mut(|m| m.request_focus(tree_id));
        tree(&ctx, &tab, &mut state, Vec::new());
        // Shift+F10 on Windows (here already turned into the Menu key by
        // the window's plugin, see context_key::translate_shift_f10).
        tree(&ctx, &tab, &mut state, vec![key(egui::Key::Menu)]);
        tree(&ctx, &tab, &mut state, Vec::new());
        tree(&ctx, &tab, &mut state, vec![key(egui::Key::ArrowUp)]);
        tree(&ctx, &tab, &mut state, Vec::new());
        let (_, actions) = tree(&ctx, &tab, &mut state, vec![key(egui::Key::Enter)]);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, RundownAction::ContextMenu { .. })),
            "{actions:?}"
        );
    }

    /// One frame of a pane's tab bar.
    fn bar(ctx: &egui::Context, pane: &Pane, events: Vec<egui::Event>) -> Vec<String> {
        let view = view();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input(events), |ui| {
            tab_bar(
                ui,
                &view,
                pane,
                0,
                pane.tabs.len(),
                &mut ViewState::default(),
                &mut actions,
            );
        });
        output.textures_delta.clear();
        texts(&output)
    }

    /// The Menu key on a tab: Qt asks the bar at its centre, so the menu is
    /// the one of the tab under the middle of the bar, which need not be the
    /// tab with the focus (`tabAt(pos)` in the C++ lambda; measured with Qt
    /// 6.4: a bar of 232 px asks at 116 and gets tab 0 whichever is current).
    #[test]
    fn the_menu_key_on_a_tab_opens_the_menu_of_the_tab_in_the_middle() {
        for (titles, left, right) in [
            (
                ["A very long rundown name.xml", "B.xml", "C.xml"],
                false,
                true,
            ),
            (
                ["A.xml", "B.xml", "A very long rundown name.xml"],
                true,
                false,
            ),
            // Two tabs as wide as each other: the centre is in the spacing
            // between them, which Qt's touching tab rectangles give to the
            // left one.
            (["New Rundown", "New Rundown", ""], false, true),
        ] {
            let ctx = egui::Context::default();
            set_platform(&ctx, Platform::Linux);
            let pane = Pane {
                tabs: titles
                    .iter()
                    .filter(|t| !t.is_empty())
                    .enumerate()
                    .map(|(i, t)| RundownTab::new(i as u64 + 1, t))
                    .collect(),
                current: 1,
            };
            bar(&ctx, &pane, Vec::new());
            // Tab: the first tab has the keys.
            bar(&ctx, &pane, vec![key(egui::Key::Tab)]);
            bar(&ctx, &pane, Vec::new());
            assert!(ctx.memory(|m| m.focused().is_some()));
            bar(&ctx, &pane, vec![key(egui::Key::Menu)]);
            let painted = bar(&ctx, &pane, Vec::new());
            assert_eq!(
                painted.iter().any(|t| t == "Move Left"),
                left,
                "{titles:?} {painted:?}"
            );
            assert_eq!(
                painted.iter().any(|t| t == "Move Right"),
                right,
                "{titles:?}"
            );
            let focused = ctx.memory(|m| m.focused());
            assert!(focused.is_none(), "the menu has the keys");
            bar(&ctx, &pane, vec![key(egui::Key::Escape)]);
            bar(&ctx, &pane, Vec::new());
            let painted = bar(&ctx, &pane, Vec::new());
            assert!(!painted.iter().any(|t| t.starts_with("Move")));
            assert!(
                ctx.memory(|m| m.focused().is_some()),
                "the tab has the keys again"
            );
        }
    }
}
