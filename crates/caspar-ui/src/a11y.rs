//! Accessibility across the window (item 120): what a screen reader gets.
//!
//! - eframe is built with AccessKit (UI Automation on Windows, NSAccessibility
//!   on macOS, AT-SPI on Linux), so Narrator, VoiceOver and Orca see the
//!   egui widgets.
//! - [`audit`] (in `caspar_common::accessible`) walks one frame's AccessKit tree and lists the controls a
//!   screen reader would announce without a name. The tests in this module
//!   draw every panel and fail on any.
//! - [`PanelFocus`]: F6 and Shift+F6 move keyboard focus from panel to panel
//!   (each panel is a named region), so every panel is reachable without a
//!   mouse; Tab then walks the panel's controls in drawing order, which
//!   follows the .ui tab order (`docs/accessibility.md`).
//!
//! The panels name their own controls with
//! [`caspar_common::accessible::Accessible`].

pub use caspar_common::accessible::{audit, Unnamed};
use eframe::egui;
use egui::accesskit::Role;

/// Ctrl+F6 / Ctrl+Shift+F6: keyboard focus from panel to panel.
///
/// F6 alone is the Update hotkey, so the panel keys take Ctrl, as Ctrl+F6
/// moves between document windows on Windows. Each panel draws a region
/// marker at its top ([`PanelFocus::region`]). The key focuses the next
/// panel's marker (bringing its dock tab to the front if another tab covers
/// it), so a screen reader reads the panel's name and the next Tab lands on
/// the panel's first control. The marker only takes focus while the key
/// points at it, so Tab never stops on it.
#[derive(Debug, Default)]
pub struct PanelFocus {
    /// The panel the key sent focus to last.
    target: Option<String>,
    /// The target's marker has yet to take focus.
    pending: bool,
}

/// Which way the key moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Ctrl+F6: the next panel.
    Next,
    /// Ctrl+Shift+F6: the previous panel.
    Previous,
}

/// The id of a panel's region marker.
pub fn region_id(name: &str) -> egui::Id {
    egui::Id::unique(("a11y-region", name))
}

impl PanelFocus {
    /// The step the keys ask for this frame, if any (read before the panels
    /// draw, after the hotkeys had their turn).
    pub fn step_from_keys(ctx: &egui::Context) -> Option<Step> {
        ctx.input_mut(|i| {
            if i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::F6,
            ) {
                Some(Step::Previous)
            } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::F6) {
                Some(Step::Next)
            } else {
                None
            }
        })
    }

    /// Moves the target one panel along `panels` (every panel the layout
    /// placed, in order) and returns the panel to bring forward. `focused`
    /// is whether any widget has focus now: without it, Next starts at the
    /// first panel and Previous at the last.
    pub fn step(&mut self, panels: &[String], step: Step, focused: bool) -> Option<&str> {
        let n = panels.len();
        if n == 0 {
            return None;
        }
        let current = self
            .target
            .as_ref()
            .filter(|_| focused)
            .and_then(|t| panels.iter().position(|p| p == t));
        let next = match (current, step) {
            (Some(i), Step::Next) => (i + 1) % n,
            (Some(i), Step::Previous) => (i + n - 1) % n,
            (None, Step::Next) => 0,
            (None, Step::Previous) => n - 1,
        };
        self.target = Some(panels[next].clone());
        self.pending = true;
        self.target.as_deref()
    }

    /// The panel the key is sending focus to.
    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    /// The panel's region marker: call first thing in the panel's `ui`.
    /// `name` is the panel's title, as its tab shows it.
    pub fn region(&mut self, ui: &mut egui::Ui, name: &str) {
        let id = region_id(name);
        let wanted = self.pending && self.target.as_deref() == Some(name);
        let has_focus = ui.memory(|m| m.has_focus(id));
        let sense = if wanted || has_focus {
            egui::Sense::focusable_noninteractive()
        } else {
            egui::Sense::hover()
        };
        let rect =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 0.0));
        let response = ui.interact(rect, id, sense);
        response.widget_info(|| egui::WidgetInfo::labeled(Role::Pane, true, name));
        if wanted {
            response.request_focus();
            self.pending = false;
        }
        if has_focus {
            // Show where focus went: a ring round the panel.
            let ring = ui.max_rect().shrink(1.0);
            ui.painter().rect_stroke(
                ring,
                2.0,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// Names the dock splitters (egui_dock's resize handles between panels) after
/// the panels either side, "Between Library and Rundown", so a screen reader
/// does not announce a bare separator. egui_dock already makes them focusable
/// splitters that the arrow keys and AccessKit's increment, decrement and
/// set-value actions move; only the name was missing. The sides are the
/// nearest panel region markers ([`PanelFocus::region`]) left and right of a
/// vertical splitter, above and below a horizontal one. Call once per frame
/// after the panels have drawn.
pub fn name_splitters(ctx: &egui::Context) {
    let names: Vec<(egui::Id, String)> = ctx.viewport(|v| {
        let pass = &v.this_pass;
        let Some(state) = pass.accesskit_state.as_ref() else {
            return Vec::new();
        };
        let nodes = &state.nodes;
        let mut panes: Vec<(egui::Rect, String)> = Vec::new();
        let mut splitters: Vec<(egui::Id, egui::Rect)> = Vec::new();
        for layer in pass.widgets.layer_ids() {
            for w in pass.widgets.get_layer(layer) {
                let Some(node) = nodes.get(&w.id) else {
                    continue;
                };
                match node.role() {
                    Role::Pane => {
                        if let Some(label) = node.label() {
                            panes.push((w.rect, label.to_owned()));
                        }
                    }
                    Role::Splitter if node.label().is_none() && !node.is_hidden() => {
                        splitters.push((w.id, w.rect));
                    }
                    _ => {}
                }
            }
        }
        splitters
            .into_iter()
            .map(|(id, rect)| (id, splitter_name(rect, &panes)))
            .collect()
    });
    for (id, name) in names {
        ctx.accesskit_node_builder(id, |node| node.set_label(name));
    }
}

/// The name of a splitter at `rect` among the panel regions `panes`.
fn splitter_name(rect: egui::Rect, panes: &[(egui::Rect, String)]) -> String {
    const SLACK: f32 = 4.0;
    let vertical = rect.height() >= rect.width();
    let mut before: Option<(f32, &str)> = None;
    let mut after: Option<(f32, &str)> = None;
    for (pane, name) in panes {
        if vertical {
            // Regions are a line at the top of each panel's body.
            if pane.top() < rect.top() - SLACK || pane.top() > rect.bottom() {
                continue;
            }
            if pane.right() <= rect.center().x + SLACK {
                let d = rect.center().x - pane.right();
                if before.is_none_or(|(b, _)| d < b - 0.5) {
                    before = Some((d, name));
                }
            } else if pane.left() >= rect.center().x - SLACK {
                let d = pane.left() - rect.center().x;
                if after.is_none_or(|(a, _)| d < a - 0.5) {
                    after = Some((d, name));
                }
            }
        } else {
            let x = pane.center().x;
            if x < rect.left() - SLACK || x > rect.right() + SLACK {
                continue;
            }
            if pane.top() <= rect.center().y {
                let d = rect.center().y - pane.top();
                if before.is_none_or(|(b, _)| d < b) {
                    before = Some((d, name));
                }
            } else {
                let d = pane.top() - rect.center().y;
                if after.is_none_or(|(a, _)| d < a) {
                    after = Some((d, name));
                }
            }
        }
    }
    match (before, after) {
        (Some((_, a)), Some((_, b))) => format!("Between {a} and {b}"),
        (Some((_, a)), None) => format!("Beside {a}"),
        (None, Some((_, b))) => format!("Beside {b}"),
        (None, None) => "Panel divider".to_owned(),
    }
}

/// Gives a menu bar or menu entry the role Qt's menus have: a bar title, a
/// submenu and an action are menu items (Orca reads "File", "New Rundown"
/// as it does in the C++ client), a checkable action a check menu item with
/// its state. egui draws them all as push buttons, so Orca read
/// "New Rundown Ctrl+N push button".
pub fn menu_role(ctx: &egui::Context, id: egui::Id, role: Role, checked: Option<bool>) {
    ctx.accesskit_node_builder(id, |node| {
        node.set_role(role);
        match checked {
            Some(on) => node.set_toggled(if on {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            }),
            None => node.clear_toggled(),
        }
    });
}

/// Names an open menu (egui's popup `Ui` of kind menu) after the entry that
/// opened it, as a `QMenu` carries its title.
pub fn name_menu(ui: &egui::Ui, title: &str) {
    // The content may sit in a scope inside the menu's own `Ui`.
    let menu = ui
        .stack()
        .iter()
        .find(|frame| frame.kind() == Some(egui::UiKind::Menu))
        .map_or(ui.unique_id(), |frame| frame.unique_id);
    ui.ctx()
        .accesskit_node_builder(menu, |node| node.set_label(title));
}

/// Makes an egui window shown as a modal dialog read like a Qt `QDialog`:
/// its node is a dialog named `title` (Orca says "Settings dialog"), and
/// while it is open the keyboard focus stays in it. When the focus is
/// nowhere or on the main window behind it (its first frame, or a click
/// behind it), it goes to the dialog's first control, as `QDialog::exec`
/// focuses the first widget in its tab chain. Popups the dialog opens (a
/// combo box's list) keep theirs.
///
/// Before this the dialog opened with the focus left on the main window, so
/// Tab walked the menu bar behind it and a screen reader never read it.
///
/// `first` names the control to start on when it is not the first one drawn
/// (a search field below the dialog's buttons).
pub fn modal_dialog(
    ctx: &egui::Context,
    window: &egui::Response,
    title: &str,
    first: Option<&str>,
) {
    ctx.accesskit_node_builder(window.id, |node| {
        node.set_role(Role::Dialog);
        node.set_label(title);
        node.set_modal();
    });
    let layer = window.layer_id;
    let focused = ctx.memory(|m| m.focused());
    let first = ctx.viewport(|v| {
        let pass = &v.prev_pass;
        let focus_layer = focused
            .and_then(|id| pass.widgets.get(id))
            .map(|w| w.layer_id);
        let outside = match focus_layer {
            None => true,
            Some(l) => l != layer && l.order == egui::Order::Background,
        };
        if !outside {
            return None;
        }
        let nodes = v.this_pass.accesskit_state.as_ref().map(|s| &s.nodes);
        let candidates = || {
            pass.widgets
                .get_layer(layer)
                .filter(|w| w.enabled && w.sense.is_focusable())
                .filter_map(|w| Some((w.id, nodes?.get(&w.id)?)))
                // The title bar's own controls are not the dialog's.
                .filter(|(_, n)| n.role() != Role::Unknown && n.label() != Some("Close window"))
        };
        first
            .and_then(|name| candidates().find(|(_, n)| n.label() == Some(name)))
            .or_else(|| candidates().next())
            .map(|(id, _)| id)
    });
    if let Some(id) = first {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// Names the window's root accessibility node (a screen reader's "frame")
/// after the window title. egui leaves it unnamed, so Orca said "frame" and
/// Where Am I read nothing.
pub fn name_window(ctx: &egui::Context, title: &str) {
    ctx.accesskit_node_builder(egui::accesskit_root_id(), |node| node.set_label(title));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::hosted::{HostedPanels, ShellHost};
    use crate::mock::MockData;
    use crate::panels::{self, PanelContext, PanelKind};
    use crate::shell::Shell;
    use crate::theme::Theme;
    use egui::accesskit::TreeUpdate;

    /// One frame of `draw` with AccessKit on; the tree it produced.
    fn frame(ctx: &egui::Context, draw: impl FnMut(&mut egui::Ui)) -> TreeUpdate {
        frame_with(ctx, Vec::new(), draw)
    }

    fn frame_with(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        mut draw: impl FnMut(&mut egui::Ui),
    ) -> TreeUpdate {
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 1000.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui));
        output.textures_delta.clear();
        output
            .platform_output
            .accesskit_update
            .expect("AccessKit is on")
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::theme::fonts());
        ctx.enable_accesskit();
        ctx
    }

    /// Draws one panel.
    type Draw<'a> = dyn Fn(&mut egui::Ui, &mut PanelContext<'_>) + 'a;

    /// The shell's panels with its stand-in data, as the window draws them
    /// without a database.
    struct Harness {
        shell: Shell,
        hosted: HostedPanels,
        data: MockData,
        palette: crate::theme::Palette,
        selected: Option<usize>,
        locks: crate::hosted::TimedLocks,
        ctx: egui::Context,
    }

    impl Harness {
        fn new() -> Self {
            let config = Config::schema_defaults();
            Harness {
                shell: Shell::new(config.clone(), false),
                hosted: HostedPanels::new(&config, None, false),
                data: MockData::new(),
                palette: Theme::Flat.palette(),
                selected: Some(0),
                locks: crate::hosted::TimedLocks::new(),
                ctx: context(),
            }
        }

        /// One frame of `draw` with `events`, ending as the window's frame
        /// does; the AccessKit tree it produced.
        fn frame(&mut self, events: Vec<egui::Event>, draw: &Draw) -> TreeUpdate {
            let ctx = self.ctx.clone();
            frame_with(&ctx, events, |ui| {
                let mut cx = PanelContext {
                    data: &self.data,
                    palette: &self.palette,
                    time: 0.0,
                    selected: &mut self.selected,
                    hosted: &mut self.hosted,
                    host: ShellHost {
                        shell: &mut self.shell,
                        services: None,
                        writes: Vec::new(),
                        servers: Vec::new(),
                        timed_locks: &mut self.locks,
                        now: chrono::Utc::now(),
                        help: None,
                        server_downloads: Vec::new(),
                        server_configs: Vec::new(),
                        sheets: None,
                    },
                    rebuild_layout: false,
                    release_outline: None,
                };
                egui::CentralPanel::default().show(ui, |ui| draw(ui, &mut cx));
                caspar_common::accessible::name_from_neighbours(ui.ctx());
            })
        }
    }

    /// Draws `what` (a panel, the rundown or Simple Mode) and audits it.
    fn audit_panel(
        what: &str,
        draw: impl Fn(&mut egui::Ui, &mut PanelContext<'_>),
    ) -> Vec<Unnamed> {
        let mut h = Harness::new();
        // Two frames: some panels lay out on the first.
        h.frame(Vec::new(), &draw);
        let tree = h.frame(Vec::new(), &draw);
        let mut found = audit(&tree);
        for f in &mut found {
            f.path.insert(0, what.to_owned());
        }
        found
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// The focused node's role and name.
    fn focused(tree: &TreeUpdate) -> Option<(Role, String)> {
        let node = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)?
            .1
            .clone();
        let name = node.label().or(node.value()).unwrap_or_default().to_owned();
        Some((node.role(), name))
    }

    /// The Tab order of each panel, as a screen reader announces it: run
    /// with `--ignored --nocapture` to refresh docs/accessibility.md.
    #[test]
    #[ignore = "prints the Tab orders for docs/accessibility.md"]
    fn print_tab_orders() {
        let mut panels: Vec<(String, Box<Draw>)> = PanelKind::ALL
            .into_iter()
            .map(|kind| {
                let draw: Box<Draw> = Box::new(move |ui, cx| panels::draw(kind, ui, cx));
                (kind.id().to_owned(), draw)
            })
            .collect();
        panels.push((
            "Rundown".into(),
            Box::new(|ui, cx| panels::rundown(ui, cx, false)),
        ));
        panels.push(("SimpleMode".into(), Box::new(panels::simple_mode)));
        for (name, draw) in &panels {
            let mut h = Harness::new();
            h.hosted.rundown.model = crate::rundown_vm::CoreRundownVm::demo();
            h.frame(Vec::new(), draw);
            h.frame(Vec::new(), draw);
            let mut stops: Vec<String> = Vec::new();
            for _ in 0..60 {
                h.frame(vec![key(egui::Key::Tab, egui::Modifiers::NONE)], draw);
                // A frame for widgets that pass focus on (Qt::NoFocus ones).
                h.frame(Vec::new(), draw);
                let tree = h.frame(Vec::new(), draw);
                let Some((role, label)) = focused(&tree) else {
                    break;
                };
                let stop = format!("{role:?} \"{}\"", label.replace('\n', " "));
                if stops.first() == Some(&stop) {
                    break;
                }
                stops.push(stop);
            }
            println!("{name}: {}", stops.join(" → "));
        }
    }

    /// Tab passes the rundown in one stop, as one QTreeWidget, and the arrow
    /// keys move the selection while it has focus.
    #[test]
    fn the_rundown_is_one_tab_stop_driven_by_the_arrows() {
        let mut h = Harness::new();
        h.hosted.rundown.model = crate::rundown_vm::CoreRundownVm::demo();
        let draw = |ui: &mut egui::Ui, cx: &mut PanelContext<'_>| panels::rundown(ui, cx, false);
        h.frame(Vec::new(), &draw);
        let mut stops = Vec::new();
        let mut tree = h.frame(Vec::new(), &draw);
        for _ in 0..20 {
            tree = h.frame(vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &draw);
            let Some(stop) = focused(&tree) else { continue };
            if stop.0 == Role::Tree {
                break;
            }
            stops.push(stop);
        }
        assert_eq!(
            focused(&tree),
            Some((Role::Tree, "Rundown".to_owned())),
            "Tab never reached the rundown; stops: {stops:?}"
        );
        assert!(
            tree.nodes.iter().all(|(_, n)| n.role() != Role::TreeItem
                || !n.supports_action(egui::accesskit::Action::Focus)),
            "rows are not Tab stops"
        );
        let selected = |tree: &TreeUpdate| {
            tree.nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::TreeItem && n.is_selected() == Some(true))
                .filter_map(|(_, n)| n.label().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        // A frame passes before the next key (egui locks the arrows to a
        // widget from its second frame with focus).
        let tree = h.frame(Vec::new(), &draw);
        let before = selected(&tree);
        h.frame(
            vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            &draw,
        );
        let after = h.frame(Vec::new(), &draw);
        assert_eq!(
            focused(&after).map(|f| f.0),
            Some(Role::Tree),
            "the arrow kept focus on the tree"
        );
        assert_ne!(selected(&after), before, "Down moved the selection");
        assert_eq!(selected(&after).len(), 1);
        // The tree points at the row the arrow moved to, so a screen reader
        // reads that row (item 357: Orca said only "Rundown tree").
        let tree_node = &after
            .nodes
            .iter()
            .find(|(id, _)| *id == after.focus)
            .unwrap()
            .1;
        let active = tree_node
            .active_descendant()
            .expect("the tree has the current row as its active descendant");
        let row = after
            .nodes
            .iter()
            .find(|(id, _)| *id == active)
            .and_then(|(_, n)| n.label().map(str::to_owned));
        assert_eq!(row.map(|r| vec![r]), Some(selected(&after)));
        // One more Tab leaves the rundown.
        let out = h.frame(vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &draw);
        assert_ne!(focused(&out).map(|f| f.0), Some(Role::Tree));
        assert_ne!(focused(&out).map(|f| f.0), Some(Role::TreeItem));
    }

    /// The window's root node carries the window title, which Orca reads
    /// as the frame's name (item 357).
    #[test]
    fn the_window_is_named_after_its_title() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let tree = frame(&ctx, |ui| {
            super::name_window(ui.ctx(), "CasparCG Client v2.3.1 build 322 - show.xml");
        });
        let root = egui::accesskit_root_id().accesskit_id();
        let node = &tree.nodes.iter().find(|(id, _)| *id == root).unwrap().1;
        assert_eq!(node.role(), Role::Window);
        assert_eq!(
            node.label(),
            Some("CasparCG Client v2.3.1 build 322 - show.xml")
        );
    }

    /// A modal egui window reads as a named dialog and takes the focus
    /// from the main window behind it, on the control asked for (item 357:
    /// Settings opened with the focus left on the menu bar).
    #[test]
    fn a_modal_dialog_is_named_and_takes_the_focus() {
        let ctx = context();
        let draw = |ui: &mut egui::Ui| {
            let behind = ui.button("Behind");
            behind.request_focus();
            let shown = egui::Window::new("Settings").show(ui.ctx(), |ui| {
                let _ = ui.button("Reset");
                let _ = ui.button("Search settings");
            });
            super::modal_dialog(
                ui.ctx(),
                &shown.unwrap().response,
                "Settings",
                Some("Search settings"),
            );
        };
        // The first frame only fills egui's widget list.
        frame(&ctx, draw);
        let draw_free = |ui: &mut egui::Ui| {
            let _ = ui.button("Behind");
            let shown = egui::Window::new("Settings").show(ui.ctx(), |ui| {
                let _ = ui.button("Reset");
                let _ = ui.button("Search settings");
            });
            super::modal_dialog(
                ui.ctx(),
                &shown.unwrap().response,
                "Settings",
                Some("Search settings"),
            );
        };
        frame(&ctx, draw_free);
        let tree = frame(&ctx, draw_free);
        let dialog = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Dialog)
            .expect("the window is a dialog");
        assert_eq!(dialog.1.label(), Some("Settings"));
        assert!(dialog.1.is_modal());
        assert_eq!(
            focused(&tree),
            Some((Role::Button, "Search settings".to_owned())),
            "the focus went to the control asked for"
        );
    }

    fn report(found: &[Unnamed]) -> String {
        found
            .iter()
            .map(|f| {
                format!(
                    "  {:?} {:?} in {} at {:?}",
                    f.role,
                    f.label,
                    f.path.join(" > "),
                    f.bounds
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn audit_finds_an_unnamed_glyph_button_and_passes_a_named_one() {
        let ctx = context();
        let tree = frame(&ctx, |ui| {
            let _ = ui.button("⏵").clicked();
            let _ = ui.button("Play").clicked();
        });
        let found = audit(&tree);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].label.as_deref(), Some("⏵"));
    }

    #[test]
    fn labelled_by_counts_as_a_name() {
        let ctx = context();
        let mut text = String::new();
        let tree = frame(&ctx, |ui| {
            let label = ui.label("Filter");
            ui.text_edit_singleline(&mut text).labelled_by(label.id);
        });
        assert_eq!(audit(&tree), vec![]);
    }

    // difference: ui/item-120
    /// Every panel the layout can place, the rundown and Simple Mode: no
    /// control without a name.
    #[test]
    fn every_panel_names_its_controls() {
        let mut found = Vec::new();
        for kind in PanelKind::ALL {
            found.extend(audit_panel(kind.id(), |ui, cx| panels::draw(kind, ui, cx)));
        }
        found.extend(audit_panel("Rundown", |ui, cx| {
            panels::rundown(ui, cx, false)
        }));
        found.extend(audit_panel("SimpleMode", panels::simple_mode));
        assert!(
            found.is_empty(),
            "{} unnamed controls:\n{}",
            found.len(),
            report(&found)
        );
    }

    /// The B1-B9 indicators are labels with their state, as the original's
    /// QLabels were, not buttons that do nothing: banks are assigned with the
    /// bank hotkeys (Ctrl+1..9).
    #[test]
    fn trigger_bank_indicators_read_as_status() {
        let draw = |ui: &mut egui::Ui, cx: &mut PanelContext<'_>| {
            panels::draw(PanelKind::TriggerBanks, ui, cx)
        };
        let mut h = Harness::new();
        h.frame(Vec::new(), &draw);
        let tree = h.frame(Vec::new(), &draw);
        let named = |role: Role, prefix: &str| {
            tree.nodes
                .iter()
                .filter(|(_, n)| {
                    n.role() == role && n.label().is_some_and(|l| l.starts_with(prefix))
                })
                .count()
        };
        assert_eq!(named(Role::Label, "Bank "), 9, "one label per bank");
        assert_eq!(named(Role::Button, "B"), 0, "no inert buttons");
        assert!(tree.nodes.iter().all(|(_, n)| n.role() != Role::Label
            || !n.label().is_some_and(|l| l.starts_with("Bank 1"))
            || n.label() == Some("Bank 1: empty")
            || n.label() == Some("Bank 1: assigned")));
    }

    // difference: ui/item-120
    /// Ctrl+F6 walks the panels in layout order and wraps; Ctrl+Shift+F6
    /// goes back; focus lands on the panel's region marker.
    #[test]
    fn ctrl_f6_cycles_the_panels() {
        let ctx = context();
        let mut focus = PanelFocus::default();
        let names: Vec<String> = ["Library", "Rundown", "Inspector"].map(String::from).into();
        let draw_with = |ctx: &egui::Context, focus: &mut PanelFocus, events| {
            frame_with(ctx, events, |ui| {
                for name in &names {
                    ui.push_id(name, |ui| {
                        focus.region(ui, name);
                        let _ = ui.button(format!("{name} button")).clicked();
                    });
                }
            });
            ctx.memory(|m| m.focused())
        };
        let draw = |ctx: &egui::Context, focus: &mut PanelFocus| draw_with(ctx, focus, Vec::new());
        draw(&ctx, &mut focus);
        let mut visited = Vec::new();
        for step in [
            Step::Next,
            Step::Next,
            Step::Next,
            Step::Next,
            Step::Previous,
        ] {
            let focused = ctx.memory(|m| m.focused()).is_some();
            focus.step(&names, step, focused);
            draw(&ctx, &mut focus);
            let got = draw(&ctx, &mut focus);
            // Tab moves on into the panel and is not pulled back.
            let _ = draw(&ctx, &mut focus);
            let name = names
                .iter()
                .find(|n| Some(region_id(n)) == got)
                .expect("focus is on a region marker");
            visited.push(name.as_str());
        }
        assert_eq!(
            visited,
            ["Library", "Rundown", "Inspector", "Library", "Inspector"]
        );

        // From a marker, Tab lands on that panel's first control and stays.
        focus.step(&names, Step::Previous, true);
        draw(&ctx, &mut focus);
        assert_eq!(draw(&ctx, &mut focus), Some(region_id("Rundown")));
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        draw_with(&ctx, &mut focus, vec![tab]);
        let on = draw(&ctx, &mut focus);
        assert!(on.is_some() && on != Some(region_id("Rundown")));
        assert_eq!(
            draw(&ctx, &mut focus),
            on,
            "the marker does not pull focus back"
        );
        let tree = frame(&ctx, |ui| {
            for name in &names {
                ui.push_id(name, |ui| {
                    focus.region(ui, name);
                    let _ = ui.button(format!("{name} button")).clicked();
                });
            }
        });
        let focused = tree.focus;
        let label = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == focused)
            .and_then(|(_, n)| n.label().map(str::to_owned));
        assert_eq!(label.as_deref(), Some("Rundown button"));
    }

    #[test]
    fn ctrl_f6_with_nothing_focused_starts_at_an_end() {
        let names: Vec<String> = ["A", "B", "C"].map(String::from).into();
        let mut focus = PanelFocus::default();
        assert_eq!(focus.step(&names, Step::Previous, false), Some("C"));
        assert_eq!(focus.step(&names, Step::Previous, true), Some("B"));
        assert_eq!(focus.step(&names, Step::Next, false), Some("A"));
        assert_eq!(focus.step(&[], Step::Next, true), None);
    }

    /// A dock as the window lays one out: Library left, Rundown right over
    /// Inspector, each panel drawing its region marker.
    struct Tabs<'a>(&'a mut PanelFocus);

    impl egui_dock::TabViewer for Tabs<'_> {
        type Tab = String;
        fn id(&mut self, tab: &mut String) -> egui::Id {
            egui::Id::unique(("a11y-test-tab", tab.as_str()))
        }
        fn title(&mut self, tab: &mut String) -> egui::WidgetText {
            tab.as_str().into()
        }
        fn ui(&mut self, ui: &mut egui::Ui, tab: &mut String) {
            self.0.region(ui, tab);
            let _ = ui.button(format!("{tab} button"));
        }
    }

    #[test]
    fn dock_splitters_are_named_after_the_panels_beside_them() {
        use egui_dock::{DockArea, DockState, NodeIndex};
        let ctx = context();
        let mut dock = DockState::new(vec!["Library".to_owned()]);
        let tree = dock.main_surface_mut();
        let [_, right] = tree.split_right(NodeIndex::root(), 0.3, vec!["Rundown".to_owned()]);
        tree.split_below(right, 0.6, vec!["Inspector".to_owned()]);
        let mut focus = PanelFocus::default();
        let mut draw = |ctx: &egui::Context| {
            frame(ctx, |ui| {
                DockArea::new(&mut dock).show_inside(ui, &mut Tabs(&mut focus));
                name_splitters(ui.ctx());
            })
        };
        draw(&ctx);
        let tree = draw(&ctx);
        let mut splitters: Vec<String> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Splitter && !n.is_hidden())
            .map(|(_, n)| n.label().unwrap_or("(unnamed)").to_owned())
            .collect();
        splitters.sort();
        assert_eq!(
            splitters,
            [
                "Between Library and Rundown",
                "Between Rundown and Inspector"
            ]
        );
        assert!(audit(&tree).is_empty(), "{:?}", audit(&tree));
    }

    #[test]
    fn a_splitter_with_no_panel_beside_it_still_has_a_name() {
        let r = egui::Rect::from_min_size(egui::pos2(100.0, 0.0), egui::vec2(4.0, 300.0));
        assert_eq!(splitter_name(r, &[]), "Panel divider");
        let left = egui::Rect::from_min_size(egui::pos2(0.0, 30.0), egui::vec2(98.0, 0.0));
        assert_eq!(
            splitter_name(r, &[(left, "Clock".to_owned())]),
            "Beside Clock"
        );
    }
}
