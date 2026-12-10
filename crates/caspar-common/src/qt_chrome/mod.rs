//! Scroll bars, tooltips, item-view rows and keyboard focus drawn the way the
//! client's style sheets make Qt draw them (item 385).
//!
//! egui draws all four its own way: floating or 6 px bars that brighten
//! under the pointer and jump to a click, tooltips under the widget in the
//! window colour after 0.5 s, hover fills on list rows, and the pressed look
//! on whatever has keyboard focus. The original draws:
//!
//! * scroll bars from the theme's `QScrollBar` rules: 12 px with gradients
//!   and a 6 px rounded handle in Curve and Light, 16 px with a 4 px inset
//!   handle in Flat, no hover or pressed look, page steps on a click
//!   ([`scroll`]);
//! * tooltips as Fusion's (Windows': `windowsvista`) tip label: pale yellow
//!   (`ToolTipBase`), black text and a 1 px black frame, 3 px margins, the
//!   `QToolTip { font-size }` of the theme, never wrapped unless the text is
//!   rich, placed at the pointer plus (2, cursor height), after 700 ms
//!   still, at once within 2 s of another, hidden after
//!   `10 s + 40 ms` per character over 100 ([`tip`]);
//! * item-view rows with no hover fill in trees and tables, Fusion's hover
//!   panel in plain lists, the theme's selection fill, and Fusion's focus
//!   panel on the current row when it is not selected ([`rows`]);
//! * no focus mark on buttons, check boxes, combo boxes and tool buttons
//!   (only a line edit shows its selection and cursor).
//!
//! The numbers come from `oracle/qt_chrome` (Qt 6.4, the client's sheets);
//! `crates/caspar-ui/tests/qt_chrome.rs` holds this module to them. The
//! theme stores its look in the context with [`install`]; without one,
//! Flat's is used.

pub mod raster;
pub mod rows;
pub mod scroll;
pub mod tip;

use egui::{Color32, Context, Id, Ui};

pub use raster::{Brush, QtBox, Rgba};
pub use rows::{item_row, ItemKind, RowLook};
pub use scroll::{BarLook, Orientation};
pub use tip::{QtTip, TipLook};

/// Everything a theme says about the four.
#[derive(Clone, Debug, PartialEq)]
pub struct Chrome {
    /// The vertical scroll bar.
    pub scroll_v: BarLook,
    /// The horizontal scroll bar.
    pub scroll_h: BarLook,
    /// Tooltips.
    pub tip: TipLook,
    /// Rows of trees, lists and tables.
    pub rows: RowLook,
}

fn chrome_id() -> Id {
    Id::unique("caspar_common::qt_chrome::chrome")
}

/// Stores a theme's look for every panel to draw with, and sets egui's
/// scroll bar room and tooltip timing to match it.
pub fn install(ctx: &Context, chrome: Chrome) {
    let scroll = scroll::egui_scroll_style(&chrome);
    ctx.all_styles_mut(|style| {
        style.spacing.scroll = scroll;
        style.interaction.tooltip_delay = tip::WAKE_UP_MS / 1000.0;
        style.interaction.tooltip_grace_time = tip::FALL_ASLEEP_MS / 1000.0;
        style.interaction.show_tooltips_only_when_still = true;
    });
    ctx.data_mut(|d| d.insert_temp(chrome_id(), std::sync::Arc::new(chrome)));
    // The controls' own lists (combo box pop-ups) get the same bars.
    caspar_widgets::set_scroll_show(
        ctx,
        std::sync::Arc::new(|ui, area, add| {
            area.show_qt(ui, add);
        }),
    );
}

/// The look the theme stored, or Flat's.
pub fn chrome(ctx: &Context) -> std::sync::Arc<Chrome> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<Chrome>>(chrome_id()))
        .unwrap_or_else(|| std::sync::Arc::new(Chrome::flat()))
}

/// A [`egui::ScrollArea`] whose bars are Qt's.
pub trait QtScrollArea: Sized {
    /// [`egui::ScrollArea::show`] with Qt's bars.
    fn show_qt<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
    /// [`egui::ScrollArea::show_rows`] with Qt's bars.
    fn show_rows_qt<R>(
        self,
        ui: &mut Ui,
        row_height: f32,
        total_rows: usize,
        add: impl FnOnce(&mut Ui, std::ops::Range<usize>) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
    /// [`egui::ScrollArea::show_viewport`] with Qt's bars.
    fn show_viewport_qt<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui, egui::Rect) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
}

fn qt_source(area: egui::ScrollArea) -> egui::ScrollArea {
    area.scroll_source(egui::scroll_area::ScrollSource {
        scroll_bar: false,
        ..Default::default()
    })
}

impl QtScrollArea for egui::ScrollArea {
    fn show_qt<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        let content = std::cell::Cell::new(None);
        let mut out = qt_source(self).show(ui, |ui| {
            let r = add(ui);
            scroll::apply_pending(ui);
            content.set(Some(ui.scope_id()));
            r
        });
        scroll::paint_bars(ui, &mut out, content.get());
        out
    }

    fn show_rows_qt<R>(
        self,
        ui: &mut Ui,
        row_height: f32,
        total_rows: usize,
        add: impl FnOnce(&mut Ui, std::ops::Range<usize>) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        let content = std::cell::Cell::new(None);
        let mut out = qt_source(self).show_rows(ui, row_height, total_rows, |ui, rows| {
            let r = add(ui, rows);
            scroll::apply_pending(ui);
            content.set(Some(ui.scope_id()));
            r
        });
        scroll::paint_bars(ui, &mut out, content.get());
        out
    }

    fn show_viewport_qt<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui, egui::Rect) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        let content = std::cell::Cell::new(None);
        let mut out = qt_source(self).show_viewport(ui, |ui, viewport| {
            let r = add(ui, viewport);
            scroll::apply_pending(ui);
            content.set(Some(ui.scope_id()));
            r
        });
        scroll::paint_bars(ui, &mut out, content.get());
        out
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r, g, b, 255]
}

impl Chrome {
    /// Flat's, as `Stylesheets/Flat/Default.css` and Qt 6.4's Fusion draw
    /// them on Linux: the fallback before a theme is installed.
    pub fn flat() -> Chrome {
        let bar_v = QtBox {
            fill: Brush::Solid(rgb(28, 28, 28)),
            border: [0.0, 0.0, 0.0, 1.0],
            border_color: rgb(65, 65, 65),
            radius: 0.0,
        };
        let bar_h = QtBox {
            border: [1.0, 0.0, 0.0, 0.0],
            ..bar_v.clone()
        };
        let page = QtBox {
            fill: Brush::Solid(rgb(28, 28, 28)),
            ..QtBox::default()
        };
        let handle = QtBox {
            fill: Brush::Solid(rgb(65, 65, 65)),
            border: [4.0; 4],
            border_color: rgb(28, 28, 28),
            radius: 0.0,
        };
        Chrome {
            scroll_v: BarLook {
                extent: 16.0,
                arrow: 17.0,
                bar: bar_v,
                page: page.clone(),
                handle: handle.clone(),
                handle_min: 50.0,
            },
            scroll_h: BarLook {
                extent: 16.0,
                arrow: 17.0,
                bar: bar_h,
                page,
                handle,
                handle_min: 50.0,
            },
            tip: TipLook::fusion(11.0),
            rows: RowLook {
                tree_hover: None,
                list_hover: Some(Color32::from_rgb(25, 25, 25)),
                selection: Color32::from_rgb(39, 50, 70),
                table_selection: Color32::from_rgb(70, 115, 195),
                selected_text: Color32::from_rgb(255, 255, 255),
                focus_fill_top: Color32::from_rgb(25, 25, 25),
                focus_fill_bottom: Color32::from_rgb(25, 25, 25),
                focus_line: Color32::from_rgb(18, 18, 18),
                row_height: 17.0,
            },
        }
    }
}
