//! What the Settings dialog does apart from drawing: the values at open, the
//! one save rule (OK keeps, Cancel puts every setting back), the changed marks,
//! Reset Section, restart notes, search, and the debounced writes.
//!
//! Source: SettingsDialog.cpp (build 315/316 parts) and SettingsDialog.h.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::catalog::{self, Kind, Row, ROWS, SECTIONS};
use crate::dialog_rules;
use crate::host::{
    LayoutRules, PackListing, SettingsBackend, SettingsServices, SCOPE_PANEL, SCOPE_SIMPLE,
};

/// A setting shown on a row: changed marks and Reset Section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Configuration key.
    pub key: String,
    /// Schema.sql's value where it has one, else the built-in default.
    pub def: String,
    /// Section part the row is in.
    pub part: &'static str,
}

/// One search result: "Section › text".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// Section.
    pub section: &'static str,
    /// Part.
    pub part: &'static str,
    /// Row id.
    pub id: String,
    /// Line shown.
    pub line: String,
}

/// Delay before a font size change applies.
pub const FONT_SIZE_DEBOUNCE: Duration = Duration::from_millis(150);
/// Delay before a slider change applies.
pub const SLIDER_DEBOUNCE: Duration = Duration::from_millis(200);

/// Settings as they were when the dialog opened, and what is tagged.
pub struct Session {
    /// Configuration at open.
    pub config_at_open: BTreeMap<String, String>,
    /// Layout rows at open.
    pub layout_at_open: BTreeMap<String, String>,
    /// Relay rows at open.
    pub relay_at_open: BTreeMap<String, String>,
    /// Tagged rows.
    pub tags: Vec<Tag>,
    pending_reset: Vec<(String, String)>,
    section_to_reopen: String,
    pending_font: Option<(i32, Instant)>,
    pending_sliders: BTreeMap<String, String>,
    sliders_due: Option<Instant>,
}

/// Every layout key, as the dialog reads them to tell whether OK changed the
/// layout (`readLayoutKeys`).
pub fn read_layout_keys(
    backend: &dyn SettingsBackend,
    rules: &dyn LayoutRules,
) -> BTreeMap<String, String> {
    let mut keys = rules.keys_for(SCOPE_PANEL);
    keys.extend(rules.keys_for(SCOPE_SIMPLE));
    keys.into_iter()
        .map(|key| {
            let value = backend.config(&key);
            (key, value)
        })
        .collect()
}

impl Session {
    /// Before anything in the dialog can write.
    pub fn open(backend: &dyn SettingsBackend, rules: &dyn LayoutRules) -> Self {
        let fresh = dialog_rules::schema_defaults(&backend.schema_sql());
        let tags = catalog::tagged()
            .into_iter()
            .map(|(key, def, part)| {
                let def = fresh.get(&key).cloned().unwrap_or(def);
                Tag { key, def, part }
            })
            .collect();
        let relay_at_open = catalog::RELAY_KEYS
            .iter()
            .map(|key| (key.to_string(), backend.config(key)))
            .collect();
        Session {
            layout_at_open: read_layout_keys(backend, rules),
            config_at_open: backend.all_config(),
            relay_at_open,
            tags,
            pending_reset: Vec::new(),
            section_to_reopen: String::new(),
            pending_font: None,
            pending_sliders: BTreeMap::new(),
            sliders_due: None,
        }
    }

    /// The tag for a key.
    pub fn tag(&self, key: &str) -> Option<&Tag> {
        self.tags.iter().find(|t| t.key == key)
    }

    /// `Some(default)` when the stored value is not what a new installation has
    /// (`markChangedSettings`): the row is drawn blue with the default in its
    /// tooltip.
    pub fn changed_from_default(&self, backend: &dyn SettingsBackend, key: &str) -> Option<String> {
        let tag = self.tag(key)?;
        let mut stored = backend.config(key);
        if stored.is_empty() {
            stored = tag.def.clone();
        }
        if dialog_rules::same_setting(&stored, &tag.def) {
            None
        } else {
            Some(tag.def.clone())
        }
    }

    /// The tooltip line for a changed row.
    pub fn changed_note(def: &str) -> String {
        format!(
            "Changed from the default ({}).",
            if def.is_empty() { "empty" } else { def }
        )
    }

    /// The settings read only at startup that differ from when the window
    /// opened (`restartNeeded`).
    pub fn restart_needed(&self, backend: &dyn SettingsBackend) -> Vec<String> {
        catalog::RESTART_KEYS
            .iter()
            .filter(|key| {
                backend.config(key) != self.config_at_open.get(**key).cloned().unwrap_or_default()
            })
            .map(|key| key.to_string())
            .collect()
    }

    /// The tagged settings in a section, with their defaults.
    pub fn section_tags(&self, section: &str) -> Vec<(String, String)> {
        let parts = SECTIONS
            .iter()
            .find(|(name, _)| *name == section)
            .map(|(_, parts)| *parts)
            .unwrap_or(&[]);
        self.tags
            .iter()
            .filter(|t| parts.contains(&t.part))
            .map(|t| (t.key.clone(), t.def.clone()))
            .collect()
    }

    /// The question Reset Section asks, or `None` when the section has nothing
    /// to reset (the button is disabled then).
    pub fn reset_question(&self, section: &str) -> Option<String> {
        let count = self.section_tags(section).len();
        (count > 0).then(|| {
            format!(
                "Put the {count} settings in {section} back to how a new installation has them?\n\n\
                 Other changes made in this window are kept. Settings opens again on {section} to show the result."
            )
        })
    }

    /// Reset Section, after Yes: the defaults are written after the OK
    /// handlers have run, so a field saved on OK cannot write its old value over
    /// the default. The caller accepts the dialog.
    pub fn request_reset(&mut self, section: &str) {
        self.pending_reset = self.section_tags(section);
        self.section_to_reopen = section.to_string();
    }

    /// The section Settings opens again on after a reset ("" for none).
    pub fn reopen_section(&self) -> &str {
        &self.section_to_reopen
    }

    /// `applyPendingReset`, called by the main window after OK.
    pub fn apply_pending_reset(
        &mut self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        for (key, value) in self.pending_reset.drain(..) {
            backend.set_config(&key, &value);
        }
        services.appearance_changed();
        let clip = qtcompat::to_double(&backend.config("MeterClipLevel")).unwrap_or(-0.1);
        services.set_meter_clip_db(clip);
        services.fire_unit_settings_changed();
        let font = qtcompat::to_int(&backend.config("FontSize")).unwrap_or(0);
        services.apply_font_size(if font > 0 { font } else { 12 });
        services.hotkeys_changed();
    }

    /// Cancel, Esc or closing the window: every setting back to what it was
    /// when the window opened, and what they drive put back with them.
    pub fn cancel(
        &mut self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        // The relay fields first (their own handler in the original): Test and
        // Check now write what is typed, and a test may have started the poll
        // timer on the tested address.
        let mut restored = false;
        for (key, value) in &self.relay_at_open {
            if backend.config(key) == *value {
                continue;
            }
            backend.set_config(key, value);
            restored = true;
        }
        if restored {
            services.relay_start();
        }

        self.discard_pending();
        let now = backend.all_config();
        let mut keys: Vec<String> = now.keys().cloned().collect();
        for key in self.config_at_open.keys() {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        let mut web = false;
        for key in keys {
            if catalog::kept_on_cancel(&key) {
                continue;
            }
            let before = self.config_at_open.get(&key).cloned().unwrap_or_default();
            if now.get(&key).cloned().unwrap_or_default() == before {
                continue;
            }
            backend.set_config(&key, &before);
            if catalog::restarts_web_server(&key) {
                web = true;
            }
        }

        services.appearance_changed();
        let clip = self
            .config_at_open
            .get("MeterClipLevel")
            .and_then(|v| qtcompat::to_double(v))
            .unwrap_or(-0.1);
        services.set_meter_clip_db(clip);
        services.fire_unit_settings_changed();
        if web {
            services.restart_web_server();
        }
        services.hotkeys_changed();
    }

    /// Whether OK changed any layout key, so the window has to be rebuilt.
    pub fn layout_changed(&self, backend: &dyn SettingsBackend, rules: &dyn LayoutRules) -> bool {
        read_layout_keys(backend, rules) != self.layout_at_open
    }

    // ── Debounced writes ─────────────────────────────────────

    /// The font size spinner: the style sheet and the write wait for the
    /// ticks to stop.
    pub fn font_size_changed(&mut self, size: i32, now: Instant) {
        self.pending_font = Some((size, now + FONT_SIZE_DEBOUNCE));
    }

    /// A channel colour slider: the panels follow at once, the write waits.
    pub fn slider_changed(&mut self, key: &str, value: String, now: Instant) {
        self.pending_sliders.insert(key.to_string(), value);
        self.sliders_due = Some(now + SLIDER_DEBOUNCE);
    }

    /// Whether there are changes not yet written.
    pub fn has_pending(&self) -> bool {
        self.pending_font.is_some() || self.sliders_due.is_some()
    }

    /// Writes whatever is due. Returns true when something was written.
    pub fn tick(
        &mut self,
        now: Instant,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) -> bool {
        let mut wrote = false;
        if let Some((size, due)) = self.pending_font {
            if now >= due {
                self.pending_font = None;
                services.apply_font_size(size);
                backend.set_config("FontSize", &size.to_string());
                wrote = true;
            }
        }
        if let Some(due) = self.sliders_due {
            if now >= due {
                self.write_sliders(backend, services);
                wrote = true;
            }
        }
        wrote
    }

    fn write_sliders(
        &mut self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        self.sliders_due = None;
        for (key, value) in std::mem::take(&mut self.pending_sliders) {
            backend.set_config(&key, &value);
        }
        services.appearance_changed();
    }

    /// OK: what is still waiting is written now (`flushPendingWrites`).
    pub fn flush(
        &mut self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        if let Some((size, _)) = self.pending_font.take() {
            services.apply_font_size(size);
            backend.set_config("FontSize", &size.to_string());
        }
        if self.sliders_due.is_some() {
            self.write_sliders(backend, services);
        }
    }

    /// Cancel: what is still waiting is dropped (`flushPendingWritesDiscard`).
    pub fn discard_pending(&mut self) {
        self.pending_font = None;
        self.pending_sliders.clear();
        self.sliders_due = None;
    }
}

// ── Search ───────────────────────────────────────────────────

/// Ids of rows that are push buttons: search reads labels, check boxes, radio
/// buttons and group titles, not buttons.
const BUTTONS: &[&str] = &[
    "v.add",
    "v.remove",
    "v.import",
    "o.add",
    "o.remove",
    "h.restore",
    "k.preview",
    "h.table",
];

fn shown_text(text: &str) -> String {
    // Tags removed, new lines to spaces, simplified.
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(if c == '\n' { ' ' } else { c }),
            _ => {}
        }
    }
    qtcompat::string::simplified(&plain)
}

fn searchable(row: &Row) -> bool {
    !BUTTONS.contains(&row.id)
}

/// What a row shows in the search list. Spin boxes, combos and text fields are
/// found by the label beside them, which is a row of its own in the original.
fn search_texts(customize_headers: bool) -> Vec<(&'static str, String, String, String)> {
    // (part, id, shown, tooltip)
    let mut out = Vec::new();
    for row in ROWS {
        if !searchable(row) {
            continue;
        }
        let tip = match row.kind {
            Kind::Group => String::new(),
            _ => row.tip.to_string(),
        };
        out.push((row.part, row.id.to_string(), row.label.to_string(), tip));
        // The settings rows that are drawn by hand still get their headers.
        if row.id == "h.table" {
            continue;
        }
    }
    for (name, suffix, _) in catalog::HOTKEYS {
        out.push((
            "Hotkeys",
            format!("Hotkey{suffix}"),
            name.to_string(),
            String::new(),
        ));
    }
    for n in 1..=8 {
        out.push((
            "GPI",
            format!("i.gpi{n}"),
            format!("GPI Input {n}:"),
            String::new(),
        ));
        out.push((
            "GPI",
            format!("i.gpo{n}"),
            format!("GPI Output {n}:"),
            String::new(),
        ));
    }
    for (label, keys) in catalog::header_rows() {
        let individual = label.starts_with("  ");
        if individual && !customize_headers {
            continue;
        }
        out.push(("Look", keys[0].clone(), label, String::new()));
    }
    out
}

/// Every row whose text or tooltip has the words in it, as "Section › text".
/// Empty input gives no results (the section list shows again).
pub fn search(text: &str, customize_headers: bool) -> Vec<SearchHit> {
    let wanted = text.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    let texts = search_texts(customize_headers);
    let mut hits = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (section, parts) in SECTIONS {
        for (part, id, shown, tip) in texts.iter().filter(|t| parts.contains(&t.0)) {
            let mut shown = shown_text(shown);
            if shown.is_empty() {
                continue;
            }
            if !qtcompat::string::contains_case_insensitive(&shown, wanted)
                && !qtcompat::string::contains_case_insensitive(tip, wanted)
            {
                continue;
            }
            if shown.ends_with(':') {
                shown.pop();
            }
            if shown.encode_utf16().count() > 70 {
                let cut: Vec<u16> = shown.encode_utf16().take(67).collect();
                shown = String::from_utf16_lossy(&cut) + "...";
            }
            let line = format!("{section} \u{203A} {shown}");
            if !seen.insert(line.clone()) {
                continue;
            }
            hits.push(SearchHit {
                section,
                part,
                id: id.clone(),
                line,
            });
        }
    }
    hits
}

// ── Relay pack list ──────────────────────────────────────────

/// One row of the pack list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackItem {
    /// Pack name.
    pub name: String,
    /// Text shown.
    pub text: String,
    /// Whether it is ticked.
    pub ticked: bool,
}

/// What the list saves: the ticked names, comma-separated - the same value the
/// field it replaced held, so nothing that reads RelayPacks changed.
pub fn relay_packs_text(items: &[PackItem]) -> String {
    items
        .iter()
        .filter(|i| i.ticked)
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `fillRelayPackList`: rebuild the list from what the source said, keeping
/// whatever was ticked. Returns the new list and the line under it.
///
/// `saved_filter` is `RelayClient::packFilter()`, used when the list has never
/// been shown: without it the first fill showed every saved pack unticked, and
/// OK then saved an empty filter.
pub fn fill_relay_pack_list(
    current: &[PackItem],
    saved_filter: &[String],
    packs: &[PackListing],
    assigned_here: &[String],
    source_assigns: bool,
) -> (Vec<PackItem>, String) {
    let mut ticked: Vec<String> = current
        .iter()
        .filter(|i| i.ticked)
        .map(|i| i.name.clone())
        .collect();
    if current.is_empty() {
        ticked = saved_filter.to_vec();
    }

    let mut items = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for pack in packs {
        let mut detail = String::new();
        if !pack.version.is_empty() {
            detail = format!("  \u{2014}  v{}, {} file(s)", pack.version, pack.files);
        } else if pack.files > 0 {
            detail = format!("  \u{2014}  {} file(s)", pack.files);
        }
        if qtcompat::string::list_contains_case_insensitive(assigned_here, &pack.name) {
            detail.push_str("  \u{b7}  assigned to this machine");
        }
        items.push(PackItem {
            name: pack.name.clone(),
            text: format!("{}{}", pack.name, detail),
            ticked: qtcompat::string::list_contains_case_insensitive(&ticked, &pack.name),
        });
        seen.push(pack.name.to_lowercase());
    }

    // A ticked pack the source no longer lists is shown as such rather than
    // silently dropped: a pack coming next week is a reason to have ticked it.
    for name in &ticked {
        if seen.contains(&name.to_lowercase()) {
            continue;
        }
        items.push(PackItem {
            name: name.clone(),
            text: format!("{name}  \u{2014}  not at the source"),
            ticked: true,
        });
    }

    let line = if source_assigns {
        if assigned_here.is_empty() {
            "The source assigns this machine NO packs. That is what a poll uses, unless the box below is ticked.".to_string()
        } else {
            format!(
                "The source assigns this machine: {}. That is what a poll uses, unless the box below is ticked.",
                assigned_here.join(", ")
            )
        }
    } else {
        "The source does not assign this machine, so the ticked packs are what it takes. Nothing ticked follows every pack."
            .to_string()
    };
    (items, line)
}

/// The list as it is before the source has been asked: names only, all ticked.
pub fn saved_pack_list(saved_filter: &[String]) -> (Vec<PackItem>, String) {
    let packs: Vec<PackListing> = saved_filter
        .iter()
        .map(|name| PackListing {
            name: name.clone(),
            ..Default::default()
        })
        .collect();
    let (items, _) = fill_relay_pack_list(&[], saved_filter, &packs, &[], false);
    let line = if saved_filter.is_empty() {
        "Nothing ticked: this client follows every pack at the source. Press Get packs to choose."
    } else {
        "As saved on this machine. Press Get packs to see what the source has."
    };
    (items, line.to_string())
}

/// The commit question before a master push: at most 25 files are listed.
pub fn push_question(files: &[String], source_label: &str) -> String {
    let shown = files.len().min(25);
    let mut list = files[..shown].join("\n");
    if files.len() > shown {
        list.push_str(&format!("\n... and {} more", files.len() - shown));
    }
    format!(
        "{} file(s) will be committed to {}:\n\n{}\n\nCommit message:",
        files.len(),
        source_label,
        list
    )
}

// ── Sheets ───────────────────────────────────────────────────

/// The Clear cache button's text, and whether it is enabled.
pub fn sheet_cache_button(count: i32, bytes: i64) -> (String, bool) {
    if count == 0 {
        return ("Clear cache  (empty)".to_string(), false);
    }
    let size = if bytes >= 1024 * 1024 {
        format!(
            "{} MB",
            qtcompat::fmt_f(bytes as f64 / (1024.0 * 1024.0), 1)
        )
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    };
    (
        format!(
            "Clear cache  ({} file{}, {})",
            count,
            if count == 1 { "" } else { "s" },
            size
        ),
        true,
    )
}

/// The Live Run Sheet check box's tooltip, with the addresses to open it at.
pub fn live_run_sheet_tip(addresses: &[String], port: i32) -> String {
    let at = if addresses.is_empty() {
        format!("http://<this machine>:{port}/runsheet")
    } else {
        addresses
            .iter()
            .map(|a| format!("http://{a}:{port}/runsheet"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "Every open rundown, with what is on air and countdowns to the end of each playing clip, as a page for any phone or laptop on the network. Read-only, and open to anyone on the network.\n\nOpen it at:\n{at}"
    )
}

/// The Web server combo: (shown, stored), and the index of what is stored.
pub fn web_server_choices(addresses: &[String], current: &str) -> (Vec<(String, String)>, usize) {
    let mut items = vec![
        ("Every network".to_string(), String::new()),
        (
            "This machine only (127.0.0.1)".to_string(),
            "127.0.0.1".to_string(),
        ),
    ];
    for address in addresses {
        items.push((address.clone(), address.clone()));
    }
    let current = current.trim();
    let index = match items.iter().position(|(_, data)| data == current) {
        Some(i) => i,
        None => {
            items.push((
                format!("{current} (not on this machine now)"),
                current.to_string(),
            ));
            items.len() - 1
        }
    };
    (items, index)
}

/// The time zone combos: specials first, then every zone sorted, each with its
/// offset now.
pub fn time_zone_choices(
    specials: &[&str],
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<(String, String)> {
    use chrono::Offset;
    let mut items: Vec<(String, String)> = specials
        .iter()
        .map(|s| (s.to_string(), s.to_string()))
        .collect();
    let mut zones: Vec<&chrono_tz::Tz> = chrono_tz::TZ_VARIANTS.iter().collect();
    zones.sort_by_key(|tz| tz.name());
    for tz in zones {
        let offset = now.with_timezone(tz).offset().fix().local_minus_utc();
        items.push((
            format!("{} ({})", tz.name(), dialog_rules::gmt_offset_text(offset)),
            tz.name().to_string(),
        ));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: panel-settings/settings-rows-data
    #[test]
    fn search_finds_rows_by_text_and_tooltip() {
        let hits = search("thumbnail", false);
        let lines: Vec<&str> = hits.iter().map(|h| h.line.as_str()).collect();
        assert!(lines.contains(&"General \u{203A} Show thumbnail tooltip"));
        assert!(lines.contains(&"General \u{203A} Store thumbnails in database"));
        assert!(lines.contains(&"General \u{203A} Delete thumbnails"));
        // By tooltip: Legacy preview mentions "thumbnail".
        assert!(lines
            .contains(&"Preview \u{203A} Legacy preview: server thumbnails only, nothing opened"));
        assert!(search("   ", false).is_empty());
    }

    #[test]
    fn search_shortens_long_lines_and_drops_duplicates() {
        let hits = search("Getting templates", false);
        assert_eq!(hits.len(), 1);
        let shown = hits[0].line.trim_start_matches("Sharing \u{203A} ");
        assert!(shown.ends_with("..."));
        assert_eq!(shown.encode_utf16().count(), 70);
        assert!(!shown.contains('<'));
        // "UDP Port:" appears twice on the OSC tab, once in the list.
        let udp: Vec<_> = search("UDP Port", false)
            .into_iter()
            .filter(|h| h.line == "Control \u{203A} UDP Port")
            .collect();
        assert_eq!(udp.len(), 1);
    }

    #[test]
    fn search_skips_hidden_header_rows() {
        assert!(search("Trigger Banks:", false)
            .iter()
            .all(|h| h.section != "Look"));
        assert!(search("Trigger Banks:", true)
            .iter()
            .any(|h| h.section == "Look"));
    }

    #[test]
    fn pack_list_keeps_ticks_and_absent_packs() {
        let (saved, line) = saved_pack_list(&["Sport".to_string(), "News".to_string()]);
        assert!(saved.iter().all(|i| i.ticked));
        assert_eq!(
            line,
            "As saved on this machine. Press Get packs to see what the source has."
        );
        assert_eq!(relay_packs_text(&saved), "Sport, News");

        let packs = vec![
            PackListing {
                name: "sport".into(),
                version: "3".into(),
                files: 12,
            },
            PackListing {
                name: "Weather".into(),
                version: String::new(),
                files: 4,
            },
            PackListing {
                name: "Empty".into(),
                version: String::new(),
                files: 0,
            },
        ];
        let (items, line) = fill_relay_pack_list(&saved, &[], &packs, &["Weather".into()], true);
        assert_eq!(items[0].text, "sport  \u{2014}  v3, 12 file(s)");
        assert!(items[0].ticked);
        assert_eq!(
            items[1].text,
            "Weather  \u{2014}  4 file(s)  \u{b7}  assigned to this machine"
        );
        assert!(!items[1].ticked);
        assert_eq!(items[2].text, "Empty");
        assert_eq!(items[3].text, "News  \u{2014}  not at the source");
        assert!(items[3].ticked);
        assert_eq!(line, "The source assigns this machine: Weather. That is what a poll uses, unless the box below is ticked.");

        let (_, none) = fill_relay_pack_list(&items, &[], &packs, &[], true);
        assert!(none.starts_with("The source assigns this machine NO packs."));
    }

    #[test]
    fn first_fill_uses_the_saved_filter() {
        let packs = vec![PackListing {
            name: "Sport".into(),
            ..Default::default()
        }];
        let (items, _) = fill_relay_pack_list(&[], &["sport".into()], &packs, &[], false);
        assert!(items[0].ticked);
    }

    #[test]
    fn push_question_lists_at_most_25() {
        let files: Vec<String> = (1..=30).map(|n| format!("pack/{n}.html")).collect();
        let q = push_question(&files, "github:o/r");
        assert!(q.starts_with("30 file(s) will be committed to github:o/r:\n\npack/1.html\n"));
        assert!(q.contains("pack/25.html\n... and 5 more\n\nCommit message:"));
        assert!(!q.contains("pack/26.html"));
    }

    #[test]
    fn sheet_cache_button_says_what_is_there() {
        assert_eq!(
            sheet_cache_button(0, 0),
            ("Clear cache  (empty)".into(), false)
        );
        assert_eq!(
            sheet_cache_button(1, 100),
            ("Clear cache  (1 file, 1 KB)".into(), true)
        );
        assert_eq!(
            sheet_cache_button(3, 5000),
            ("Clear cache  (3 files, 4 KB)".into(), true)
        );
        assert_eq!(
            sheet_cache_button(2, 3 * 1024 * 1024 + 512 * 1024),
            ("Clear cache  (2 files, 3.5 MB)".into(), true)
        );
    }

    #[test]
    fn web_server_choices_keep_an_address_not_here() {
        let (items, index) = web_server_choices(&["10.0.0.2".into()], "");
        assert_eq!(index, 0);
        assert_eq!(items.len(), 3);
        let (items, index) = web_server_choices(&["10.0.0.2".into()], "192.168.1.9");
        assert_eq!(items[index].0, "192.168.1.9 (not on this machine now)");
        let (_, index) = web_server_choices(&["10.0.0.2".into()], " 10.0.0.2 ");
        assert_eq!(index, 2);
    }

    #[test]
    fn live_run_sheet_tip_lists_addresses() {
        assert!(live_run_sheet_tip(&[], 3000)
            .ends_with("Open it at:\nhttp://<this machine>:3000/runsheet"));
        assert!(
            live_run_sheet_tip(&["10.0.0.2".into(), "10.0.0.3".into()], 80)
                .ends_with("http://10.0.0.2:80/runsheet\nhttp://10.0.0.3:80/runsheet")
        );
    }

    #[test]
    fn time_zones_list_specials_then_sorted_ids() {
        use chrono::TimeZone;
        let now = chrono::Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        let items = time_zone_choices(&["UTC", "Local"], now);
        assert_eq!(items[0], ("UTC".into(), "UTC".into()));
        assert_eq!(items[1], ("Local".into(), "Local".into()));
        assert!(items.contains(&("Europe/Amsterdam (GMT+1)".into(), "Europe/Amsterdam".into())));
        assert!(items.contains(&("Asia/Kolkata (GMT+5:30)".into(), "Asia/Kolkata".into())));
        let ids: Vec<&String> = items[2..].iter().map(|i| &i.1).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted);
    }
}
