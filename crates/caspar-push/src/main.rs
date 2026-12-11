//! CasparCG Template Push, the egui window.
//!
//! The widgets of `src/Push/PushWindow.cpp` and `AssignmentsDialog.cpp`. Every
//! button calls the method of [`caspar_push::window::PushWindow`] or
//! [`caspar_push::assignments::AssignmentsDialog`] that the original's button was
//! connected to; this file only draws.
#![deny(missing_docs)]
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use caspar_common::os_window::OsWindow;
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use caspar_push::assignments::AssignmentsDialog;
use caspar_push::http::Network;
use caspar_push::job::human_bytes;
use caspar_push::settings;
use caspar_push::window::{colour, PushWindow};
use eframe::egui::{self, Color32, RichText};
use std::sync::Arc;

const TARGETS_TOOLTIP: &str = "Three kinds of address, told apart by how they are written:\n\n\
  10.0.0.5:3000                 a client, token from its Settings -> Templates\n\
  https://host/relay/relay.php  a relay, that relay's UPLOAD token\n\
  github:owner/repo@branch      a private repository, a GitHub token with\n\
                                read and write access to its contents\n\n\
Use a relay or a repository for any client you cannot reach directly. Those\n\
clients pull for themselves, so nothing has to reach in to them.";

fn rgb((r, g, b): colour::Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

struct App {
    window: PushWindow,
    assignments: Option<AssignmentsDialog>,
    /// The "Add machine" input, while it is open.
    machine_name: Option<String>,
}

impl App {
    fn new() -> Self {
        Self {
            window: PushWindow::new(settings::native(), Arc::new(Network::new())),
            assignments: None,
            machine_name: None,
        }
    }

    fn source_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Templates folder:");
            let browse_width = 80.0;
            let edit = caspar_common::text_field::TextField::singleline(&mut self.window.source)
                .hint_text(if cfg!(windows) { r"C:\CasparCG\templates" } else { "/srv/casparcg/templates" })
                .desired_width(ui.available_width() - browse_width);
            let response = ui.add(edit).qt_tooltip(
                "The folder that HOLDS the packs, not a pack itself.\n\
                 Each subfolder is one pack: point this at ...\\templates, not at ...\\templates\\SEVILLE.",
            );
            // editingFinished: Enter, or leaving the field.
            if caspar_common::text_field::editing_finished(&response) {
                self.window.refresh_packs();
            }
            if ui.button("Browse...").clicked() {
                let mut dialog = rfd::FileDialog::new().set_title("Templates folder");
                if !self.window.source.trim().is_empty() {
                    dialog = dialog.set_directory(self.window.source.trim());
                }
                if let Some(chosen) = dialog.pick_folder() {
                    self.window.set_source_chosen(&chosen.to_string_lossy());
                }
            }
        });
    }

    fn packs_box(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size() - egui::vec2(12.0, 12.0);
        ui.group(|ui| {
            ui.vertical(|ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                ui.label(RichText::new("Packs").strong());
                egui::ScrollArea::vertical()
                    .id_salt("packs")
                    .auto_shrink([false, false])
                    .show_qt(ui, |ui| {
                        if let Some(problem) = &self.window.pack_problem {
                            // Say why the list is empty.
                            ui.add_enabled(false, egui::Label::new(problem.as_str()).wrap());
                        }
                        for pack in &mut self.window.packs {
                            ui.checkbox(&mut pack.ticked, pack.name.as_str())
                                .qt_tooltip("Ticked packs are compared.");
                        }
                    });
            });
        });
    }

    fn targets_box(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size() - egui::vec2(12.0, 12.0);
        ui.group(|ui| {
            ui.vertical(|ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                ui.label(RichText::new("Clients").strong())
                    .qt_tooltip(TARGETS_TOOLTIP);
                let height = 20.0;
                let widths = [40.0, 110.0, 200.0];
                ui.horizontal(|ui| {
                    for (title, width) in ["Use", "Name", "Host : Port"].iter().zip(widths) {
                        ui.add_sized([width, height], egui::Label::new(*title));
                    }
                    ui.label("Token");
                });
                let buttons_height = 30.0;
                egui::ScrollArea::vertical()
                    .id_salt("targets")
                    .max_height(ui.available_height() - buttons_height)
                    .auto_shrink([false, false])
                    .show_qt(ui, |ui| {
                        let current = self.window.current_target;
                        let mut clicked = None;
                        for (index, row) in self.window.targets.iter_mut().enumerate() {
                            let selected = current == Some(index);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [widths[0], height],
                                    egui::Checkbox::without_text(&mut row.send),
                                );
                                let name = ui.add_sized(
                                    [widths[1], height],
                                    caspar_common::text_field::TextField::singleline(&mut row.name),
                                );
                                let address = ui
                                    .add_sized(
                                        [widths[2], height],
                                        caspar_common::text_field::TextField::singleline(
                                            &mut row.address,
                                        ),
                                    )
                                    .qt_tooltip(TARGETS_TOOLTIP);
                                let token = ui.add_sized(
                                    [ui.available_width(), height],
                                    caspar_common::text_field::TextField::singleline(
                                        &mut row.token,
                                    )
                                    .background_color(
                                        if selected {
                                            ui.visuals().selection.bg_fill.gamma_multiply(0.3)
                                        } else {
                                            ui.visuals().extreme_bg_color
                                        },
                                    ),
                                );
                                if name.gained_focus()
                                    || address.gained_focus()
                                    || token.gained_focus()
                                {
                                    clicked = Some(index);
                                }
                            });
                        }
                        if clicked.is_some() {
                            self.window.current_target = clicked;
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Add").clicked() {
                        self.window.add_target();
                    }
                    if ui.button("Remove").clicked() {
                        self.window.remove_target();
                    }
                });
            });
        });
    }

    fn review_header(&mut self, ui: &mut egui::Ui) {
        let busy = self.window.busy;
        ui.horizontal(|ui| {
            ui.label("Files");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!busy, egui::Button::new("Push ticked"))
                    .qt_tooltip("Send the ticked files, and only those.")
                    .clicked()
                {
                    self.window.start_push();
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Compare"))
                    .qt_tooltip("Ask each client what it has and list what differs. Writes nothing.")
                    .clicked()
                {
                    self.window.start_compare();
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Assignments..."))
                    .qt_tooltip(
                        "Which machine takes which packs, decided here instead of on every machine.\n\
                         Tick one relay or one repository first. A client pushed to directly has no\n\
                         assignments: it gets what you send it.",
                    )
                    .clicked()
                {
                    self.window.show_assignments();
                }
                if ui
                    .add_enabled(self.window.can_clear(), egui::Button::new("Clear"))
                    .qt_tooltip(
                        "Take ticked \"only there\" files off a RELAY. Clients are never touched:\n\
                         removing a template from a machine that may be on air is not a decision\n\
                         to make from another network.",
                    )
                    .clicked()
                {
                    self.window.remove_extras();
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Identify"))
                    .qt_tooltip("Ask each ticked client who it is, and check the token. Writes nothing.")
                    .clicked()
                {
                    self.window.identify_targets();
                }
                if ui.button("Tick none").clicked() {
                    self.window.tick_none();
                }
                if ui.button("Tick all").clicked() {
                    self.window.tick_all();
                }
            });
        });
    }

    fn file_table(&mut self, ui: &mut egui::Ui) {
        let dim = rgb(colour::DIM);
        let row_height = ui.spacing().interact_size.y;
        let header = ["Send", "Client", "Pack", "File", "State", "Size"];
        let widths = [44.0, 110.0, 110.0, 0.0, 80.0, 70.0];
        let file_width = (ui.available_width() - widths.iter().sum::<f32>() - 40.0).max(120.0);

        ui.horizontal(|ui| {
            for (title, width) in header.iter().zip(widths) {
                let width = if width == 0.0 { file_width } else { width };
                ui.add_sized(
                    [width, row_height],
                    egui::Label::new(RichText::new(*title).strong()),
                );
            }
        });
        ui.separator();

        let window = &mut self.window;
        egui::ScrollArea::vertical()
            .id_salt("files")
            .auto_shrink([false, false])
            .show_rows_qt(ui, row_height, window.rows.len(), |ui, range| {
                for index in range {
                    let job = &window.results[index];
                    let row = &mut window.rows[index];
                    let text = |value: String, colour: Option<Color32>| {
                        let mut rich = RichText::new(value);
                        if let Some(colour) = colour {
                            rich = rich.color(colour);
                        }
                        egui::Label::new(rich).truncate()
                    };
                    let cell = if row.dimmed { Some(dim) } else { None };
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [widths[0], row_height],
                            egui::Checkbox::without_text(&mut row.send),
                        );
                        ui.add_sized([widths[1], row_height], text(job.target.label(), cell));
                        ui.add_sized([widths[2], row_height], text(job.pack.clone(), cell));
                        ui.add_sized(
                            [file_width, row_height],
                            text(job.relative_path.clone(), cell),
                        );
                        let state_colour = row.state_colour.map(rgb).or(cell);
                        ui.add_sized(
                            [widths[4], row_height],
                            text(job.state_text().to_string(), state_colour),
                        );
                        ui.add_sized([widths[5], row_height], text(human_bytes(job.bytes), cell));
                    });
                }
            });
    }

    fn log_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("log")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show_qt(ui, |ui| {
                // logView->setReadOnly(true): selectable and copyable.
                let text = self.window.log_text();
                ui.add_sized(
                    ui.available_size(),
                    caspar_common::text_field::TextField::multiline_read_only(&text)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .code_editor(),
                );
            });
    }

    fn removal_question(&mut self, ctx: &egui::Context) {
        let Some(question) = self.window.removal_question.clone() else {
            return;
        };
        // QMessageBox::question(Yes | No, No).
        use caspar_common::button_box::{MessageSpec, StandardButton};
        let answer =
            caspar_common::dialog::message_box(ctx, egui::Id::unique("removal_question"), || {
                MessageSpec::question(
                    question.title.clone(),
                    question.text.clone(),
                    &[StandardButton::Yes, StandardButton::No],
                    Some(StandardButton::No),
                )
            })
            .map(|a| a.is(StandardButton::Yes));
        if let Some(yes) = answer {
            self.window.answer_removal(yes);
        }
    }

    fn assignments_window(&mut self, ctx: &egui::Context) {
        if let Some((target, packs)) = self.window.assignments_request.take() {
            self.assignments = Some(AssignmentsDialog::new(target, packs, self.window.http()));
        }

        let Some(dialog) = self.assignments.as_mut() else {
            return;
        };
        if dialog.pump() {
            ctx.request_repaint();
        }
        if dialog.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        let mut close = false;
        let mut open = true;
        let window = OsWindow::new(dialog.title.clone())
            .id(egui::Id::unique("assignments"))
            .default_size([760.0, 460.0])
            .modal(true)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "A tick means that machine takes that pack. The * row is what a machine gets\n\
                         when it is not listed here. A machine listed with nothing ticked takes nothing,\n\
                         which is not the same as leaving it off the list entirely.",
                    )
                    .color(Color32::from_rgba_unmultiplied(150, 150, 150, 220)),
                );

                egui::ScrollArea::both().max_height(ui.available_height() - 40.0).auto_shrink([false, false]).show_qt(
                    ui,
                    |ui| {
                        egui::Grid::new("assignment_grid").striped(true).show(ui, |ui| {
                            ui.label(RichText::new("Machine").strong());
                            for pack in &dialog.packs {
                                ui.label(RichText::new(pack.as_str()).strong());
                            }
                            ui.end_row();

                            let current = dialog.current_row;
                            let mut selected = None;
                            for (index, row) in dialog.rows.iter_mut().enumerate() {
                                let mut text = RichText::new(row.text.as_str());
                                if let Some(colour) = row.colour {
                                    text = text.color(rgb(colour));
                                }
                                let mut name = ui.selectable_label(current == Some(index), text);
                                if !row.tooltip.is_empty() {
                                    name = name.qt_tooltip(row.tooltip.as_str());
                                }
                                if name.clicked() {
                                    selected = Some(index);
                                }
                                for tick in &mut row.ticks {
                                    ui.checkbox(tick, "");
                                }
                                ui.end_row();
                            }
                            if selected.is_some() {
                                dialog.current_row = selected;
                            }
                        });
                    },
                );

                ui.horizontal(|ui| {
                    let colour = if dialog.status_bad {
                        rgb(caspar_push::assignments::BAD)
                    } else {
                        Color32::from_rgba_unmultiplied(170, 170, 170, 220)
                    };
                    ui.label(RichText::new(dialog.status.as_str()).color(colour));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                        if ui
                            .add_enabled(dialog.can_save(), egui::Button::new("Save"))
                            .qt_tooltip("Write this back. Nothing is written until you press it.")
                            .clicked()
                        {
                            dialog.save();
                        }
                        if ui
                            .add_enabled(!dialog.busy, egui::Button::new("Reload"))
                            .qt_tooltip("Throw away what is on screen and ask the source again.")
                            .clicked()
                        {
                            dialog.load();
                        }
                        if ui
                            .add_enabled(!dialog.busy, egui::Button::new("Remove"))
                            .qt_tooltip(
                                "Take the selected machine off the list. It then follows the * row, or its own\n\
                                 local setting if there is no * row. It does not stop that machine updating.",
                            )
                            .clicked()
                        {
                            dialog.remove_machine();
                        }
                        if ui
                            .add_enabled(!dialog.busy, egui::Button::new("Add machine..."))
                            .qt_tooltip(
                                "For a machine that has not checked in yet, or one you are setting up before\n\
                                 it exists. The name is its machine name, exactly as Windows reports it.",
                            )
                            .clicked()
                        {
                            self.machine_name = Some(String::new());
                        }
                    });
                });
                assignment_boxes(ui.ctx(), &mut self.machine_name, dialog);
            });
        // A window a modal box blocks takes no close (Qt drops the close
        // event of a blocked window).
        let boxed = self.machine_name.is_some()
            || self
                .assignments
                .as_ref()
                .is_some_and(|d| d.save_question.is_some());
        open &= !(window.close_requested && !boxed);

        if close || !open {
            self.assignments = None;
            self.machine_name = None;
        }
    }
}

/// The boxes the Assignments dialog `exec()`s over itself (QInputDialog
/// "Add machine", the save question), drawn from its window so they block
/// it rather than the main window behind it.
fn assignment_boxes(
    ctx: &egui::Context,
    machine_name: &mut Option<String>,
    dialog: &mut AssignmentsDialog,
) {
    // The machine name, asked as QInputDialog asked it.
    if let Some(name) = machine_name.as_mut() {
        // QInputDialog::getText: Enter is OK, Esc cancels.
        let done = caspar_common::dialog::input_box(
            ctx,
            egui::Id::unique("add_machine"),
            "Add machine",
            "Machine name, exactly as that computer reports it:",
            |ui| {
                ui.add(
                    caspar_common::text_field::TextField::singleline(name)
                        .desired_width(f32::INFINITY),
                )
            },
        );
        match done {
            Some(true) => {
                let typed = name.clone();
                *machine_name = None;
                dialog.add_machine(&typed);
            }
            Some(false) => *machine_name = None,
            None => {}
        }
    }

    if let Some(question) = dialog.save_question.clone() {
        // QMessageBox::question(Yes | No, No).
        use caspar_common::button_box::{MessageSpec, StandardButton};
        let answer =
            caspar_common::dialog::message_box(ctx, egui::Id::unique("save_question"), || {
                MessageSpec::question(
                    question.title.clone(),
                    question.text.clone(),
                    &[StandardButton::Yes, StandardButton::No],
                    Some(StandardButton::No),
                )
            })
            .map(|a| a.is(StandardButton::Yes));
        if let Some(yes) = answer {
            dialog.answer_save(yes);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.window.pump();
        if self.window.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        } else {
            // Identify runs without marking the window busy; keep listening.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        // The Assignments dialog is modal, as dialog.exec() was.
        let modal = self.assignments.is_some();

        egui::Panel::top("source").show(ui, |ui| {
            ui.add_enabled_ui(!modal, |ui| self.source_row(ui));
        });

        // Packs and clients, a third and two thirds, as the splitter's stretch.
        egui::Panel::top("packs_and_clients")
            .exact_size(190.0)
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal, |ui| {
                    ui.horizontal_top(|ui| {
                        let height = ui.available_height();
                        let third = (ui.available_width() - 8.0) / 3.0;
                        ui.allocate_ui(egui::vec2(third, height), |ui| self.packs_box(ui));
                        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                            self.targets_box(ui)
                        });
                    });
                });
            });

        egui::Panel::bottom("log")
            .resizable(true)
            .default_size(170.0)
            .show(ui, |ui| {
                self.log_view(ui);
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_enabled_ui(!modal, |ui| {
                self.review_header(ui);
                self.file_table(ui);
            });
        });

        self.removal_question(&ctx);
        self.assignments_window(&ctx);
    }
}

fn main() -> Result<(), caspar_renderer::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CasparCG Template Push")
            .with_inner_size([1000.0, 700.0]),
        ..Default::default()
    };
    // OpenGL, or wgpu down to a software adapter over Remote Desktop and in VMs.
    let result = caspar_renderer::run("TemplatePush", options, (), |_, ()| Box::new(App::new()));
    if let Err(error) = &result {
        // Template Push has no console on Windows and no log file: say it on
        // screen, or nothing would show why no window appeared.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("CasparCG Template Push")
            .set_description(error.to_string())
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    result
}
