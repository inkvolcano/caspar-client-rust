//! Drawing Qt's widget `QFileDialog` (`qfiledialog.ui`) with the client's
//! stylesheet, and its mouse and keys. Sizes are the oracle's
//! (`oracle/file_dialog`, Qt 6.4.2 with the client's 12 px font):
//! 11 px margins, 6 px spacing, 22 px rows and tool buttons, a 106 px
//! sidebar, 23 px header and 19 px rows, 26 px sidebar rows.

use caspar_common::tool_tip::QtToolTip;
use std::collections::HashMap;

use eframe::egui;
use std::path::PathBuf;

use egui::{Align2, Color32, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Vec2};

use super::icons::{self, Builtin, IconLookup, Picture};
use super::model::{LookIn, Mode, Model, Outcome, Root, ViewMode};
use crate::color::ToColor32;
use crate::theme::{Palette, Theme};
use caspar_common::button_box::{Icon, MessageSpec, StandardButton};
use caspar_common::dialog::MessageBox;

/// `QDialog`'s layout margins.
pub const MARGIN: f32 = 11.0;
/// The grid's spacing.
pub const SPACING: f32 = 6.0;
/// Combo boxes, line edit and tool buttons.
pub const ROW: f32 = 22.0;
/// The sidebar's width at the start (`QSidebar::sizeHint`).
pub const SIDEBAR: f32 = 106.0;
/// The splitter handle.
pub const HANDLE: f32 = 4.0;
/// The tree's header.
pub const HEADER: f32 = 23.0;
/// A file row.
pub const ROW_HEIGHT: f32 = 19.0;
/// A sidebar row (24 px icons).
pub const SIDE_ROW: f32 = 26.0;
/// The horizontal scroll bar under the list.
pub const SCROLL_BAR: f32 = 16.0;
/// The header sections at the start: `createWidgets` measures them with
/// `QFontMetrics(q->font())`, the application font before the stylesheet's
/// size applies (`QFont("Open Sans")`, 12 pt = 16 px).
pub const SECTIONS: [f32; 4] = [323.0, 76.0, 81.0, 136.0];
/// The dialog's first size for each theme (`sizeHint` after the stylesheet).
pub fn initial_size(theme: Theme) -> Vec2 {
    match theme {
        Theme::Flat => Vec2::new(621.0, 408.0),
        _ => Vec2::new(621.0, 406.0),
    }
}

/// A push button's height: Flat's padding makes it 23 px, Curve's and
/// Light's 22.
fn button_height(theme: Theme) -> f32 {
    match theme {
        Theme::Flat => 23.0,
        _ => 22.0,
    }
}

/// The rectangles of every part for a dialog of `size`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// "Look in:".
    pub look_in_label: Rect,
    /// The Look in combo box.
    pub look_in: Rect,
    /// Back, Forward, Parent Directory, Create New Folder, List View, Detail View.
    pub tools: [Rect; 6],
    /// The sidebar.
    pub sidebar: Rect,
    /// The file list's frame.
    pub view: Rect,
    /// "File name:" / "Directory:".
    pub file_name_label: Rect,
    /// The line edit.
    pub file_name: Rect,
    /// The accept button.
    pub accept: Rect,
    /// Cancel.
    pub cancel: Rect,
    /// "Files of type:".
    pub file_type_label: Rect,
    /// The Files of type combo box.
    pub file_type: Rect,
}

impl Layout {
    /// The grid of `qfiledialog.ui` for `size`, a label column `label` wide,
    /// buttons `button` wide and `button_h` high, the sidebar `sidebar` wide.
    pub fn new(size: Vec2, label: f32, button: f32, button_h: f32, sidebar: f32) -> Layout {
        let rect =
            |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        let right = size.x - MARGIN;
        let field_x = MARGIN + label + SPACING;
        let mut tools = [Rect::NOTHING; 6];
        for (i, tool) in tools.iter_mut().enumerate() {
            let x = right - (6 - i) as f32 * ROW - (5 - i) as f32 * SPACING;
            *tool = rect(x, MARGIN, ROW, ROW);
        }
        let look_in = rect(field_x, MARGIN, tools[0].min.x - SPACING - field_x, ROW);
        let box_h = 2.0 * button_h + SPACING;
        let bottom_y = size.y - MARGIN - box_h;
        let box_x = right - button;
        let split_y = MARGIN + ROW + SPACING;
        let split_h = (bottom_y - SPACING - split_y).max(0.0);
        let sidebar_rect = rect(MARGIN, split_y, sidebar, split_h);
        let view_x = MARGIN + sidebar + HANDLE;
        let field_w = box_x - SPACING - field_x;
        let type_y = bottom_y + button_h + SPACING;
        Layout {
            look_in_label: rect(MARGIN, MARGIN, label, ROW),
            look_in,
            tools,
            sidebar: sidebar_rect,
            view: rect(view_x, split_y, right - view_x, split_h),
            file_name_label: rect(MARGIN, bottom_y, label, ROW),
            file_name: rect(field_x, bottom_y, field_w, ROW),
            accept: rect(box_x, bottom_y, button, button_h),
            cancel: rect(box_x, type_y, button, button_h),
            file_type_label: rect(MARGIN, type_y + (ROW - 17.0) / 2.0, label, 17.0),
            file_type: rect(field_x, type_y, field_w, ROW),
        }
    }
}

/// Colours of the dialog's parts from the theme's rules.
struct Look {
    palette: Palette,
    dialog: Color32,
    text: Color32,
    disabled_text: Color32,
    field: Color32,
    field_border: Color32,
    hover_border: Color32,
    view: Color32,
    folder_row: Color32,
    selection: Color32,
    selected_text: Color32,
    header: Color32,
    header_border: Color32,
    button: Color32,
    handle: Color32,
    window_rgb: [u8; 3],
}

impl Look {
    fn new(theme: Theme) -> Look {
        let sheet = theme.stylesheet();
        let palette = theme.effective_palette();
        let c = |c: crate::color::Rgba| c.to_color32();
        let get = |selector: &str, property: &str| {
            sheet
                .fill(selector, property)
                .map(|f| c(f.representative()))
        };
        let colour = |selector: &str, property: &str| sheet.color(selector, property).map(c);
        let field = get("QLineEdit", "background-color").unwrap_or(c(palette.line_edit));
        let field_border = colour("QLineEdit", "border-color").unwrap_or(c(palette.border));
        let view = get("QTreeView", "background-color").unwrap_or(c(palette.base));
        Look {
            dialog: get("QDialog", "background-color").unwrap_or(c(palette.dialog)),
            text: c(palette.text),
            disabled_text: c(palette.disabled),
            field,
            field_border,
            hover_border: c(palette.button_hover_border),
            view,
            folder_row: get("QTreeView::item:has-children", "background-color").unwrap_or(view),
            selection: get("QTreeView::item:selected", "background-color")
                .unwrap_or(c(palette.selection)),
            selected_text: colour("QTreeView::item:selected", "color")
                .unwrap_or(c(palette.selected_text)),
            header: get("QHeaderView::section", "background-color").unwrap_or(c(palette.button)),
            header_border: colour("QHeaderView::section", "border-color").unwrap_or(field_border),
            button: get("QPushButton", "background-color").unwrap_or(c(palette.button)),
            handle: c(palette.scroll_handle),
            window_rgb: [palette.window.r, palette.window.g, palette.window.b],
            palette,
        }
    }
}

/// Which popup list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Popup {
    LookIn,
    FileType,
}

/// A question or warning on top of the dialog.
enum Asking {
    Warning(MessageBox),
    Overwrite(MessageBox, PathBuf),
}

/// The dialog window's state.
pub struct DialogView {
    /// What the dialog shows and does.
    pub model: Model,
    title: String,
    theme: Theme,
    look: Look,
    /// Sidebar places: Computer, then the home folder (`initialBookmarks`).
    places: Vec<Root>,
    sections: [f32; 4],
    sidebar: f32,
    scroll: Vec2,
    popup: Option<Popup>,
    asking: Option<Asking>,
    textures: HashMap<String, egui::TextureHandle>,
    theme_icons: IconLookup,
    first_frame: bool,
    view_focused: bool,
    /// Set once the dialog has an answer: Some(path) or None for Cancel.
    pub result: Option<Option<PathBuf>>,
}

impl DialogView {
    /// A view of `model` titled `title` in `theme`, with icons from
    /// `icon_theme` (None: Qt's built-in pictures).
    pub fn new(
        model: Model,
        title: String,
        theme: Theme,
        icon_theme: Option<String>,
    ) -> DialogView {
        let home = model.home().to_path_buf();
        DialogView {
            model,
            title,
            theme,
            look: Look::new(theme),
            places: vec![Root::Computer, Root::Dir(home)],
            sections: SECTIONS,
            sidebar: SIDEBAR,
            scroll: Vec2::ZERO,
            popup: None,
            asking: None,
            textures: HashMap::new(),
            theme_icons: IconLookup::new(icon_theme),
            first_frame: true,
            view_focused: false,
            result: None,
        }
    }

    /// Sidebar places restored from the settings (`setUrls`).
    pub fn set_places(&mut self, places: Vec<Root>) {
        self.places = places;
    }

    /// The sidebar's places, for the settings.
    pub fn places(&self) -> &[Root] {
        &self.places
    }

    /// The sidebar's width, for the settings.
    pub fn sidebar_width(&self) -> f32 {
        self.sidebar
    }

    /// Restores the sidebar width from the settings.
    pub fn set_sidebar_width(&mut self, width: f32) {
        if width > 0.0 {
            self.sidebar = width;
        }
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        key: String,
        make: impl FnOnce(&mut IconLookup) -> Picture,
    ) -> egui::TextureHandle {
        if let Some(t) = self.textures.get(&key) {
            return t.clone();
        }
        let picture = make(&mut self.theme_icons);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [picture.width, picture.height],
            &picture.rgba,
        );
        let handle = ctx.load_texture(
            format!("qt-file-dialog-{key}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.textures.insert(key, handle.clone());
        handle
    }

    /// A standard icon (`QStyle::standardIcon`): its theme icon when the
    /// theme has one Qt can read, else Qt's own image.
    fn builtin(
        &mut self,
        ctx: &egui::Context,
        which: Builtin,
        size: f32,
        enabled: bool,
    ) -> egui::TextureHandle {
        self.themed(ctx, &[which.theme_name()], which, size, enabled)
    }

    /// The first of `names` the icon theme has, else `fallback`'s built-in
    /// image; greyed with Qt's disabled-icon rule when not `enabled`.
    fn themed(
        &mut self,
        ctx: &egui::Context,
        names: &[&str],
        fallback: Builtin,
        size: f32,
        enabled: bool,
    ) -> egui::TextureHandle {
        let scale = ctx.pixels_per_point().round().max(1.0) as u32;
        let px = (size * ctx.pixels_per_point()).round() as usize;
        let window = self.look.window_rgb;
        let key = format!("{}|{fallback:?}-{px}-{enabled}", names.join(","));
        self.texture(ctx, key, |lookup| {
            let p = names
                .iter()
                .find_map(|name| lookup.picture(name, size as u32, scale))
                .map(|p| {
                    if p.width == px {
                        p
                    } else {
                        icons::scale(&p, px)
                    }
                })
                .unwrap_or_else(|| fallback.picture(px));
            if enabled {
                p
            } else {
                icons::disabled(&p, window)
            }
        })
    }

    /// A row's icon from `QFileIconProvider::icon(QFileInfo)` on Linux:
    /// the platform theme's MIME icon (`inode-directory` for folders), then
    /// the style's `SP_DirIcon` / `SP_FileIcon`.
    fn file_icon(
        &mut self,
        ctx: &egui::Context,
        folder: bool,
        icon_names: &[String],
        size: f32,
        enabled: bool,
    ) -> egui::TextureHandle {
        let (fallback, generic) = if folder {
            (Builtin::Folder, vec!["inode-directory", "folder"])
        } else {
            (Builtin::File, vec!["text-x-generic"])
        };
        let mut names: Vec<&str> = icon_names.iter().map(String::as_str).collect();
        names.extend(generic);
        self.themed(ctx, &names, fallback, size, enabled)
    }

    fn label_width(&self, ctx: &egui::Context, font: &FontId) -> f32 {
        let labels = [
            "Look in:",
            &plain(self.model.file_name_label()),
            "Files of type:",
        ];
        labels
            .iter()
            .map(|t| text_width(ctx, t, font))
            .fold(0.0, f32::max)
            .ceil()
    }

    fn button_width(&self, ctx: &egui::Context, font: &FontId) -> f32 {
        // QPushButton::sizeHint under the stylesheet: icon 16 + 4, the text,
        // 10 px padding each side, 1 px borders; at least 80 (autoDefault).
        let accept = self.model.accept_button();
        [
            plain(accept.text),
            "Cancel".into(),
            plain(match self.model.mode() {
                Mode::Open => "&Open",
                Mode::Save => "&Save",
                Mode::Folder => "&Choose",
            }),
        ]
        .iter()
        .map(|t| (text_width(ctx, t, font) + 16.0 + 4.0 + 22.0).ceil())
        .fold(80.0, f32::max)
    }

    /// Draws the dialog and handles its input. Call each frame.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let font = egui::TextStyle::Body.resolve(ui.style());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.look.dialog))
            .show(ui, |ui| self.contents(ui, &font));
        let ctx = ui.ctx().clone();
        self.ask(&ctx);
    }

    fn contents(&mut self, ui: &mut egui::Ui, font: &FontId) {
        let ctx = ui.ctx().clone();
        let size = ui.max_rect().size();
        let label = self.label_width(&ctx, font);
        let button = self.button_width(&ctx, font);
        let layout = Layout::new(size, label, button, button_height(self.theme), self.sidebar);
        let blocked = self.asking.is_some();
        let painter = ui.painter().clone();

        // Labels.
        for (rect, text) in [
            (layout.look_in_label, "Look in:".to_string()),
            (
                layout.file_name_label,
                self.model.file_name_label().to_string(),
            ),
            (layout.file_type_label, "Files of type:".to_string()),
        ] {
            draw_mnemonic_text(
                &painter,
                rect.left_center(),
                &text,
                font,
                self.look.text,
                &ctx,
            );
        }

        self.look_in_combo(ui, &layout, font, blocked);
        self.tool_buttons(ui, &layout, blocked);
        self.sidebar(ui, &layout, font, blocked);
        self.splitter(ui, &layout);
        match self.model.view {
            ViewMode::Detail => self.tree(ui, &layout, font, blocked),
            ViewMode::List => self.list(ui, &layout, font, blocked),
        }
        self.line_edit(ui, &layout, font);
        self.push_buttons(ui, &layout, font, blocked);
        self.file_type_combo(ui, &layout, font, blocked);
        self.popups(ui, &layout, font);
        if !blocked {
            self.keys(&ctx);
        }
        self.first_frame = false;
    }

    fn look_in_combo(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId, blocked: bool) {
        let ctx = ui.ctx().clone();
        let response = ui.interact(layout.look_in, Id::unique("look-in"), Sense::click());
        let hovered = response.hovered() && !blocked;
        // No theme styles QComboBox:hover with a border.
        let _ = hovered;
        self.field_frame(ui.painter(), layout.look_in, false, true);
        let (text, folder) = match self.model.root() {
            Root::Computer => ("Computer".to_string(), false),
            Root::Dir(p) => (p.display().to_string(), true),
        };
        let icon = if folder {
            self.file_icon(&ctx, true, &[], 16.0, true)
        } else {
            self.builtin(&ctx, Builtin::Computer, 16.0, true)
        };
        let icon_rect = Rect::from_min_size(
            Pos2::new(layout.look_in.min.x + 4.0, layout.look_in.center().y - 8.0),
            Vec2::splat(16.0),
        );
        ui.painter()
            .image(icon.id(), icon_rect, uv(), Color32::WHITE);
        // QFileDialogComboBox::paintEvent elides the middle.
        let room = layout.look_in.width() - 16.0 - 4.0 - 4.0 - 4.0 - 20.0;
        let shown = elide_middle(&ctx, &text, font, room);
        ui.painter().text(
            Pos2::new(icon_rect.max.x + 4.0, layout.look_in.center().y),
            Align2::LEFT_CENTER,
            shown,
            font.clone(),
            self.look.text,
        );
        draw_arrow(ui.painter(), layout.look_in, self.look.text);
        if response.clicked() && !blocked {
            self.popup = if self.popup == Some(Popup::LookIn) {
                None
            } else {
                Some(Popup::LookIn)
            };
        }
    }

    fn tool_buttons(&mut self, ui: &mut egui::Ui, layout: &Layout, blocked: bool) {
        let ctx = ui.ctx().clone();
        let tools = [
            (Builtin::Back, "Back", self.model.can_go_back()),
            (Builtin::Forward, "Forward", self.model.can_go_forward()),
            (Builtin::Up, "Parent Directory", self.model.can_go_up()),
            (
                Builtin::NewFolder,
                "Create New Folder",
                matches!(self.model.root(), Root::Dir(_)),
            ),
            (Builtin::ListView, "List View", true),
            (Builtin::DetailView, "Detail View", true),
        ];
        for (i, (which, tip, enabled)) in tools.into_iter().enumerate() {
            let rect = layout.tools[i];
            let response = ui.interact(
                rect,
                Id::unique(("tool", i)),
                if enabled && !blocked {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let down = (which == Builtin::ListView && self.model.view == ViewMode::List)
                || (which == Builtin::DetailView && self.model.view == ViewMode::Detail);
            let fill = if enabled {
                self.look.button
            } else {
                Color32::TRANSPARENT
            };
            // The shown view's button is setDown(true): only Curve and Light
            // style QToolButton:pressed; Flat shows nothing.
            let down = down && self.theme != Theme::Flat;
            let border = if (response.hovered() && enabled && !blocked) || down {
                self.look.hover_border
            } else {
                self.look.field_border
            };
            ui.painter().rect_filled(rect, 0.0, fill);
            ui.painter().rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, border),
                egui::StrokeKind::Middle,
            );
            let icon = self.builtin(&ctx, which, 16.0, enabled);
            ui.painter().image(
                icon.id(),
                Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                uv(),
                Color32::WHITE,
            );
            let response = response.qt_tooltip(tip);
            if response.clicked() {
                self.popup = None;
                match which {
                    Builtin::Back => self.model.back(),
                    Builtin::Forward => self.model.forward(),
                    Builtin::Up => self.model.up(),
                    Builtin::NewFolder => {
                        self.model.create_folder();
                    }
                    Builtin::ListView => self.model.view = ViewMode::List,
                    _ => self.model.view = ViewMode::Detail,
                }
                self.scroll = Vec2::ZERO;
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId, blocked: bool) {
        let ctx = ui.ctx().clone();
        let rect = layout.sidebar;
        ui.painter().rect_filled(rect, 0.0, self.look.view);
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, self.look.field_border),
            egui::StrokeKind::Middle,
        );
        let painter = ui.painter().with_clip_rect(rect.shrink(1.0));
        let places = self.places.clone();
        for (i, place) in places.iter().enumerate() {
            let row = Rect::from_min_size(
                Pos2::new(rect.min.x + 1.0, rect.min.y + 1.0 + i as f32 * SIDE_ROW),
                Vec2::new(rect.width() - 2.0, SIDE_ROW),
            );
            // QUrlModel::setUrl: a place whose folder is gone is greyed and
            // cannot be clicked, named by its last path part.
            let exists = place.path().is_none_or(|p| p.exists());
            let current = self.model.root() == place;
            if current {
                painter.rect_filled(row, 0.0, self.look.selection);
            }
            let (icon, name) = match place {
                // The sidebar draws at PM_ListViewIconSize (24); Qt's own
                // computer picture stays 16 (only folders get QUrlModel's
                // 32 px copy), and the text follows it.
                Root::Computer => {
                    let scale = ctx.pixels_per_point().round().max(1.0) as u32;
                    let size = if self
                        .theme_icons
                        .find(Builtin::Computer.theme_name(), 24, scale)
                        .is_some()
                    {
                        24.0
                    } else {
                        16.0
                    };
                    (
                        self.builtin(&ctx, Builtin::Computer, size, true),
                        "Computer".to_string(),
                    )
                }
                Root::Dir(p) => (
                    if exists {
                        self.file_icon(&ctx, true, &[], 24.0, true)
                    } else {
                        // provider->icon(Folder), drawn disabled.
                        self.builtin(&ctx, Builtin::Folder, 24.0, false)
                    },
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "/".into()),
                ),
            };
            let icon_size = icon.resolution_vec2() / ctx.pixels_per_point();
            let icon_rect = Rect::from_min_size(
                Pos2::new(row.min.x + 2.0, row.center().y - icon_size.y / 2.0),
                icon_size,
            );
            painter.image(icon.id(), icon_rect, uv(), Color32::WHITE);
            let colour = if !exists {
                self.look.disabled_text
            } else if current {
                self.look.selected_text
            } else {
                self.look.text
            };
            painter.text(
                Pos2::new(icon_rect.max.x + 6.0, row.center().y),
                Align2::LEFT_CENTER,
                name,
                font.clone(),
                colour,
            );
            let response = ui.interact(row, Id::unique(("place", i)), Sense::click());
            if let Root::Dir(p) = place {
                response.clone().qt_tooltip(p.display().to_string());
            }
            if response.clicked() && exists && !blocked {
                self.popup = None;
                if let Outcome::Warn(text) = self.model.go_to(place) {
                    self.warn(text);
                }
                self.scroll = Vec2::ZERO;
            }
        }
    }

    fn splitter(&mut self, ui: &mut egui::Ui, layout: &Layout) {
        let handle = Rect::from_min_max(
            Pos2::new(layout.sidebar.max.x, layout.sidebar.min.y),
            Pos2::new(layout.view.min.x, layout.view.max.y),
        );
        let response = ui.interact(handle, Id::unique("splitter"), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if response.dragged() {
            let max = (layout.view.max.x - MARGIN - HANDLE - 1.0).max(1.0);
            self.sidebar = (self.sidebar + response.drag_delta().x).clamp(1.0, max);
        }
        // Qt draws the handle's image from the stylesheet (SplitterHorizontal.png).
        let c = handle.center();
        for dy in [-6.0, -3.0, 0.0, 3.0, 6.0] {
            ui.painter().rect_filled(
                Rect::from_center_size(Pos2::new(c.x, c.y + dy), Vec2::new(1.0, 1.0)),
                0.0,
                self.look.field_border,
            );
        }
    }

    fn tree(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId, blocked: bool) {
        let ctx = ui.ctx().clone();
        let frame = layout.view;
        ui.painter().rect_filled(frame, 0.0, self.look.view);
        ui.painter().rect_stroke(
            frame.shrink(0.5),
            0.0,
            Stroke::new(1.0, self.look.field_border),
            egui::StrokeKind::Middle,
        );
        let inner = frame.shrink(1.0);
        let content_w: f32 = self.sections.iter().sum();
        let rows_h = self.model.entries().len() as f32 * ROW_HEIGHT;
        let h_bar = content_w > inner.width();
        let body_h = inner.height() - HEADER - if h_bar { SCROLL_BAR } else { 0.0 };
        let v_bar = rows_h > body_h;
        let body_w = inner.width() - if v_bar { SCROLL_BAR } else { 0.0 };
        let h_bar = content_w > body_w;
        let body = Rect::from_min_size(
            Pos2::new(inner.min.x, inner.min.y + HEADER),
            Vec2::new(
                body_w,
                (inner.height() - HEADER - if h_bar { SCROLL_BAR } else { 0.0 }).max(0.0),
            ),
        );
        self.scroll.x = self
            .scroll
            .x
            .clamp(0.0, (content_w - body.width()).max(0.0));
        self.scroll.y = self.scroll.y.clamp(0.0, (rows_h - body.height()).max(0.0));

        // Header.
        let header = Rect::from_min_size(inner.min, Vec2::new(body_w, HEADER));
        let hp = ui.painter().with_clip_rect(header);
        let (sort_col, ascending) = self.model.sort();
        let mut x = header.min.x - self.scroll.x;
        for (i, title) in ["Name", "Size", "Type", "Date Modified"].iter().enumerate() {
            let w = self.sections[i];
            let section = Rect::from_min_size(Pos2::new(x, header.min.y), Vec2::new(w, HEADER));
            hp.rect_filled(section, 0.0, self.look.header);
            hp.line_segment(
                [
                    section.left_bottom() - Vec2::new(0.0, 0.5),
                    section.right_bottom() - Vec2::new(0.0, 0.5),
                ],
                Stroke::new(1.0, self.look.header_border),
            );
            if i < 3 {
                hp.line_segment(
                    [
                        section.right_top() - Vec2::new(0.5, 0.0),
                        section.right_bottom() - Vec2::new(0.5, 0.0),
                    ],
                    Stroke::new(1.0, self.look.header_border),
                );
            }
            // padding: 4px, then the 20 px Qt keeps for the sort arrow.
            hp.text(
                Pos2::new(
                    section.min.x + 4.0 + if i == 0 { 20.0 } else { 0.0 },
                    section.center().y,
                ),
                Align2::LEFT_CENTER,
                *title,
                font.clone(),
                self.look.text,
            );
            if i == sort_col {
                draw_sort_arrow(
                    &hp,
                    Rect::from_min_size(
                        Pos2::new(section.max.x - 18.0, section.min.y),
                        Vec2::new(14.0, HEADER),
                    ),
                    ascending,
                    self.look.text,
                );
            }
            let click = ui.interact(
                section.intersect(header),
                Id::unique(("section", i)),
                Sense::click(),
            );
            if click.clicked() && !blocked {
                self.model.sort_by(i);
            }
            let edge = Rect::from_center_size(
                Pos2::new(section.max.x, section.center().y),
                Vec2::new(6.0, HEADER),
            )
            .intersect(header);
            let drag = ui.interact(edge, Id::unique(("edge", i)), Sense::drag());
            if drag.hovered() || drag.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if drag.dragged() {
                self.sections[i] = (self.sections[i] + drag.drag_delta().x).max(20.0);
            }
            x += w;
        }
        if x < header.max.x {
            hp.rect_filled(
                Rect::from_min_max(Pos2::new(x, header.min.y), header.max),
                0.0,
                self.look.header,
            );
        }

        // Rows.
        let rp = ui.painter().with_clip_rect(body);
        let entries = self.model.entries().to_vec();
        let first = (self.scroll.y / ROW_HEIGHT).floor() as usize;
        let last =
            (((self.scroll.y + body.height()) / ROW_HEIGHT).ceil() as usize).min(entries.len());
        for (i, entry) in entries.iter().enumerate().take(last).skip(first) {
            let y = body.min.y + i as f32 * ROW_HEIGHT - self.scroll.y;
            let row = Rect::from_min_size(
                Pos2::new(body.min.x - self.scroll.x, y),
                Vec2::new(content_w.max(body.width() + self.scroll.x), ROW_HEIGHT),
            );
            let selected = self.model.selected == Some(i);
            if entry.is_dir {
                rp.rect_filled(
                    Rect::from_min_size(row.min, Vec2::new(content_w, ROW_HEIGHT)),
                    0.0,
                    self.look.folder_row,
                );
            }
            if selected {
                rp.rect_filled(
                    Rect::from_min_size(row.min, Vec2::new(content_w, ROW_HEIGHT)),
                    0.0,
                    self.look.selection,
                );
            }
            let colour = if selected {
                self.look.selected_text
            } else {
                self.look.text
            };
            let icon = self.file_icon(&ctx, entry.is_dir, &entry.icon_names, 16.0, true);
            let icon_rect = Rect::from_min_size(
                Pos2::new(row.min.x + 3.0, row.center().y - 8.0),
                Vec2::splat(16.0),
            );
            rp.image(icon.id(), icon_rect, uv(), Color32::WHITE);
            let columns = self.model.columns(entry);
            let mut cx = row.min.x;
            for (c, w) in self.sections.iter().enumerate() {
                let cell = Rect::from_min_size(Pos2::new(cx, y), Vec2::new(*w, ROW_HEIGHT));
                let (text, left) = match c {
                    0 => (entry.name.clone(), icon_rect.max.x + 4.0),
                    _ => (columns[c - 1].clone(), cx + 3.0),
                };
                let room = cell.max.x - left - 3.0;
                // setTextElideMode(Qt::ElideMiddle).
                let shown = elide_middle(&ctx, &text, font, room);
                if c == 1 {
                    rp.text(
                        Pos2::new(cell.max.x - 3.0, cell.center().y),
                        Align2::RIGHT_CENTER,
                        shown,
                        font.clone(),
                        colour,
                    );
                } else {
                    rp.text(
                        Pos2::new(left, cell.center().y),
                        Align2::LEFT_CENTER,
                        shown,
                        font.clone(),
                        colour,
                    );
                }
                cx += w;
            }
            let response = ui.interact(
                Rect::from_min_size(
                    Pos2::new(body.min.x, y),
                    Vec2::new(body.width(), ROW_HEIGHT),
                )
                .intersect(body),
                Id::unique(("row", i)),
                Sense::click(),
            );
            if blocked {
                continue;
            }
            if response.clicked() {
                self.popup = None;
                self.view_focused = true;
                self.model.select_row(Some(i), false);
            }
            if response.double_clicked() {
                self.scroll = Vec2::ZERO;
                let outcome = self.model.activate(i);
                self.outcome(outcome);
            }
        }
        // Wheel.
        let body_response = ui.interact(body, Id::unique("tree-body"), Sense::click());
        if body_response.hovered() {
            let delta = ctx.input(|i| i.smooth_scroll_delta);
            self.scroll -= delta;
        }
        if body_response.clicked() && !blocked {
            self.view_focused = true;
        }
        if h_bar {
            let track = Rect::from_min_size(
                Pos2::new(inner.min.x, inner.max.y - SCROLL_BAR),
                Vec2::new(body_w, SCROLL_BAR),
            );
            self.scroll.x = scroll_bar(
                ui,
                track,
                content_w,
                body.width(),
                self.scroll.x,
                true,
                self.look.handle,
                "h-bar",
            );
        }
        if v_bar {
            let track = Rect::from_min_size(
                Pos2::new(inner.max.x - SCROLL_BAR, body.min.y),
                Vec2::new(SCROLL_BAR, body.height()),
            );
            self.scroll.y = scroll_bar(
                ui,
                track,
                rows_h,
                body.height(),
                self.scroll.y,
                false,
                self.look.handle,
                "v-bar",
            );
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId, blocked: bool) {
        let ctx = ui.ctx().clone();
        let frame = layout.view;
        ui.painter().rect_filled(frame, 0.0, self.look.view);
        ui.painter().rect_stroke(
            frame.shrink(0.5),
            0.0,
            Stroke::new(1.0, self.look.field_border),
            egui::StrokeKind::Middle,
        );
        let inner = frame.shrink(1.0);
        let entries = self.model.entries().to_vec();
        // QListView with wrapping, top to bottom: columns as wide as the widest name.
        let item_w = entries
            .iter()
            .map(|e| 3.0 + 16.0 + 4.0 + text_width(&ctx, &e.name, font) + 3.0)
            .fold(0.0, f32::max)
            .ceil();
        let per_column = ((inner.height() - SCROLL_BAR) / ROW_HEIGHT)
            .floor()
            .max(1.0) as usize;
        let columns = entries.len().div_ceil(per_column).max(1);
        let content_w = columns as f32 * item_w;
        let body = Rect::from_min_size(
            inner.min,
            Vec2::new(
                inner.width(),
                inner.height()
                    - if content_w > inner.width() {
                        SCROLL_BAR
                    } else {
                        0.0
                    },
            ),
        );
        self.scroll.x = self
            .scroll
            .x
            .clamp(0.0, (content_w - body.width()).max(0.0));
        let painter = ui.painter().with_clip_rect(body);
        for (i, entry) in entries.iter().enumerate() {
            let (col, row) = (i / per_column, i % per_column);
            let rect = Rect::from_min_size(
                Pos2::new(
                    body.min.x + col as f32 * item_w - self.scroll.x,
                    body.min.y + row as f32 * ROW_HEIGHT,
                ),
                Vec2::new(item_w, ROW_HEIGHT),
            );
            let selected = self.model.selected == Some(i);
            if entry.is_dir {
                painter.rect_filled(rect, 0.0, self.look.folder_row);
            }
            if selected {
                painter.rect_filled(rect, 0.0, self.look.selection);
            }
            let icon = self.file_icon(&ctx, entry.is_dir, &entry.icon_names, 16.0, true);
            painter.image(
                icon.id(),
                Rect::from_min_size(
                    Pos2::new(rect.min.x + 3.0, rect.center().y - 8.0),
                    Vec2::splat(16.0),
                ),
                uv(),
                Color32::WHITE,
            );
            painter.text(
                Pos2::new(rect.min.x + 23.0, rect.center().y),
                Align2::LEFT_CENTER,
                &entry.name,
                font.clone(),
                if selected {
                    self.look.selected_text
                } else {
                    self.look.text
                },
            );
            let response = ui.interact(
                rect.intersect(body),
                Id::unique(("item", i)),
                Sense::click(),
            );
            if blocked {
                continue;
            }
            if response.clicked() {
                self.popup = None;
                self.view_focused = true;
                self.model.select_row(Some(i), false);
            }
            if response.double_clicked() {
                self.scroll = Vec2::ZERO;
                let outcome = self.model.activate(i);
                self.outcome(outcome);
            }
        }
        let response = ui.interact(body, Id::unique("list-body"), Sense::hover());
        if response.hovered() {
            let delta = ctx.input(|i| i.smooth_scroll_delta);
            self.scroll.x -= delta.x + delta.y;
        }
        if content_w > inner.width() {
            let track = Rect::from_min_size(
                Pos2::new(inner.min.x, inner.max.y - SCROLL_BAR),
                Vec2::new(inner.width(), SCROLL_BAR),
            );
            self.scroll.x = scroll_bar(
                ui,
                track,
                content_w,
                body.width(),
                self.scroll.x,
                true,
                self.look.handle,
                "list-bar",
            );
        }
    }

    fn line_edit(&mut self, ui: &mut egui::Ui, layout: &Layout, _font: &FontId) {
        let rect = layout.file_name;
        let id = Id::unique("file-name");
        let focused = ui.ctx().memory(|m| m.has_focus(id));
        // No theme styles QLineEdit:focus or :hover (commented out in
        // Default.css).
        let _ = focused;
        self.field_frame(ui.painter(), rect, false, true);
        let mut text = self.model.line.clone();
        let edit = egui::TextEdit::singleline(&mut text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(3, 2))
            .text_color(self.look.text)
            .align(Align2::LEFT_CENTER);
        let response = ui.put(rect.shrink(1.0), edit);
        if self.first_frame {
            response.request_focus();
            // lineEdit()->selectAll().
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(text.chars().count()),
                );
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), id);
            }
        }
        if response.gained_focus() {
            self.view_focused = false;
        }
        if response.changed() {
            self.model.typed(text);
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && self.asking.is_none()
        {
            let outcome = self.model.accept();
            self.outcome(outcome);
            response.request_focus();
        }
    }

    fn push_buttons(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId, blocked: bool) {
        let ctx = ui.ctx().clone();
        let accept = self.model.accept_button();
        let accept_icon = match self.model.mode() {
            Mode::Save if accept.text == "&Save" => Builtin::Save,
            _ => Builtin::Open,
        };
        for (rect, text, icon, enabled, is_accept) in [
            (
                layout.accept,
                accept.text,
                accept_icon,
                accept.enabled,
                true,
            ),
            (layout.cancel, "Cancel", Builtin::Cancel, true, false),
        ] {
            let response = ui.interact(
                rect,
                Id::unique(("push", is_accept)),
                if enabled && !blocked {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let fill = if enabled {
                self.look.button
            } else {
                Color32::TRANSPARENT
            };
            // The default button (Open/Save/Choose) carries the accent border in Flat.
            let border = if response.hovered() && enabled && !blocked {
                self.look.hover_border
            } else {
                self.look.field_border
            };
            ui.painter().rect_filled(rect, 0.0, fill);
            ui.painter().rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, border),
                egui::StrokeKind::Middle,
            );
            let label = plain(text);
            let text_w = text_width(&ctx, &label, font);
            let total = 16.0 + 4.0 + text_w;
            let left = rect.center().x - total / 2.0;
            let tex = self.builtin(&ctx, icon, 16.0, enabled);
            ui.painter().image(
                tex.id(),
                Rect::from_min_size(Pos2::new(left, rect.center().y - 8.0), Vec2::splat(16.0)),
                uv(),
                Color32::WHITE,
            );
            let colour = if enabled {
                self.look.text
            } else {
                self.look.disabled_text
            };
            draw_mnemonic_text(
                ui.painter(),
                Pos2::new(left + 20.0, rect.center().y),
                text,
                font,
                colour,
                &ctx,
            );
            if response.clicked() {
                if is_accept {
                    let outcome = self.model.accept();
                    self.outcome(outcome);
                } else {
                    self.result = Some(None);
                }
            }
        }
    }

    fn file_type_combo(
        &mut self,
        ui: &mut egui::Ui,
        layout: &Layout,
        font: &FontId,
        blocked: bool,
    ) {
        let enabled = self.model.mode() != Mode::Folder;
        let response = ui.interact(
            layout.file_type,
            Id::unique("file-type"),
            if enabled && !blocked {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        self.field_frame(ui.painter(), layout.file_type, false, enabled);
        let texts = self.model.filter_texts();
        let text = texts.get(self.model.filter()).cloned().unwrap_or_default();
        let colour = if enabled {
            self.look.text
        } else {
            self.look.disabled_text
        };
        ui.painter().text(
            Pos2::new(layout.file_type.min.x + 4.0, layout.file_type.center().y),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            colour,
        );
        draw_arrow(ui.painter(), layout.file_type, colour);
        if response.clicked() {
            self.popup = if self.popup == Some(Popup::FileType) {
                None
            } else {
                Some(Popup::FileType)
            };
        }
    }

    fn popups(&mut self, ui: &mut egui::Ui, layout: &Layout, font: &FontId) {
        let Some(popup) = self.popup else { return };
        let ctx = ui.ctx().clone();
        let (anchor, items): (Rect, Vec<(String, bool)>) = match popup {
            Popup::LookIn => (
                layout.look_in,
                self.model
                    .look_in()
                    .iter()
                    .map(|l| match l {
                        LookIn::Place(Root::Computer) => ("Computer".to_string(), true),
                        LookIn::Place(Root::Dir(p)) => (p.display().to_string(), true),
                        LookIn::RecentPlaces => ("Recent Places".to_string(), false),
                    })
                    .collect(),
            ),
            Popup::FileType => (
                layout.file_type,
                self.model
                    .filter_texts()
                    .into_iter()
                    .map(|t| (t, true))
                    .collect(),
            ),
        };
        let rect = Rect::from_min_size(
            anchor.left_bottom(),
            Vec2::new(anchor.width(), items.len() as f32 * ROW_HEIGHT + 2.0),
        );
        let mut picked = None;
        egui::Area::new(Id::unique("qt-file-dialog-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(&ctx, |ui| {
                let (_, painter) = ui.allocate_painter(rect.size(), Sense::hover());
                painter.rect_filled(rect, 0.0, self.look.field);
                painter.rect_stroke(
                    rect.shrink(0.5),
                    0.0,
                    Stroke::new(1.0, self.look.field_border),
                    egui::StrokeKind::Middle,
                );
                for (i, (text, enabled)) in items.iter().enumerate() {
                    let row = Rect::from_min_size(
                        Pos2::new(rect.min.x + 1.0, rect.min.y + 1.0 + i as f32 * ROW_HEIGHT),
                        Vec2::new(rect.width() - 2.0, ROW_HEIGHT),
                    );
                    let response = ui.interact(row, Id::unique(("popup-row", i)), Sense::click());
                    if response.hovered() && *enabled {
                        painter.rect_filled(row, 0.0, self.look.selection);
                    }
                    painter.text(
                        Pos2::new(row.min.x + 4.0, row.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        font.clone(),
                        if *enabled {
                            self.look.text
                        } else {
                            self.look.disabled_text
                        },
                    );
                    if response.clicked() && *enabled {
                        picked = Some(i);
                    }
                }
            });
        if let Some(i) = picked {
            self.popup = None;
            match popup {
                Popup::LookIn => {
                    if let Some(LookIn::Place(place)) = self.model.look_in().get(i).cloned() {
                        if let Outcome::Warn(text) = self.model.go_to(&place) {
                            self.warn(text);
                        }
                        self.scroll = Vec2::ZERO;
                    }
                }
                Popup::FileType => self.model.use_filter(i),
            }
        } else if ctx.input(|i| i.pointer.any_click())
            && !ctx.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|p| rect.contains(p) || anchor.contains(p))
            })
        {
            self.popup = None;
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let pressed = |key: Key, alt: bool| {
            ctx.input_mut(|i| {
                i.consume_key(
                    if alt {
                        egui::Modifiers::ALT
                    } else {
                        egui::Modifiers::NONE
                    },
                    key,
                )
            })
        };
        if pressed(Key::Escape, false) {
            if self.popup.is_some() {
                self.popup = None;
            } else {
                self.result = Some(None);
            }
            return;
        }
        if pressed(Key::ArrowLeft, true) {
            self.model.back();
        }
        if pressed(Key::ArrowRight, true) {
            self.model.forward();
        }
        if pressed(Key::ArrowUp, true) {
            self.model.up();
        }
        if !self.view_focused {
            return;
        }
        let rows = self.model.entries().len();
        if pressed(Key::Backspace, false) {
            self.model.up();
        }
        if rows == 0 {
            return;
        }
        let current = self.model.selected;
        let next = if pressed(Key::ArrowDown, false) {
            Some(current.map_or(0, |c| (c + 1).min(rows - 1)))
        } else if pressed(Key::ArrowUp, false) {
            Some(current.map_or(0, |c| c.saturating_sub(1)))
        } else if pressed(Key::Home, false) {
            Some(0)
        } else if pressed(Key::End, false) {
            Some(rows - 1)
        } else {
            None
        };
        if let Some(row) = next {
            self.model.select_row(Some(row), false);
            let top = row as f32 * ROW_HEIGHT;
            if top < self.scroll.y {
                self.scroll.y = top;
            }
        }
        if pressed(Key::Enter, false) {
            if let Some(row) = self.model.selected {
                let outcome = self.model.activate(row);
                self.outcome(outcome);
            }
        }
    }

    fn outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Accept(path) => self.result = Some(Some(path)),
            Outcome::Warn(text) => self.warn(text),
            Outcome::ConfirmOverwrite(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let spec = MessageSpec::question(
                    self.title.clone(),
                    format!("{name} already exists.\nDo you want to replace it?"),
                    &[StandardButton::Yes, StandardButton::No],
                    Some(StandardButton::No),
                )
                .icon(Icon::Warning);
                self.asking = Some(Asking::Overwrite(MessageBox::new(spec), path));
            }
        }
    }

    fn warn(&mut self, text: String) {
        self.asking = Some(Asking::Warning(MessageBox::new(MessageSpec::warning(
            self.title.clone(),
            text,
        ))));
    }

    fn ask(&mut self, ctx: &egui::Context) {
        let Some(asking) = &mut self.asking else {
            return;
        };
        let id = Id::unique("qt-file-dialog-message");
        match asking {
            Asking::Warning(b) => {
                if b.show(ctx, id).is_some() {
                    self.asking = None;
                }
            }
            Asking::Overwrite(b, path) => {
                if let Some(answer) = b.show(ctx, id) {
                    if answer.is(StandardButton::Yes) {
                        self.result = Some(Some(path.clone()));
                    }
                    self.asking = None;
                }
            }
        }
    }

    fn field_frame(&self, painter: &egui::Painter, rect: Rect, highlight: bool, enabled: bool) {
        let fill = if enabled {
            self.look.field
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 0.0, fill);
        let border = if highlight {
            self.look.hover_border
        } else {
            self.look.field_border
        };
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, border),
            egui::StrokeKind::Middle,
        );
        let _ = &self.look.palette;
    }
}

fn uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// The text without its `&` mnemonic marker.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn text_width(ctx: &egui::Context, text: &str, font: &FontId) -> f32 {
    ctx.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

/// Draws `text` with its mnemonic letter underlined (Qt shows the underline
/// on Linux without Alt held).
fn draw_mnemonic_text(
    painter: &egui::Painter,
    left_center: Pos2,
    text: &str,
    font: &FontId,
    colour: Color32,
    ctx: &egui::Context,
) {
    let shown = plain(text);
    let rect = painter.text(
        left_center,
        Align2::LEFT_CENTER,
        &shown,
        font.clone(),
        colour,
    );
    if let Some(at) = text
        .find('&')
        .filter(|i| text[i + 1..].chars().next().is_some_and(|c| c != '&'))
    {
        let before = plain(&text[..at]);
        let letter: String = text[at + 1..].chars().take(1).collect();
        let x0 = rect.min.x + text_width(ctx, &before, font);
        let x1 = x0 + text_width(ctx, &letter, font);
        let y = rect.max.y - 2.5;
        painter.line_segment(
            [Pos2::new(x0, y), Pos2::new(x1, y)],
            Stroke::new(1.0, colour),
        );
    }
}

fn draw_arrow(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let c = Pos2::new(rect.max.x - 10.0, rect.center().y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 4.0, c.y - 2.0),
            Pos2::new(c.x + 4.0, c.y - 2.0),
            Pos2::new(c.x, c.y + 2.0),
        ],
        colour,
        Stroke::NONE,
    ));
}

fn draw_sort_arrow(painter: &egui::Painter, rect: Rect, ascending: bool, colour: Color32) {
    let c = rect.center();
    // Qt (Fusion under the stylesheet) points the arrow up for ascending.
    let points = if ascending {
        vec![
            Pos2::new(c.x - 4.0, c.y + 2.0),
            Pos2::new(c.x + 4.0, c.y + 2.0),
            Pos2::new(c.x, c.y - 2.0),
        ]
    } else {
        vec![
            Pos2::new(c.x - 4.0, c.y - 2.0),
            Pos2::new(c.x + 4.0, c.y - 2.0),
            Pos2::new(c.x, c.y + 2.0),
        ]
    };
    painter.add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
}

/// `QFontMetrics::elidedText(text, Qt::ElideMiddle, width)`.
fn elide_middle(ctx: &egui::Context, text: &str, font: &FontId, width: f32) -> String {
    if text_width(ctx, text, font) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 0 {
        keep -= 1;
        let left = keep.div_ceil(2);
        let right = keep / 2;
        let candidate: String = chars[..left]
            .iter()
            .chain(std::iter::once(&'…'))
            .chain(chars[chars.len() - right..].iter())
            .collect();
        if text_width(ctx, &candidate, font) <= width {
            return candidate;
        }
    }
    String::from("…")
}

#[allow(clippy::too_many_arguments)]
fn scroll_bar(
    ui: &mut egui::Ui,
    track: Rect,
    content: f32,
    visible: f32,
    offset: f32,
    horizontal: bool,
    colour: Color32,
    id: &str,
) -> f32 {
    let length = if horizontal {
        track.width()
    } else {
        track.height()
    };
    let handle_len = (length * visible / content).clamp(20.0, length);
    let max_offset = (content - visible).max(0.0);
    let pos = if max_offset > 0.0 {
        offset / max_offset * (length - handle_len)
    } else {
        0.0
    };
    let handle = if horizontal {
        Rect::from_min_size(
            Pos2::new(track.min.x + pos, track.center().y - 3.0),
            Vec2::new(handle_len, 6.0),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(track.center().x - 3.0, track.min.y + pos),
            Vec2::new(6.0, handle_len),
        )
    };
    ui.painter().rect_filled(handle, 0.0, colour);
    let response = ui.interact(track, Id::unique(id), Sense::drag());
    if response.dragged() && length > handle_len {
        let delta = if horizontal {
            response.drag_delta().x
        } else {
            response.drag_delta().y
        };
        return (offset + delta / (length - handle_len) * max_offset).clamp(0.0, max_offset);
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat, open mode, from the oracle's facts.txt.
    #[test]
    fn layout_is_the_oracles() {
        let l = Layout::new(Vec2::new(621.0, 408.0), 70.0, 80.0, 23.0, SIDEBAR);
        let r = |r: Rect| [r.min.x, r.min.y, r.width(), r.height()];
        assert_eq!(r(l.look_in_label), [11.0, 11.0, 70.0, 22.0]);
        assert_eq!(r(l.look_in), [87.0, 11.0, 355.0, 22.0]);
        let xs: Vec<f32> = l.tools.iter().map(|t| t.min.x).collect();
        assert_eq!(xs, [448.0, 476.0, 504.0, 532.0, 560.0, 588.0]);
        assert_eq!(r(l.sidebar), [11.0, 39.0, 106.0, 300.0]);
        assert_eq!(r(l.view), [121.0, 39.0, 489.0, 300.0]);
        assert_eq!(r(l.file_name), [87.0, 345.0, 437.0, 22.0]);
        assert_eq!(r(l.accept), [530.0, 345.0, 80.0, 23.0]);
        assert_eq!(r(l.cancel), [530.0, 374.0, 80.0, 23.0]);
        assert_eq!(r(l.file_type), [87.0, 374.0, 437.0, 22.0]);
        // Curve/Light: 22 px buttons, two px less high.
        let l = Layout::new(Vec2::new(621.0, 406.0), 70.0, 80.0, 22.0, SIDEBAR);
        assert_eq!(r(l.cancel), [530.0, 373.0, 80.0, 22.0]);
        assert_eq!(r(l.file_type), [87.0, 373.0, 437.0, 22.0]);
        // Folder mode: Choose makes the buttons 84 wide.
        let l = Layout::new(Vec2::new(621.0, 408.0), 70.0, 84.0, 23.0, SIDEBAR);
        assert_eq!(r(l.file_name), [87.0, 345.0, 433.0, 22.0]);
        assert_eq!(r(l.accept), [526.0, 345.0, 84.0, 23.0]);
    }

    #[test]
    fn mnemonics() {
        assert_eq!(plain("File &name:"), "File name:");
        assert_eq!(plain("A && B"), "A & B");
    }
}
