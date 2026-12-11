//! `src/Widgets/PerformancePanelWidget`: CPU and memory of this client, the
//! CasparCG servers on this machine and the whole system, and how much of each
//! Sheets API key's per-minute budget is being spent.
//!
//! Readings come from [`Sampler`] (the `sysinfo` crate) every two seconds while
//! the panel is shown. The original read them on Windows only and showed N/A
//! elsewhere; see PORTING.md's deliberate differences.

use caspar_common::tool_tip::QtToolTip;
use std::collections::BTreeMap;

use egui::{Color32, RichText};

use crate::style::{self, rgba};

/// Readings are taken this often while the panel is shown.
pub const POLL_MS: i64 = 2000;

/// Red from 75 %, yellow from 50 %, green below.
pub fn threshold_colour(percent: f64) -> Color32 {
    if percent >= 75.0 {
        rgba(239, 83, 80, 230)
    } else if percent >= 50.0 {
        rgba(255, 202, 40, 230)
    } else {
        rgba(102, 187, 106, 230)
    }
}

/// `QString("%1%").arg(value, 0, 'f', 1)`.
pub fn percent_text(value: f64) -> String {
    format!("{}%", qtcompat::fmt_f(value, 1))
}

/// One cell: its text and the percentage that colours it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// The text.
    pub text: String,
    /// The percentage behind it.
    pub percent: f64,
}

impl Cell {
    fn blank() -> Self {
        Cell {
            text: "--".into(),
            percent: 0.0,
        }
    }
}

/// The three rows, CPU then memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// The client's CPU and memory.
    pub client: (Cell, Cell),
    /// The servers' CPU and memory.
    pub server: (Cell, Cell),
    /// The machine's CPU and memory.
    pub system: (Cell, Cell),
}

impl Default for Stats {
    fn default() -> Self {
        Stats {
            client: (Cell::blank(), Cell::blank()),
            server: (Cell::blank(), Cell::blank()),
            system: (Cell::blank(), Cell::blank()),
        }
    }
}

/// A process the panel counts as a CasparCG server: its executable name has
/// "casparcg" in it and not "client", and it is not this process.
pub fn is_server_process(executable_name: &str, pid: u32, own_pid: u32) -> bool {
    let name = executable_name.to_lowercase();
    name.contains("casparcg") && !name.contains("client") && pid != own_pid
}

/// One raw reading, as a sampler sees it. CPU figures are percentages of the
/// whole machine (all cores), `None` until a second reading gives a delta.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    /// This process's CPU.
    pub client_cpu: Option<f64>,
    /// This process's memory in bytes.
    pub client_memory: u64,
    /// The machine's CPU.
    pub system_cpu: Option<f64>,
    /// Whole percent of physical memory in use, as Windows' `dwMemoryLoad`.
    pub system_memory_load: u32,
    /// Physical memory in bytes.
    pub total_memory: u64,
    /// Servers found, with CPU where a delta exists yet.
    pub servers: Vec<(Option<f64>, u64)>,
}

/// `updateStats` and `discoverServers`: a reading made into the cells.
pub fn stats_from(reading: &Reading) -> Stats {
    let of_total = |bytes: u64| {
        if bytes > 0 && reading.total_memory > 0 {
            bytes as f64 / reading.total_memory as f64 * 100.0
        } else {
            0.0
        }
    };

    let client_cpu = match reading.client_cpu {
        Some(cpu) => Cell {
            text: percent_text(cpu),
            percent: cpu,
        },
        None => Cell::blank(),
    };
    let client_memory_percent = of_total(reading.client_memory);
    let client_memory = Cell {
        text: percent_text(client_memory_percent),
        percent: client_memory_percent,
    };

    let system_cpu_value = reading.system_cpu.unwrap_or(0.0);
    let system_cpu = Cell {
        text: percent_text(system_cpu_value),
        percent: system_cpu_value,
    };
    let system_memory = Cell {
        text: format!("{}%", reading.system_memory_load),
        percent: reading.system_memory_load as f64,
    };

    let server = if reading.servers.is_empty() {
        (Cell::blank(), Cell::blank())
    } else {
        let has_cpu = reading.servers.iter().any(|(cpu, _)| cpu.is_some());
        let cpu: f64 = reading.servers.iter().filter_map(|(cpu, _)| *cpu).sum();
        let memory: u64 = reading.servers.iter().map(|(_, m)| *m).sum();
        let memory_percent = of_total(memory);
        (
            Cell {
                text: if has_cpu {
                    percent_text(cpu)
                } else {
                    "--".into()
                },
                percent: cpu,
            },
            Cell {
                text: if memory > 0 {
                    percent_text(memory_percent)
                } else {
                    "--".into()
                },
                percent: memory_percent,
            },
        )
    };

    Stats {
        client: (client_cpu, client_memory),
        server,
        system: (system_cpu, system_memory),
    }
}

/// Reads the machine with `sysinfo`. CPU needs two readings: the first only
/// primes the counters, as the original's did.
pub struct Sampler {
    /// `None` where this system cannot be read.
    system: Option<sysinfo::System>,
    own_pid: sysinfo::Pid,
    primed: bool,
    known_servers: Vec<sysinfo::Pid>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    /// A sampler with no readings yet.
    pub fn new() -> Self {
        Sampler {
            system: sysinfo::System::new().ok(),
            own_pid: sysinfo::Pid::from_u32(std::process::id()),
            primed: false,
            known_servers: Vec::new(),
        }
    }

    /// Reads the processes and the machine now.
    pub fn sample(&mut self) -> Reading {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
        let Some(system) = self.system.as_mut() else {
            return Reading::default();
        };
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );

        let cores = system.cpus().len().max(1) as f64;
        let primed = self.primed;
        self.primed = true;

        let total_memory = system.total_memory();
        let used = system.used_memory();
        let load = if total_memory > 0 {
            ((used as f64 / total_memory as f64) * 100.0).round() as u32
        } else {
            0
        };

        let own = system.process(self.own_pid);
        let client_cpu = if primed {
            own.map(|p| p.cpu_usage() as f64 / cores)
        } else {
            None
        };
        let client_memory = own.map(|p| p.memory()).unwrap_or(0);

        let own_pid = self.own_pid.as_u32();
        let mut found = Vec::new();
        let mut servers = Vec::new();
        for (pid, process) in system.processes() {
            let name = process.name().to_string_lossy();
            if is_server_process(&name, pid.as_u32(), own_pid) {
                // A server seen for the first time has no CPU delta yet.
                let cpu = self
                    .known_servers
                    .contains(pid)
                    .then(|| process.cpu_usage() as f64 / cores);
                servers.push((cpu, process.memory()));
                found.push(*pid);
            }
        }
        self.known_servers = found;

        Reading {
            client_cpu,
            client_memory,
            system_cpu: primed.then(|| system.global_cpu_usage() as f64),
            system_memory_load: load,
            total_memory,
            servers,
        }
    }
}

/// `SheetsKeyUsage`: reads of one API key in the last minute.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SheetsKeyUsage {
    /// Digest of the key.
    pub key_id: String,
    /// The project using it.
    pub project: String,
    /// Reads by this client.
    pub client_reads: i32,
    /// Reads by templates.
    pub template_reads: i32,
    /// Reads other applications reported.
    pub external_reads: i32,
}

impl SheetsKeyUsage {
    /// Every read.
    pub fn total(&self) -> i32 {
        self.client_reads + self.template_reads + self.external_reads
    }
}

/// One key's meter.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetsRow {
    /// The project's name.
    pub name: String,
    /// Reads in the last minute.
    pub value: i32,
    /// The reads per minute allowed.
    pub limit: i32,
    /// The text shown.
    pub text: String,
    /// The meter's colour.
    pub colour: Color32,
    /// The tooltip.
    pub tooltip: String,
}

/// The Sheets strain rows: one per key ever seen, kept at zero once quiet so
/// the panel does not jump.
#[derive(Debug, Clone, Default)]
pub struct SheetsStrain {
    rows: BTreeMap<String, SheetsRow>,
    order: Vec<String>,
}

impl SheetsStrain {
    /// Takes the latest usage against `limit`.
    pub fn update(&mut self, usage: &[SheetsKeyUsage], limit: i32) {
        if usage.is_empty() && self.rows.is_empty() {
            return;
        }
        for u in usage {
            let total = u.total();
            let percent = if limit > 0 {
                total as f64 / limit as f64 * 100.0
            } else {
                0.0
            };
            let name = if u.project.is_empty() {
                qtcompat::string::left_utf16(&u.key_id, 10).to_string()
            } else {
                u.project.clone()
            };
            let mut tooltip = if u.project.is_empty() {
                "Sheet API reads in the last minute, for one key".to_string()
            } else {
                format!("Sheet API reads in the last minute \u{2014} {}", u.project)
            };
            tooltip.push_str(&format!(
                "\n{} from this client, {} from templates",
                u.client_reads, u.template_reads
            ));
            if u.external_reads > 0 {
                tooltip.push_str(&format!(
                    "\n{} reported by other applications",
                    u.external_reads
                ));
            }
            if !self.rows.contains_key(&u.key_id) {
                self.order.push(u.key_id.clone());
            }
            self.rows.insert(
                u.key_id.clone(),
                SheetsRow {
                    name,
                    value: total.min(limit),
                    limit,
                    text: format!("{total}/{limit}"),
                    colour: threshold_colour(percent),
                    tooltip,
                },
            );
        }
        for (key, row) in self.rows.iter_mut() {
            if usage.iter().any(|u| &u.key_id == key) {
                continue;
            }
            row.value = 0;
            row.limit = limit;
            row.text = format!("0/{limit}");
            row.colour = threshold_colour(0.0);
        }
    }

    /// Rows in the order their keys were first seen.
    pub fn rows(&self) -> Vec<&SheetsRow> {
        self.order.iter().filter_map(|k| self.rows.get(k)).collect()
    }

    /// Whether any key has been seen.
    pub fn is_visible(&self) -> bool {
        !self.rows.is_empty()
    }
}

/// What the Performance panel asks of the rest of the client.
pub trait PerformanceHost {
    /// The time now, in milliseconds.
    fn now_ms(&self) -> i64;
    /// `SheetDataResolver::quotaUsageByKey`.
    fn sheets_usage(&self) -> Vec<SheetsKeyUsage>;
    /// `SheetDataResolver::quotaLimit`.
    fn sheets_quota_limit(&self) -> i32;
    /// `PanelHelper::setPanelCollapsed("Performance", ...)`.
    fn save_collapsed(&mut self, collapsed: bool);
}

/// The Performance panel. Samples only while it is drawn, as the original
/// polled only while shown.
pub struct PerformancePanel {
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// The CPU and memory rows.
    pub stats: Stats,
    /// The Sheets strain rows.
    pub sheets: SheetsStrain,
    sampler: Option<Sampler>,
    last_poll: Option<i64>,
}

impl PerformancePanel {
    /// A panel with no readings.
    pub fn new(collapsed: bool) -> Self {
        PerformancePanel {
            collapsed,
            stats: Stats::default(),
            sheets: SheetsStrain::default(),
            sampler: None,
            last_poll: None,
        }
    }

    /// Takes a reading now if one is due.
    pub fn poll(&mut self, host: &dyn PerformanceHost) {
        let now = host.now_ms();
        if self.last_poll.is_some_and(|t| now - t < POLL_MS) {
            return;
        }
        self.last_poll = Some(now);
        self.sheets
            .update(&host.sheets_usage(), host.sheets_quota_limit());
        let reading = self.sampler.get_or_insert_with(Sampler::new).sample();
        self.stats = stats_from(&reading);
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn PerformanceHost) {
        self.poll(host);

        style::panel_header(ui, "Performance", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "Performance");
            if ui
                .button(if self.collapsed { "Expand" } else { "Collapse" })
                .clicked()
            {
                self.collapsed = !self.collapsed;
                host.save_collapsed(self.collapsed);
            }
        });
        if self.collapsed {
            return;
        }

        let header = |t: &str| RichText::new(t).size(9.0).color(rgba(120, 120, 120, 180));
        // QGridLayout shares the panel's width out between its three columns
        // (none has a stretch factor), so CPU and MEM sit over the right
        // two thirds rather than packed beside the names.
        let column = ((ui.available_width() - 2.0 * 8.0) / 3.0).max(0.0);
        egui::Grid::new(ui.scope_id().with("performance"))
            .spacing([8.0, 2.0])
            .min_col_width(column)
            .show(ui, |ui| {
                ui.label("");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(header("CPU"))
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(header("MEM"))
                });
                ui.end_row();
                for (name, (cpu, mem)) in [
                    ("Client", &self.stats.client),
                    ("Server", &self.stats.server),
                    ("System", &self.stats.system),
                ] {
                    ui.label(header(name));
                    for cell in [cpu, mem] {
                        let colour = if cell.text == "--" {
                            ui.visuals().text_color()
                        } else {
                            threshold_colour(cell.percent)
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&cell.text).color(colour))
                        });
                    }
                    ui.end_row();
                }
            });

        if self.sheets.is_visible() {
            for row in self.sheets.rows() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_sized(
                        [52.0, 12.0],
                        egui::Label::new(
                            RichText::new(&row.name)
                                .size(10.0)
                                .color(rgba(160, 160, 160, 200)),
                        )
                        .truncate(),
                    );
                    let text_width = 48.0;
                    let fraction = if row.limit > 0 {
                        row.value as f32 / row.limit as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .fill(row.colour)
                            .desired_height(6.0)
                            .desired_width((ui.available_width() - text_width).max(10.0)),
                    );
                    ui.label(RichText::new(&row.text).color(row.colour));
                })
                .response
                .qt_tooltip(&row.tooltip);
            }
        }

        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(POLL_MS as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds() {
        assert_eq!(threshold_colour(74.9), threshold_colour(50.0));
        assert_eq!(threshold_colour(75.0), rgba(239, 83, 80, 230));
        assert_eq!(threshold_colour(49.99), rgba(102, 187, 106, 230));
        assert_eq!(percent_text(12.345), "12.3%");
        assert_eq!(percent_text(0.0), "0.0%");
    }

    #[test]
    fn which_processes_are_servers() {
        assert!(is_server_process("casparcg.exe", 10, 1));
        assert!(is_server_process("CasparCG Server", 10, 1));
        assert!(!is_server_process("casparcg-client.exe", 10, 1));
        assert!(
            !is_server_process("casparcg.exe", 1, 1),
            "never this process"
        );
        assert!(!is_server_process("scanner.exe", 10, 1));
    }

    #[test]
    fn cells_from_a_reading() {
        let first = stats_from(&Reading {
            client_memory: 1024,
            total_memory: 4096,
            system_memory_load: 37,
            ..Default::default()
        });
        assert_eq!(
            first.client.0.text, "--",
            "the first reading only primes CPU"
        );
        assert_eq!(first.client.1.text, "25.0%");
        assert_eq!(first.system.0.text, "0.0%");
        assert_eq!(first.system.1.text, "37%");
        assert_eq!(first.server.0.text, "--");

        let next = stats_from(&Reading {
            client_cpu: Some(3.24),
            system_cpu: Some(80.0),
            total_memory: 1000,
            servers: vec![(None, 100), (Some(20.0), 200)],
            ..Default::default()
        });
        assert_eq!(next.client.0.text, "3.2%");
        assert_eq!(next.server.0.text, "20.0%");
        assert_eq!(next.server.1.text, "30.0%");
        assert_eq!(
            threshold_colour(next.system.0.percent),
            rgba(239, 83, 80, 230)
        );

        let none = stats_from(&Reading {
            total_memory: 1000,
            servers: vec![(None, 0)],
            ..Default::default()
        });
        assert_eq!(
            (none.server.0.text.as_str(), none.server.1.text.as_str()),
            ("--", "--")
        );
    }

    #[test]
    fn sheets_rows_are_kept_once_seen() {
        let mut strain = SheetsStrain::default();
        strain.update(&[], 60);
        assert!(!strain.is_visible(), "hidden until a sheet is touched");

        strain.update(
            &[
                SheetsKeyUsage {
                    key_id: "abcdef0123456789".into(),
                    client_reads: 40,
                    template_reads: 10,
                    external_reads: 2,
                    ..Default::default()
                },
                SheetsKeyUsage {
                    key_id: "k2".into(),
                    project: "Election".into(),
                    client_reads: 1,
                    ..Default::default()
                },
            ],
            60,
        );
        let rows = strain.rows();
        assert_eq!(rows[0].name, "abcdef0123");
        assert_eq!(rows[0].text, "52/60");
        assert_eq!(rows[0].colour, threshold_colour(86.0));
        assert_eq!(rows[0].tooltip, "Sheet API reads in the last minute, for one key\n40 from this client, 10 from templates\n2 reported by other applications");
        assert_eq!(rows[1].tooltip, "Sheet API reads in the last minute \u{2014} Election\n1 from this client, 0 from templates");

        strain.update(
            &[SheetsKeyUsage {
                key_id: "k2".into(),
                project: "Election".into(),
                client_reads: 70,
                ..Default::default()
            }],
            60,
        );
        let rows = strain.rows();
        assert_eq!(
            (rows[0].value, rows[0].text.as_str()),
            (0, "0/60"),
            "a quiet key stays, at zero"
        );
        assert_eq!(
            (rows[1].value, rows[1].text.as_str()),
            (60, "70/60"),
            "the meter stops at the limit, the text does not"
        );
    }

    // difference: panel-status/performance-figures-every-system
    #[test]
    fn the_sampler_reads_this_machine() {
        let mut sampler = Sampler::new();
        let first = sampler.sample();
        assert!(first.client_cpu.is_none() && first.total_memory > 0 && first.client_memory > 0);
        let second = sampler.sample();
        assert!(second.client_cpu.is_some() && second.system_cpu.is_some());
    }
}
