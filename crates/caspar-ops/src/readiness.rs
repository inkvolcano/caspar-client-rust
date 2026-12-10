//! `src/Widgets/ReadinessDialog`: Rundown > Check Before Going Live -
//! everything that would stop the open rundown going to air as meant, in one
//! list, each with Show to select the item it is about:
//!
//! - media and templates that are not there (MissingMediaScanner, the same
//!   check as the row warnings);
//! - servers that are not connected, or not set up here;
//! - items aimed at a locked channel, which will not play;
//! - sheet sources that do not answer - read once each, with no forced read.
//!
//! Run when someone asks for it; nothing is watched in the background. Rules:
//! `caspar_common::readiness_rules`.

use std::collections::BTreeMap;

use caspar_common::readiness_rules::{self as rules, Finding, Item, Kind, Server};

use crate::deps::{CommandKind, Devices, ItemId, MissingMedia, Rundown, Sheets, SheetsProject};

/// A sheet read counts as failed after this long.
pub const SHEET_WAIT_MS: u64 = 20_000;

/// How the list names `kind`.
pub fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Server => "Server",
        Kind::Locked => "Locked channel",
        Kind::Media => "Media",
        Kind::Sheet => "Sheet",
    }
}

/// A sheet read in flight: which items it is for, and what to call it.
#[derive(Debug, Clone, Default)]
struct PendingSheet {
    item_ids: Vec<i32>,
    what: String,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What kind of problem.
    pub what: &'static str,
    /// The item.
    pub item: String,
    /// What is wrong.
    pub why: String,
    /// The finding's item id, -1 for none: Show is enabled when >= 0.
    pub id: i32,
}

#[derive(Debug, Default)]
/// Rundown > Check Before Going Live: servers, locked channels, media and sheets, without the window.
pub struct Readiness {
    /// The rundown's rows, by the id the findings carry.
    rows: Vec<ItemId>,
    items: Vec<Item>,
    /// What the check found.
    pub findings: Vec<Finding>,
    not_checked: String,
    pending: BTreeMap<String, PendingSheet>,
    gone: bool,
}

/// `QMap<QString, ..>` order: UTF-16.
fn sorted_utf16<V>(map: BTreeMap<String, V>) -> Vec<(String, V)> {
    let mut v: Vec<(String, V)> = map.into_iter().collect();
    v.sort_by(|a, b| qtcompat::compare_utf16(&a.0, &b.0));
    v
}

impl Readiness {
    /// A check that has not run.
    pub fn new() -> Self {
        Self::default()
    }

    /// Check (and Check Again). `rundown` is `None` once it has been closed.
    /// Sheet reads are started; their answers come to [`Self::sheet_answered`],
    /// and after [`SHEET_WAIT_MS`] the caller calls [`Self::sheet_timeout`].
    pub fn run_checks(
        &mut self,
        rundown: Option<&dyn Rundown>,
        devices: &dyn Devices,
        missing: &dyn MissingMedia,
        sheets: &mut dyn Sheets,
        stamp_ms: i64,
    ) {
        self.rows.clear();
        self.items.clear();
        self.findings.clear();
        self.pending.clear();
        self.not_checked.clear();
        let Some(rundown) = rundown else {
            self.gone = true;
            return;
        };
        self.gone = false;

        // Every row, groups included all the way down, level by level.
        for item in rundown.breadth_first() {
            let Some(d) = rundown.item(item) else {
                continue;
            };
            self.items.push(Item {
                id: self.rows.len() as i32,
                label: d.label_or_name().to_string(),
                device: d.device_name.clone(),
                channel: d.channel,
                disabled: d.disabled,
            });
            self.rows.push(item);
        }

        // Servers and locked channels.
        self.findings = rules::check(&self.items, |name| {
            let mut server = Server::default();
            let Some(model) = devices.model(name) else {
                return server;
            };
            server.known = true;
            server.connected = devices.is_connected(name);
            for channel in 1..=model.channels.max(8) {
                if devices.is_channel_locked(name, channel) {
                    server.locked_channels.insert(channel);
                }
            }
            server
        });

        // Media and templates: the row warnings' own check.
        if missing.is_enabled() {
            for (row, why) in missing.scan(rundown) {
                let id = self
                    .rows
                    .iter()
                    .rposition(|r| *r == row)
                    .map(|i| i as i32)
                    .unwrap_or(-1);
                if id >= 0 && self.items[id as usize].disabled {
                    continue;
                }
                self.findings.push(Finding {
                    kind: Kind::Media,
                    item: id,
                    text: why,
                });
            }
        } else {
            self.not_checked =
                "Media and templates were not checked: the missing-media check is off in Settings."
                    .into();
        }

        self.check_sheets(rundown, sheets, stamp_ms);
    }

    fn check_sheets(&mut self, rundown: &dyn Rundown, sheets: &mut dyn Sheets, stamp_ms: i64) {
        // One read per sheet tab, however many items use it.
        let mut reads: BTreeMap<String, (SheetsProject, String)> = BTreeMap::new();
        let mut waiting: BTreeMap<String, PendingSheet> = BTreeMap::new();
        let mut discovered = false;
        for id in 0..self.rows.len() {
            if self.items[id].disabled {
                continue;
            }
            let Some(d) = rundown.item(self.rows[id]) else {
                continue;
            };
            let Some(t) = d
                .template
                .as_ref()
                .filter(|_| d.kind == CommandKind::Template)
            else {
                continue;
            };
            if t.template_name.is_empty() {
                continue;
            }
            let name = t.template_name.clone();
            let connection = sheets.connection_for(&self.items[id].device, &name);
            if !connection.declared {
                continue;
            }
            if connection.tab.is_empty() {
                self.findings.push(Finding {
                    kind: Kind::Sheet,
                    item: id as i32,
                    text: format!("Its template {name} declares a sheet connection with no tab, so it reads nothing."),
                });
                continue;
            }
            let mut project = sheets.project_for_template(&name);
            if project.is_none() && !discovered {
                sheets.discover();
                discovered = true;
                project = sheets.project_for_template(&name);
            }
            let Some(project) = project else {
                self.findings.push(Finding {
                    kind: Kind::Sheet,
                    item: id as i32,
                    text: format!(
                        "Its template {name} reads a sheet, but no sheet project is found for it."
                    ),
                });
                continue;
            };
            let key = format!("{}|{}", project.spreadsheet_id, connection.tab);
            if !reads.contains_key(&key) {
                waiting.entry(key.clone()).or_default().what =
                    format!("tab {} of {}", connection.tab, project.name);
                reads.insert(key.clone(), (project, connection.tab.clone()));
            }
            waiting.entry(key).or_default().item_ids.push(id as i32);
        }
        for (key, (project, tab)) in sorted_utf16(reads) {
            let request_id = format!("readiness|{stamp_ms}|{key}");
            self.pending.insert(
                request_id.clone(),
                waiting.get(&key).cloned().unwrap_or_default(),
            );
            sheets.fetch_rows(&project, &tab, &request_id);
        }
    }

    /// Whether sheet reads are still out (the caller's 20 s timer runs while so).
    pub fn waiting_for_sheets(&self) -> bool {
        !self.pending.is_empty()
    }

    /// A sheet read answered; `failure` is empty when it worked.
    pub fn sheet_answered(&mut self, request_id: &str, failure: &str) {
        let Some(sheet) = self.pending.remove(request_id) else {
            return;
        };
        if !failure.is_empty() && !sheet.item_ids.is_empty() {
            let count = sheet.item_ids.len();
            self.findings.push(Finding {
                kind: Kind::Sheet,
                item: sheet.item_ids[0],
                text: format!(
                    "The sheet ({}) did not answer: {failure}. {}.",
                    sheet.what,
                    if count == 1 {
                        "1 item reads it".to_string()
                    } else {
                        format!("{count} items read it")
                    }
                ),
            });
        }
    }

    /// The 20 seconds are up: every read still out failed.
    pub fn sheet_timeout(&mut self) {
        let waiting: Vec<String> = self.pending.keys().cloned().collect();
        for id in sorted_utf16(waiting.into_iter().map(|k| (k, ())).collect()) {
            self.sheet_answered(
                &id.0,
                &format!("no answer within {} seconds", SHEET_WAIT_MS / 1000),
            );
        }
    }

    /// The list, one row per finding.
    pub fn rows(&self) -> Vec<Row> {
        self.findings
            .iter()
            .map(|f| Row {
                what: kind_text(f.kind),
                item: usize::try_from(f.item)
                    .ok()
                    .and_then(|i| self.items.get(i))
                    .map(|i| i.label.clone())
                    .unwrap_or_default(),
                why: f.text.clone(),
                id: f.item,
            })
            .collect()
    }

    /// The bold line over the list.
    pub fn summary(&self) -> String {
        let mut text = if self.gone {
            "The rundown is gone.".to_string()
        } else {
            rules::summary(&self.findings)
        };
        if !self.pending.is_empty() {
            let n = self.pending.len();
            text += &format!(
                " Still reading {n} sheet source{}...",
                if n == 1 { "" } else { "s" }
            );
        }
        if !self.not_checked.is_empty() {
            text += "\n";
            text += &self.not_checked;
        }
        text
    }

    /// Green when nothing was found and nothing is still being read.
    pub fn summary_is_ready(&self) -> bool {
        self.findings.is_empty() && self.pending.is_empty()
    }

    /// Show: the row to select for a finding's id, if it is still in the rundown.
    pub fn item_to_show(&self, id: i32, rundown: &dyn Rundown) -> Option<ItemId> {
        let row = *self.rows.get(usize::try_from(id).ok()?)?;
        rundown.item(row).map(|_| row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::{DeviceInfo, ItemData, SheetConnection, TemplateData};
    use crate::mock::{MockDevices, MockRundown};

    struct Missing(bool, Vec<(ItemId, String)>);
    impl MissingMedia for Missing {
        fn is_enabled(&self) -> bool {
            self.0
        }
        fn scan(&self, _: &dyn Rundown) -> Vec<(ItemId, String)> {
            self.1.clone()
        }
    }

    #[derive(Default)]
    struct FakeSheets {
        fetched: Vec<String>,
        discovered: bool,
    }
    impl Sheets for FakeSheets {
        fn connection_for(&self, _device: &str, template: &str) -> SheetConnection {
            match template {
                "SHEET" => SheetConnection {
                    declared: true,
                    tab: "Names".into(),
                },
                "NOTAB" => SheetConnection {
                    declared: true,
                    tab: String::new(),
                },
                _ => SheetConnection::default(),
            }
        }
        fn project_for_template(&mut self, template: &str) -> Option<SheetsProject> {
            (self.discovered && template == "SHEET").then(|| SheetsProject {
                name: "Show".into(),
                spreadsheet_id: "abc".into(),
            })
        }
        fn discover(&mut self) {
            self.discovered = true;
        }
        fn fetch_rows(&mut self, _: &SheetsProject, _: &str, request_id: &str) {
            self.fetched.push(request_id.to_string());
        }
    }

    fn template(label: &str, name: &str, device: &str) -> ItemData {
        ItemData {
            kind: CommandKind::Template,
            label: label.into(),
            device_name: device.into(),
            template: Some(TemplateData {
                template_name: name.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn findings_summary_and_sheets() {
        let mut r = MockRundown::new("/a.xml");
        let a = r.add(
            None,
            ItemData {
                label: "Clip".into(),
                device_name: "Main".into(),
                channel: 2,
                ..Default::default()
            },
        );
        r.add(None, template("Strap 1", "SHEET", "Main"));
        r.add(None, template("Strap 2", "SHEET", "Main"));
        r.add(None, template("Bad", "NOTAB", "Main"));
        r.add(
            None,
            ItemData {
                label: "Off".into(),
                device_name: "Ghost".into(),
                disabled: true,
                ..Default::default()
            },
        );
        r.add(
            None,
            ItemData {
                label: "Far".into(),
                device_name: "Backup".into(),
                ..Default::default()
            },
        );

        let mut devices = MockDevices::default();
        devices.devices.push(DeviceInfo {
            name: "Main".into(),
            channels: 2,
            ..Default::default()
        });
        devices.connected.insert("Main".into());
        devices.locked.insert(("Main".into(), 2));
        let mut sheets = FakeSheets::default();
        let missing = Missing(true, vec![(a, "AMB is not on Main".into())]);

        let mut check = Readiness::new();
        check.run_checks(Some(&r), &devices, &missing, &mut sheets, 42);
        let rows = check.rows();
        assert_eq!(
            rows[0].why,
            "Server 'Backup' is not set up in this client - 1 item uses it."
        );
        assert_eq!(rows[1].what, "Locked channel");
        assert_eq!(
            rows[2],
            Row {
                what: "Media",
                item: "Clip".into(),
                why: "AMB is not on Main".into(),
                id: 0
            }
        );
        assert_eq!(
            rows[3].why,
            "Its template NOTAB declares a sheet connection with no tab, so it reads nothing."
        );
        assert_eq!(sheets.fetched, ["readiness|42|abc|Names"]);
        assert_eq!(check.summary(), "4 things to look at: 1 missing media or template, 1 server, 1 item on a locked channel, 1 sheet source not answering. Still reading 1 sheet source...");
        assert!(!check.summary_is_ready());

        check.sheet_timeout();
        assert!(!check.waiting_for_sheets());
        assert_eq!(
            check.rows().last().unwrap().why,
            "The sheet (tab Names of Show) did not answer: no answer within 20 seconds. 2 items read it."
        );
        assert_eq!(check.item_to_show(0, &r), Some(a));

        let mut fine = MockRundown::new("/b.xml");
        fine.add(
            None,
            ItemData {
                label: "x".into(),
                ..Default::default()
            },
        );
        check.run_checks(
            Some(&fine),
            &devices,
            &Missing(false, vec![]),
            &mut sheets,
            43,
        );
        assert_eq!(
            check.summary(),
            "Ready: nothing found that would stop this rundown.\nMedia and templates were not checked: the missing-media check is off in Settings."
        );
        check.run_checks(None, &devices, &missing, &mut sheets, 44);
        assert_eq!(check.summary(), "The rundown is gone.");
    }
}
