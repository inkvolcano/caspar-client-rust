//! The rundown panel in a window, over a mock model.
//!
//!     cargo run -p caspar-panel-rundown --example rundown

use caspar_panel_rundown::keys::KeyCommand;
use caspar_panel_rundown::menus::{ContextCommand, RundownCommand};
use caspar_panel_rundown::model::*;
use caspar_panel_rundown::{RundownPanel, RundownViewModel};

struct Mock {
    view: RundownView,
    next_id: u64,
}

impl Mock {
    fn tab_mut(&mut self, id: TabId) -> Option<&mut RundownTab> {
        self.view
            .panes
            .iter_mut()
            .flat_map(|p| p.tabs.iter_mut())
            .find(|t| t.id == id)
    }
}

fn item_mut(items: &mut [RundownItem], id: ItemId) -> Option<&mut RundownItem> {
    for item in items {
        if item.id == id {
            return Some(item);
        }
        if let Some(group) = &mut item.group {
            if let Some(found) = item_mut(&mut group.children, id) {
                return Some(found);
            }
        }
    }
    None
}

impl RundownViewModel for Mock {
    fn view(&self) -> &RundownView {
        &self.view
    }

    fn now_seconds(&self) -> i32 {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        (secs % 86_400) as i32
    }

    fn apply(&mut self, action: RundownAction) {
        println!("{action:?}");
        match action {
            RundownAction::Select {
                tab, item, toggle, ..
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    t.current = Some(item);
                    if toggle {
                        if let Some(at) = t.selected.iter().position(|i| *i == item) {
                            t.selected.remove(at);
                        } else {
                            t.selected.push(item);
                        }
                    } else {
                        t.selected = vec![item];
                    }
                }
            }
            RundownAction::Key {
                tab,
                command: KeyCommand::Copy,
                ..
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    let ids: Vec<ItemId> = t.walk().iter().map(|(i, _)| i.id).collect();
                    for i in ids {
                        if let Some(row) = item_mut(&mut t.items, i) {
                            row.active = false;
                        }
                    }
                    // Stands in for Play in this mock: Ctrl+C flashes the row.
                    if let Some(row) = t.current.and_then(|c| item_mut(&mut t.items, c)) {
                        row.active = true;
                        row.play_count += 1;
                    }
                }
            }
            // A mock of the real selection rules (caspar_rundown::mouse):
            // a left press selects (Ctrl toggles), a double click opens or
            // closes a group.
            RundownAction::MousePress {
                tab,
                item: Some(item),
                button: MouseButton::Left,
                ctrl,
                double,
                ..
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    if double {
                        if let Some(group) =
                            item_mut(&mut t.items, item).and_then(|i| i.group.as_mut())
                        {
                            group.expanded = !group.expanded;
                        }
                        return;
                    }
                    t.current = Some(item);
                    if ctrl {
                        if let Some(at) = t.selected.iter().position(|i| *i == item) {
                            t.selected.remove(at);
                        } else {
                            t.selected.push(item);
                        }
                    } else {
                        t.selected = vec![item];
                    }
                }
            }
            RundownAction::SetExpanded {
                tab,
                item,
                expanded,
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    if let Some(group) = item_mut(&mut t.items, item).and_then(|i| i.group.as_mut())
                    {
                        group.expanded = expanded;
                    }
                }
            }
            RundownAction::Key {
                tab,
                command: KeyCommand::ToggleDisable,
                ..
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    for id in t.selected.clone() {
                        if let Some(row) = item_mut(&mut t.items, id) {
                            row.disabled = !row.disabled;
                        }
                    }
                }
            }
            RundownAction::ContextMenu {
                tab,
                command: ContextCommand::Colorize(color),
            } => {
                if let Some(t) = self.tab_mut(tab) {
                    for id in t.selected.clone() {
                        if let Some(row) = item_mut(&mut t.items, id) {
                            row.color = if color.is_empty() {
                                "Transparent".into()
                            } else {
                                color.into()
                            };
                        }
                    }
                }
            }
            RundownAction::ContextMenu {
                tab,
                command: ContextCommand::AddItem(item_type),
            } => {
                self.next_id += 1;
                let id = self.next_id;
                if let Some(t) = self.tab_mut(tab) {
                    t.items.push(RundownItem::new(id, item_type, item_type));
                }
            }
            RundownAction::SelectGatewayExit { tab, item, label } => {
                if let Some(t) = self.tab_mut(tab) {
                    if let Some(gateway) =
                        item_mut(&mut t.items, item).and_then(|r| r.gateway.as_mut())
                    {
                        gateway.selected_exit = label;
                    }
                }
            }
            RundownAction::SetHardOut { tab, hard_out } => {
                if let Some(t) = self.tab_mut(tab) {
                    t.hard_out = hard_out;
                }
            }
            RundownAction::SelectTab { pane, index } => self.view.panes[pane].current = index,
            RundownAction::FocusPane(pane) => self.view.focused_pane = pane,
            RundownAction::Rundown(RundownCommand::CompactView(on)) => {
                let pane = &mut self.view.panes[self.view.focused_pane];
                pane.tabs[pane.current].compact_view = on;
            }
            RundownAction::Rundown(RundownCommand::Lock(on)) => {
                let pane = &mut self.view.panes[self.view.focused_pane];
                pane.tabs[pane.current].locked = on;
            }
            RundownAction::Rundown(RundownCommand::SplitHorizontal) => {
                self.view.split = Some(SplitOrientation::Horizontal);
                self.view.panes.push(Pane {
                    tabs: vec![RundownTab::new(99, "")],
                    current: 0,
                });
            }
            RundownAction::Rundown(RundownCommand::CloseSplit) => {
                self.view.split = None;
                self.view.panes.truncate(1);
                self.view.focused_pane = 0;
            }
            RundownAction::Reveal {
                pane, tab, item, ..
            } => {
                let Some(tab_index) = self.view.panes[pane].tabs.iter().position(|t| t.id == tab)
                else {
                    return;
                };
                self.view.panes[pane].current = tab_index;
                let t = &mut self.view.panes[pane].tabs[tab_index];
                t.current = Some(item);
                t.selected = vec![item];
            }
            _ => {}
        }
    }
}

fn mock() -> Mock {
    let mut movie = RundownItem::new(1, "MOVIE", "clips/Opening titles");
    movie.device = "Server 1".into();
    movie.fps = 25.0;
    movie.color = "rgba(70, 150, 210, 112)".into();
    movie.clip = Some(ClipTiming {
        timecode: "00:01:30:00".into(),
        seek_frames: 0,
        length_frames: 0,
    });
    movie.auto_play = true;
    movie.allow_gpi = true;
    movie.trigger_bank = 2;
    movie.show_in_simple_mode = true;

    let mut playing = RundownItem::new(2, "MOVIE", "Interview");
    playing.device = "Server 1".into();
    playing.channel = 2;
    playing.active = true;
    playing.looping = true;
    playing.playback = Some(Playback {
        time_text: "00:00:42:10".into(),
        progress: 0.4,
        paused: false,
        looping: true,
        length_seconds: 105.0,
        in_text: "00:00:00:00".into(),
        out_text: "00:01:45:00".into(),
        ..Default::default()
    });
    playing.missing_media = Some("Interview is not in the Library of Server 1".into());
    playing.frozen = true;

    let mut lower_third = RundownItem::new(11, "TEMPLATE", "Lower third");
    lower_third.device = "Server 1".into();
    lower_third.videolayer = 20;
    lower_third.duration = 8000;
    lower_third.note = "Name: Jane Doe".into();
    lower_third.clone_group_id = "a".into();
    let mut logo = RundownItem::new(12, "STILL", "Logo");
    logo.device = "Server 1".into();
    logo.delay = 2000;
    logo.duration = 30000;
    logo.disabled = true;
    let mut group = RundownItem::new(10, "GROUP", "Block A");
    group.group = Some(Group {
        expanded: true,
        notes: "Open with applause".into(),
        children: vec![lower_third, logo],
    });

    let mut separator = RundownItem::new(3, "SEPARATOR", "— Break —");
    separator.color = "rgba(150, 25, 25, 160)".into();
    let mut gpo = RundownItem::new(4, "GPIOUTPUT", "Tally");
    gpo.gpi_output_port = Some(1);
    gpo.used = true;

    let mut entrance = RundownItem::new(5, "FOCUSGATEWAY", "Gateway 1");
    entrance.gateway = Some(Gateway {
        badge_color: "rgba(100, 80, 180, 220)".into(),
        gateway_id: "1".into(),
        exits: vec!["Exit A".into(), "Exit B".into(), "Exit C".into()],
        selected_exit: "Exit B".into(),
        ..Gateway::default()
    });
    let mut exit = RundownItem::new(6, "FOCUSGATEWAY", "Gateway 1");
    exit.gateway = Some(Gateway {
        is_exit: true,
        badge_color: "rgba(100, 80, 180, 220)".into(),
        exit_label: "Exit B".into(),
        gateway_id: "1".into(),
        ..Gateway::default()
    });
    let mut shell = RundownItem::new(7, "SHELLCOMMAND", "Shell Command");
    shell.command_line = "backup-show.cmd --now".into();

    let mut tab = RundownTab::new(1, "/shows/evening.xml");
    tab.items = vec![movie, group, playing, entrance, exit, shell, separator, gpo];
    tab.current = Some(ItemId(1));
    tab.selected = vec![ItemId(1)];
    tab.hard_out = "23:30:00".into();
    let mut second = RundownTab::new(2, "New Rundown");
    second.allow_remote_triggering = true;

    Mock {
        view: RundownView {
            panes: vec![Pane {
                tabs: vec![tab, second],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: DisplaySettings::default(),
            recent: vec!["/shows/morning.xml".into()],
            menu: Default::default(),
        },
        next_id: 100,
    }
}

fn main() -> eframe::Result<()> {
    let mut panel = RundownPanel::new(mock());
    eframe::run_ui_native(
        "Rundown",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        move |ui, _frame| {
            install_symbol_font(ui.ctx());
            panel.ui(ui);
        },
    )
}

/// The row texts use symbols (⏳ ⏱ ⧉ ⇥) egui's own fonts lack; the shell
/// supplies a font with them. Here a system DejaVu Sans is used if present.
fn install_symbol_font(ctx: &egui::Context) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else {
            return;
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "dejavu".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("dejavu".into());
        }
        ctx.set_fonts(fonts);
    });
}
