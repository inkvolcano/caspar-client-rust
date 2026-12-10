//! Port of `src/Widgets/Rundown/OpenRundownFromUrlDialog` and of the download
//! half of `RundownTreeWidget::openRundownFromUrl` / `doOpenRundownFromUrl`.
//!
//! The repository serves a plain-text listing: one rundown URL per line. The
//! dialog fetches it from the `RundownRepository` setting (the host reads it
//! from the database and passes it in), lists each URL under the last segment
//! of its path, and gives back the URL of the selected row. The host then
//! opens a new rundown tab and downloads that URL with [`download_rundown`],
//! which also gives the MD5 the original keeps to notice remote changes, and
//! subscribes to the repository at [`repository_host`] for
//! [`subscription`]'s rundown and profile.
//!
//! What the original does that may look odd, kept on purpose:
//!
//! - The listing's last line is always dropped (`rundowns.removeLast()`), so a
//!   listing without a trailing newline loses its last rundown.
//! - The HTTP status is not looked at: an error page's lines are listed too,
//!   and a network error lists nothing. No message is shown either way.
//! - Enter, the OK button and a double-click accept even with no row selected;
//!   the path is then empty and the host opens nothing.

use caspar_common::item_view::{self, ItemView};
use caspar_common::qt_chrome::QtScrollArea as _;
use std::sync::Arc;

use caspar_web::client::{Client, Reply};
use caspar_web::http::Method;
use md5::{Digest, Md5};
use qtcompat::url::recode;
use qtcompat::url::QUrl;
use tokio::sync::oneshot;

/// `windowTitle` in OpenRundownFromUrlDialog.ui.
pub const WINDOW_TITLE: &str = "Open Rundown from repository";
/// The dialog's geometry in the .ui file.
pub const DEFAULT_SIZE: [f32; 2] = [679.0, 521.0];
/// `setColumnWidth(0, 25)`.
pub const ICON_COLUMN_WIDTH: f32 = 25.0;
/// `headerDefaultSectionSize` in the .ui file (the Name column).
pub const NAME_COLUMN_WIDTH: f32 = 350.0;
/// The OK button's text as the .ui has it: `&O` makes Alt+O its shortcut
/// (drawn underlined; none on macOS), see caspar_common::mnemonic.
pub const OK_TEXT: &str = "&OK";

/// One row of the dialog: column 1 (Name) and the hidden column 3 (Url).
/// Column 2 (Description) is always empty in the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRundown {
    /// The rundown's name.
    pub name: String,
    /// Its URL.
    pub url: String,
}

/// `QUrl(rundown).path().split("/").last()`: the fully decoded last path
/// segment, empty when the URL ends in `/` or has no path.
pub fn listing_name(url: &str) -> String {
    let parsed = QUrl::parse(url);
    let path = recode::recoded(parsed.path(), recode::FULLY_DECODED, &[]);
    path.rsplit('/').next().unwrap_or_default().to_string()
}

/// `OpenRundownFromUrlDialog::finished`: the reply body split on `\n`, the
/// last piece dropped, one row per remaining line (empty lines included).
pub fn parse_listing(data: &str) -> Vec<ListedRundown> {
    let mut lines: Vec<&str> = data.split('\n').collect();
    lines.pop();
    lines
        .into_iter()
        .map(|line| ListedRundown {
            name: listing_name(line),
            url: line.to_string(),
        })
        .collect()
}

/// `QNetworkAccessManager::get(QNetworkRequest(QUrl(url)))`, as both the
/// dialog and the rundown download make it. Must run inside a tokio runtime.
pub async fn fetch(client: &Client, url: &str) -> Reply {
    client.execute(Method::Get, QUrl::parse(url), None).await
}

/// The rundown text the original hands to `pasteXml`, with the hash it keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRundown {
    /// `QString::fromUtf8(reply->readAll())`.
    pub data: String,
    /// `QCryptographicHash::hash(data.toUtf8(), Md5).toHex()`.
    pub hex_hash: String,
}

/// The `hexHash` of `doOpenRundownFromUrl`: lower-case hex MD5 of the text
/// re-encoded as UTF-8.
pub fn rundown_hash(data: &str) -> String {
    let digest = Md5::digest(data.as_bytes());
    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

/// `RundownTreeWidget::openRundownFromUrl`'s download, finished as
/// `doOpenRundownFromUrl` finishes it (minus the tree, which is the rundown's).
pub async fn download_rundown(client: &Client, url: &str) -> RemoteRundown {
    let reply = fetch(client, url).await;
    RemoteRundown {
        hex_hash: rundown_hash(&reply.body),
        data: reply.body,
    }
}

/// `QUrl(url).host()`: the address the rundown's `RepositoryDevice` connects to.
pub fn repository_host(url: &str) -> String {
    QUrl::parse(url).host()
}

/// `repositoryConnectionStateChanged`: the URL split on `/`, the last piece is
/// the rundown and the one before it the profile, passed to
/// `RepositoryDevice::subscribe(rundown, profile)`. `None` where the original
/// would call `takeLast()` on an empty list (a URL without a `/`).
pub fn subscription(url: &str) -> Option<(String, String)> {
    let mut parts: Vec<&str> = url.split('/').collect();
    let rundown = parts.pop()?;
    let profile = parts.pop()?;
    Some((rundown.to_string(), profile.to_string()))
}

/// How the dialog closed, as `QDialog::exec()` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogResult {
    /// OK.
    Accepted,
    /// Cancel.
    Rejected,
}

/// The dialog's state between frames. Open it with [`Self::open`], draw it
/// with [`Self::ui`] every frame until that returns a result, then read
/// [`Self::path`] (the original's `getPath()`).
pub struct OpenRundownFromUrlDialog {
    repository_url: String,
    rows: Vec<ListedRundown>,
    /// The tree's current row and selection, and its type-ahead (work item
    /// 395): `QTreeWidget` key handling, single selection.
    view: ItemView<usize>,
    /// The column of the current index type-ahead searches: 0 (the icon
    /// column, no text) until a click on a name makes it 1.
    search_column: usize,
    /// `ui`'s clock, for type-ahead between key presses.
    now: f64,
    pending: Option<oneshot::Receiver<Reply>>,
    /// Set by keyboard moves so the list scrolls to the new selection.
    scroll_to_selected: bool,
    /// The list's visible height when last drawn: what Page Up/Down move by.
    viewport: f32,
}

/// `treeWidgetRundowns`: a plain `QTreeWidget`, single selection.
const TREE: item_view::Config = item_view::Config::tree(item_view::Mode::Single);

/// The listing as the tree's model: column 0 holds only the icon, column 1
/// the name.
struct UrlRows<'a> {
    rows: &'a [ListedRundown],
    column: usize,
}

impl item_view::Model for UrlRows<'_> {
    type Key = usize;
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn key(&self, i: usize) -> usize {
        i
    }
    fn find(&self, key: &usize) -> Option<usize> {
        (*key < self.rows.len()).then_some(*key)
    }
    fn text(&self, i: usize) -> &str {
        if self.column == 1 {
            &self.rows[i].name
        } else {
            ""
        }
    }
}

impl OpenRundownFromUrlDialog {
    /// The dialog with no request sent, for hosts and tests that feed the
    /// listing themselves through [`Self::finished`].
    pub fn new(repository_url: impl Into<String>) -> Self {
        OpenRundownFromUrlDialog {
            repository_url: repository_url.into(),
            rows: Vec::new(),
            view: ItemView::new(),
            search_column: 0,
            now: 0.0,
            pending: None,
            scroll_to_selected: false,
            viewport: LIST_VIEWPORT,
        }
    }

    /// The constructor: sends the GET for `repository_url` (the
    /// `RundownRepository` setting) on `runtime` with a client of its own, as
    /// the original makes a `QNetworkAccessManager` per dialog.
    pub fn open(repository_url: impl Into<String>, runtime: &tokio::runtime::Handle) -> Self {
        Self::open_with(repository_url, runtime, Arc::new(Client::new()))
    }

    /// [`Self::open`] with a given client.
    pub fn open_with(
        repository_url: impl Into<String>,
        runtime: &tokio::runtime::Handle,
        client: Arc<Client>,
    ) -> Self {
        let mut dialog = Self::new(repository_url);
        let (tx, rx) = oneshot::channel();
        let url = dialog.repository_url.clone();
        runtime.spawn(async move {
            let reply = fetch(&client, &url).await;
            let _ = tx.send(reply);
        });
        dialog.pending = Some(rx);
        dialog
    }

    /// The repository the rundowns are listed from.
    pub fn repository_url(&self) -> &str {
        &self.repository_url
    }

    /// True until the listing has arrived (or failed).
    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Take the reply if it has arrived. [`Self::ui`] calls this; call it
    /// yourself when driving the dialog without drawing it. Returns true when
    /// the rows changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = self.pending.as_mut() else {
            return false;
        };
        match rx.try_recv() {
            Ok(reply) => {
                self.pending = None;
                self.finished(&reply.body);
                true
            }
            Err(oneshot::error::TryRecvError::Empty) => false,
            Err(oneshot::error::TryRecvError::Closed) => {
                // the task died without a reply: Qt would have finished
                // with an error and an empty body
                self.pending = None;
                self.finished("");
                true
            }
        }
    }

    /// The `finished(QNetworkReply*)` slot: rows are appended.
    pub fn finished(&mut self, data: &str) {
        self.rows.extend(parse_listing(data));
    }

    /// The rundowns listed.
    pub fn rows(&self) -> &[ListedRundown] {
        &self.rows
    }

    /// The selected row.
    pub fn selected(&self) -> Option<usize> {
        self.view.selected().first().copied()
    }

    /// Select a row (and make it current), or clear the selection.
    pub fn select(&mut self, row: Option<usize>) {
        match row.filter(|&r| r < self.rows.len()) {
            Some(r) => {
                let model = UrlRows {
                    rows: &self.rows,
                    column: self.search_column,
                };
                self.view.set_current(&model, &TREE, &r);
            }
            None => self.view.clear_selection(),
        }
    }

    /// `getPath()`: the selected row's URL, or "" when nothing is selected.
    pub fn path(&self) -> String {
        self.selected()
            .and_then(|r| self.rows.get(r))
            .map(|r| r.url.clone())
            .unwrap_or_default()
    }

    /// A key pressed while the dialog has focus. Arrow keys, Home, End and
    /// Page Up/Down move the selection like `QTreeView::moveCursor` (from no
    /// current row, any of them goes to the first row); Enter accepts (Alt+O
    /// is the OK button's mnemonic, answered where it is drawn); Escape
    /// rejects.
    pub fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Option<DialogResult> {
        use egui::Key;
        match key {
            Key::Enter => return Some(DialogResult::Accepted),
            Key::Escape => return Some(DialogResult::Rejected),
            _ => {}
        }
        let k = match key {
            Key::ArrowUp => item_view::Key::Up,
            Key::ArrowDown => item_view::Key::Down,
            Key::ArrowLeft => item_view::Key::Left,
            Key::ArrowRight => item_view::Key::Right,
            Key::Home => item_view::Key::Home,
            Key::End => item_view::Key::End,
            Key::Space => item_view::Key::Space,
            Key::A if modifiers.command => item_view::Key::SelectAll,
            // `QTreeViewPrivate::pageUp`/`pageDown`: a visible height away.
            Key::PageUp | Key::PageDown => {
                let heights = vec![ROW_HEIGHT; self.rows.len()];
                let at = self.view.current().copied();
                let to = caspar_common::page_keys::target(
                    caspar_common::page_keys::View::Tree,
                    &heights,
                    at,
                    self.viewport,
                    key == Key::PageDown,
                )?;
                item_view::Key::Page(to)
            }
            _ => return None,
        };
        self.view_key(&k, item_view::mods(modifiers));
        None
    }

    /// Text typed on the list: type-ahead (`keyboardSearch`) in the
    /// current index's column. The name column is searched only once a
    /// click on a name made it the current column; from the keyboard alone
    /// the current column is the icon's, which has no text, so nothing is
    /// found (as in the C++ client).
    pub fn type_text(&mut self, text: &str, shift: bool) {
        let mods = item_view::Mods {
            shift,
            ..item_view::Mods::NONE
        };
        self.view_key(&item_view::Key::Text(text.to_string()), mods);
    }

    fn view_key(&mut self, key: &item_view::Key, mods: item_view::Mods) {
        let mut model = UrlRows {
            rows: &self.rows,
            column: self.search_column,
        };
        let out = self.view.key(&mut model, &TREE, key, mods, self.now);
        if out.current_changed {
            self.scroll_to_selected = true;
        }
    }

    /// A click on a row. Ctrl/Cmd+click on the selected row clears the
    /// selection, as single-selection trees do in Qt.
    pub fn click(&mut self, row: usize, modifiers: egui::Modifiers) {
        let model = UrlRows {
            rows: &self.rows,
            column: self.search_column,
        };
        self.view
            .click(&model, &TREE, Some(&row), item_view::mods(modifiers));
    }

    /// A click on a row at `x` pixels from the list's left edge: a click on
    /// the name makes the name column the one type-ahead searches.
    pub fn click_at(&mut self, row: usize, x: f32, modifiers: egui::Modifiers) {
        self.search_column = usize::from(x >= ICON_COLUMN_WIDTH);
        self.click(row, modifiers);
    }

    /// Draw the dialog as a modal window. Returns the result on the frame it
    /// closes.
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<DialogResult> {
        if self.poll() {
            ctx.request_repaint();
        }
        if self.is_loading() {
            // keep polling while the listing is on its way
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        let mut result = None;
        // OpenRundownFromUrlDialog.ui: 679x521, `exec()`ed.
        let window = caspar_common::os_window::OsWindow::new(WINDOW_TITLE)
            .id(egui::Id::unique("open_rundown_from_url_dialog"))
            .behaviour(&caspar_common::dialog_behaviour::OPEN_FROM_URL)
            .show(ctx, |ui| {
                // Type-ahead on the list (work item 395).
                self.now = ui.input(|i| i.time);
                let typed: Vec<String> = ui.input(|i| {
                    if i.modifiers.command || i.modifiers.alt || i.modifiers.ctrl {
                        return Vec::new();
                    }
                    i.events
                        .iter()
                        .filter_map(|e| match e {
                            egui::Event::Text(t) if t != " " => Some(t.clone()),
                            _ => None,
                        })
                        .collect()
                });
                let shift = ui.input(|i| i.modifiers.shift);
                for t in &typed {
                    self.type_text(t, shift);
                }
                let keys: Vec<(egui::Key, egui::Modifiers)> = ui.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| match e {
                            egui::Event::Key {
                                key,
                                pressed: true,
                                modifiers,
                                ..
                            } => Some((*key, *modifiers)),
                            _ => None,
                        })
                        .collect()
                });
                for (key, modifiers) in keys {
                    if let Some(r) = self.key(key, modifiers) {
                        result = Some(r);
                        break;
                    }
                }
                if result.is_some() {
                    return;
                }
                let list_height = ui.available_height() - 40.0;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ui.available_width(), list_height));
                    // header: column 0's text is set to "" by the constructor
                    let (header, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), ROW_HEIGHT),
                        egui::Sense::hover(),
                    );
                    ui.painter().text(
                        egui::pos2(header.left() + ICON_COLUMN_WIDTH + 4.0, header.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Name",
                        egui::TextStyle::Body.resolve(ui.style()),
                        ui.visuals().strong_text_color(),
                    );
                    ui.separator();
                    let scrolled = egui::ScrollArea::vertical()
                        .max_height(list_height - 30.0)
                        .auto_shrink([false, false])
                        .show_qt(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for i in 0..self.rows.len() {
                                let selected = self.view.is_selected(&i);
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                                    egui::Sense::click(),
                                );
                                let visuals = ui.visuals();
                                if selected {
                                    ui.painter()
                                        .rect_filled(rect, 0.0, visuals.selection.bg_fill);
                                } else if response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        0.0,
                                        visuals.widgets.hovered.weak_bg_fill,
                                    );
                                }
                                let text_color = if selected {
                                    visuals.selection.stroke.color
                                } else {
                                    visuals.text_color()
                                };
                                paint_rundown_icon(ui.painter(), rect);
                                ui.painter().text(
                                    egui::pos2(
                                        rect.left() + ICON_COLUMN_WIDTH + 4.0,
                                        rect.center().y,
                                    ),
                                    egui::Align2::LEFT_CENTER,
                                    &self.rows[i].name,
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    text_color,
                                );
                                if response.double_clicked() {
                                    self.select(Some(i));
                                    result = Some(DialogResult::Accepted);
                                } else if response.clicked() {
                                    let modifiers = ui.input(|i| i.modifiers);
                                    let x = response
                                        .interact_pointer_pos()
                                        .map_or(0.0, |p| p.x - rect.left());
                                    self.click_at(i, x, modifiers);
                                }
                                if selected && self.scroll_to_selected {
                                    response.scroll_to_me(None);
                                }
                            }
                            self.scroll_to_selected = false;
                        });
                    self.viewport = scrolled.inner_rect.height();
                });
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Qt::NoFocus in the .ui.
                    let ok = |t| egui::Button::new(t).sense(egui::Sense::CLICK);
                    if caspar_common::mnemonic::button(ui, ok, OK_TEXT, false).1 {
                        result = Some(DialogResult::Accepted);
                    }
                });
            });
        if window.close_requested && result.is_none() {
            result = Some(DialogResult::Rejected);
        }
        result
    }
}

/// Row height of the list.
const ROW_HEIGHT: f32 = 20.0;

/// The original's `:/Graphics/Images/Rundown.png` (16x16) in column 0.
fn paint_rundown_icon(painter: &egui::Painter, row: egui::Rect) {
    let icon = egui::Rect::from_center_size(
        egui::pos2(row.left() + ICON_COLUMN_WIDTH / 2.0, row.center().y),
        egui::vec2(16.0, 16.0),
    );
    caspar_common::images::paint(painter, ROW_ICON, icon);
}

/// The rows' icon, a file of `caspar_common::images`.
const ROW_ICON: &str = "Rundown.png";

/// The list's visible height before it is first drawn (the scroll area's
/// height in the dialog's default size).
const LIST_VIEWPORT: f32 = DEFAULT_SIZE[1] - 140.0;

#[cfg(test)]
mod tests {
    use super::*;

    // difference: panel-rundown/kept-though-odd-listing-s-last
    #[test]
    fn last_line_is_dropped() {
        let rows = parse_listing("http://h/p/a.xml\nhttp://h/p/b.xml");
        assert_eq!(
            rows,
            vec![ListedRundown {
                name: "a.xml".into(),
                url: "http://h/p/a.xml".into()
            }]
        );
        assert!(parse_listing("").is_empty());
        assert_eq!(parse_listing("\n").len(), 1);
    }

    #[test]
    fn names_are_decoded_last_segments() {
        assert_eq!(listing_name("http://h/p/My%20Show.xml"), "My Show.xml");
        assert_eq!(listing_name("http://h/p/"), "");
        assert_eq!(listing_name("http://h"), "");
        assert_eq!(listing_name("http://h/p/a.xml?x=1/2"), "a.xml");
    }

    #[test]
    fn subscription_and_hash() {
        assert_eq!(
            subscription("http://repo:8250/profile/show.xml"),
            Some(("show.xml".into(), "profile".into()))
        );
        assert_eq!(subscription("noslash"), None);
        assert_eq!(rundown_hash(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(
            repository_host("http://Repo.Example:8250/a/b"),
            "repo.example"
        );
    }

    // difference: panel-rundown/kept-though-odd-listing-s-last
    #[test]
    fn keyboard_and_path() {
        let mut d = OpenRundownFromUrlDialog::new("");
        let none = egui::Modifiers::NONE;
        assert_eq!(d.key(egui::Key::Enter, none), Some(DialogResult::Accepted));
        assert_eq!(d.path(), "");
        d.finished("http://h/p/a\nhttp://h/p/b\nhttp://h/p/c\n");
        assert_eq!(d.key(egui::Key::ArrowUp, none), None);
        assert_eq!(d.path(), "http://h/p/a");
        d.key(egui::Key::End, none);
        assert_eq!(d.path(), "http://h/p/c");
        d.key(egui::Key::ArrowDown, none);
        assert_eq!(d.path(), "http://h/p/c");
        d.key(egui::Key::ArrowUp, none);
        assert_eq!(d.path(), "http://h/p/b");
        d.click(1, egui::Modifiers::COMMAND);
        assert_eq!(d.path(), "");
        d.key(egui::Key::ArrowDown, none);
        assert_eq!(d.path(), "http://h/p/c");
        assert_eq!(d.key(egui::Key::O, egui::Modifiers::ALT), None);
        assert_eq!(d.key(egui::Key::Escape, none), Some(DialogResult::Rejected));
    }

    /// Type-ahead searches the current index's column: from the keyboard
    /// alone that is the icon column, which has no text, so typing finds
    /// nothing; after a click on a name it is the name column (Qt 6.4 does
    /// this with the C++ dialog too).
    #[test]
    fn typing_finds_a_name_only_after_a_click_on_one() {
        let mut d = OpenRundownFromUrlDialog::new("");
        d.finished("http://h/p/alpha.xml\nhttp://h/p/bravo.xml\nhttp://h/p/charlie.xml\n");
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(d.selected(), Some(0));
        d.now = 1.0;
        d.type_text("c", false);
        assert_eq!(d.selected(), Some(0), "the icon column has no text");
        d.click_at(0, ICON_COLUMN_WIDTH + 10.0, egui::Modifiers::NONE);
        d.now = 2.0;
        d.type_text("c", false);
        assert_eq!(d.path(), "http://h/p/charlie.xml");
        d.now = 3.0;
        d.type_text("B", true);
        assert_eq!(d.path(), "http://h/p/bravo.xml");
    }

    /// Page Up/Down move by the list's visible height, as a QTreeWidget
    /// does, here at two heights (the dialog's own, and a taller one).
    #[test]
    fn page_up_and_down_move_by_the_visible_height() {
        for (viewport, page) in [(LIST_VIEWPORT, 19), (500.0, 25)] {
            let mut d = OpenRundownFromUrlDialog::new("");
            let listing: String = (0..60).map(|i| format!("http://h/p/r{i}.xml\n")).collect();
            d.finished(&listing);
            d.viewport = viewport;
            let none = egui::Modifiers::NONE;
            // From no current row: the first.
            d.key(egui::Key::PageDown, none);
            assert_eq!(d.path(), "http://h/p/r0.xml");
            d.key(egui::Key::PageDown, none);
            assert_eq!(d.path(), format!("http://h/p/r{page}.xml"));
            d.key(egui::Key::PageDown, egui::Modifiers::SHIFT);
            assert_eq!(d.path(), format!("http://h/p/r{}.xml", 2 * page));
            d.key(egui::Key::PageDown, none);
            d.key(egui::Key::PageDown, none);
            assert_eq!(d.path(), "http://h/p/r59.xml");
            d.key(egui::Key::PageUp, none);
            // ceil: a partly shown row counts on the way up.
            let up = 59 - (viewport / ROW_HEIGHT).ceil() as usize;
            assert_eq!(d.path(), format!("http://h/p/r{up}.xml"));
        }
    }

    // difference: panel-rundown/dialog-egui-modal
    #[test]
    fn the_dialog_is_sized_like_the_ui_file_and_escape_rejects() {
        assert_eq!(DEFAULT_SIZE, [679.0, 521.0]);
        let mut d = OpenRundownFromUrlDialog::new("");
        assert_eq!(
            d.key(egui::Key::Escape, egui::Modifiers::NONE),
            Some(DialogResult::Rejected)
        );
    }

    #[test]
    fn the_row_icon_is_the_original_rundown_png() {
        let ctx = egui::Context::default();
        let row = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, ROW_HEIGHT));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_rundown_icon(ui.painter(), row);
        });
        output.textures_delta.clear();
        let images: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some(m.calc_bounds())
                }
                _ => None,
            })
            .collect();
        assert_eq!(images.len(), 1, "{images:?}");
        assert_eq!(images[0].size(), egui::vec2(16.0, 16.0));
        assert_eq!(images[0].center().x, ICON_COLUMN_WIDTH / 2.0);
        assert!(caspar_common::images::bytes(ROW_ICON).is_some());
    }
}
