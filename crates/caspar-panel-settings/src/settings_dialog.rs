//! The Settings window (`SettingsDialog`): every section, drawn from
//! [`crate::catalog::ROWS`] where the original used `add*Setting` helpers, and
//! by hand where it built a tab by hand.
//!
//! Most settings are written the moment they change (write-through), as in the
//! original; Cancel puts them all back from [`Session`]. The fields the original
//! saves only on OK (Sheets, Templates, Simple Mode, Panel Sizing, the stream
//! parameters) are held in [`OkFields`] until then.
//!
//! The window that opens it runs the loop `MainWindow::showSettingsDialog`
//! runs: on [`Outcome::Accepted`] it collects its `restart` keys, and when
//! `reopen` is not empty it calls [`Session::apply_pending_reset`] and opens
//! Settings again on that section. [`restart_question`] is the question asked
//! at the end.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_common::mnemonic;
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use std::collections::BTreeMap;
use std::time::Instant;

use crate::host::{DeviceModel, OscOutputModel};
use caspar_common::item_view;
use caspar_common::os_window::OsWindow;
use caspar_common::qt_table::{Header, ItemView};
use caspar_widgets::SpinBox;
use egui::{Color32, RichText, ScrollArea, Ui};

use crate::appearance::ChannelColor;
use crate::catalog::{self, IntRead, Kind, Read, Row, SECTIONS};
use crate::device_dialog::{
    Closed, DeviceDialog, DeviceForm, ImportDeviceDialog, OscOutputDialog, OscOutputForm,
};
use crate::dialog_rules;
use crate::host::{
    GpiPortModel, GpoPortModel, LayoutRules, PanelCatalog, PlayoutType, ServiceEvent,
    SettingsBackend, SettingsServices, SheetsProject, DEFAULT_STATUS_TIMEOUT_MS, SCOPE_PANEL,
    SCOPE_SIMPLE,
};
use crate::layout_editor::{LayoutEditor, LayoutPresetBar};
use crate::modal::{Answer, Buttons, Prompt};
use crate::session::{self, PackItem, SearchHit, Session};
use qtcompat::color::Rgba;

/// The colour of a row whose setting differs from a new installation
/// (`*[settingChanged="true"] { color: rgb(110, 170, 255); }`).
pub const CHANGED_COLOR: Color32 = Color32::from_rgb(110, 170, 255);
const HELP_COLOR: Color32 = Color32::from_rgb(150, 150, 150);
/// The line under a group's title (`addSection`).
const SECTION_LINE_COLOR: Color32 = Color32::from_rgb(70, 115, 195);
/// The family the shell registers Open Sans Bold under (`caspar_ui::theme::BOLD`).
const BOLD_FAMILY: &str = "OpenSans-Bold";

/// `addSection`'s title and line, outside a rows grid: some space first
/// (`space`), the title in bold, and the blue line across the page.
/// `makePage`'s grid columns: column 0 at least 170 px and as wide as its
/// widest label, columns 1-3 sharing the rest (stretch 1 each, 8 px apart).
/// Qt's `qGeomCalc` can give column 1 more when a widget in it asks for more
/// than its share (the Panels page's 211 px); that is not modelled.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowColumns {
    /// Column 1, where combo boxes, spin boxes and sliders sit.
    editor: f32,
    /// Columns 1-2 and the gap between them (`addWidget(w, row, 1, 1, 2)`).
    pair: f32,
    /// Columns 1-3 and the gaps between them (`addWidget(w, row, 1, 1, 3)`).
    span: f32,
}

impl Default for RowColumns {
    fn default() -> Self {
        RowColumns {
            editor: 188.0,
            pair: 384.0,
            span: 580.0,
        }
    }
}

impl RowColumns {
    fn measure(ui: &Ui, rows: &[&'static Row]) -> Self {
        let labelled = |r: &&&'static Row| {
            !matches!(r.kind, Kind::Group | Kind::Check { .. } | Kind::Label)
                && !matches!(r.id, "KeepAwake" | "LiveRunSheet" | "ServerReleaseNotice")
        };
        let label = rows
            .iter()
            .filter(labelled)
            .map(|r| caspar_common::qt_grid::text_width(ui, &SettingsDialog::label_text(r)))
            .fold(170.0, f32::max);
        Self::for_width(ui.available_width(), label)
    }

    fn for_width(width: f32, label: f32) -> Self {
        let gap = 8.0;
        let shares = caspar_common::group_box::shares(width - label - gap, 3, gap);
        RowColumns {
            editor: shares[0],
            pair: shares[0] + gap + shares[1],
            span: shares.iter().sum::<f32>() + gap * 2.0,
        }
    }
}

fn fill_right_id() -> egui::Id {
    egui::Id::unique("settings-group-fill-right")
}

/// From the cursor to the right edge of the group box being drawn
/// ([`SettingsDialog::group`]), or `fallback` outside one.
fn fill_width(ui: &Ui, fallback: f32) -> f32 {
    ui.data(|d| d.get_temp::<f32>(fill_right_id()))
        .map_or(fallback, |right| (right - ui.cursor().left()).max(60.0))
}

/// A hotkey's `QKeySequenceEdit`: a line edit `size` big showing the key
/// from its left edge, or its "Press shortcut" placeholder; a click starts
/// capturing.
fn hotkey_field(ui: &mut Ui, size: egui::Vec2, text: &str, capturing: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    if ui.is_rect_visible(rect) {
        let look = if capturing || response.has_focus() {
            ui.visuals().widgets.active
        } else if response.hovered() {
            ui.visuals().widgets.hovered
        } else {
            ui.visuals().widgets.inactive
        };
        ui.painter().rect(
            rect,
            0.0,
            ui.visuals().extreme_bg_color,
            look.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let (shown, colour) = if text.is_empty() {
            ("Press shortcut", ui.visuals().weak_text_color())
        } else {
            (text, ui.visuals().text_color())
        };
        let galley = ui.painter().layout_no_wrap(
            shown.to_owned(),
            egui::TextStyle::Body.resolve(ui.style()),
            colour,
        );
        let pos = egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, colour);
    }
    response
}

/// The width SettingsDialog.ui gives a Control page's editor (its widgets
/// are placed by absolute geometry, no layout).
fn ui_form_width(id: &str) -> Option<f32> {
    Some(match id {
        "OscMonitorPort" | "OscControlPort" | "OscWebSocketPort" => 113.0,
        "GpiSerialPort" | "GpiBaudRate" => GPI_FIELD_WIDTH,
        "LogLevel" | "StreamPort" => 120.0,
        "StreamQuality" | "NetworkCache" => 81.0,
        "StreamParameters" | "t.try" => 434.0,
        _ => return None,
    })
}

/// SettingsDialog.ui's GPI combo boxes and serial port field.
const GPI_FIELD_WIDTH: f32 = 131.0;
/// SettingsDialog.ui's GPI output pulse length spin boxes.
const GPI_PULSE_WIDTH: f32 = 81.0;

fn group_heading(ui: &mut Ui, title: &str, space: bool) {
    if space {
        ui.add_space(12.0);
    }
    ui.label(
        RichText::new(title)
            .font(bold_font(ui))
            .color(group_title_color(ui)),
    );
    let (rect, _) = ui.allocate_exact_size(egui::vec2(0.0, 7.0), egui::Sense::hover());
    ui.painter().hline(
        rect.left()..=ui.clip_rect().right() - 8.0,
        rect.center().y,
        egui::Stroke::new(1.0, SECTION_LINE_COLOR),
    );
}

/// `addSection`'s title colour, `rgb(200, 200, 200)`, on the dark themes.
/// On Light that grey is unreadable (the original has the same fault), so the
/// theme's strong text colour is used there.
fn group_title_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(200, 200, 200)
    } else {
        ui.visuals().strong_text_color()
    }
}

/// Bold body text: Open Sans Bold where the shell's fonts are loaded, else
/// the body font (tests and the examples run on egui's own fonts).
fn bold_font(ui: &Ui) -> egui::FontId {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let family = egui::FontFamily::Name(BOLD_FAMILY.into());
    if ui.fonts(|f| f.families().contains(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::TextStyle::Body.resolve(ui.style())
    }
}

/// The line under the pages.
pub const INFO_LINE: &str = "* takes effect when the client starts again; OK offers to restart it. Blue: changed from \
                             the default. Server, GPI and OSC output lists save as you change them.";

/// The GPI action combo's items (SettingsDialog.ui), in
/// `Playout::enumConstants()` order.
pub const GPI_ACTIONS: &[&str] = &[
    "Stop",
    "Play",
    "Play Now",
    "Pause / Resume",
    "Load",
    "Next",
    "Update",
    "Invoke",
    "Preview",
    "Clear",
    "Clear Video Layer",
    "Clear Channel",
];
/// GPI edge combo entries.
pub const EDGES: &[&str] = &["Rising Edge", "Falling Edge"];

/// The device list's columns (SettingsDialog.ui), after the hidden id column
/// and the icon column.
pub const DEVICE_COLUMNS: &[&str] = &[
    "Name",
    "Address",
    "Port",
    "Description",
    "Username",
    "Password",
    "Version",
    "Shadow",
    "Channels",
    "Channel Formats",
    "Preview Channel",
    "Locked Channel",
];
/// OSC output table columns.
pub const OSC_OUTPUT_COLUMNS: &[&str] = &["Name", "Address", "Port", "Description"];

/// Every column of the Servers tree (SettingsDialog.ui), the hidden Id and
/// the untitled icon column first.
pub const DEVICE_TABLE_TITLES: [&str; 14] = [
    "Id",
    "",
    "Name",
    "Address",
    "Port",
    "Description",
    "Username",
    "Password",
    "Version",
    "Shadow",
    "Channels",
    "Channel Formats",
    "Preview Channel",
    "Locked Channel",
];
/// Section sizes: `headerDefaultSectionSize` 150, `setColumnWidth(1, 25)`
/// (raised to the 36 px minimum section size), `setColumnWidth(4, 50)`.
pub const DEVICE_TABLE_SIZES: [i32; 14] = [
    150, 25, 150, 150, 50, 150, 150, 150, 150, 150, 150, 150, 150, 150,
];
/// Every column of the OSC outputs tree.
pub const OSC_TABLE_TITLES: [&str; 6] = ["Id", "", "Name", "Address", "Port", "Description"];
/// Its section sizes, as the Servers tree's.
pub const OSC_TABLE_SIZES: [i32; 6] = [150, 25, 150, 150, 50, 150];

/// A server's row as `loadDevice` fills it: the id, no text under the icon,
/// the password as stars, zero channel numbers left empty.
pub fn device_cells(d: &DeviceModel) -> Vec<String> {
    let number = |n: i32| if n > 0 { n.to_string() } else { String::new() };
    vec![
        d.id.to_string(),
        String::new(),
        d.name.clone(),
        d.address.clone(),
        d.port.to_string(),
        d.description.clone(),
        d.username.clone(),
        "*".repeat(d.password.chars().count()),
        d.version.clone(),
        d.shadow.clone(),
        number(d.channels),
        d.channel_formats.clone(),
        number(d.preview_channel),
        number(d.locked_channel),
    ]
}

/// An OSC output's row as `loadOscOutput` fills it.
pub fn osc_cells(o: &OscOutputModel) -> Vec<String> {
    vec![
        o.id.to_string(),
        String::new(),
        o.name.clone(),
        o.address.clone(),
        o.port.to_string(),
        o.description.clone(),
    ]
}

/// What a Settings table's view is kept for: the rows' ids. A server's
/// version or channels stored after a connect change only cells and must not
/// clear the current row (the original reloads only on open, add, edit,
/// remove and import; [`reload`]).
fn table_key(cells: &[Vec<String>]) -> Vec<String> {
    cells
        .iter()
        .map(|c| c.first().cloned().unwrap_or_default())
        .collect()
}

/// `loadDevice` / `loadOscOutput` on the next frame: the rows are read again
/// and nothing is current or selected; the header stays as the user left it.
fn reload(state: &mut Option<(ItemView, Vec<String>)>) {
    if let Some((_, key)) = state {
        *key = vec!["\u{0}reload".to_owned()];
    }
}

/// A Settings list (Servers, OSC outputs) as the C++ QTreeWidget: the hidden
/// Id column, Qt's keys and mouse ([`caspar_common::qt_table`]), a firebrick
/// frame when empty. Returns the row double clicked (the edit dialog opens).
/// Enter only activates (nothing is connected to it) and Esc goes on to the
/// dialog, which closes.
#[allow(clippy::too_many_arguments)]
fn settings_table(
    ui: &mut Ui,
    id: &str,
    state: &mut Option<(ItemView, Vec<String>)>,
    cells: &[Vec<String>],
    titles: &[&str],
    sizes: &[i32],
    size: egui::Vec2,
    empty: bool,
) -> Option<usize> {
    use caspar_common::qt_table_ui::{self as view_ui, TableLook};
    let key = table_key(cells);
    // loadDevice / loadOscOutput clear the tree: a new list is a new view,
    // with the header as the user left it.
    let header = state.as_ref().map(|(v, _)| v.header.clone());
    if state.as_ref().is_none_or(|(_, k)| *k != key) {
        let mut header = header
            .unwrap_or_else(|| Header::new(sizes, caspar_common::qt_table::MINIMUM_SECTION_SIZE));
        // Every load: setColumnHidden(0), setColumnWidth(1, 25) (36, the
        // minimum section size) and setColumnWidth(4, 50); the other columns
        // keep what the user made of them.
        header.set_hidden(0, true);
        header.resize_section(1, 25);
        header.resize_section(4, 50);
        let mut view = ItemView::new(header, cells.len(), 18);
        // Only the icon column and the numbers left out at 0 are never set.
        view.unset_when_empty = if id == "settings-servers" {
            vec![1, 10, 12, 13]
        } else {
            vec![1]
        };
        *state = Some((view, key));
    }
    let (view, _) = state.as_mut().expect("made above");
    let look = TableLook {
        row_height: 18.0,
        header_height: 19.0,
        alternating: false,
        delegate_columns: Vec::new(),
        frame: empty.then_some(egui::Color32::from_rgb(178, 34, 34)),
        name: if id == "settings-servers" {
            "CasparCG Servers"
        } else {
            "OSC Outputs"
        }
        .into(),
    };
    // The tree is a stretch widget in the page's layout: 561 (251) is its
    // height in the 1000 x 740 dialog; a smaller dialog shrinks it so the
    // tool buttons (22 px) under it stay on the page.
    let below = 22.0 + ui.spacing().item_spacing.y;
    let size = egui::vec2(
        size.x.min(ui.available_width()),
        size.y.min((ui.available_height() - below).max(60.0)),
    );
    let text = |r: usize, c: usize| {
        cells
            .get(r)
            .and_then(|row| row.get(c))
            .cloned()
            .unwrap_or_default()
    };
    let out = view_ui::table(
        ui,
        egui::Id::unique(id),
        view,
        titles,
        size,
        &look,
        &text,
        &mut |painter, cell| {
            if cell.column == 1 {
                // setIcon(1, ServerSmall.png): 16 x 16 at the cell's left,
                // after Qt's 3 px decoration margin.
                let icon = egui::Rect::from_min_size(
                    egui::pos2(cell.rect.left() + 3.0, cell.rect.center().y - 8.0),
                    egui::vec2(16.0, 16.0),
                );
                if let Some(texture) = server_small(painter.ctx()) {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    painter.image(texture, icon, uv, egui::Color32::WHITE);
                } else {
                    // No image loaders installed (headless tests): an outline.
                    let colour = egui::Color32::from_gray(170);
                    painter.rect_stroke(
                        icon.shrink(3.0),
                        1.0,
                        egui::Stroke::new(1.0, colour),
                        egui::StrokeKind::Inside,
                    );
                }
                return true;
            }
            false
        },
        &mut |_, _| false,
        &mut |_, _| {},
    );
    out.reply.double_clicked.map(|(row, _)| row)
}

/// The original's `:/Graphics/Images/ServerSmall.png`, copied unchanged from
/// the C++ client's `src/Widgets/Images` (same licence, GPLv3).
const SERVER_SMALL_PNG: &[u8] = include_bytes!("../assets/images/ServerSmall.png");

/// ServerSmall.png as a texture, once the host's image loaders have it.
fn server_small(ctx: &egui::Context) -> Option<egui::TextureId> {
    const URI: &str = "bytes://caspar-panel-settings/ServerSmall.png";
    let loaded = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::unique(URI)))
        .unwrap_or(false);
    if !loaded {
        ctx.include_bytes(URI, SERVER_SMALL_PNG);
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(URI), true));
    }
    match ctx.try_load_texture(
        URI,
        egui::TextureOptions::LINEAR,
        egui::SizeHint::Size {
            width: 16,
            height: 16,
            maintain_aspect_ratio: true,
        },
    ) {
        Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture.id),
        _ => None,
    }
}

/// The question the main window asks after Settings closes with settings that
/// are read only at startup changed.
pub fn restart_question(keys: &[String]) -> String {
    format!(
        "These changes take effect when the client starts again:\n\n{}\n\nRestart it now? Rundowns with unsaved \
         changes are asked about first.",
        keys.join(", ")
    )
}

// ── Reading and writing a row ────────────────────────────────

/// Whether a check box row is ticked for what is stored.
pub fn check_value(stored: &str, on: &str, off: &str, read: Read) -> bool {
    match read {
        Read::IsOn => stored == on,
        Read::UnsetOrOn => stored.is_empty() || stored == on,
        Read::NotOff => stored != off,
    }
}

/// What a spin box row shows for what is stored.
pub fn int_value(stored: &str, min: i32, max: i32, read: IntRead) -> i32 {
    match read {
        IntRead::Strict(def) => match qtcompat::to_int(stored) {
            Some(v) if v >= min && v <= max => v,
            _ => def,
        },
        IntRead::Clamp(def) => {
            if stored.is_empty() {
                def.clamp(min, max)
            } else {
                qtcompat::to_int(stored).unwrap_or(0).clamp(min, max)
            }
        }
    }
}

/// What `addDoubleSetting` shows for what is stored.
pub fn double_value(stored: &str, min: f64, max: f64, default: f64) -> f64 {
    match qtcompat::to_double(stored) {
        Some(v) if v >= min && v <= max => v,
        _ => default,
    }
}

/// The index a combo row shows: the stored value, else the row's default, else
/// the first item.
pub fn combo_index(items: &[(&str, &str)], stored: &str, default: Option<&str>) -> usize {
    items
        .iter()
        .position(|(_, data)| *data == stored)
        .or_else(|| default.and_then(|d| items.iter().position(|(_, data)| *data == d)))
        .unwrap_or(0)
}

/// A colour row's colour.
pub fn color_value(stored: &str, default: Rgba) -> Rgba {
    dialog_rules::parse_hex_color(stored).unwrap_or(default)
}

/// A slider row's position: the stored value times the divisor, or the
/// default position when nothing usable is stored (`loadSlider`).
pub fn slider_position(stored: &str, min: i32, max: i32, default: i32, divisor: f64) -> i32 {
    match qtcompat::to_double(stored) {
        Some(v) => ((v * divisor).round() as i32).clamp(min, max),
        None => default,
    }
}

/// The text beside a slider.
pub fn slider_text(position: i32, divisor: f64) -> String {
    if divisor > 1.0 {
        qtcompat::fmt_f(position as f64 / divisor, 1)
    } else {
        position.to_string()
    }
}

/// What a channel colour slider writes: `QString::number(v / divisor)`.
pub fn slider_stored(position: i32, divisor: f64) -> String {
    qtcompat::fmt_g(position as f64 / divisor)
}

/// `updateGpiDevice`'s `qDebug() <<` line: QDebug puts a space between the
/// pieces and quotes a QString.
pub fn log_gpi_device(backend: &dyn SettingsBackend) {
    let serial_port = backend.config("GpiSerialPort").trim().to_string();
    let baud_rate = qtcompat::to_int(&backend.config("GpiBaudRate")).unwrap_or(0);
    log::debug!("GPO Device changed -- Serial port:  \"{serial_port}\"  Baud rate:  {baud_rate}");
}

/// `updateGpo`'s `qDebug() <<` line, spaced as QDebug spaces it.
pub fn log_gpo(port: GpoPortModel) {
    let (gpo, rising_edge, pulse) = (port.port, port.rising_edge, port.pulse_length_millis);
    log::debug!("GPO  {gpo}  changed -- rising edge:  {rising_edge}  pulse length:  {pulse} ms");
}

/// What a setting drives besides the database, run after it is written
/// (the slots and `applied` callbacks of the original).
pub fn after_write(key: &str, backend: &dyn SettingsBackend, services: &mut dyn SettingsServices) {
    match key {
        "AutoRefreshLibrary" | "RefreshLibraryInterval" => {
            let on = backend.config("AutoRefreshLibrary") == "true";
            let interval = qtcompat::to_int(&backend.config("RefreshLibraryInterval")).unwrap_or(0);
            services.fire_auto_refresh_library(on, interval * 1000);
        }
        "ShowThumbnailTooltip" | "ReverseOscTime" | "MarkUsedItems" | "UseFreezeOnLoad" => {
            services.invalidate_rundown_config();
        }
        "DurationFormat" => services.fire_unit_settings_changed(),
        "DelayType" | "DurationUnit" => {
            services.invalidate_rundown_config();
            services.fire_unit_settings_changed();
        }
        "UndoHistoryLimit" => {
            let limit = qtcompat::to_int(&backend.config(key)).unwrap_or(50);
            services.fire_undo_limit_changed(limit);
        }
        "MeterClipLevel" => {
            let db = qtcompat::to_double(&backend.config(key)).unwrap_or(-0.1);
            services.set_meter_clip_db(db);
        }
        "ReferencePictureSource" => {
            let value = backend.config(key);
            services.set_reference_source(&value);
        }
        "GpiSerialPort" | "GpiBaudRate" => {
            log_gpi_device(backend);
            services.reinitialize_gpi();
        }
        "WebServerAddress" => services.restart_web_server(),
        "CustomizeWidgetHeaders" => services.appearance_changed(),
        _ if key.starts_with("Header") => services.appearance_changed(),
        _ => {
            if let Some(row) = catalog::ROWS.iter().find(|r| r.id == key) {
                if matches!(row.kind, Kind::Color { .. }) {
                    services.appearance_changed();
                }
            }
        }
    }
}

/// The OSC input ports: an empty field writes the default port.
pub fn osc_port_text(key: &str, typed: &str) -> String {
    let typed = typed.trim();
    if !typed.is_empty() {
        return typed.to_string();
    }
    match key {
        "OscMonitorPort" => "6250",
        "OscControlPort" => "3250",
        "OscWebSocketPort" => "4250",
        "StreamPort" => "9250",
        "RepositoryPort" => "8250",
        _ => "",
    }
    .to_string()
}

// ── Fields saved on OK ───────────────────────────────────────

/// The fields the original keeps in widgets and writes in its `accepted`
/// handlers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OkFields {
    /// Text fields, by key.
    pub text: BTreeMap<&'static str, String>,
    /// Number fields, by key.
    pub int: BTreeMap<&'static str, i32>,
    /// Check boxes, by key.
    pub check: BTreeMap<&'static str, bool>,
    /// Relay packs.
    pub relay_packs: Vec<PackItem>,
    /// Relay packs summary line.
    pub relay_packs_line: String,
    /// Update source.
    pub update_source: String,
    /// Panel sizes: (panel, width, height).
    pub panel_sizes: Vec<(String, String, String)>,
}

/// (key, min, max, step, suffix, fallback when the stored number is not above 0).
pub const SHEETS_INTS: &[(&str, i32, i32, i32, &str, i32)] = &[
    ("SheetsQuotaPerMinute", 1, 6000, 1, "", 60),
    ("SheetsHostCachePort", 1, 65535, 1, "", 3000),
    ("SheetsWarmStaleSeconds", 1, 3600, 1, " s", 30),
    ("SheetsWarmSpacingMs", 0, 60000, 100, " ms", 1500),
];

impl OkFields {
    /// Reads the fields from the backend.
    pub fn load(
        backend: &dyn SettingsBackend,
        services: &dyn SettingsServices,
        panels: &dyn PanelCatalog,
    ) -> Self {
        let mut f = OkFields::default();
        let config = |key: &str| backend.config(key);
        for key in [
            "SheetsCacheUrl",
            "SheetsCacheDirectory",
            "SheetsStrainReportUrl",
            "TemplatePushPath",
            "RelayGitHubApi",
            "StreamParameters",
        ] {
            f.text.insert(key, config(key));
        }
        f.text
            .insert("TemplatePushToken", services.template_push_token());
        f.text.insert("RelayUrl", services.relay_url());
        f.text.insert("RelayToken", services.relay_token());
        f.text
            .insert("RelayCheckInUrl", services.relay_check_in_url());
        f.text
            .insert("RelayCheckInToken", services.relay_check_in_token());
        f.text.insert("UpdateToken", services.update_token());
        f.text.insert("RelayPushToken", services.repo_push_token());

        for (key, min, max, _, _, fallback) in SHEETS_INTS {
            let v = qtcompat::to_int(&config(key)).unwrap_or(0);
            f.int.insert(
                key,
                if v > 0 {
                    v.clamp(*min, *max)
                } else {
                    *fallback
                },
            );
        }
        f.int.insert(
            "RelayPollMinutes",
            services.relay_poll_minutes().clamp(1, 1440),
        );
        f.int.insert(
            "RelayFilesPerPoll",
            services.relay_files_per_poll().clamp(1, 5000),
        );
        f.int.insert(
            "RelayCheckInHeartbeat",
            services.relay_heartbeat_minutes().clamp(0, 10080),
        );

        f.check
            .insert("SheetsHostCache", config("SheetsHostCache") == "true");
        f.check
            .insert("SheetsCacheBypass", config("SheetsCacheBypass") == "true");
        f.check
            .insert("TemplatePushEnabled", services.template_push_enabled());
        f.check.insert("RelayEnabled", services.relay_enabled());
        f.check
            .insert("RelayPacksLocal", services.relay_packs_decided_locally());
        f.check.insert("RelayMaster", services.repo_is_master());
        for key in ["SimpleModeShowPlayStop", "SimpleModeShowPreview"] {
            let v = config(key);
            f.check.insert(key, v.is_empty() || v == "true");
        }
        f.check
            .insert("ShowEmptyPanels", config("ShowEmptyPanels") == "true");

        let (items, line) = session::saved_pack_list(&services.relay_pack_filter());
        f.relay_packs = items;
        f.relay_packs_line = line;
        f.update_source = services.update_source();
        f.panel_sizes = panel_sizing(backend, panels);
        f
    }

    fn text(&self, key: &str) -> String {
        self.text
            .get(key)
            .map(|t| t.trim().to_string())
            .unwrap_or_default()
    }

    fn flag(&self, key: &str) -> &'static str {
        if self.check.get(key).copied().unwrap_or(false) {
            "true"
        } else {
            "false"
        }
    }

    fn number(&self, key: &str) -> String {
        self.int.get(key).copied().unwrap_or(0).to_string()
    }

    /// The Templates tab's `accepted` handler.
    pub fn write_templates(
        &self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        backend.set_config("TemplatePushEnabled", self.flag("TemplatePushEnabled"));
        backend.set_config("TemplatePushToken", &self.text("TemplatePushToken"));
        backend.set_config("TemplatePushPath", &self.text("TemplatePushPath"));
        backend.set_config("RelayEnabled", self.flag("RelayEnabled"));
        backend.set_config("RelayUrl", &self.text("RelayUrl"));
        backend.set_config("RelayToken", &self.text("RelayToken"));
        backend.set_config("RelayPollMinutes", &self.number("RelayPollMinutes"));
        backend.set_config("RelayFilesPerPoll", &self.number("RelayFilesPerPoll"));
        backend.set_config("RelayGitHubApi", &self.text("RelayGitHubApi"));
        if !services.update_sources().is_empty() {
            backend.set_config("UpdateSource", &self.update_source);
        }
        backend.set_config("RelayPacks", &session::relay_packs_text(&self.relay_packs));
        backend.set_config("RelayPacksLocal", self.flag("RelayPacksLocal"));
        backend.set_config("RelayCheckInUrl", &self.text("RelayCheckInUrl"));
        backend.set_config("RelayCheckInToken", &self.text("RelayCheckInToken"));
        backend.set_config(
            "RelayCheckInHeartbeat",
            &self.number("RelayCheckInHeartbeat"),
        );
        backend.set_config("UpdateToken", &self.text("UpdateToken"));
        backend.set_config("RelayMaster", self.flag("RelayMaster"));
        backend.set_config("RelayPushToken", &self.text("RelayPushToken"));
        services.restart_web_server();
        services.relay_start();
    }

    /// The Sheets tab's `accepted` handler.
    pub fn write_sheets(
        &self,
        backend: &mut dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) {
        backend.set_config("SheetsCacheUrl", &self.text("SheetsCacheUrl"));
        backend.set_config("SheetsQuotaPerMinute", &self.number("SheetsQuotaPerMinute"));
        backend.set_config("SheetsStrainReportUrl", &self.text("SheetsStrainReportUrl"));
        backend.set_config("SheetsHostCache", self.flag("SheetsHostCache"));
        backend.set_config("SheetsHostCachePort", &self.number("SheetsHostCachePort"));
        backend.set_config("SheetsCacheDirectory", &self.text("SheetsCacheDirectory"));
        backend.set_config("SheetsCacheBypass", self.flag("SheetsCacheBypass"));
        backend.set_config(
            "SheetsWarmStaleSeconds",
            &self.number("SheetsWarmStaleSeconds"),
        );
        backend.set_config("SheetsWarmSpacingMs", &self.number("SheetsWarmSpacingMs"));
        services.restart_web_server();
    }

    /// What Test and Check now write first: they act on what is typed.
    pub fn apply_relay_fields(&self, backend: &mut dyn SettingsBackend) {
        backend.set_config("RelayUrl", &self.text("RelayUrl"));
        backend.set_config("RelayToken", &self.text("RelayToken"));
        backend.set_config("RelayPacks", &session::relay_packs_text(&self.relay_packs));
    }
}

/// The Panel Sizing rows: (panel id, shown name, mode). Legacy panels are
/// listed only when shown, or when a layout already places them.
pub fn panel_sizing(
    backend: &dyn SettingsBackend,
    panels: &dyn PanelCatalog,
) -> Vec<(String, String, String)> {
    let show_legacy = backend.config("ShowLegacyPanels") == "true";
    let mut keys = panels.column_keys(false);
    keys.extend(panels.column_keys(true));
    let placed: Vec<String> = keys.iter().map(|k| backend.config(k)).collect();
    panels
        .all()
        .into_iter()
        .filter(|p| !p.legacy || show_legacy || panels.is_placed(&p.id, &placed))
        .map(|p| {
            let mut mode = backend.config(&format!("PanelSizeMode_{}", p.id));
            if mode.is_empty() {
                mode = p.default_size_mode.clone();
            }
            (p.id, p.display_name, mode)
        })
        .collect()
}

// ── The dialog ───────────────────────────────────────────────

/// Everything the dialog reaches, for one frame.
pub struct Env<'a> {
    /// The database.
    pub backend: &'a mut dyn SettingsBackend,
    /// Everything else.
    pub services: &'a mut dyn SettingsServices,
    /// Layout rules.
    pub rules: &'a dyn LayoutRules,
    /// Panel catalog.
    pub panels: &'a dyn PanelCatalog,
}

/// How the window ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still open.
    Open,
    /// OK. `restart` are the startup-only settings changed; `reopen` is the
    /// section to open again on after a Reset Section ("" for none).
    Accepted {
        /// Startup-only settings changed.
        restart: Vec<String>,
        /// Section to reopen on ("" for none).
        reopen: String,
    },
    /// Cancel.
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pending {
    Reset(String),
    ClearSheetCache,
    PushMessage,
    Nothing,
}

enum Child {
    Device(DeviceDialog, Option<i32>),
    Osc(OscOutputDialog, Option<i32>),
    Import(ImportDeviceDialog),
}

/// The Settings dialog.
pub struct SettingsDialog {
    /// Settings at open.
    pub session: Session,
    /// Selected section.
    pub section: usize,
    /// Selected part.
    pub part: usize,
    /// Search text.
    pub search: String,
    /// Search hits.
    pub hits: Vec<SearchHit>,
    /// The search results or relay pack list were refilled since they were
    /// last drawn: their keyboard views start again (`clear()` in C++).
    lists_refilled: (bool, bool),
    /// The row a search result jumped to, drawn highlighted.
    pub found: Option<String>,
    /// Values written on OK.
    pub ok_fields: OkFields,
    texts: BTreeMap<String, String>,
    /// Live Stream > Try: the preset shown (`comboBoxStreamPreset`'s current
    /// index, the first one when the dialog opens).
    stream_preset: usize,
    font_size: i32,
    /// The catalogue page's grid columns this frame, as `makePage`'s
    /// QGridLayout gives them: the editor column's width and the width of
    /// columns 1-3 together (what a row spanning them fills).
    columns: RowColumns,
    sliders: BTreeMap<&'static str, i32>,
    hotkey_capture: Option<String>,
    gpi: Vec<GpiPortModel>,
    gpo: Vec<GpoPortModel>,
    /// The Servers table's Qt view (current row, selection, columns), and
    /// the rows it was made for: `loadDevice` clears the tree whenever the
    /// list is loaded again.
    device_view: Option<(ItemView, Vec<String>)>,
    /// The OSC outputs table's view, as `device_view`.
    osc_view: Option<(ItemView, Vec<String>)>,
    child: Option<Child>,
    layout_editor: LayoutEditor,
    simple_editor: LayoutEditor,
    layout_bar: LayoutPresetBar,
    simple_bar: LayoutPresetBar,
    sheet_projects: Vec<(SheetsProject, String, bool, bool)>,
    relay_status: String,
    check_in_status: String,
    push_status: String,
    planned_files: Vec<String>,
    prompt: Option<(Prompt, Pending)>,
    /// Where Import looks first (`./CasparCG.xml`); the host may change it.
    pub import_text: Option<String>,
    /// Import CasparCG Servers was pressed and its file dialog is up.
    importing: bool,
}

impl SettingsDialog {
    /// Opens on `section` ("" for the first).
    pub fn open(env: &mut Env, section: &str) -> Self {
        let session = Session::open(env.backend, env.rules);
        let backend: &dyn SettingsBackend = env.backend;
        let ok_fields = OkFields::load(backend, env.services, env.panels);
        let mut texts = BTreeMap::new();
        for row in catalog::ROWS {
            if let Kind::Text { .. } = row.kind {
                texts.insert(row.id.to_string(), backend.config(row.id));
            }
        }
        let mut sliders = BTreeMap::new();
        for row in catalog::ROWS {
            if let Kind::Slider {
                min,
                max,
                default,
                divisor,
            } = row.kind
            {
                sliders.insert(
                    row.id,
                    slider_position(&backend.config(row.id), min, max, default, divisor),
                );
            }
        }
        let font_size = match catalog::row("FontSize").kind {
            Kind::Int { min, max, read, .. } => {
                int_value(&backend.config("FontSize"), min, max, read)
            }
            Kind::Check { .. }
            | Kind::Double { .. }
            | Kind::Text { .. }
            | Kind::Combo(_)
            | Kind::Color { .. }
            | Kind::Slider { .. }
            | Kind::Group
            | Kind::Label
            | Kind::Custom => 12,
        };
        let mut layout_editor = LayoutEditor::new("");
        layout_editor.load(backend, env.panels);
        let mut simple_editor = LayoutEditor::new("Simple");
        simple_editor.load(backend, env.panels);
        let section_index = SECTIONS
            .iter()
            .position(|(name, _)| *name == section)
            .unwrap_or(0);
        let mut dialog = SettingsDialog {
            session,
            section: section_index,
            part: 0,
            search: String::new(),
            hits: Vec::new(),
            lists_refilled: (true, true),
            found: None,
            ok_fields,
            texts,
            stream_preset: 0,
            font_size,
            columns: RowColumns::default(),
            sliders,
            hotkey_capture: None,
            gpi: backend.gpi_ports(),
            gpo: backend.gpo_ports(),
            device_view: None,
            osc_view: None,
            child: None,
            layout_editor,
            simple_editor,
            layout_bar: LayoutPresetBar::new(SCOPE_PANEL, backend),
            simple_bar: LayoutPresetBar::new(SCOPE_SIMPLE, backend),
            sheet_projects: Vec::new(),
            relay_status: env.services.relay_last_summary(),
            check_in_status: String::new(),
            push_status: String::new(),
            planned_files: Vec::new(),
            prompt: None,
            import_text: None,
            importing: false,
        };
        dialog.rescan_sheet_projects(env);
        dialog
    }

    /// The title of the dialog opened from the window (server, OSC output,
    /// import), if one is open.
    pub fn child_title(&self) -> Option<&'static str> {
        match self.child.as_ref()? {
            Child::Device(dialog, _) => Some(dialog.form.title()),
            Child::Osc(dialog, _) => Some(dialog.form.title()),
            Child::Import(_) => Some("Import CasparCG Servers"),
        }
    }

    /// Closes the dialog opened from the window as its Cancel does.
    pub fn reject_child(&mut self) {
        self.child = None;
    }

    /// The Servers table's view (for tests).
    pub fn device_view(&self) -> Option<&ItemView> {
        self.device_view.as_ref().map(|(v, _)| v)
    }

    /// The OSC outputs table's view (for tests).
    pub fn osc_view(&self) -> Option<&ItemView> {
        self.osc_view.as_ref().map(|(v, _)| v)
    }

    /// Name of the selected section.
    pub fn section_name(&self) -> &'static str {
        SECTIONS[self.section].0
    }

    /// Name of the selected part.
    pub fn part_name(&self) -> &'static str {
        let parts = SECTIONS[self.section].1;
        parts[self.part.min(parts.len() - 1)]
    }

    /// Opens the section and part a search result names.
    pub fn go_to(&mut self, hit: &SearchHit) {
        if let Some(s) = SECTIONS.iter().position(|(name, _)| *name == hit.section) {
            self.section = s;
            self.part = SECTIONS[s]
                .1
                .iter()
                .position(|p| *p == hit.part)
                .unwrap_or(0);
        }
        self.found = Some(hit.id.clone());
    }

    /// Sets the search text and finds hits.
    pub fn set_search(&mut self, text: &str, backend: &dyn SettingsBackend) {
        self.search = text.to_string();
        let customize = backend.config("CustomizeWidgetHeaders") == "true";
        self.hits = if text.trim().is_empty() {
            Vec::new()
        } else {
            session::search(text, customize)
        };
        self.lists_refilled.0 = true;
    }

    fn rescan_sheet_projects(&mut self, env: &mut Env) {
        let projects = env.services.discover_sheet_projects();
        self.sheet_projects = projects
            .into_iter()
            .map(|p| {
                let (local, found) = env.services.read_local_flag(&p.folder);
                let key = env.services.read_api_key(&p.folder);
                (p, key, local, found)
            })
            .collect();
    }

    /// Writes one setting and runs what it drives.
    pub fn write(&mut self, env: &mut Env, key: &str, value: &str) {
        env.backend.set_config(key, value);
        after_write(key, env.backend, env.services);
    }

    /// OK: the `accepted` handlers, in the order the original connects them.
    pub fn accept(&mut self, env: &mut Env) -> Outcome {
        self.ok_fields.write_templates(env.backend, env.services);
        self.ok_fields.write_sheets(env.backend, env.services);
        let params = self.ok_fields.text("StreamParameters");
        env.backend.set_config("StreamParameters", &params);
        self.session.flush(env.backend, env.services);
        self.layout_editor.save(env.backend);
        self.simple_editor.save(env.backend);
        env.backend.set_config(
            "SimpleModeShowPlayStop",
            self.ok_fields.flag("SimpleModeShowPlayStop"),
        );
        env.backend.set_config(
            "SimpleModeShowPreview",
            self.ok_fields.flag("SimpleModeShowPreview"),
        );
        for (id, _, mode) in &self.ok_fields.panel_sizes {
            env.backend.set_config(&format!("PanelSizeMode_{id}"), mode);
        }
        env.backend
            .set_config("ShowEmptyPanels", self.ok_fields.flag("ShowEmptyPanels"));
        if self.session.layout_changed(env.backend, env.rules) {
            env.services.fire_rebuild_layout();
        }
        Outcome::Accepted {
            restart: self.session.restart_needed(env.backend),
            reopen: self.session.reopen_section().to_string(),
        }
    }

    /// Cancel, Esc or the window's close button.
    pub fn cancel(&mut self, env: &mut Env) -> Outcome {
        self.session.discard_pending();
        self.session.cancel(env.backend, env.services);
        Outcome::Cancelled
    }

    /// Restore Defaults on the Hotkeys tab.
    pub fn restore_default_hotkeys(&mut self, env: &mut Env) {
        for (key, value) in catalog::hotkey_defaults() {
            env.backend.set_config(&key, &value);
        }
        env.backend.set_config("PreviewModifier", "Shift");
        env.backend.set_config("PanicDoubleEsc", "false");
        env.backend.set_config("HotkeyOnRelease", "false");
        env.backend.set_config("PreviewFreezeTemplate", "false");
        env.services.hotkeys_changed();
    }

    /// A GPI row changed: written, the port set up, the rundown told.
    pub fn set_gpi(&mut self, env: &mut Env, index: usize, rising_edge: bool, action: PlayoutType) {
        let port = GpiPortModel {
            port: self.gpi[index].port,
            rising_edge,
            action,
        };
        if self.gpi[index] == port {
            return;
        }
        self.gpi[index] = port;
        env.backend.update_gpi_port(port);
        env.services.setup_gpi_port(port.port, rising_edge);
        env.services.gpi_binding_changed(port.port, action);
    }

    /// Sets a GPO port.
    pub fn set_gpo(&mut self, env: &mut Env, index: usize, rising_edge: bool, pulse: i32) {
        let port = GpoPortModel {
            port: self.gpo[index].port,
            rising_edge,
            pulse_length_millis: pulse,
        };
        if self.gpo[index] == port {
            return;
        }
        self.gpo[index] = port;
        log_gpo(port);
        env.backend.update_gpo_port(port);
        env.services.setup_gpo_port(port.port, pulse, rising_edge);
    }

    /// Remove CasparCG Server.
    pub fn remove_device(&mut self, env: &mut Env) {
        // removeDevice: nothing without a selected row, then the current
        // row's server is deleted and the list loaded again.
        let devices = env.backend.devices();
        let Some((view, _)) = &self.device_view else {
            return;
        };
        if let (Some(_), Some((row, _))) = (view.selected, view.current) {
            if let Some(d) = devices.get(row) {
                env.backend.delete_device(d.id);
                env.services.fire_refresh_library();
                reload(&mut self.device_view);
            }
        }
    }

    /// Removes the selected OSC output.
    pub fn remove_osc_output(&mut self, env: &mut Env) {
        let outputs = env.backend.osc_outputs();
        let Some((view, _)) = &self.osc_view else {
            return;
        };
        if let (Some(_), Some((row, _))) = (view.selected, view.current) {
            if let Some(o) = outputs.get(row) {
                env.backend.delete_osc_output(o.id);
                env.services.fire_osc_output_changed();
                reload(&mut self.osc_view);
            }
        }
    }

    /// What the services reported since the last frame.
    pub fn handle_events(&mut self, env: &mut Env) {
        for event in env.services.poll() {
            match event {
                ServiceEvent::RelayProgress(line) => self.relay_status = line,
                ServiceEvent::PacksListed {
                    packs,
                    assigned_here,
                    source_assigns,
                    error,
                } => {
                    if !error.is_empty() {
                        self.ok_fields.relay_packs_line =
                            format!("Could not list the packs: {error}");
                        continue;
                    }
                    let saved = env.services.relay_pack_filter();
                    let (items, line) = session::fill_relay_pack_list(
                        &self.ok_fields.relay_packs,
                        &saved,
                        &packs,
                        &assigned_here,
                        source_assigns,
                    );
                    self.ok_fields.relay_packs = items;
                    self.ok_fields.relay_packs_line = line;
                    self.lists_refilled.1 = true;
                }
                ServiceEvent::CheckInTested { line, .. } => self.check_in_status = line,
                ServiceEvent::PublishProgress(line) => self.push_status = line,
                ServiceEvent::PublishPlanned { files, problem } => {
                    if !problem.is_empty() {
                        self.push_status = problem;
                    } else if files.is_empty() {
                        self.push_status =
                            "Nothing differs: the repository already has everything this machine has.".into();
                    } else {
                        let question =
                            session::push_question(&files, &env.services.relay_source_label());
                        self.planned_files = files;
                        self.prompt = Some((
                            Prompt::input("Push to the source", question, ""),
                            Pending::PushMessage,
                        ));
                    }
                }
                ServiceEvent::Pushed { summary, .. } => self.push_status = summary,
                ServiceEvent::ConnectionTested {
                    address,
                    port,
                    connected,
                } => {
                    if let Some(Child::Device(dialog, _)) = self.child.as_mut() {
                        dialog.connection_tested(&address, port, connected);
                    }
                }
            }
        }
    }

    fn answer(&mut self, env: &mut Env, pending: Pending, answer: Answer) -> Option<Outcome> {
        match (pending, answer) {
            (Pending::Reset(section), Answer::Yes) => {
                self.session.request_reset(&section);
                return Some(self.accept(env));
            }
            (Pending::ClearSheetCache, Answer::Yes) => match env.services.clear_sheet_cache() {
                Ok(removed) => env.services.status(
                    &format!("Cleared {removed} cached sheet file(s)"),
                    DEFAULT_STATUS_TIMEOUT_MS,
                    false,
                ),
                Err(error) => env.services.status(&error, 8000, true),
            },
            (Pending::PushMessage, Answer::Text(message)) if !message.trim().is_empty() => {
                env.services.repo_push(message.trim());
            }
            (Pending::PushMessage, _) => self.push_status = "Not pushed.".into(),
            _ => {}
        }
        None
    }

    /// Draws the window's contents. The host puts it in a window or viewport
    /// and closes that on anything but [`Outcome::Open`].
    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env) -> Outcome {
        self.handle_events(env);
        let now = Instant::now();
        self.session.tick(now, env.backend, env.services);
        if self.session.has_pending() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }

        if let Some((prompt, pending)) = self.prompt.as_mut() {
            if let Some(answer) = prompt.show(ui.ctx(), ui.scope_id().with("settings prompt")) {
                let pending = std::mem::replace(pending, Pending::Nothing);
                self.prompt = None;
                if let Some(outcome) = self.answer(env, pending, answer) {
                    return outcome;
                }
            }
        }
        self.child_ui(ui, env);

        let mut outcome = Outcome::Open;
        // SettingsDialog's top bar: Reset Section to Defaults... on the left,
        // a stretch, then Cancel and OK (Qt's 6 px apart).
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = caspar_common::dialog::QT_LAYOUT_SPACING;
            let question = self.session.reset_question(self.section_name());
            let reset_button =
                caspar_common::dialog::push_button(ui, "Reset Section to Defaults...");
            let reset = ui
                .add_enabled(question.is_some(), reset_button)
                .qt_tooltip("Puts the settings in the section on screen back to how a new installation has them.");
            if reset.clicked() {
                if let Some(q) = question {
                    self.prompt = Some((
                        Prompt::question("Reset Section to Defaults", q)
                            .with_buttons(Buttons::YesCancel),
                        Pending::Reset(self.section_name().to_string()),
                    ));
                }
            }
            caspar_common::dialog::trailing(ui, |ui| {
                // An open combo list takes Esc and closes only itself.
                let popup = caspar_common::dialog::popup_has_keys(ui.ctx());
                if ui
                    .add(caspar_common::dialog::push_button(ui, "Cancel"))
                    .clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        && !popup
                        && self.hotkey_capture.is_none()
                        && self.prompt.is_none()
                        && self.child.is_none()
                {
                    outcome = self.cancel(env);
                }
                // "&OK" in the .ui: Qt::NoFocus, so Enter does nothing, and
                // its mnemonic Alt+O presses it (not on macOS, where Qt has
                // no mnemonics), drawn with the O underlined as Qt does.
                let answers = self.prompt.is_none()
                    && self.child.is_none()
                    && self.hotkey_capture.is_none();
                let size = caspar_common::dialog::push_button_size(
                    ui,
                    "OK",
                    egui::Vec2::ZERO,
                    caspar_common::dialog::PushKind::Plain,
                );
                let ok = mnemonic::text(ui, "&OK", egui::TextStyle::Button, mnemonic::Place::Widget);
                let response = ui.add(egui::Button::new(ok).min_size(size).sense(egui::Sense::CLICK));
                let alt_o = answers
                    && mnemonic::register(
                        ui,
                        response.id,
                        "&OK",
                        mnemonic::Kind::Button { focusable: false },
                    )
                    .is_some();
                if response.clicked() || alt_o {
                    outcome = self.accept(env);
                }
            });
        });
        if outcome != Outcome::Open {
            return outcome;
        }
        let qt_spacing = caspar_common::dialog::QT_LAYOUT_SPACING;
        ui.add_space(qt_spacing - ui.spacing().item_spacing.y);

        // What follows the page: the info line, 6 px under it. Reserving
        // less than it takes made the window a few pixels taller every frame.
        let bottom = qt_spacing + ui.text_style_height(&egui::TextStyle::Small);
        let height = (ui.available_height() - bottom).max(100.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                // The left column: setFixedWidth(190), the search box, 6 px,
                // the section list (a framed QListWidget) to the bottom.
                ui.set_width(190.0);
                let mut text = self.search.clone();
                if ui
                    .add_sized(
                        [190.0, 22.0],
                        // settingsSearch->setClearButtonEnabled(true)
                        caspar_common::text_field::TextField::singleline(&mut text)
                            .hint_text("Search settings")
                            .clear_button(true),
                    )
                    .accessible_name("Search settings")
                    .changed()
                {
                    self.set_search(&text, env.backend);
                }
                ui.add_space(qt_spacing - ui.spacing().item_spacing.y);
                let list_height = (height - 22.0 - qt_spacing).max(40.0);
                egui::Frame::new()
                    .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(188.0, list_height - 2.0));
                        ui.set_max_width(188.0);
                        // The section list scrolls too: eleven sections and the search
                        // results are taller than a short window.
                        // Item 282: `QListWidget` scrolls whole rows, three a notch.
                        ScrollArea::vertical()
                            .id_salt("sections")
                            .max_height(list_height - 2.0)
                            .wheel_scroll_multiplier(caspar_common::wheel::multiplier(
                                ui.ctx(),
                                caspar_common::wheel::per_item_factor(17.0),
                            ))
                            .show_qt(ui, |ui| {
                                if !self.hits.is_empty() {
                                    let mut chosen = None;
                                    // Another `QListWidget`: three hits a notch.
                                    let hit_row =
                                        ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                                    ScrollArea::vertical()
                                        .id_salt("hits")
                                        .max_height(height / 2.0)
                                        .wheel_scroll_multiplier(caspar_common::wheel::multiplier(
                                            ui.ctx(),
                                            caspar_common::wheel::per_item_factor(hit_row),
                                        ))
                                        .show_qt(ui, |ui| {
                                            let list_id =
                                                egui::Id::unique("settings-search-results");
                                            if std::mem::take(&mut self.lists_refilled.0) {
                                                item_view::forget(ui.ctx(), list_id);
                                            }
                                            let view = item_view::stored(ui.ctx(), list_id);
                                            let mut rows = Vec::with_capacity(self.hits.len());
                                            for (i, hit) in self.hits.iter().enumerate() {
                                                let row = ui
                                                    .selectable_label(
                                                        view.is_selected(&i),
                                                        &hit.line,
                                                    )
                                                    .qt_tooltip(&hit.line);
                                                if row.clicked() {
                                                    chosen = Some(hit.clone());
                                                }
                                                rows.push(row);
                                            }
                                            // A QListWidget: the keys move the current
                                            // row (and type ahead); the jump is on a
                                            // click or Enter (`itemClicked`,
                                            // `itemActivated`).
                                            let mut model = item_view::Rows::list(
                                                self.hits
                                                    .iter()
                                                    .enumerate()
                                                    .map(|(i, h)| (i, h.line.clone())),
                                            );
                                            if let Some((_, out)) = item_view::focused_rows(
                                                ui, list_id, &rows, &mut model, &LIST,
                                            ) {
                                                if let Some(i) = out.activated {
                                                    chosen = self.hits.get(i).cloned();
                                                }
                                            }
                                        });
                                    if let Some(hit) = chosen {
                                        self.go_to(&hit);
                                    }
                                    ui.separator();
                                } else if !self.search.trim().is_empty() {
                                    // A list item with no flags: shown, greyed, not selectable.
                                    ui.add_enabled(false, egui::Label::new("Nothing matches"));
                                    ui.separator();
                                }
                                // A QListWidget's rows: full width, 17 px high
                                // (the font's line), no gap between them.
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.spacing_mut().interact_size.y = 17.0;
                                ui.spacing_mut().button_padding.y = 0.0;
                                let list_id = egui::Id::unique("settings-section-list");
                                let mut rows = Vec::with_capacity(SECTIONS.len());
                                for (i, (name, _)) in SECTIONS.iter().enumerate() {
                                    let item = egui::Button::selectable(self.section == i, *name)
                                        .min_size(egui::vec2(ui.available_width(), 17.0));
                                    let row = ui.add(item);
                                    if row.clicked() {
                                        self.section = i;
                                        self.part = 0;
                                        self.found = None;
                                    }
                                    rows.push(row);
                                }
                                // A QListWidget: the keys move the current row (and
                                // type ahead); the new current row shows its page
                                // (`currentRowChanged`).
                                let mut model = item_view::Rows::list(
                                    SECTIONS
                                        .iter()
                                        .enumerate()
                                        .map(|(i, (name, _))| (i, name.to_string())),
                                );
                                // `setCurrentRow`: the view follows the page shown.
                                let mut view = item_view::stored(ui.ctx(), list_id);
                                if view.current() != Some(&self.section) {
                                    view.set_current(&model, &LIST, &self.section);
                                    ui.data_mut(|d| d.insert_temp(list_id, view));
                                }
                                if let Some((Some(i), out)) =
                                    item_view::focused_rows(ui, list_id, &rows, &mut model, &LIST)
                                {
                                    if out.current_changed && i != self.section {
                                        self.section = i;
                                        self.part = 0;
                                        self.found = None;
                                    }
                                }
                            });
                    });
            });
            // The body's QHBoxLayout spacing: 10 px between the list and the page.
            ui.add_space(10.0 - ui.spacing().item_spacing.x);
            ui.vertical(|ui| {
                let top = ui.cursor().top();
                let parts = SECTIONS[self.section].1;
                if parts.len() > 1 {
                    ui.horizontal(|ui| {
                        for (i, part) in parts.iter().enumerate() {
                            if ui.selectable_label(self.part == i, *part).clicked() {
                                self.part = i;
                            }
                        }
                    });
                    // The QTabWidget's 22 px tab bar with the pane's top line
                    // under it; the page starts right below (it was a
                    // separator's height lower, 16 px, than the C++ page).
                    let line = top + 22.0;
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        line - 0.5,
                        ui.visuals().widgets.noninteractive.bg_stroke,
                    );
                    ui.add_space(line - ui.cursor().top());
                }
                // The part tabs take their row out of the page's height.
                let used = ui.cursor().top() - top;
                ScrollArea::vertical()
                    .id_salt(("page", self.section, self.part))
                    .max_height((height - used).max(50.0))
                    .show_qt(ui, |ui| {
                        // Each page's grid: setContentsMargins(10, 10, 10, 10).
                        egui::Frame::new().inner_margin(10).show(ui, |ui| {
                            self.page_ui(ui, env);
                        });
                    });
            });
        });
        ui.add_space(qt_spacing - ui.spacing().item_spacing.y);
        ui.label(RichText::new(INFO_LINE).small().color(HELP_COLOR));
        outcome
    }

    fn child_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        let done = match child {
            Child::Device(dialog, id) => {
                let mut open = true;
                let mut closed = None;
                // DeviceDialog.ui: fixed 472x370, `exec()`ed.
                let r = OsWindow::new(dialog.form.title())
                    .behaviour(&caspar_common::dialog_behaviour::DEVICE)
                    .show(ui.ctx(), |ui| {
                        closed = dialog.ui(ui, env.backend, env.services);
                    });
                open &= !r.close_requested;
                if closed == Some(Closed::Accepted) {
                    match id {
                        None => {
                            let error = env.backend.insert_device(&dialog.form.new_model());
                            if !error.is_empty() {
                                self.prompt = Some((
                                    Prompt::warning(
                                        "Add Device",
                                        format!("Failed to add device to database.\n\n{error}"),
                                    ),
                                    Pending::Nothing,
                                ));
                            }
                        }
                        Some(id) => {
                            if let Some(existing) = env.backend.device_by_id(*id) {
                                env.backend
                                    .update_device(&dialog.form.updated_model(&existing));
                            }
                        }
                    }
                    env.services.fire_refresh_library();
                    reload(&mut self.device_view);
                }
                let done = closed.is_some() || !open;
                if done {
                    env.services.cancel_test();
                }
                done
            }
            Child::Osc(dialog, id) => {
                let mut open = true;
                let mut closed = None;
                // OscOutputDialog.ui: fixed 450x147, `exec()`ed.
                let r = OsWindow::new(dialog.form.title())
                    .behaviour(&caspar_common::dialog_behaviour::OSC_OUTPUT)
                    .show(ui.ctx(), |ui| {
                        closed = dialog.ui(ui, env.backend);
                    });
                open &= !r.close_requested;
                if closed == Some(Closed::Accepted) {
                    match id {
                        None => env.backend.insert_osc_output(&dialog.form.model(0)),
                        Some(id) => env.backend.update_osc_output(&dialog.form.model(*id)),
                    }
                    env.services.fire_osc_output_changed();
                    reload(&mut self.osc_view);
                }
                closed.is_some() || !open
            }
            Child::Import(dialog) => {
                let mut open = true;
                let mut closed = None;
                // ImportDeviceDialog.ui: 680x520, `exec()`ed.
                let r = OsWindow::new("Import CasparCG Servers")
                    .behaviour(&caspar_common::dialog_behaviour::IMPORT_DEVICE)
                    .show(ui.ctx(), |ui| {
                        closed = dialog.ui(ui);
                    });
                open &= !r.close_requested;
                if closed == Some(Closed::Accepted) {
                    for model in dialog.chosen() {
                        env.backend
                            .insert_device(&crate::device_dialog::imported_model(&model));
                    }
                    env.services.fire_refresh_library();
                    reload(&mut self.device_view);
                }
                closed.is_some() || !open
            }
        };
        if done {
            self.child = None;
        }
    }

    fn page_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        match self.part_name() {
            "Hotkeys" => self.hotkeys_ui(ui, env),
            "Servers" => self.servers_ui(ui, env),
            "OSC" => self.osc_ui(ui, env),
            "GPI" => self.gpi_ui(ui, env),
            "Layout" => self.layout_ui(ui, env),
            "Simple Mode" => self.simple_ui(ui, env),
            "Sheets" => self.sheets_ui(ui, env),
            "Templates" => self.templates_ui(ui, env),
            part => self.rows_ui(ui, env, part),
        }
    }

    // ── Pages drawn from the catalogue ──────────────────────

    fn rows_ui(&mut self, ui: &mut Ui, env: &mut Env, part: &str) {
        // The OSC output list's Add/Remove rows are the picture buttons under
        // the list (`osc_ui`), not rows of their own.
        let rows: Vec<&'static Row> = catalog::ROWS
            .iter()
            .filter(|r| r.part == part && !matches!(r.id, "o.add" | "o.remove"))
            .collect();
        let legacy = env.backend.config("PreviewLegacyMode") != "false";
        // makePage's QGridLayout: 8 px between rows and columns, the label
        // column at least 170 px, the editor columns sharing the rest (188 px
        // each in the 1000 px dialog).
        self.columns = RowColumns::measure(ui, &rows);
        let columns = self.columns;
        egui::Grid::new(("rows", part))
            .num_columns(2)
            .spacing([8.0, 8.0])
            .min_col_width(170.0)
            // Rows as high as what is in them (the section line is 1 px).
            .min_row_height(1.0)
            .show(ui, |ui| {
                // The original's combo boxes and spin boxes fill their
                // column; egui's shrink to their text.
                ui.spacing_mut().combo_width = columns.editor;
                let mut first = true;
                for row in rows {
                    let disabled = part == "Preview"
                        && legacy
                        && matches!(
                            row.id,
                            "PreviewShowStills"
                                | "PreviewShowMovies"
                                | "PreviewAutoPlayVideo"
                                | "PreviewAudioMeters"
                                | "PreviewTemplates"
                        )
                        || row.id == "PreviewTemplates"
                            && !env.services.template_rendering_available();
                    if row.kind == Kind::Group {
                        // `addSection`: 12 px of space before all but the
                        // first, the title in bold, and a blue line under it
                        // across the page.
                        if !first {
                            // setRowMinimumHeight(row, 12).
                            ui.allocate_exact_size(egui::vec2(0.0, 12.0), egui::Sense::hover());
                            ui.end_row();
                        }
                        // The title's style sheet adds 2 px of padding under
                        // it; it is aligned to the bottom of its row.
                        let line = caspar_common::dialog::qt_line_height(ui) + 2.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(170.0, line),
                            egui::Layout::left_to_right(egui::Align::Max),
                            |ui| {
                                ui.set_min_height(line);
                                ui.add_space(0.0);
                                ui.label(
                                    RichText::new(row.label)
                                        .font(bold_font(ui))
                                        .color(group_title_color(ui)),
                                );
                            },
                        );
                        ui.end_row();
                        // The 1 px QFrame line, a row of its own.
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(0.0, 1.0), egui::Sense::hover());
                        ui.painter().hline(
                            rect.left()..=ui.clip_rect().right() - 8.0,
                            rect.center().y,
                            egui::Stroke::new(1.0, SECTION_LINE_COLOR),
                        );
                        ui.end_row();
                        first = false;
                        continue;
                    }
                    first = false;
                    ui.add_enabled_ui(!disabled, |ui| self.row_label(ui, env, row));
                    ui.add_enabled_ui(!disabled, |ui| self.row_editor(ui, env, row));
                    ui.end_row();
                }
            });
    }

    fn label_text(row: &Row) -> String {
        let mut text = row.label.to_string();
        if catalog::RESTART_KEYS.contains(&row.id) && !text.ends_with(" *") {
            text.push_str(" *");
        }
        text
    }

    fn changed(&self, env: &Env, key: &str) -> Option<String> {
        self.session.changed_from_default(env.backend, key)
    }

    fn styled(&self, env: &Env, row: &Row, text: String) -> (RichText, String) {
        let mut rich = RichText::new(text);
        let mut tip = catalog::tip(row);
        if let Some(key) = row.key() {
            if let Some(def) = self.changed(env, key) {
                rich = rich.color(CHANGED_COLOR);
                // `tip + "\n" + note` (markChangedSettings).
                if !tip.is_empty() {
                    tip.push('\n');
                }
                tip.push_str(&Session::changed_note(&def));
            }
        }
        if self.found.as_deref() == Some(row.id) {
            rich = rich.background_color(Color32::from_rgba_unmultiplied(230, 200, 40, 60));
        }
        (rich, tip)
    }

    fn row_label(&mut self, ui: &mut Ui, env: &mut Env, row: &'static Row) {
        match row.kind {
            // Drawn by `rows_ui` across the page.
            Kind::Group => {}
            // A note: its text is in the editor column only (it was drawn in
            // both, which also made the dialog wider than its page).
            Kind::Check { .. } | Kind::Label => {
                ui.label("");
            }
            Kind::Custom
                if matches!(row.id, "KeepAwake" | "LiveRunSheet" | "ServerReleaseNotice") =>
            {
                ui.label("");
            }
            Kind::Int { .. }
            | Kind::Double { .. }
            | Kind::Text { .. }
            | Kind::Combo(_)
            | Kind::Color { .. }
            | Kind::Slider { .. }
            | Kind::Custom => {
                // The label's own tooltip, which most rows' labels lack: the
                // restart line and the changed note go on the editor only
                // (registerSetting, markChangedSettings).
                let (text, _) = self.styled(env, row, Self::label_text(row));
                let tip = catalog::label_tip(row).unwrap_or_default();
                // labelInterval follows its spin box (autoSynchronizeChanged).
                let enabled = row.id != "RefreshLibraryInterval"
                    || env.backend.config("AutoRefreshLibrary") == "true";
                // `addLabel`: right-aligned against the editors.
                let response = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled(enabled, egui::Label::new(text))
                    })
                    .inner;
                response.qt_tooltip(tip);
            }
        }
    }

    fn row_editor(&mut self, ui: &mut Ui, env: &mut Env, row: &'static Row) {
        // The Control pages come from SettingsDialog.ui, whose widgets have
        // fixed geometry: those keep the .ui's width, not a grid column's.
        let Some(width) = ui_form_width(row.id) else {
            return self.row_editor_inner(ui, env, row);
        };
        let columns = self.columns;
        self.columns = RowColumns {
            editor: width,
            pair: width,
            span: width,
        };
        ui.scope(|ui| {
            ui.spacing_mut().combo_width = width;
            self.row_editor_inner(ui, env, row);
        });
        self.columns = columns;
    }

    fn row_editor_inner(&mut self, ui: &mut Ui, env: &mut Env, row: &'static Row) {
        match row.kind {
            Kind::Group => {}
            Kind::Label => {
                if row.part != "Preview" {
                    ui.label(RichText::new(row.label).color(HELP_COLOR));
                }
            }
            Kind::Check { on, off, read } => {
                let mut checked = check_value(&env.backend.config(row.id), on, off, read);
                // Said plainly when the build cannot render, rather than a
                // tickbox that quietly achieves nothing.
                let no_renderer = match row.id {
                    "OgrafEnabled" | "PreviewTemplates" => {
                        !env.services.template_rendering_available()
                    }
                    _ => false,
                };
                let (label, mut tip) = (Self::label_text(row), None);
                let label = match (no_renderer, row.id) {
                    (true, "OgrafEnabled") => {
                        tip = Some("This client was built without Qt WebEngine, so a graphic cannot be rendered.\nThe Library and the Inspector still read manifests when this is on.");
                        "Enable OGraf graphics support (rendering needs Qt WebEngine)".to_string()
                    }
                    (true, _) => {
                        tip = Some("This client was built without Qt WebEngine, so it cannot render a template. Everything else in the panel works.");
                        "Render templates in the Preview panel (needs Qt WebEngine)".to_string()
                    }
                    _ => label,
                };
                let (text, row_tip) = self.styled(env, row, label);
                let tip = tip.map(str::to_string).unwrap_or(row_tip);
                let response = caspar_widgets::checkbox(ui, &mut checked, text);
                if response.changed() {
                    self.write(env, row.id, if checked { on } else { off });
                }
                if !tip.is_empty() {
                    response.qt_tooltip(&tip);
                }
            }
            Kind::Int {
                min,
                max,
                step,
                suffix,
                read,
            } => {
                // Font size, Interval and Network cache have their unit as a
                // label beside a spin box as wide as the combo boxes (`new
                // QLabel("pixels")`, `labelSeconds`, `labelMilliseconds`); the
                // others use `setSuffix`.
                let beside = matches!(
                    row.id,
                    "FontSize" | "RefreshLibraryInterval" | "NetworkCache"
                );
                // The interval is only editable while the Library refreshes
                // on its own (autoSynchronizeChanged).
                let enabled = row.id != "RefreshLibraryInterval"
                    || env.backend.config("AutoRefreshLibrary") == "true";
                let columns = self.columns;
                let spin = |value: &mut i32, ui: &mut Ui| {
                    let spin = SpinBox::new(value).range(min..=max).step(f64::from(step));
                    if beside {
                        ui.horizontal(|ui| {
                            let r = ui.add_enabled(enabled, spin.width(ui.spacing().combo_width));
                            ui.add_enabled(enabled, egui::Label::new(suffix.trim()));
                            r
                        })
                        .inner
                    } else {
                        // `setSizePolicy(Expanding, Fixed)`: as wide as
                        // the column.
                        ui.add_enabled(enabled, spin.suffix(suffix).width(columns.editor))
                    }
                };
                if row.id == "FontSize" {
                    let mut size = self.font_size;
                    if spin(&mut size, ui).changed() {
                        self.font_size = size;
                        self.session.font_size_changed(size, Instant::now());
                    }
                    return;
                }
                let mut value = int_value(&env.backend.config(row.id), min, max, read);
                let response = spin(&mut value, ui);
                if response.changed() {
                    self.write(env, row.id, &value.to_string());
                }
                response.qt_tooltip(self.styled(env, row, String::new()).1);
            }
            Kind::Double {
                min,
                max,
                suffix,
                default,
            } => {
                let mut value = double_value(&env.backend.config(row.id), min, max, default);
                let response = ui.add(
                    // addDoubleSetting: one decimal, steps of 0.5.
                    SpinBox::new(&mut value)
                        .range(min..=max)
                        .step(0.5)
                        .decimals(1)
                        .suffix(suffix)
                        // `setSizePolicy(Expanding, Fixed)`.
                        .width(self.columns.editor),
                );
                // `setSingleStep(0.5)` (SettingsDialog.cpp addDoubleSetting);
                // the SpinBox's field menu steps by it too.
                if response.changed() {
                    let text = qtcompat::fmt_f(value, 1);
                    self.write(env, row.id, &text);
                    if row.id == "LoudnessTarget" {
                        // The standard combo follows (`showPreset`).
                    }
                }
                response.qt_tooltip(self.styled(env, row, String::new()).1);
            }
            Kind::Text { placeholder } => {
                let placeholder = text_placeholder(env.services, row.id, placeholder);
                let mut text = self.texts.get(row.id).cloned().unwrap_or_default();
                let response = ui.add(
                    caspar_common::text_field::TextField::singleline(&mut text)
                        .hint_text(placeholder)
                        // addTextSetting puts the field over columns 1-3;
                        // the port fields sit in column 1 alone.
                        .desired_width(if row.id.ends_with("Port") {
                            self.columns.editor
                        } else {
                            self.columns.span
                        }),
                );
                if response.changed() {
                    self.texts.insert(row.id.to_string(), text.clone());
                    // Saved on OK only (flushPendingWrites), from what the
                    // field holds then.
                    if row.id == "StreamParameters" {
                        self.ok_fields.text.insert("StreamParameters", text.clone());
                    }
                }
                if caspar_common::text_field::editing_finished(&response)
                    && row.id != "StreamParameters"
                {
                    let value = if matches!(
                        row.id,
                        "OscMonitorPort"
                            | "OscControlPort"
                            | "OscWebSocketPort"
                            | "StreamPort"
                            | "RepositoryPort"
                    ) {
                        osc_port_text(row.id, &text)
                    } else {
                        text.trim().to_string()
                    };
                    if value != env.backend.config(row.id) {
                        self.write(env, row.id, &value);
                    }
                    self.texts.insert(row.id.to_string(), value);
                }
                response.qt_tooltip(self.styled(env, row, String::new()).1);
            }
            Kind::Combo(items) => {
                let stored = env.backend.config(row.id);
                let mut index = combo_index(items, &stored, row.tag);
                let before = index;
                // `comboReferenceSource` is laid over columns 1-3.
                let width = if row.id == "ReferencePictureSource" {
                    self.columns.span
                } else {
                    self.columns.editor
                };
                caspar_widgets::ComboBox::from_id_salt(row.id)
                    .width(width)
                    .show_index(ui, &mut index, items.len(), |i| items[i].0)
                    .qt_tooltip(self.styled(env, row, String::new()).1);
                if index != before {
                    self.write(env, row.id, items[index].1);
                }
            }
            Kind::Color { alpha, default } => {
                let color = color_value(&env.backend.config(row.id), default);
                if let Some(chosen) = color_button(ui, color, alpha) {
                    self.write(env, row.id, &chosen.name_hex_argb());
                }
            }
            Kind::Slider {
                min, max, divisor, ..
            } => {
                let mut position = self.sliders.get(row.id).copied().unwrap_or(min);
                ui.horizontal(|ui| {
                    // The original's slider: about 180 px, a grey groove that
                    // is filled blue up to the handle. In the themes the
                    // groove was the window's own colour, so only the handle
                    // showed.
                    // addSliderRow: the QSlider fills column 1.
                    ui.spacing_mut().slider_width = self.columns.editor;
                    ui.visuals_mut().slider_trailing_fill = true;
                    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_gray(90);
                    if ui
                        .add(egui::Slider::new(&mut position, min..=max).show_value(false))
                        .changed()
                    {
                        self.sliders.insert(row.id, position);
                        self.session.slider_changed(
                            row.id,
                            slider_stored(position, divisor),
                            Instant::now(),
                        );
                    }
                    ui.label(slider_text(position, divisor));
                });
            }
            Kind::Custom => self.custom_row(ui, env, row),
        }
    }

    fn channel_color(&self) -> ChannelColor {
        let get = |id: &str| self.sliders.get(id).copied().unwrap_or(0) as f64;
        ChannelColor {
            angle: get("ChannelColorAngle") / 10.0,
            offset: get("ChannelColorOffset"),
            saturation: get("ChannelColorSaturation") / 100.0,
            lightness: get("ChannelColorLightness") / 100.0,
        }
    }

    fn custom_row(&mut self, ui: &mut Ui, env: &mut Env, row: &'static Row) {
        match row.id {
            "DeleteThumbnails" => {
                // "&Delete Now!": Alt+D presses it while the Database
                // section is shown (Qt: a hidden button has no shortcut).
                let (_, pressed) = mnemonic::button(ui, egui::Button::new, "&Delete Now!", true);
                if pressed {
                    env.services
                        .status("Deleting thumbnails...", DEFAULT_STATUS_TIMEOUT_MS, false);
                    env.backend.delete_thumbnails();
                    env.services.status("", DEFAULT_STATUS_TIMEOUT_MS, false);
                    self.prompt = Some((
                        Prompt::information_picture(
                            "Database",
                            "Successfully deleted all thumbnails from the database.",
                        ),
                        Pending::Nothing,
                    ));
                }
            }
            "KeepAwake" => {
                let mut on = env.services.keep_awake_enabled();
                let (text, tip) = self.styled(env, row, row.label.to_string());
                if caspar_widgets::checkbox(ui, &mut on, text)
                    .qt_tooltip(tip)
                    .changed()
                {
                    env.services.set_keep_awake(on);
                }
            }
            "LiveRunSheet" => {
                let mut on = env.services.live_run_sheet_enabled();
                let tip = session::live_run_sheet_tip(
                    &env.services.local_ipv4_addresses(),
                    env.services.sheet_cache_port(),
                );
                let (text, _) = self.styled(env, row, row.label.to_string());
                if caspar_widgets::checkbox(ui, &mut on, text)
                    .qt_tooltip(tip)
                    .changed()
                {
                    env.services.set_live_run_sheet(on);
                    if on {
                        env.services.start_web_server();
                    }
                }
            }
            "ServerReleaseNotice" => {
                let mut on = env.services.server_release_notice_enabled();
                if ui
                    .add(caspar_widgets::CheckBox::new(&mut on, row.label))
                    .qt_tooltip(catalog::tip(row))
                    .changed()
                {
                    env.services.set_server_release_notice(on);
                }
            }
            "WebServerAddress" => {
                let (items, mut index) = session::web_server_choices(
                    &env.services.local_ipv4_addresses(),
                    &env.backend.config("WebServerAddress"),
                );
                let before = index;
                caspar_widgets::ComboBox::from_id_salt("WebServerAddress")
                    // `addWidget(listen, row, 1, 1, 2)`.
                    .width(self.columns.pair)
                    .show_index(ui, &mut index, items.len(), |i| items[i].0.as_str())
                    .qt_tooltip(catalog::tip(row));
                if index != before {
                    let value = items[index].1.clone();
                    self.write(env, "WebServerAddress", &value);
                }
            }
            "LoudnessPreset" => {
                let target =
                    double_value(&env.backend.config("LoudnessTarget"), -40.0, -5.0, -23.0);
                let mut index = catalog::loudness_preset_index(target);
                let before = index;
                caspar_widgets::ComboBox::from_id_salt("LoudnessPreset").show_index(
                    ui,
                    &mut index,
                    catalog::LOUDNESS_PRESETS.len(),
                    |i| catalog::LOUDNESS_PRESETS[i].0,
                );
                if index != before {
                    let value = catalog::LOUDNESS_PRESETS[index].1;
                    if !value.is_nan() {
                        self.write(env, "LoudnessTarget", &qtcompat::fmt_f(value, 1));
                    }
                }
            }
            "ClockTimezone1" | "ClockTimezone2" => {
                let specials: &[&str] = if row.id == "ClockTimezone1" {
                    &["Local"]
                } else {
                    &["UTC", "Local"]
                };
                let fallback = row.tag.unwrap_or("Local");
                let mut stored = env.backend.config(row.id);
                if stored.is_empty() {
                    stored = fallback.to_string();
                }
                let shown = stored.clone();
                let mut chosen = None;
                caspar_widgets::ComboBox::from_id_salt(row.id)
                    .selected_text(shown)
                    // `addWidget(comboBoxTimezone, row, 1, 1, 2)`.
                    .width(self.columns.pair)
                    .show_ui(ui, |ui| {
                        for (text, data) in session::time_zone_choices(specials, chrono::Utc::now())
                        {
                            if ui.selectable_label(data == stored, text).clicked() {
                                chosen = Some(data);
                            }
                        }
                    });
                if let Some(data) = chosen {
                    self.write(env, row.id, &data);
                }
            }
            "k.preview" => {
                let colors = self.channel_color();
                ui.horizontal(|ui| {
                    for ch in 1..=5 {
                        let c = colors.color(ch);
                        egui::Frame::new()
                            .fill(Color32::from_rgb(c.r, c.g, c.b))
                            .corner_radius(3.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(" {ch} "))
                                        .color(Color32::WHITE)
                                        .strong(),
                                );
                            });
                    }
                });
            }
            "k.master" | "k.rundown" => {
                let customize = env.backend.config("CustomizeWidgetHeaders") == "true";
                let rows = catalog::header_rows();
                let wanted: Vec<_> = if row.id == "k.master" {
                    rows.into_iter().take(1).collect()
                } else {
                    let mut rest: Vec<_> = rows.into_iter().skip(1).collect();
                    if !customize {
                        rest.truncate(1);
                    }
                    rest
                };
                ui.vertical(|ui| {
                    for (label, keys) in wanted {
                        ui.horizontal(|ui| {
                            if !label.ends_with(':') || label.starts_with(' ') {
                                ui.label(label.trim());
                            }
                            let defaults = [
                                catalog::HEADER_LINE_DEFAULT,
                                catalog::HEADER_BLOCK_DEFAULT,
                                catalog::HEADER_TEXT_DEFAULT,
                            ];
                            for ((key, def), name) in
                                keys.iter().zip(defaults).zip(["Line", "Block", "Text"])
                            {
                                ui.label(name);
                                let color = color_value(&env.backend.config(key), def);
                                if let Some(chosen) = color_button(ui, color, false) {
                                    self.write(env, key, &chosen.name_hex_argb());
                                }
                            }
                        });
                    }
                });
            }
            "StreamQuality" => {
                let stored = qtcompat::to_int(&env.backend.config("StreamQuality")).unwrap_or(0);
                let mut quality = (100 - stored).clamp(0, 100);
                if ui
                    .add(
                        SpinBox::new(&mut quality)
                            .range(0..=100)
                            .width(self.columns.editor),
                    )
                    .changed()
                {
                    self.write(env, "StreamQuality", &(100 - quality).to_string());
                }
            }
            "t.try" => {
                let presets = env.services.stream_presets();
                let mut chosen = None;
                // A QComboBox shows its current item: the first preset
                // ("Default") until another is picked.
                let shown = presets
                    .get(self.stream_preset)
                    .map(|(name, _, _)| name.clone())
                    .unwrap_or_default();
                caspar_widgets::ComboBox::from_id_salt("stream preset")
                    .selected_text(shown)
                    .width(self.columns.span)
                    .show_ui(ui, |ui| {
                        for (index, (name, parameters, note)) in presets.iter().enumerate() {
                            if ui
                                .selectable_label(index == self.stream_preset, name)
                                .qt_tooltip(note)
                                .clicked()
                            {
                                self.stream_preset = index;
                                chosen = Some(parameters.clone());
                            }
                        }
                    });
                if let Some(parameters) = chosen {
                    // The preset goes into the Parameters field, which OK saves.
                    self.texts
                        .insert("StreamParameters".to_string(), parameters.clone());
                    self.ok_fields.text.insert("StreamParameters", parameters);
                }
            }
            _ => {}
        }
    }

    // ── Hand-built pages ────────────────────────────────────

    /// A key pressed while the button of setting `key` says "Press a key...":
    /// Esc keeps the old value, Backspace clears it, anything else is stored
    /// as the shortcut rules write it.
    fn capture_hotkey(
        &mut self,
        env: &mut Env,
        key: &str,
        k: egui::Key,
        modifiers: egui::Modifiers,
    ) {
        let text = if k == egui::Key::Escape && modifiers.is_none() {
            env.backend.config(key)
        } else if k == egui::Key::Backspace && modifiers.is_none() {
            String::new()
        } else {
            env.services.key_sequence_text(modifiers, k)
        };
        // A key Qt has no code for is not taken: keep listening.
        if !text.is_empty() || k == egui::Key::Backspace {
            env.backend.set_config(key, &text);
            env.services.hotkeys_changed();
            self.hotkey_capture = None;
        }
    }

    fn hotkeys_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        if let Some(key) = self.hotkey_capture.clone() {
            let pressed = ui.input(|i| {
                i.events.iter().find_map(|e| {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = e
                    {
                        Some((*key, *modifiers))
                    } else {
                        None
                    }
                })
            });
            if let Some((k, modifiers)) = pressed {
                self.capture_hotkey(env, &key, k, modifiers);
            }
        }
        // setupHotkeyTab's QGridLayout: the actions' column as wide as its
        // widest name, the two key fields sharing the rest (6 px apart, 22 px
        // high, rows 6 px apart), bold headers.
        let actions = catalog::HOTKEYS
            .iter()
            .map(|(shown, _, _)| caspar_common::qt_grid::text_width(ui, shown))
            .fold(caspar_common::qt_grid::text_width(ui, "Action"), f32::max);
        let gap = caspar_common::dialog::QT_LAYOUT_SPACING;
        let field = ((ui.available_width() - actions - gap * 2.0) / 2.0)
            .floor()
            .max(120.0);
        let bold = bold_font(ui);
        egui::Grid::new("hotkeys")
            .num_columns(3)
            .spacing([gap, gap])
            .min_col_width(actions)
            .show(ui, |ui| {
                ui.label(RichText::new("Action").font(bold.clone()));
                ui.label(RichText::new("Primary Hotkey").font(bold.clone()));
                ui.label(RichText::new("Alternative Hotkey").font(bold.clone()));
                ui.end_row();
                for (shown, suffix, _) in catalog::HOTKEYS {
                    ui.label(*shown);
                    for (key, which) in [
                        (format!("Hotkey{suffix}"), "Primary Hotkey"),
                        (format!("Hotkey{suffix}Alt"), "Alternative Hotkey"),
                    ] {
                        let capturing = self.hotkey_capture.as_deref() == Some(key.as_str());
                        let text = if capturing {
                            "Press a key...".to_string()
                        } else {
                            env.backend.config(&key)
                        };
                        // The button shows only the key: say whose key it is.
                        let name = if text.is_empty() {
                            format!("{shown} {which}: none")
                        } else {
                            format!("{shown} {which}: {text}")
                        };
                        if hotkey_field(ui, egui::vec2(field, 22.0), &text, capturing)
                            .accessible_name(name)
                            .clicked()
                        {
                            self.hotkey_capture = Some(key.clone());
                        }
                    }
                    ui.end_row();
                }
            });
        // `mainLayout->addWidget(restoreButton)`: across the page.
        let restore =
            egui::Button::new("Restore Defaults").min_size(egui::vec2(ui.available_width(), 23.0));
        if ui.add(restore).clicked() {
            self.restore_default_hotkeys(env);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Preview Modifier Key (hold):");
            let stored = env.backend.config("PreviewModifier");
            let mut current = if stored.is_empty() {
                "Shift".to_string()
            } else {
                stored.clone()
            };
            let modifiers = catalog::PREVIEW_MODIFIERS;
            let mut index = modifiers
                .iter()
                .position(|m| *m == current)
                .unwrap_or(usize::MAX);
            if caspar_widgets::ComboBox::from_id_salt("PreviewModifier")
                .selected_text(current.clone())
                .show_index(ui, &mut index, modifiers.len(), |i| modifiers[i])
                .changed()
            {
                current = modifiers[index].to_string();
            }
            if current != stored && !(stored.is_empty() && current == "Shift") {
                env.backend.set_config("PreviewModifier", &current);
                env.services.hotkeys_changed();
            }
        });
        let mut release = env.backend.config("HotkeyOnRelease") == "true";
        if ui
            .add(caspar_widgets::CheckBox::new(
                &mut release,
                catalog::row("HotkeyOnRelease").label,
            ))
            .changed()
        {
            env.backend
                .set_config("HotkeyOnRelease", if release { "true" } else { "false" });
            env.services.hotkeys_changed();
        }
        ui.label(RichText::new(catalog::row("h.releasehelp").label).color(HELP_COLOR));
        let mut panic = env.backend.config("PanicDoubleEsc") == "true";
        if ui
            .add(caspar_widgets::CheckBox::new(
                &mut panic,
                catalog::row("PanicDoubleEsc").label,
            ))
            .changed()
        {
            env.backend
                .set_config("PanicDoubleEsc", if panic { "true" } else { "false" });
            env.services.hotkeys_changed();
        }
        ui.horizontal(|ui| {
            ui.label("Second Esc within:");
            let mut ms = int_value(
                &env.backend.config("PanicDoubleEscMs"),
                200,
                3000,
                IntRead::Strict(500),
            );
            let response = ui.add(
                // panicWindow->setSingleStep(100)
                SpinBox::new(&mut ms)
                    .range(200..=3000)
                    .step(100.0)
                    .suffix(" ms"),
            );
            // `setSingleStep(100)` (SettingsDialog.cpp); the field menu too.
            if response.changed() {
                env.backend.set_config("PanicDoubleEscMs", &ms.to_string());
            }
            response.qt_tooltip(catalog::row("PanicDoubleEscMs").tip);
        });
        ui.label(RichText::new(catalog::row("h.panichelp").label).color(HELP_COLOR));
    }

    fn servers_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        ui.label(RichText::new("CasparCG").strong());
        let devices = env.backend.devices();
        let cells: Vec<Vec<String>> = devices.iter().map(device_cells).collect();
        let open = settings_table(
            ui,
            "settings-servers",
            &mut self.device_view,
            &cells,
            &DEVICE_TABLE_TITLES,
            &DEVICE_TABLE_SIZES,
            egui::vec2(535.0, 561.0),
            devices.is_empty(),
        )
        .and_then(|row| devices.get(row).cloned());
        if let Some(model) = open {
            self.child = Some(Child::Device(
                DeviceDialog::new(DeviceForm::edit(&model)),
                Some(model.id),
            ));
        }
        ui.horizontal(|ui| {
            // toolButtonAddDevice / RemoveDevice / ImportDevice: 33x22
            // pictures from the style sheet, the tool tip is the name.
            if list_button(ui, true, "Add", "Add CasparCG Server") {
                self.child = Some(Child::Device(
                    DeviceDialog::new(DeviceForm::default()),
                    None,
                ));
            }
            // The tool button is always enabled; removeDevice does nothing
            // without a selected row.
            if list_button(ui, true, "Remove", "Remove CasparCG Server") {
                self.remove_device(env);
            }
            // Import sits at the page's right edge (x 612 of 655).
            let import = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    list_button(ui, true, "Import", "Import CasparCG Servers")
                })
                .inner;
            if import {
                self.importing = true;
            }
        });
        if self.importing {
            let text = match self.import_text.clone() {
                Some(text) => std::task::Poll::Ready(Some(text)),
                None => import_file_text(env.services),
            };
            if let std::task::Poll::Ready(text) = text {
                self.importing = false;
                if let Some(text) = text {
                    self.child = Some(Child::Import(ImportDeviceDialog::new(&text)));
                }
            }
        }
    }

    fn osc_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        self.rows_ui(ui, env, "OSC");
        let outputs = env.backend.osc_outputs();
        let cells: Vec<Vec<String>> = outputs.iter().map(osc_cells).collect();
        // checkEmptyOscOutputList: a firebrick frame with no outputs.
        let open = settings_table(
            ui,
            "settings-osc-outputs",
            &mut self.osc_view,
            &cells,
            &OSC_TABLE_TITLES,
            &OSC_TABLE_SIZES,
            egui::vec2(535.0, 251.0),
            outputs.is_empty(),
        )
        .and_then(|row| outputs.get(row).cloned());
        if let Some(model) = open {
            // The original looks the row up again by address.
            let model = env
                .backend
                .osc_output_by_address(&model.address)
                .unwrap_or(model);
            self.child = Some(Child::Osc(
                OscOutputDialog::new(OscOutputForm::edit(&model)),
                Some(model.id),
            ));
        }
        ui.horizontal(|ui| {
            if list_button(ui, true, "Add", "Add OSC Output") {
                self.child = Some(Child::Osc(
                    OscOutputDialog::new(OscOutputForm::default()),
                    None,
                ));
            }
            // Always enabled; removeOscOutput does nothing without a selected row.
            if list_button(ui, true, "Remove", "Remove OSC Output") {
                self.remove_osc_output(env);
            }
        });
    }

    fn gpi_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        group_heading(ui, "GPI Device", false);
        egui::Grid::new("gpi device").num_columns(2).show(ui, |ui| {
            for id in ["GpiSerialPort", "GpiBaudRate"] {
                let row = catalog::row(id);
                self.row_label(ui, env, row);
                self.row_editor(ui, env, row);
                ui.end_row();
            }
        });
        group_heading(ui, "GPI Input", true);
        egui::Grid::new("gpi inputs").num_columns(3).show(ui, |ui| {
            // The original's page has eight inputs (comboBoxAction1-8).
            for i in 0..self.gpi.len().min(8) {
                ui.label(format!("GPI Input {}:", i + 1));
                let port = self.gpi[i];
                let mut edge = if port.rising_edge { 0 } else { 1 };
                let mut action = PlayoutType::ALL
                    .iter()
                    .position(|p| *p == port.action)
                    .unwrap_or(0);
                // The action on the left and the edge beside it, as the
                // original's form places them.
                caspar_widgets::ComboBox::from_id_salt(("gpi action", i))
                    .selected_text(GPI_ACTIONS[action])
                    .width(GPI_FIELD_WIDTH)
                    .show_ui(ui, |ui| {
                        for (n, a) in GPI_ACTIONS.iter().enumerate() {
                            ui.selectable_value(&mut action, n, *a);
                        }
                    })
                    .response
                    .accessible_name(format!("GPI Input {} Action", i + 1));
                caspar_widgets::ComboBox::from_id_salt(("gpi edge", i))
                    .selected_text(EDGES[edge])
                    .width(GPI_FIELD_WIDTH)
                    .show_ui(ui, |ui| {
                        for (n, e) in EDGES.iter().enumerate() {
                            ui.selectable_value(&mut edge, n, *e);
                        }
                    })
                    .response
                    .accessible_name(format!("GPI Input {} Edge", i + 1));
                self.set_gpi(env, i, edge == 0, PlayoutType::ALL[action]);
                ui.end_row();
            }
        });
        group_heading(ui, "GPI Output", true);
        egui::Grid::new("gpo outputs")
            .num_columns(3)
            .show(ui, |ui| {
                for i in 0..self.gpo.len() {
                    ui.label(format!("GPI Output {}:", i + 1));
                    let port = self.gpo[i];
                    let mut edge = if port.rising_edge { 0 } else { 1 };
                    let mut pulse = port.pulse_length_millis;
                    caspar_widgets::ComboBox::from_id_salt(("gpo edge", i))
                        .selected_text(EDGES[edge])
                        .width(GPI_FIELD_WIDTH)
                        .show_ui(ui, |ui| {
                            for (n, e) in EDGES.iter().enumerate() {
                                ui.selectable_value(&mut edge, n, *e);
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.label("Pulse Length:");
                        ui.add(
                            SpinBox::new(&mut pulse)
                                .range(1..=10000)
                                .width(GPI_PULSE_WIDTH),
                        );
                        ui.label("milliseconds");
                    });
                    self.set_gpo(env, i, edge == 0, pulse);
                    ui.end_row();
                }
            });
    }

    fn layout_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        // The tab's `QVBoxLayout`: the saved-layouts box, the editor, the
        // Panel Sizing box and the two check boxes, 6 px apart, each as wide
        // as the page. The tab is built in code, so its layout has the
        // style's 9 px margins, not the .ui pages' 10.
        ui.spacing_mut().item_spacing.y = caspar_common::dialog::QT_LAYOUT_SPACING;
        ui.add_space(-1.0);
        if self.layout_bar.ui(ui, env.backend, env.rules, env.services) {
            self.layout_editor.load(env.backend, env.panels);
            self.ok_fields.panel_sizes = panel_sizing(env.backend, env.panels);
            self.ok_fields.check.insert(
                "ShowEmptyPanels",
                env.backend.config("ShowEmptyPanels") == "true",
            );
            env.services.fire_rebuild_layout();
        }
        self.layout_editor.ui(ui, env.panels);
        // `panelSizingGroup`: a QGridLayout spaced out (margins 10, 18, 10,
        // 10; 8 px apart) whose two columns share the box, the combo boxes
        // filling theirs.
        let sizes = &mut self.ok_fields.panel_sizes;
        caspar_common::group_box::group_box(
            ui,
            "Panel Sizing",
            caspar_common::group_box::SPACED_OUT_MARGINS,
            |ui| {
                use caspar_common::qt_grid::{Col, QtGrid};
                let mut grid =
                    QtGrid::with_spacing(ui, &[Col::Fill, Col::Fill], egui::vec2(8.0, 8.0));
                let line = caspar_common::dialog::qt_line_height(ui);
                grid.row(ui, line, |r| {
                    r.label(0, "Panel", egui::Align::Min);
                    r.label(1, "Size Mode", egui::Align::Min);
                });
                for (id, name, mode) in sizes.iter_mut() {
                    grid.row(ui, 22.0, |r| {
                        r.label(0, name.as_str(), egui::Align::Min);
                        let width = r.rect(1, 1).width();
                        r.cell(1, 1, |ui| {
                            let mut index = catalog::SIZE_MODES
                                .iter()
                                .position(|(_, d)| d == mode)
                                .unwrap_or(0);
                            caspar_widgets::ComboBox::from_id_salt(("size", id.as_str()))
                                .selected_text(catalog::SIZE_MODES[index].0)
                                .width(width)
                                .show_ui(ui, |ui| {
                                    for (n, (shown, _)) in catalog::SIZE_MODES.iter().enumerate() {
                                        ui.selectable_value(&mut index, n, *shown);
                                    }
                                })
                                .response
                                .accessible_name(format!("{name} Size Mode"));
                            *mode = catalog::SIZE_MODES[index].1.to_string();
                        });
                    });
                }
                grid.finish(ui);
            },
        );
        let mut empty = self
            .ok_fields
            .check
            .get("ShowEmptyPanels")
            .copied()
            .unwrap_or(false);
        if ui
            .add(caspar_widgets::CheckBox::new(
                &mut empty,
                "Show empty panel columns",
            ))
            .changed()
        {
            self.ok_fields.check.insert("ShowEmptyPanels", empty);
        }
        let row = catalog::row("ShowLegacyPanels");
        let mut legacy = env.backend.config("ShowLegacyPanels") == "true";
        if ui
            .add(caspar_widgets::CheckBox::new(&mut legacy, row.label))
            .qt_tooltip(catalog::tip(row))
            .changed()
        {
            env.backend
                .set_config("ShowLegacyPanels", if legacy { "true" } else { "false" });
            self.layout_editor.load(env.backend, env.panels);
            self.simple_editor.load(env.backend, env.panels);
        }
    }

    fn simple_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        // smVBox: the note, the saved-layouts box, the editor and the Button
        // Grid box, 6 px apart. The tab is built in code: the style's 9 px
        // margins.
        ui.spacing_mut().item_spacing.y = caspar_common::dialog::QT_LAYOUT_SPACING;
        ui.add_space(-1.0);
        ui.label(catalog::row("m.intro").label);
        if self.simple_bar.ui(ui, env.backend, env.rules, env.services) {
            self.simple_editor.load(env.backend, env.panels);
            env.services.fire_rebuild_layout();
        }
        // The editor is added with stretch 1: its lists take what the page
        // has left above the Button Grid box (60 px and 6 px of spacing) and
        // the page's bottom margin.
        let height = ui.available_height() - 60.0 - 6.0 - 10.0;
        self.simple_editor.ui_filling(ui, env.panels, height);
        // `smButtonsGroup`: a QHBoxLayout spaced out (margins 10, 18, 10,
        // 10; 8 px apart), the two check boxes then a stretch.
        let checks = &mut self.ok_fields.check;
        caspar_common::group_box::group_box(
            ui,
            "Button Grid",
            caspar_common::group_box::SPACED_OUT_MARGINS,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for key in ["SimpleModeShowPlayStop", "SimpleModeShowPreview"] {
                        let row = catalog::row(key);
                        let mut on = checks.get(key).copied().unwrap_or(true);
                        let mut response = caspar_widgets::checkbox(ui, &mut on, row.label);
                        if !catalog::tip(row).is_empty() {
                            response = response.qt_tooltip(catalog::tip(row));
                        }
                        if response.changed() {
                            checks.insert(key, on);
                        }
                    }
                });
            },
        );
    }

    fn ok_text(&mut self, ui: &mut Ui, key: &'static str, placeholder: &str) {
        let row = catalog::ROWS.iter().find(|r| r.id == key);
        let text = self.ok_fields.text.entry(key).or_default();
        // A line edit in a group's grid stretches to the group's right edge;
        // GitHub API sits mid-row at the .ui width, the token leaves room for
        // Generate after it.
        let width = match key {
            "RelayGitHubApi" => 113.0,
            "TemplatePushToken" => {
                fill_width(ui, 340.0)
                    - caspar_common::qt_grid::text_width(ui, "Generate")
                    - 22.0
                    - 8.0
            }
            _ => fill_width(ui, 340.0),
        };
        let mut response = ui.add(
            caspar_common::text_field::TextField::singleline(text)
                .hint_text(placeholder)
                .desired_width(width),
        );
        if let Some(row) = row {
            if !catalog::tip(row).is_empty() {
                response = response.qt_tooltip(catalog::tip(row));
            }
        }
        let _ = response;
    }

    fn ok_int(
        &mut self,
        ui: &mut Ui,
        key: &'static str,
        min: i32,
        max: i32,
        step: i32,
        suffix: &str,
    ) {
        let value = self.ok_fields.int.entry(key).or_insert(min);
        let response = ui.add(
            SpinBox::new(value)
                .range(min..=max)
                .step(f64::from(step).max(1.0))
                .suffix(suffix),
        );
        if let Some(row) = catalog::ROWS.iter().find(|r| r.id == key) {
            response.qt_tooltip(catalog::tip(row));
        }
    }

    fn ok_check(&mut self, ui: &mut Ui, key: &'static str) {
        let row = catalog::row(key);
        let on = self.ok_fields.check.entry(key).or_insert(false);
        let response = caspar_widgets::checkbox(ui, on, row.label);
        if !catalog::tip(row).is_empty() {
            response.qt_tooltip(catalog::tip(row));
        }
    }

    /// A `QGroupBox` with `spaceOutGroup`'s layout (margins 10, 18, 10, 10;
    /// 8 px apart): no frame, its title over the top edge, and its line edits
    /// reaching its right edge ([`fill_width`]), as the C++ grids stretch
    /// them.
    fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
        ui.add_space(6.0);
        caspar_common::group_box::group_box(
            ui,
            title,
            caspar_common::group_box::SPACED_OUT_MARGINS,
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                let right = ui.max_rect().right();
                ui.data_mut(|d| d.insert_temp(fill_right_id(), right));
                add(ui);
                ui.data_mut(|d| d.remove::<f32>(fill_right_id()));
            },
        );
    }

    fn sheets_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        Self::group(ui, "Cache Service", |ui| {
            egui::Grid::new("sheets cache")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Service URL:");
                    self.ok_text(
                        ui,
                        "SheetsCacheUrl",
                        "http://localhost:3000/local_server.php",
                    );
                    ui.end_row();
                    ui.label("Reads per minute:");
                    self.ok_int(ui, "SheetsQuotaPerMinute", 1, 6000, 1, "");
                    ui.end_row();
                });
        });
        let app_dir = env.services.application_dir();
        let mut clear = false;
        let (button_text, enabled) = {
            let (count, bytes) = env.services.cached_sheet_count();
            session::sheet_cache_button(count, bytes)
        };
        Self::group(ui, "Host The Cache In This Client", |ui| {
            self.ok_check(ui, "SheetsHostCache");
            egui::Grid::new("sheets host")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Port:");
                    self.ok_int(ui, "SheetsHostCachePort", 1, 65535, 1, "");
                    ui.end_row();
                    ui.label("Cache folder:");
                    self.ok_text(
                        ui,
                        "SheetsCacheDirectory",
                        &format!("{app_dir}/sheets_data"),
                    );
                    ui.end_row();
                });
            self.ok_check(ui, "SheetsCacheBypass");
            let tip = "Deletes the cached sheet files. Nothing is lost that a read will not fetch again \u{2014}\nthe next request for each tab goes to the sheet and warms it back up.";
            clear = ui
                .add_enabled(enabled, egui::Button::new(button_text))
                .qt_tooltip(tip)
                .clicked();
        });
        if clear {
            let (count, _) = env.services.cached_sheet_count();
            if count == 0 {
                env.services.status(
                    "The sheet cache is already empty",
                    DEFAULT_STATUS_TIMEOUT_MS,
                    false,
                );
            } else {
                // setText, then setInformativeText under it.
                let informative = format!(
                    "{}\n\nEach tab is read from the sheet again the next time something asks for it, so this costs reads rather than data.",
                    env.services.sheet_cache_directory()
                );
                self.prompt = Some((
                    Prompt::question(
                        "Clear Sheet Cache",
                        format!("Delete {count} cached sheet file(s)?"),
                    )
                    .with_informative(informative)
                    .with_buttons(Buttons::YesCancel)
                    .with_default(Answer::Cancel),
                    Pending::ClearSheetCache,
                ));
            }
        }
        let mut rescan = false;
        let mut writes: Vec<(usize, Option<String>, Option<bool>)> = Vec::new();
        Self::group(ui, "Template Projects", |ui| {
            ui.label(RichText::new(catalog::row("e.projectshelp").label).color(HELP_COLOR));
            if self.sheet_projects.is_empty() {
                ui.label(
                    RichText::new("No project.js found under any device's template path.")
                        .color(Color32::from_rgba_unmultiplied(140, 140, 140, 200)),
                );
            }
            for (i, (project, key, local, found)) in self.sheet_projects.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(&project.name).qt_tooltip(&project.folder);
                    let key_tip = format!(
                        "The API key in {}/project.js. Written as you type, so a half-typed key is a half-typed key on disk. Templates pick it up the next time they load.",
                        project.folder
                    );
                    if ui.add(caspar_common::text_field::TextField::singleline(key).hint_text("Google API key")).qt_tooltip(key_tip).changed() {
                        writes.push((i, Some(key.trim().to_string()), None));
                    }
                    let tip = if *found {
                        format!(
                            "local = {} \u{2014} ticked, this project's templates read the cache at localhost",
                            if *local { "true" } else { "false" }
                        )
                    } else {
                        format!(
                            "No 'local = true/false' in {}/project.js, so there is nothing to switch.",
                            project.folder
                        )
                    };
                    let mut on = *local;
                    if ui.add_enabled(*found, caspar_widgets::CheckBox::new(&mut on, "Use cache")).qt_tooltip(tip).changed() {
                        writes.push((i, None, Some(on)));
                    }
                });
            }
            rescan = ui.button("Rescan").clicked();
        });
        for (i, key, local) in writes {
            let (project, _, current, _) = &mut self.sheet_projects[i];
            if let Some(key) = key {
                if let Err(error) = env.services.write_api_key(&project.folder, &key) {
                    env.services.status(&error, 6000, true);
                }
            }
            if let Some(on) = local {
                match env.services.write_local_flag(&project.folder, on) {
                    Ok(()) => {
                        *current = on;
                        let line = format!(
                            "{}: local = {}",
                            project.name,
                            if on { "true" } else { "false" }
                        );
                        env.services.status(&line, DEFAULT_STATUS_TIMEOUT_MS, false);
                    }
                    Err(error) => env.services.status(&error, 6000, true),
                }
            }
        }
        if rescan {
            self.rescan_sheet_projects(env);
        }
        Self::group(ui, "Warming", |ui| {
            egui::Grid::new("sheets warm")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Treat a tab as stale after:");
                    self.ok_int(ui, "SheetsWarmStaleSeconds", 1, 3600, 1, " s");
                    ui.end_row();
                    ui.label("Space refreshes by:");
                    self.ok_int(ui, "SheetsWarmSpacingMs", 0, 60000, 100, " ms");
                    ui.end_row();
                });
            ui.label(RichText::new(catalog::row("e.warmhelp").label).color(HELP_COLOR));
        });
        Self::group(ui, "Strain Reporting", |ui| {
            ui.label(RichText::new(catalog::row("e.strainhelp").label).color(HELP_COLOR));
            ui.horizontal(|ui| {
                ui.label("Report to URL:");
                self.ok_text(
                    ui,
                    "SheetsStrainReportUrl",
                    "leave empty to publish nothing",
                );
            });
        });
    }

    fn templates_ui(&mut self, ui: &mut Ui, env: &mut Env) {
        ui.add(
            egui::Label::new(bold_runs_job(ui, catalog::row("x.intro").label, HELP_COLOR)).wrap(),
        );
        let root = env.services.templates_root();
        let mut generate = false;
        Self::group(ui, "Accept Template Pushes", |ui| {
            self.ok_check(ui, "TemplatePushEnabled");
            egui::Grid::new("push").num_columns(2).show(ui, |ui| {
                ui.label("Token:");
                ui.horizontal(|ui| {
                    self.ok_text(ui, "TemplatePushToken", "press Generate");
                    generate = ui.button("Generate").clicked();
                });
                ui.end_row();
                ui.label("Install into:");
                self.ok_text(ui, "TemplatePushPath", &root);
                ui.end_row();
            });
            ui.label(RichText::new(catalog::row("x.pushhelp").label).color(HELP_COLOR));
        });
        if generate {
            let token = env.services.new_token();
            self.ok_fields.text.insert("TemplatePushToken", token);
        }

        let (mut test, mut check_now, mut get_packs) = (false, false, false);
        Self::group(ui, "Pull Packs From A Relay Or GitHub", |ui| {
            self.ok_check(ui, "RelayEnabled");
            egui::Grid::new("relay").num_columns(2).show(ui, |ui| {
                ui.label("Source:");
                self.ok_text(
                    ui,
                    "RelayUrl",
                    "https://example.com/relay/relay.php   or   github:owner/repo",
                );
                ui.end_row();
                ui.label("Token:");
                self.ok_text(
                    ui,
                    "RelayToken",
                    "read-only token for whichever source is above",
                );
                ui.end_row();
                ui.label("");
                ui.label(RichText::new(catalog::row("x.tokenhelp").label).color(HELP_COLOR));
                ui.end_row();
                ui.label("Check every:");
                ui.horizontal(|ui| {
                    self.ok_int(ui, "RelayPollMinutes", 1, 1440, 1, " min");
                    ui.label("Files per check:");
                    self.ok_int(ui, "RelayFilesPerPoll", 1, 5000, 1, "");
                    ui.label("GitHub API:");
                    self.ok_text(ui, "RelayGitHubApi", "https://api.github.com");
                });
                ui.end_row();
                ui.label("Packs:");
                ui.horizontal_top(|ui| {
                    ScrollArea::vertical()
                        .id_salt("packs")
                        .max_height(120.0)
                        .show_qt(ui, |ui| {
                            let rows: Vec<egui::Response> = self
                                .ok_fields
                                .relay_packs
                                .iter_mut()
                                .map(|item| {
                                    caspar_widgets::checkbox(ui, &mut item.ticked, &item.text)
                                })
                                .collect();
                            // A QListWidget of checkable rows: the keys move
                            // the current row (and type ahead); Space ticks,
                            // which the focused check box does itself.
                            let mut model = item_view::Rows::list(
                                self.ok_fields
                                    .relay_packs
                                    .iter()
                                    .enumerate()
                                    .map(|(i, p)| (i, p.text.clone())),
                            );
                            let list_id = egui::Id::unique("settings-relay-packs");
                            if std::mem::take(&mut self.lists_refilled.1) {
                                item_view::forget(ui.ctx(), list_id);
                            }
                            item_view::focused_rows(ui, list_id, &rows, &mut model, &LIST);
                        });
                    get_packs = ui
                        .button("Get packs")
                        .qt_tooltip("Ask the source which packs it has. Installs nothing.")
                        .clicked();
                });
                ui.end_row();
                ui.label("");
                ui.label(RichText::new(&self.ok_fields.relay_packs_line).color(HELP_COLOR));
                ui.end_row();
            });
            self.ok_check(ui, "RelayPacksLocal");
            ui.horizontal(|ui| {
                test = ui
                    .button("Test")
                    .qt_tooltip("Reach the source and say what it is. Writes nothing.")
                    .clicked();
                check_now = ui
                    .button("Check now")
                    .qt_tooltip("Check now and install anything that differs.")
                    .clicked();
            });
            ui.label(RichText::new(catalog::row("x.private").label).strong());
            ui.label(RichText::new(catalog::row("x.relayhelp").label).color(HELP_COLOR));
            ui.label(&self.relay_status);
        });
        if test {
            self.ok_fields.apply_relay_fields(env.backend);
            self.relay_status = "Asking the relay...".into();
            env.services.relay_ping();
        }
        if check_now {
            self.ok_fields.apply_relay_fields(env.backend);
            if !env.services.relay_check_now() {
                self.relay_status = "Already checking, or nothing is configured.".into();
            }
        }
        if get_packs {
            self.ok_fields.apply_relay_fields(env.backend);
            self.ok_fields.relay_packs_line = "Asking the source...".into();
            env.services.relay_list_packs();
        }

        let mut push = false;
        Self::group(ui, "Push From This Client (Master)", |ui| {
            self.ok_check(ui, "RelayMaster");
            ui.horizontal(|ui| {
                ui.label("Write token:");
                self.ok_text(
                    ui,
                    "RelayPushToken",
                    "a second GitHub token with Contents: read and write - not the pull token",
                );
            });
            // Always enabled, as the original's: RepoPublisher says what is
            // missing when this machine is not the master.
            let push_tip =
                "Read the repository, show what differs, ask for a commit message, then send.";
            push = ui
                .button("Push my changes...")
                .qt_tooltip(push_tip)
                .clicked();
            ui.label(RichText::new(catalog::row("x.masterhelp").label).color(HELP_COLOR));
            ui.label(&self.push_status);
        });
        if push {
            // applyRelayFields, then applyMasterFields.
            self.ok_fields.apply_relay_fields(env.backend);
            env.backend
                .set_config("RelayMaster", self.ok_fields.flag("RelayMaster"));
            env.backend
                .set_config("RelayPushToken", &self.ok_fields.text("RelayPushToken"));
            self.push_status = "Reading the repository...".into();
            env.services.repo_prepare();
        }

        let mut test_check_in = false;
        Self::group(ui, "Report Back To A Relay", |ui| {
            egui::Grid::new("checkin").num_columns(2).show(ui, |ui| {
                ui.label("Report to:");
                self.ok_text(
                    ui,
                    "RelayCheckInUrl",
                    "optional - a relay address, for the estate view",
                );
                ui.end_row();
                ui.label("Download token:");
                self.ok_text(
                    ui,
                    "RelayCheckInToken",
                    "the relay's DOWNLOAD_TOKEN, from line 60 of relay.php - not the GitHub token",
                );
                ui.end_row();
                ui.label("Report at least every:");
                ui.horizontal(|ui| {
                    let value = self.ok_fields.int.entry("RelayCheckInHeartbeat").or_insert(0);
                    let response = ui.add(heartbeat_spin(value));
                    response.qt_tooltip(catalog::row("RelayCheckInHeartbeat").tip);
                    test_check_in = ui
                        .button("Test")
                        .qt_tooltip("Reach the address above with the token above and say what answered.\nWrites nothing, and tells you if the token is the wrong one of the two.")
                        .clicked();
                });
                ui.end_row();
            });
            ui.label(&self.check_in_status);
            ui.label(RichText::new(catalog::row("x.checkinhelp").label).color(HELP_COLOR));
        });
        if test_check_in {
            env.backend
                .set_config("RelayCheckInUrl", &self.ok_fields.text("RelayCheckInUrl"));
            env.backend.set_config(
                "RelayCheckInToken",
                &self.ok_fields.text("RelayCheckInToken"),
            );
            self.check_in_status = "Asking the relay...".into();
            env.services.relay_ping_check_in();
        }

        let sources = env.services.update_sources();
        let mut check_updates = false;
        Self::group(ui, "Update This Client", |ui| {
            egui::Grid::new("update").num_columns(2).show(ui, |ui| {
                ui.label("Update source:");
                caspar_widgets::ComboBox::from_id_salt("UpdateSource")
                    .selected_text(self.ok_fields.update_source.clone())
                    // `addWidget(comboUpdateSource, 0, 1, 1, 2)`: to the
                    // group's edge.
                    .width(fill_width(ui, 300.0))
                    .show_ui(ui, |ui| {
                        for source in &sources {
                            ui.selectable_value(
                                &mut self.ok_fields.update_source,
                                source.clone(),
                                source,
                            );
                        }
                    })
                    .response
                    .qt_tooltip(catalog::tip(catalog::row("UpdateSource")));
                ui.end_row();
                ui.label("Update token:");
                self.ok_text(
                    ui,
                    "UpdateToken",
                    "only needed if that repository is private",
                );
                ui.end_row();
            });
            check_updates = ui
                .button("Check for Updates...")
                .qt_tooltip("The same as Help -> Check for Updates.")
                .clicked();
            ui.label(RichText::new(catalog::row("x.updatehelp").label).color(HELP_COLOR));
        });
        if check_updates {
            env.services.open_update_dialog();
        }
    }
}

/// A text row's placeholder: the catalog's, except the two server release
/// rows, whose `addTextSetting` placeholders are `ServerReleases::GITHUB_API`
/// and `ServerReleases::NIGHTLY_ROOT` (the addresses used when they are
/// empty).
pub fn text_placeholder(services: &dyn SettingsServices, id: &str, catalog: &str) -> String {
    match id {
        "ServerReleasesUrl" => services.server_releases_api(),
        "ServerNightliesUrl" => services.server_nightlies_root(),
        _ => catalog.to_string(),
    }
}

/// `spinBoxRelayHeartbeat`: 0 to 10080 minutes, with 0 shown as its special
/// value text.
fn heartbeat_spin(value: &mut i32) -> SpinBox<'_> {
    SpinBox::new(value)
        .range(0..=10080)
        .special_value_text(HEARTBEAT_SPECIAL)
        .suffix(HEARTBEAT_SUFFIX)
}

const HEARTBEAT_SPECIAL: &str = "only when something changes";
const HEARTBEAT_SUFFIX: &str = " minutes";

/// `QSpinBox::textFromValue` with `setSpecialValueText`: the minimum shows the
/// text (what `heartbeat_spin` shows; kept for the tests that pin the wording).
#[cfg(test)]
fn heartbeat_text(minutes: i32) -> String {
    if minutes == 0 {
        HEARTBEAT_SPECIAL.to_string()
    } else {
        format!("{minutes}{HEARTBEAT_SUFFIX}")
    }
}

/// The server and OSC output lists' `QToolButton`s (33x22): the style
/// sheet's `image: url(<name>.png)` and `:hover` `<name>Hover.png`, no text.
/// `tip` is the tool tip and the name screen readers (and tests) find it by.
fn list_button(ui: &mut Ui, enabled: bool, name: &str, tip: &str) -> bool {
    let look = caspar_common::images::ToolButtonLook::from_visuals(ui.visuals());
    caspar_common::images::tool_button(
        ui,
        enabled,
        egui::vec2(33.0, 22.0),
        &format!("{name}.png"),
        &format!("{name}Hover.png"),
        tip,
        look,
    )
    .clicked()
}

/// `showImportDeviceDialog`: `./CasparCG.xml` when it is there, else the file
/// the user picks; `None` when the picker is cancelled, pending while it is
/// up.
pub fn import_file_text(services: &mut dyn SettingsServices) -> std::task::Poll<Option<String>> {
    let mut path = "./CasparCG.xml".to_string();
    if !std::path::Path::new(&path).exists() {
        match services.choose_file("Import CasparCG Servers", "", "CasparCG (*.xml)") {
            std::task::Poll::Pending => return std::task::Poll::Pending,
            std::task::Poll::Ready(None) => return std::task::Poll::Ready(None),
            std::task::Poll::Ready(Some(chosen)) => path = chosen,
        }
    }
    if path.is_empty() {
        return std::task::Poll::Ready(None);
    }
    std::task::Poll::Ready(Some(crate::device_dialog::read_import_file(
        &std::fs::read(&path).unwrap_or_default(),
    )))
}

/// A colour swatch that opens a picker; `Some` when a colour was chosen.
fn color_button(ui: &mut Ui, color: Rgba, alpha: bool) -> Option<Rgba> {
    let mut rgba = Color32::from_rgba_unmultiplied(
        color.r,
        color.g,
        color.b,
        if alpha { color.a } else { 255 },
    );
    let alpha_mode = if alpha {
        egui::color_picker::Alpha::BlendOrAdditive
    } else {
        egui::color_picker::Alpha::Opaque
    };
    let response = egui::color_picker::color_edit_button_srgba(ui, &mut rgba, alpha_mode);
    if response.changed() {
        let [r, g, b, a] = rgba.to_srgba_unmultiplied();
        Some(Rgba::new(r, g, b, if alpha { a } else { 255 }))
    } else {
        None
    }
}

/// The intro's rich text as plain lines: tags dropped, `<br>` kept as breaks.
/// The intro's rich text as the `QLabel` shows it: runs of plain and
/// `<b>` text, `<br>` as a line break, `&mdash;` as the dash.
pub fn bold_runs(html: &str) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = Vec::new();
    let mut bold = false;
    let mut rest = html;
    while !rest.is_empty() {
        let (text, after) = match rest.find('<') {
            Some(at) => (&rest[..at], Some(&rest[at..])),
            None => (rest, None),
        };
        if !text.is_empty() {
            let text = text.replace("&mdash;", "\u{2014}");
            match runs.last_mut() {
                Some((t, b)) if *b == bold => t.push_str(&text),
                _ => runs.push((text, bold)),
            }
        }
        let Some(after) = after else { break };
        let end = after.find('>').map_or(after.len(), |e| e + 1);
        match after[..end].to_ascii_lowercase().as_str() {
            "<b>" => bold = true,
            "</b>" => bold = false,
            "<br>" => match runs.last_mut() {
                Some((t, b)) if *b == bold => t.push('\n'),
                _ => runs.push(("\n".into(), bold)),
            },
            _ => {}
        }
        rest = &after[end..];
    }
    runs
}

/// [`bold_runs`] laid out in the body font, bold runs in the window's bold
/// face, all in `colour`.
fn bold_runs_job(ui: &Ui, html: &str, colour: egui::Color32) -> egui::text::LayoutJob {
    let plain = egui::TextStyle::Body.resolve(ui.style());
    let bold = caspar_common::panel_tabs::bold_font(ui, plain.size);
    let mut job = egui::text::LayoutJob::default();
    for (text, is_bold) in bold_runs(html) {
        let font = if is_bold { bold.clone() } else { plain.clone() };
        job.append(&text, 0.0, egui::TextFormat::simple(font, colour));
    }
    job
}

/// A `QListWidget`, single selection.
const LIST: item_view::Config = item_view::Config::list(item_view::Mode::Single);

#[cfg(test)]
#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "tests walk egui's painted shapes, picking the few kinds they check"
)]
mod tests {
    use super::*;
    use crate::mock::{MemoryBackend, RecordingServices};
    use crate::rules::{CommonLayoutRules, CommonPanels};

    struct Fixture {
        backend: MemoryBackend,
        services: RecordingServices,
        rules: CommonLayoutRules,
        panels: CommonPanels,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                backend: MemoryBackend::new(),
                services: RecordingServices::default(),
                rules: CommonLayoutRules,
                panels: CommonPanels,
            }
        }

        fn env(&mut self) -> Env<'_> {
            Env {
                backend: &mut self.backend,
                services: &mut self.services,
                rules: &self.rules,
                panels: &self.panels,
            }
        }
    }

    #[test]
    fn gpio_changes_are_logged_as_qdebug_spaces_them() {
        caspar_log::capture::start();
        let mut backend = MemoryBackend::new();
        backend.set_config("GpiSerialPort", " COM3 ");
        backend.set_config("GpiBaudRate", "9600");
        log_gpi_device(&backend);
        log_gpo(GpoPortModel {
            port: 2,
            rising_edge: true,
            pulse_length_millis: 100,
        });
        assert_eq!(
            caspar_log::capture::taken(),
            [
                "[D] GPO Device changed -- Serial port:  \"COM3\"  Baud rate:  9600",
                "[D] GPO  2  changed -- rising edge:  true  pulse length:  100 ms",
            ]
        );
    }

    #[test]
    fn check_boxes_read_like_the_original() {
        assert!(!check_value("", "true", "false", Read::IsOn));
        assert!(check_value("", "true", "false", Read::UnsetOrOn));
        assert!(!check_value("no", "true", "false", Read::UnsetOrOn));
        assert!(check_value("", "grow", "fit", Read::NotOff));
        assert!(!check_value("fit", "grow", "fit", Read::NotOff));
    }

    #[test]
    fn spin_boxes_fall_back_or_clamp() {
        assert_eq!(int_value("", 1, 200, IntRead::Strict(10)), 10);
        assert_eq!(int_value("500", 1, 200, IntRead::Strict(10)), 10);
        assert_eq!(int_value("abc", 1, 200, IntRead::Strict(10)), 10);
        assert_eq!(int_value("20", 1, 200, IntRead::Strict(10)), 20);
        assert_eq!(int_value("", 50, 1000, IntRead::Clamp(200)), 200);
        assert_eq!(int_value("abc", 50, 1000, IntRead::Clamp(200)), 50);
        assert_eq!(int_value("5000", 50, 1000, IntRead::Clamp(200)), 1000);
        assert_eq!(double_value("-0.5", -20.0, 0.0, -0.1), -0.5);
        assert_eq!(double_value("3", -20.0, 0.0, -0.1), -0.1);
    }

    #[test]
    fn combos_fall_back_to_the_default() {
        let units = catalog::DELAY_UNITS;
        assert_eq!(combo_index(units, "Frames", Some("Milliseconds")), 0);
        assert_eq!(combo_index(units, "", Some("Milliseconds")), 1);
        assert_eq!(combo_index(units, "junk", None), 0);
    }

    #[test]
    fn sliders_store_the_real_value() {
        assert_eq!(slider_position("137.5", 0, 3600, 1375, 10.0), 1375);
        assert_eq!(slider_position("", 0, 3600, 1375, 10.0), 1375);
        assert_eq!(slider_position("0.65", 0, 100, 65, 100.0), 65);
        assert_eq!(slider_text(1375, 10.0), "137.5");
        assert_eq!(slider_text(120, 1.0), "120");
        assert_eq!(slider_stored(65, 100.0), "0.65");
        assert_eq!(slider_stored(1200, 10.0), "120");
    }

    // difference: panel-settings/osc-input-ports-stream-port-repository
    #[test]
    fn empty_ports_write_their_defaults() {
        assert_eq!(osc_port_text("OscMonitorPort", "  "), "6250");
        assert_eq!(osc_port_text("OscControlPort", ""), "3250");
        assert_eq!(osc_port_text("OscWebSocketPort", ""), "4250");
        assert_eq!(osc_port_text("OscMonitorPort", " 7000 "), "7000");
    }

    #[test]
    fn writes_drive_what_they_drive() {
        let mut f = Fixture::new();
        f.backend.set_config("AutoRefreshLibrary", "true");
        f.backend.set_config("RefreshLibraryInterval", "30");
        after_write("RefreshLibraryInterval", &f.backend, &mut f.services);
        after_write("DelayType", &f.backend, &mut f.services);
        after_write("PVWButtonColor", &f.backend, &mut f.services);
        after_write("Theme", &f.backend, &mut f.services);
        assert_eq!(
            f.services.calls,
            vec![
                "auto refresh library true 30000",
                "invalidate rundown config",
                "unit settings changed",
                "appearance changed",
            ]
        );
    }

    // difference: panel-settings/sheetswarmspacingms-set-0-reads-back-1500
    #[test]
    fn ok_fields_fall_back_when_not_above_zero() {
        let mut f = Fixture::new();
        f.backend.set_config("SheetsWarmSpacingMs", "0");
        f.backend.set_config("SheetsQuotaPerMinute", "120");
        let fields = OkFields::load(&f.backend, &f.services, &f.panels);
        assert_eq!(fields.int["SheetsWarmSpacingMs"], 1500);
        assert_eq!(fields.int["SheetsQuotaPerMinute"], 120);
        assert_eq!(fields.int["SheetsHostCachePort"], 3000);
        assert!(fields.check["SimpleModeShowPlayStop"]);
        assert!(!fields.check["ShowEmptyPanels"]);
    }

    // difference: panel-settings/first-ok-fresh-database-rebuilds-layout
    // difference: panel-settings/changing-simple-mode-layout-key-ok
    #[test]
    fn ok_writes_the_ok_only_fields_and_rebuilds_only_for_layout() {
        let mut f = Fixture::new();
        // A first OK on a fresh database writes the layout keys (as the
        // original's saveToConfig does); the second has nothing to rebuild.
        {
            let mut env = f.env();
            SettingsDialog::open(&mut env, "").accept(&mut env);
        }
        f.services.calls.clear();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "");
        dialog
            .ok_fields
            .text
            .insert("SheetsCacheUrl", "  http://cache/  ".into());
        dialog
            .ok_fields
            .check
            .insert("SimpleModeShowPreview", false);
        dialog
            .ok_fields
            .text
            .insert("StreamParameters", " -codec x ".into());
        let outcome = dialog.accept(&mut env);
        assert_eq!(
            outcome,
            Outcome::Accepted {
                restart: vec![],
                reopen: String::new()
            }
        );
        assert_eq!(f.backend.config("SheetsCacheUrl"), "http://cache/");
        assert_eq!(f.backend.config("SimpleModeShowPreview"), "false");
        assert_eq!(f.backend.config("StreamParameters"), "-codec x");
        assert_eq!(f.backend.config("SheetsWarmStaleSeconds"), "30");
        // SimpleModeShowPreview is one of LayoutPreset's simple-scope keys, so
        // changing it rebuilds the window, as in the original.
        assert!(f.services.calls.iter().any(|c| c == "rebuild layout"));

        // An OK that changes no layout key rebuilds nothing.
        f.services.calls.clear();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "");
        dialog
            .ok_fields
            .check
            .insert("SimpleModeShowPreview", false);
        dialog.accept(&mut env);
        assert!(!f.services.calls.iter().any(|c| c == "rebuild layout"));
    }

    #[test]
    fn heartbeat_zero_shows_the_special_value_text() {
        assert_eq!(heartbeat_text(0), "only when something changes");
        assert_eq!(heartbeat_text(60), "60 minutes");
    }

    #[test]
    fn startup_settings_ask_for_a_restart() {
        let mut f = Fixture::new();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "General");
        dialog.write(&mut env, "Theme", "Light");
        match dialog.accept(&mut env) {
            Outcome::Accepted { restart, .. } => assert_eq!(restart, vec!["Theme".to_string()]),
            other @ Outcome::Open | other @ Outcome::Cancelled => panic!("{other:?}"),
        }
        assert!(restart_question(&["Theme".into()]).starts_with("These changes take effect"));
    }

    #[test]
    fn cancel_puts_settings_back() {
        let mut f = Fixture::new();
        f.backend.set_config("UndoHistoryLimit", "50");
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "Rundown");
        assert_eq!(dialog.section_name(), "Rundown");
        dialog.write(&mut env, "UndoHistoryLimit", "70");
        assert_eq!(dialog.cancel(&mut env), Outcome::Cancelled);
        assert_eq!(f.backend.config("UndoHistoryLimit"), "50");
    }

    // difference: panel-settings/dialogs-egui-modals-windows
    #[test]
    fn reset_section_accepts_and_names_the_section() {
        let mut f = Fixture::new();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "Audio");
        let outcome = dialog
            .answer(&mut env, Pending::Reset("Audio".into()), Answer::Yes)
            .unwrap();
        assert_eq!(
            outcome,
            Outcome::Accepted {
                restart: vec![],
                reopen: "Audio".into()
            }
        );
    }

    // difference: panel-settings/hotkeys-captured-button
    #[test]
    fn a_hotkey_button_captures_keeps_on_esc_and_clears_on_backspace() {
        let mut f = Fixture::new();
        f.backend.set_config("HotkeyStop", "F9");
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "Hotkeys");
        let none = egui::Modifiers::NONE;

        dialog.hotkey_capture = Some("HotkeyStop".into());
        dialog.capture_hotkey(&mut env, "HotkeyStop", egui::Key::Escape, none);
        assert_eq!(env.backend.config("HotkeyStop"), "F9");
        assert_eq!(dialog.hotkey_capture, None);

        dialog.hotkey_capture = Some("HotkeyStop".into());
        dialog.capture_hotkey(
            &mut env,
            "HotkeyStop",
            egui::Key::F5,
            egui::Modifiers::COMMAND,
        );
        assert_eq!(
            env.backend.config("HotkeyStop"),
            env.services
                .key_sequence_text(egui::Modifiers::COMMAND, egui::Key::F5)
        );

        dialog.hotkey_capture = Some("HotkeyStop".into());
        dialog.capture_hotkey(&mut env, "HotkeyStop", egui::Key::Backspace, none);
        assert_eq!(env.backend.config("HotkeyStop"), "");
        assert_eq!(dialog.hotkey_capture, None);
    }

    #[test]
    fn restore_default_hotkeys_resets_the_toggles_too() {
        let mut f = Fixture::new();
        f.backend.set_config("HotkeyStop", "F9");
        f.backend.set_config("PanicDoubleEsc", "true");
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "Hotkeys");
        dialog.restore_default_hotkeys(&mut env);
        assert_eq!(f.backend.config("HotkeyStop"), "F1");
        assert_eq!(f.backend.config("HotkeyToggleAutostep"), "Ctrl+Shift+N");
        assert_eq!(f.backend.config("PanicDoubleEsc"), "false");
        assert_eq!(f.backend.config("PreviewModifier"), "Shift");
        assert!(f.services.calls.iter().any(|c| c == "hotkeys changed"));
    }

    #[test]
    fn a_gpi_change_is_written_once() {
        let mut f = Fixture::new();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "Control");
        let before = dialog.gpi[2];
        dialog.set_gpi(&mut env, 2, before.rising_edge, before.action);
        dialog.set_gpi(&mut env, 2, !before.rising_edge, PlayoutType::Clear);
        let calls: Vec<_> = f
            .services
            .calls
            .iter()
            .filter(|c| c.starts_with("setup gpi"))
            .collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(f.backend.gpi_ports()[2].action, PlayoutType::Clear);
    }

    #[test]
    fn search_jumps_to_the_part() {
        let mut f = Fixture::new();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "");
        dialog.set_search("bandwidth", env.backend);
        let hit = dialog.hits.first().cloned().expect("a hit");
        dialog.go_to(&hit);
        assert_eq!(dialog.section_name(), "Panels");
        assert_eq!(dialog.part_name(), "Panels");
        assert_eq!(dialog.found.as_deref(), Some("NdiBandwidth"));
    }

    /// A new search clears the results list (`searchResults->clear()`):
    /// the row the old results had current is not current among the new.
    #[test]
    fn a_new_search_starts_the_results_list_again() {
        let mut f = Fixture::new();
        let mut env = f.env();
        let mut dialog = SettingsDialog::open(&mut env, "");
        let ctx = egui::Context::default();
        let id = egui::Id::unique("settings-search-results");
        let frame = |dialog: &mut SettingsDialog, env: &mut Env| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = dialog.ui(ui, env);
            });
            output.textures_delta.clear();
        };
        dialog.set_search("o", env.backend);
        assert!(dialog.hits.len() > 3);
        frame(&mut dialog, &mut env);
        let rows = item_view::Rows::list((0..dialog.hits.len()).map(|i| (i, String::new())));
        let mut view = item_view::stored(&ctx, id);
        view.set_current(&rows, &LIST, &3);
        ctx.data_mut(|d| d.insert_temp(id, view));
        frame(&mut dialog, &mut env);
        assert_eq!(item_view::stored(&ctx, id).current(), Some(&3));
        dialog.set_search("os", env.backend);
        frame(&mut dialog, &mut env);
        let view = item_view::stored(&ctx, id);
        assert_eq!(view.current(), None);
        assert!(view.selected().is_empty());
    }

    #[test]
    fn import_asks_for_a_file_when_there_is_none_here() {
        let mut services = RecordingServices::default();
        assert_eq!(
            import_file_text(&mut services),
            std::task::Poll::Ready(None)
        );
        assert_eq!(
            services.calls,
            vec!["choose file Import CasparCG Servers  CasparCG (*.xml)"]
        );
    }

    #[test]
    fn browse_fills_the_field_and_cancel_leaves_it() {
        let mut services = RecordingServices::default();
        let mut dialog = DeviceDialog::new(DeviceForm::default());
        dialog.form.media_path = "/old".into();
        dialog.browse = Some(crate::device_dialog::Browse::MediaPath);
        dialog.run_browse(&mut services);
        assert_eq!(dialog.form.media_path, "/old");
        assert!(dialog.browse.is_none());
        services.chosen_path = Some("/srv/media".into());
        dialog.browse = Some(crate::device_dialog::Browse::MediaPath);
        dialog.run_browse(&mut services);
        assert_eq!(dialog.form.media_path, "/srv/media");
        assert_eq!(
            services.calls[0],
            "choose directory Select Media Folder /old"
        );
    }

    #[test]
    fn browse_waits_while_the_picker_is_up() {
        let mut services = RecordingServices {
            picker_up: true,
            ..RecordingServices::default()
        };
        let mut dialog = DeviceDialog::new(DeviceForm::default());
        dialog.browse = Some(crate::device_dialog::Browse::TemplatePath);
        dialog.run_browse(&mut services);
        dialog.run_browse(&mut services);
        assert!(dialog.browse.is_some());
        services.picker_up = false;
        services.chosen_path = Some("/srv/templates".into());
        dialog.run_browse(&mut services);
        assert_eq!(dialog.form.template_path, "/srv/templates");
        assert!(dialog.browse.is_none());
    }

    #[test]
    fn import_waits_while_the_picker_is_up() {
        let mut services = RecordingServices {
            picker_up: true,
            ..RecordingServices::default()
        };
        assert_eq!(import_file_text(&mut services), std::task::Poll::Pending);
    }

    #[test]
    fn the_intro_keeps_its_bold_runs() {
        assert_eq!(
            bold_runs("<b>Getting</b> is &mdash; <b>push</b>, x<br><br><b>Up</b> y"),
            [
                ("Getting".to_string(), true),
                (" is \u{2014} ".to_string(), false),
                ("push".to_string(), true),
                (", x\n\n".to_string(), false),
                ("Up".to_string(), true),
                (" y".to_string(), false),
            ]
        );
        let runs = bold_runs(catalog::row("x.intro").label);
        let bold: Vec<&str> = runs.iter().filter(|r| r.1).map(|r| r.0.as_str()).collect();
        assert_eq!(
            bold,
            [
                "Getting templates here",
                "push",
                "pull",
                "Updating the client itself"
            ]
        );
        // Drawn in the window's bold face when the theme has loaded it.
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let regular = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts
            .families
            .insert(egui::FontFamily::Name("OpenSans-Bold".into()), regular);
        ctx.set_fonts(fonts);
        let mut families = Vec::new();
        for _ in 0..2 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let job = bold_runs_job(ui, "<b>a</b>b", HELP_COLOR);
                families = job
                    .sections
                    .iter()
                    .map(|s| s.format.font_id.family.clone())
                    .collect();
            });
            out.drop_without_applying_deltas();
        }
        assert_eq!(
            families,
            [
                egui::FontFamily::Name("OpenSans-Bold".into()),
                egui::FontFamily::Proportional
            ]
        );
    }

    // ── tools/check-settings-tabs.py ─────────────────────────────

    /// Draw one frame of `draw` into a window `height` points tall and return
    /// how far down the drawing reached.
    fn drawn_bottom(height: f32, mut draw: impl FnMut(&mut Ui)) -> f32 {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, height));
        let mut bottom = 0.0;
        // Two passes: egui sizes some widgets from the previous frame.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                draw(ui);
                bottom = ui.min_rect().bottom();
            });
            output.drop_without_applying_deltas();
        }
        bottom
    }

    /// Every Settings page scrolls. The original's tabs built in code each had
    /// to call scrollableTab(), and one that did not drew its rows on top of
    /// one another once it stopped fitting (the Templates tab did). Here every
    /// page goes through the one ScrollArea in `SettingsDialog::ui`, so this
    /// checks the behaviour instead of the call: in a window too short for the
    /// page, the dialog still ends inside the window. (It found two: the
    /// section list did not scroll, and a page with part tabs overran by the
    /// height of the tabs, pushing the info line out of the window.)
    /// Item 120: every control on every Settings page has a name a screen
    /// reader can read out.
    #[test]
    fn every_settings_page_names_its_controls() {
        let mut f = Fixture::new();
        let mut found = Vec::new();
        for (s, (section, parts)) in SECTIONS.iter().enumerate() {
            for (p, part) in parts.iter().enumerate() {
                let mut dialog = SettingsDialog::open(&mut f.env(), section);
                dialog.section = s;
                dialog.part = p;
                let mut env = f.env();
                let ctx = egui::Context::default();
                ctx.enable_accesskit();
                let screen =
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 4000.0));
                let mut tree = None;
                for _ in 0..2 {
                    let input = egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        let _ = dialog.ui(ui, &mut env);
                        // As the window does at the end of every frame.
                        caspar_common::accessible::name_from_neighbours(ui.ctx());
                    });
                    output.textures_delta.clear();
                    tree = output.platform_output.accesskit_update;
                }
                for unnamed in caspar_common::accessible::audit(&tree.expect("AccessKit is on")) {
                    found.push(format!("{section} > {part}: {unnamed:?}"));
                }
            }
        }
        assert!(
            found.is_empty(),
            "{} unnamed controls:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    /// Item 362: the server and OSC output lists' Add/Remove/Import buttons
    /// are the original's pictures (Add.png, Remove.png, Import.png), no
    /// text, named by their tool tips.
    #[test]
    fn list_buttons_are_pictures_named_by_their_tips() {
        let mut f = Fixture::new();
        for (section, s, p, names) in [
            (
                "Servers",
                7,
                0,
                &[
                    "Add CasparCG Server",
                    "Remove CasparCG Server",
                    "Import CasparCG Servers",
                ][..],
            ),
            (
                "Control",
                8,
                0,
                &["Add OSC Output", "Remove OSC Output"][..],
            ),
        ] {
            assert_eq!(SECTIONS[s].0, section);
            let mut dialog = SettingsDialog::open(&mut f.env(), section);
            dialog.section = s;
            dialog.part = p;
            let mut env = f.env();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 740.0));
            let mut last = None;
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let _ = dialog.ui(ui, &mut env);
                });
                output.textures_delta.clear();
                last = Some(output);
            }
            let output = last.unwrap();
            let tree = output
                .platform_output
                .accesskit_update
                .expect("AccessKit is on");
            let buttons: Vec<(String, egui::Rect)> = tree
                .nodes
                .iter()
                .filter(|(_, n)| n.role() == egui::accesskit::Role::Button)
                .filter_map(|(_, n)| {
                    let b = n.bounds()?;
                    Some((
                        n.label()?.to_string(),
                        egui::Rect::from_min_max(
                            egui::pos2(b.x0 as f32, b.y0 as f32),
                            egui::pos2(b.x1 as f32, b.y1 as f32),
                        ),
                    ))
                })
                .collect();
            let mut texts = Vec::new();
            let mut pictures = Vec::new();
            for clipped in &output.shapes {
                match &clipped.shape {
                    egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                    egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                        pictures.push(m.calc_bounds())
                    }
                    _ => {}
                }
            }
            for name in names {
                let (_, rect) = buttons
                    .iter()
                    .find(|(n, _)| n == name)
                    .unwrap_or_else(|| panic!("no button named {name:?}: {buttons:?}"));
                assert_eq!(rect.size(), egui::vec2(33.0, 22.0), "{name}");
                assert!(
                    pictures
                        .iter()
                        .any(|p| (p.center() - rect.center()).length() < 1.0
                            && p.size() == egui::vec2(16.0, 16.0)),
                    "{name} has no centred 16x16 picture"
                );
                assert!(
                    !texts.iter().any(|t| t == name),
                    "{name} is painted as text"
                );
            }
        }
    }

    #[test]
    fn every_settings_page_scrolls_in_a_short_window() {
        const HEIGHT: f32 = 320.0;
        let mut f = Fixture::new();
        let mut overflowing = Vec::new();
        for (s, (section, parts)) in SECTIONS.iter().enumerate() {
            for (p, part) in parts.iter().enumerate() {
                let mut dialog = SettingsDialog::open(&mut f.env(), section);
                dialog.section = s;
                dialog.part = p;
                let mut env = f.env();
                let bottom = drawn_bottom(HEIGHT, |ui| {
                    let _ = dialog.ui(ui, &mut env);
                });
                assert!(
                    bottom <= HEIGHT + 1.0,
                    "the {part} page ({section}) does not scroll: it draws down to {bottom} in a window {HEIGHT} tall"
                );
                // The same page drawn bare, to know the test had something to scroll.
                let bare = drawn_bottom(HEIGHT, |ui| dialog.page_ui(ui, &mut env));
                if bare > HEIGHT {
                    overflowing.push(*part);
                }
            }
        }
        // If no page outgrew the window, the check above proved nothing.
        assert!(
            overflowing.len() >= 5,
            "only {overflowing:?} are taller than the test window: make it shorter"
        );
    }

    /// The section list (a QListWidget) takes Page Up/Down like
    /// `QListView::moveCursor`: by its visible height, here at two window
    /// heights, and the new current row's page shows.
    #[test]
    fn page_keys_move_the_section_list_by_its_height() {
        fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => {}
            }
        }
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut after_one_page = Vec::new();
        for height in [150.0, 700.0] {
            let mut f = Fixture::new();
            let mut dialog = SettingsDialog::open(&mut f.env(), "");
            let mut env = f.env();
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, height));
            let mut frame = |dialog: &mut SettingsDialog, events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let _ = dialog.ui(ui, &mut env);
                });
                output.textures_delta.clear();
                let mut out = Vec::new();
                for clipped in &output.shapes {
                    texts(&clipped.shape, &mut out);
                }
                out
            };
            let drawn = frame(&mut dialog, Vec::new());
            let first = SECTIONS[0].0;
            let (_, rect) = drawn
                .iter()
                // The list's row, not the page's title of the same name.
                .filter(|(t, r)| t == first && r.left() < 190.0)
                .max_by(|a, b| a.1.top().total_cmp(&b.1.top()))
                .expect("the first section is drawn")
                .clone();
            let at = rect.center();
            frame(&mut dialog, vec![egui::Event::PointerMoved(at)]);
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(&mut dialog, vec![press(true), press(false)]);
            frame(&mut dialog, Vec::new());
            assert_eq!(dialog.section, 0);
            frame(&mut dialog, vec![key(egui::Key::PageDown)]);
            let one = dialog.section;
            frame(&mut dialog, Vec::new());
            frame(&mut dialog, vec![key(egui::Key::PageDown)]);
            let two = dialog.section;
            assert!(
                one > 0 && (two > one || two == SECTIONS.len() - 1),
                "{height}: {one} {two}"
            );
            frame(&mut dialog, Vec::new());
            frame(&mut dialog, vec![key(egui::Key::PageUp)]);
            assert!(dialog.section < two || two == 0, "{height}");
            after_one_page.push(one);
        }
        // The short list moves fewer rows than the tall one, which shows
        // every section and so goes to the last.
        assert!(after_one_page[0] < after_one_page[1], "{after_one_page:?}");
        assert_eq!(after_one_page[1], SECTIONS.len() - 1);
    }

    /// The section list takes a QListWidget's keys (work item 395): arrows,
    /// Home/End, and type-ahead, where a repeated letter searches the whole
    /// input (`QAbstractItemView::keyboardSearch`; only trees step through
    /// rows by a repeated letter).
    #[test]
    fn the_section_list_takes_arrows_and_type_ahead() {
        fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => {}
            }
        }
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut f = Fixture::new();
        let mut dialog = SettingsDialog::open(&mut f.env(), "");
        let mut env = f.env();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |dialog: &mut SettingsDialog, events: Vec<egui::Event>| {
            time += 1.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let _ = dialog.ui(ui, &mut env);
            });
            output.textures_delta.clear();
            let mut out = Vec::new();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut out);
            }
            out
        };
        let drawn = frame(&mut dialog, Vec::new());
        let (_, rect) = drawn
            .iter()
            .filter(|(t, r)| t == SECTIONS[0].0 && r.left() < 190.0)
            .max_by(|a, b| a.1.top().total_cmp(&b.1.top()))
            .expect("the first section is drawn")
            .clone();
        let at = rect.center();
        frame(&mut dialog, vec![egui::Event::PointerMoved(at)]);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut dialog, vec![press(true), press(false)]);
        frame(&mut dialog, Vec::new());
        frame(&mut dialog, vec![key(egui::Key::ArrowDown)]);
        assert_eq!(dialog.section, 1, "Down");
        frame(&mut dialog, vec![key(egui::Key::End)]);
        assert_eq!(dialog.section, SECTIONS.len() - 1, "End");
        frame(&mut dialog, vec![key(egui::Key::Home)]);
        assert_eq!(dialog.section, 0, "Home");
        frame(&mut dialog, vec![egui::Event::Text("s".into())]);
        assert_eq!(SECTIONS[dialog.section].0, "Servers");
        // A pause, then "s" again: the next row starting with it.
        frame(&mut dialog, vec![egui::Event::Text("s".into())]);
        assert_eq!(SECTIONS[dialog.section].0, "Sharing");
        frame(&mut dialog, vec![egui::Event::Text("s".into())]);
        assert_eq!(SECTIONS[dialog.section].0, "Simple Mode");
    }
}
