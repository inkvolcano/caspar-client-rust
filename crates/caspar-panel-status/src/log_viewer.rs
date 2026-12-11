//! `src/Widgets/LogViewerDialog`: Help > Show Log, the client's own daily log
//! in the client. Pick the day, filter to warnings and errors or errors only,
//! search; today's log is followed as it is written.

use caspar_common::os_window::OsWindow;
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use egui::RichText;

use caspar_common::log_lines::{self, Entry, Filter, Reader};

/// The newest this many matching entries are shown.
pub const SHOWN: usize = 5000;
/// Today's log is read again this often while following.
pub const FOLLOW_MS: i64 = 2000;
/// A search waits for a pause in typing this long.
pub const SEARCH_DELAY_MS: i64 = 250;

/// `%USERPROFILE%/.CasparCG/Client/Logs`.
pub fn log_folder(home: &Path) -> PathBuf {
    home.join(".CasparCG").join("Client").join("Logs")
}

/// `Client_2026-12-10.log`.
pub fn file_name_for(day: NaiveDate) -> String {
    format!("Client_{}.log", day.format("%Y-%m-%d"))
}

/// A day in the picker: "Today", "Wed 9 Dec 2026", or the file name when it
/// holds no date.
pub fn day_label(file_name: &str, today: NaiveDate) -> String {
    let date = file_name
        .get(7..17)
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    match date {
        Some(day) if day == today => "Today".into(),
        Some(day) => day.format("%a %-d %b %Y").to_string(),
        None => file_name.into(),
    }
}

/// The logs in `folder`, newest first, as (label, path).
pub fn days(folder: &Path, today: NaiveDate) -> Vec<(String, PathBuf)> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.starts_with("Client_") && n.ends_with(".log"))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by(|a, b| qtcompat::compare_utf16(b, a));
    names
        .into_iter()
        .map(|n| (day_label(&n, today), folder.join(&n)))
        .collect()
}

/// The count line under the log.
pub fn count_text(matching: usize, total: usize) -> String {
    if matching > SHOWN {
        format!("The newest {SHOWN} of {matching} matching entries, of {total} in this log.")
    } else {
        format!("{matching} matching entries, of {total} in this log.")
    }
}

/// What is shown: the newest matching entries, formatted, and the count line.
pub fn view(
    entries: &[Entry],
    writing: Option<&Entry>,
    filter: Filter,
    search: &str,
) -> (String, String) {
    let all: Vec<&Entry> = entries.iter().chain(writing).collect();
    let mut lines: Vec<String> = Vec::new();
    let mut matching = 0;
    for entry in all.iter().rev() {
        if !log_lines::passes(entry, filter, search) {
            continue;
        }
        matching += 1;
        if lines.len() < SHOWN {
            lines.push(log_lines::format(entry));
        }
    }
    lines.reverse();
    (lines.join("\n"), count_text(matching, all.len()))
}

/// One open log, read as it grows.
#[derive(Debug, Default)]
pub struct LogFile {
    /// The log file; `None` when there is none for the day.
    pub path: Option<PathBuf>,
    /// The entries read so far.
    pub entries: Vec<Entry>,
    reader: Reader,
    read_to: u64,
    /// Holds a character the client was half way through writing when the
    /// file was read, for the next read.
    decoder: qtcompat::utf8::Utf8Decoder,
}

impl LogFile {
    /// Opens `path` and reads what is there.
    pub fn open(path: Option<PathBuf>) -> Self {
        LogFile {
            path,
            ..Default::default()
        }
    }

    /// `follow()`: reads what was added. Only today's log grows; another day's
    /// is read once. Returns whether anything changed.
    pub fn follow(&mut self, today: NaiveDate, following: bool) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        let is_today =
            path.file_name().and_then(|n| n.to_str()) == Some(file_name_for(today).as_str());
        if self.read_to > 0 && (!is_today || !following) {
            return false;
        }
        let Ok(mut file) = fs::File::open(&path) else {
            return false;
        };
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        if size < self.read_to {
            // Shorter than before: started again. Read it from the top.
            self.entries.clear();
            self.reader = Reader::default();
            self.read_to = 0;
            self.decoder = qtcompat::utf8::Utf8Decoder::new();
        }
        if size == self.read_to {
            return false;
        }
        if file.seek(SeekFrom::Start(self.read_to)).is_err() {
            return false;
        }
        let mut piece = Vec::new();
        if file.read_to_end(&mut piece).is_err() {
            return false;
        }
        self.read_to += piece.len() as u64;
        // difference: panel-status/log-viewer-reads-split-characters-whole
        // The original decodes each read on its own (`QString::fromUtf8`), so
        // a character the client was still writing when the viewer read
        // became U+FFFD, and so did the rest of it on the next read.
        let text = self.decoder.decode(&piece);
        self.entries.extend(self.reader.feed(&text));
        if !is_today {
            self.entries.extend(self.reader.flush());
        }
        true
    }

    /// The entry still being written, so following is not one behind.
    pub fn writing(&self) -> Option<Entry> {
        self.reader.peek().cloned()
    }
}

/// What the log viewer asks of the rest of the client.
pub trait LogViewerHost {
    /// The time now, in milliseconds.
    fn now_ms(&self) -> i64;
    /// Today's date.
    fn today(&self) -> NaiveDate;
    /// Opens the log folder in the file manager.
    fn open_folder(&mut self, folder: &Path);
}

/// The id of the log viewer's window, to raise it by (`LogViewerDialog::openFor`
/// raises the one open).
pub fn window_id() -> egui::Id {
    egui::Id::unique("caspar-log-viewer")
}

/// The log viewer window.
pub struct LogViewer {
    /// The log folder.
    pub folder: PathBuf,
    /// Whether the window is open.
    pub open: bool,
    days: Vec<(String, PathBuf)>,
    day: usize,
    filter: Filter,
    search: String,
    search_changed_at: Option<i64>,
    following: bool,
    file: LogFile,
    last_follow: i64,
    shown: (String, String),
    /// The text was set again since it was last drawn: the view goes to the
    /// end or the top, as `refreshView` leaves it.
    refreshed: bool,
    /// The text view as last drawn: content height, visible height and
    /// scroll offset, in points.
    text_view: (f32, f32, f32),
}

/// Where `LogViewerDialog::refreshView` leaves the text after setting it
/// again (`caspar_common::scroll_to::log_viewer_after_refresh`, item 424):
/// at the end (`true`) when it was within two lines of the end, otherwise at
/// the top. `view` is (content height, visible height, offset) before, in
/// points; `line` is a line's height.
fn after_refresh(view: (f32, f32, f32), line: f32) -> bool {
    let (content, visible, offset) = view;
    let line = line.max(1.0);
    let value = (offset / line).round() as i64;
    let max = ((content - visible).max(0.0) / line).ceil() as i64;
    caspar_common::scroll_to::log_viewer_at_end(value, max)
}

impl LogViewer {
    /// A viewer over `folder`, showing `today`'s log.
    pub fn new(folder: PathBuf, today: NaiveDate) -> Self {
        let mut viewer = LogViewer {
            folder,
            open: true,
            days: Vec::new(),
            day: 0,
            filter: Filter::Everything,
            search: String::new(),
            search_changed_at: None,
            following: true,
            file: LogFile::default(),
            last_follow: 0,
            shown: (String::new(), String::new()),
            refreshed: false,
            text_view: (0.0, 0.0, 0.0),
        };
        viewer.fill_days(today);
        viewer.load(today);
        viewer
    }

    /// The log text in its scroll area, `max_height` high at most: after
    /// a refresh at the end or the top, as [`after_refresh`] says.
    /// Returns the area's id and its rectangle on screen.
    fn text_area(&mut self, ui: &mut egui::Ui, max_height: f32) -> (egui::Id, egui::Rect) {
        let mut area = egui::ScrollArea::both()
            .id_salt("caspar-log-viewer-text")
            .max_height(max_height)
            .min_scrolled_height(max_height)
            .auto_shrink([false, false]);
        let mut to_end = false;
        if std::mem::take(&mut self.refreshed) {
            let line = ui.text_style_height(&egui::TextStyle::Monospace);
            to_end = after_refresh(self.text_view, line);
            if !to_end {
                area = area.vertical_scroll_offset(0.0);
            }
        }
        let shown = area.show_qt(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(&self.shown.0).monospace())
                    .selectable(true)
                    .extend(),
            );
            if to_end {
                // The end of the new text as laid out, so the offset
                // stays in range (past it egui rubber-bands back,
                // showing nothing); drawn from the next frame.
                ui.scroll_to_cursor_animation(
                    Some(egui::Align::BOTTOM),
                    egui::style::ScrollAnimation::none(),
                );
                ui.ctx().request_repaint();
            }
        });
        self.text_view = (
            shown.content_size.y,
            shown.inner_rect.height(),
            shown.state.clamped_offset().y,
        );
        (shown.id, shown.inner_rect)
    }

    fn fill_days(&mut self, today: NaiveDate) {
        self.days = days(&self.folder, today);
        self.day = 0;
    }

    fn load(&mut self, today: NaiveDate) {
        let path = self.days.get(self.day).map(|(_, p)| p.clone());
        self.file = LogFile::open(path);
        if self.file.path.is_none() {
            let folder = self.folder.display().to_string();
            let folder = if cfg!(windows) {
                folder.replace('/', "\\")
            } else {
                folder
            };
            self.shown = (format!("No log files in {folder}"), String::new());
            self.refreshed = true;
            return;
        }
        self.file.follow(today, self.following);
        self.refresh();
    }

    fn refresh(&mut self) {
        let writing = self.file.writing();
        self.shown = view(
            &self.file.entries,
            writing.as_ref(),
            self.filter,
            &self.search,
        );
        self.refreshed = true;
    }

    /// Draws the window, if open.
    pub fn show(&mut self, ctx: &egui::Context, host: &mut dyn LogViewerHost) {
        let now = host.now_ms();
        let today = host.today();
        if now - self.last_follow >= FOLLOW_MS {
            self.last_follow = now;
            if self.file.follow(today, self.following) {
                self.refresh();
            }
        }
        if self
            .search_changed_at
            .is_some_and(|t| now - t >= SEARCH_DELAY_MS)
        {
            self.search_changed_at = None;
            self.refresh();
        }

        let mut open = self.open;
        let window = OsWindow::new("Client Log")
            .id(window_id())
            .behaviour(&caspar_common::dialog_behaviour::LOG_VIEWER)
            .esc_rejects(true)
            .show(ctx, |ui| self.contents(ui, host, now, today));
        open &= !window.close_requested;
        self.open = self.open && open;
        if self.open {
            ctx.request_repaint_after(std::time::Duration::from_millis(SEARCH_DELAY_MS as u64));
        }
    }

    /// The dialog's contents: the Day/Show/Search/Follow row, the log and the
    /// count with Open Folder and Close. `show` puts them in the window; the
    /// visual comparison draws them alone (tests/visual/status).
    pub fn contents(
        &mut self,
        ui: &mut egui::Ui,
        host: &mut dyn LogViewerHost,
        now: i64,
        today: NaiveDate,
    ) {
        // Qt makes Open Folder, the first auto-default button, the
        // default: Enter anywhere in the dialog but on Close opens
        // the folder (Esc is the window's reject). Taken before the
        // combo boxes and the check box, which do not take Enter in
        // Qt. The first combo box has the focus when it opens.
        let close_key = egui::Id::unique("log-viewer-close-button");
        let close_id = ui.data(|d| d.get_temp::<egui::Id>(close_key));
        let enter = !ui.ctx().any_popup_open()
            && ui.ctx().memory(|m| m.focused()) != close_id
            && caspar_common::dialog::window_is_active(ui, egui::Id::unique("Client Log"))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        ui.horizontal(|ui| {
            // LogViewerDialog's QHBoxLayout: Qt's 6 px between widgets.
            ui.spacing_mut().item_spacing.x = caspar_common::dialog::QT_LAYOUT_SPACING;
            ui.label("Day");
            let current = self
                .days
                .get(self.day)
                .map(|(l, _)| l.clone())
                .unwrap_or_default();
            let mut chosen = self.day;
            let day_width =
                caspar_common::qt_grid::combo_width(ui, self.days.iter().map(|(l, _)| l.as_str()));
            let day = egui::ComboBox::from_id_salt("log-day")
                .width(day_width)
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (index, (label, _)) in self.days.iter().enumerate() {
                        ui.selectable_value(&mut chosen, index, label);
                    }
                });
            caspar_common::os_window::focus_on_open(day.response);
            if chosen != self.day {
                self.day = chosen;
                self.load(today);
            }
            ui.add_space(12.0);
            ui.label("Show");
            let names = ["Everything", "Warnings and errors", "Errors only"];
            let filters = [
                Filter::Everything,
                Filter::WarningsAndErrors,
                Filter::Errors,
            ];
            let mut filter = self.filter;
            let filter_width = caspar_common::qt_grid::combo_width(ui, names);
            egui::ComboBox::from_id_salt("log-filter")
                .width(filter_width)
                .selected_text(names[filters.iter().position(|f| *f == filter).unwrap_or(0)])
                .show_ui(ui, |ui| {
                    for (name, f) in names.iter().zip(filters) {
                        ui.selectable_value(&mut filter, f, *name);
                    }
                });
            if filter != self.filter {
                self.filter = filter;
                self.refresh();
            }
            ui.add_space(12.0);
            if ui
                .add(
                    caspar_common::text_field::TextField::singleline(&mut self.search)
                        .hint_text("Search")
                        .desired_width(ui.available_width() - 80.0),
                )
                .changed()
            {
                self.search_changed_at = Some(now);
            }
            ui.checkbox(&mut self.following, "Follow")
                .qt_tooltip("Add new lines as the client writes them (today's log only).");
        });

        // plainTextEditLog: a read-only, non-wrapping QPlainTextEdit, one Tab
        // stop. The style sheet's text-field background and 1 px border round
        // the log, which starts 4 px in (as the HTTP log's field).
        let bottom = 28.0;
        let visuals = ui.visuals();
        let field = egui::Frame::new()
            .fill(visuals.extreme_bg_color)
            .stroke(egui::Stroke::new(
                1.0,
                visuals.widgets.noninteractive.bg_stroke.color,
            ))
            .inner_margin(egui::Margin::same(4));
        let height = (ui.available_height() - bottom - 8.0).max(0.0);
        let text_rect = field
            .show(ui, |ui| self.text_area(ui, height).1)
            .inner;
        caspar_common::focus::tab_stop(
            ui,
            text_rect,
            egui::Id::unique("log-viewer-text"),
            "Log",
        );

        ui.horizontal(|ui| {
            ui.label(&self.shown.1);
            // Drawn left to right: Tab reaches Open Folder first.
            caspar_common::dialog::trailing(ui, |ui| {
                ui.spacing_mut().item_spacing.x = caspar_common::dialog::QT_LAYOUT_SPACING;
                if ui
                    .add(caspar_common::dialog::push_button(ui, "Open Folder"))
                    .clicked()
                    || enter
                {
                    host.open_folder(&self.folder);
                }
                let close = ui.add(caspar_common::dialog::push_button(ui, "Close"));
                ui.data_mut(|d| d.insert_temp(close_key, close.id));
                if close.clicked() {
                    self.open = false;
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("caspar-panel-status-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn day_labels() {
        let today = day(2026, 12, 10);
        assert_eq!(day_label("Client_2026-12-10.log", today), "Today");
        assert_eq!(day_label("Client_2026-12-09.log", today), "Wed 9 Dec 2026");
        assert_eq!(day_label("Client_old.log", today), "Client_old.log");
        assert_eq!(file_name_for(today), "Client_2026-12-10.log");
    }

    #[test]
    fn days_are_newest_first() {
        let dir = temp_folder("days");
        for name in [
            "Client_2026-12-08.log",
            "Client_2026-12-10.log",
            "other.txt",
            "Client_2026-12-09.log",
        ] {
            fs::write(dir.join(name), "").unwrap();
        }
        let labels: Vec<String> = days(&dir, day(2026, 12, 10))
            .into_iter()
            .map(|(l, _)| l)
            .collect();
        assert_eq!(labels, vec!["Today", "Wed 9 Dec 2026", "Tue 8 Dec 2026"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn counts() {
        assert_eq!(count_text(3, 10), "3 matching entries, of 10 in this log.");
        assert_eq!(
            count_text(5001, 6000),
            "The newest 5000 of 5001 matching entries, of 6000 in this log."
        );
    }

    #[test]
    fn view_keeps_the_newest_and_shows_the_one_being_written() {
        let entries: Vec<Entry> = (0..(SHOWN + 2))
            .map(|i| Entry {
                time: "2026-11-15 09:00:00.000".into(),
                level: 'I',
                text: i.to_string(),
            })
            .collect();
        let writing = Entry {
            time: "2026-11-15 09:00:01.000".into(),
            level: 'C',
            text: "last".into(),
        };
        let (text, count) = view(&entries, Some(&writing), Filter::Everything, "");
        assert_eq!(text.lines().count(), SHOWN);
        assert!(text.ends_with("09:00:01.000  C  last"));
        assert_eq!(
            count,
            format!(
                "The newest {SHOWN} of {} matching entries, of {} in this log.",
                SHOWN + 3,
                SHOWN + 3
            )
        );
        let (text, count) = view(&entries, Some(&writing), Filter::Errors, "");
        assert_eq!(
            (text.as_str(), count.as_str()),
            (
                "09:00:01.000  C  last",
                "1 matching entries, of 5003 in this log."
            )
        );
    }

    // Qt: LogViewerDialog::refreshView, QPlainTextEdit::setPlainText (item 424)
    #[test]
    fn a_refresh_follows_the_end_only_from_near_it_else_goes_to_the_top() {
        let line = 14.0;
        // 100 lines, 20 shown: the end is 80 lines down.
        let view = |at: f32| (100.0 * line, 20.0 * line, at * line);
        assert!(after_refresh(view(80.0), line));
        assert!(after_refresh(view(78.0), line));
        assert!(!after_refresh(view(77.0), line));
        assert!(!after_refresh(view(0.0), line));
        // Opened: nothing drawn yet, at the end.
        assert!(after_refresh((0.0, 0.0, 0.0), line));
    }

    /// Following the end keeps the offset inside the text, never past it
    /// (egui would show empty space while it springs back).
    #[test]
    fn the_viewer_follows_the_end_without_overscrolling() {
        let ctx = egui::Context::default();
        let mut viewer = LogViewer::new(temp_folder("follow-end"), day(2026, 12, 10));
        let lines = |n: usize| -> String { (0..n).map(|i| format!("line {i}\n")).collect() };
        let mut seen = Vec::new();
        for n in [200, 200, 260, 260, 260] {
            if viewer.shown.0.lines().count() != n {
                viewer.shown.0 = lines(n);
                viewer.refreshed = true;
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let mut id = None;
            let mut out = ctx.run_ui(input, |ui| id = Some(viewer.text_area(ui, 500.0).0));
            out.textures_delta.clear();
            let (content, visible, _) = viewer.text_view;
            let offset = egui::scroll_area::State::load(&ctx, id.unwrap())
                .unwrap()
                .unclamped_offset()
                .y;
            assert!(
                offset <= content - visible + 0.5,
                "{offset} {content} {visible}"
            );
            seen.push((offset, content - visible));
        }
        let (offset, max) = *seen.last().unwrap();
        assert!(max > 1000.0 && (offset - max).abs() < 0.5, "{seen:?}");
    }

    #[test]
    fn following_todays_log() {
        let dir = temp_folder("follow");
        let today = day(2026, 12, 10);
        let path = dir.join(file_name_for(today));
        let mut file = fs::File::create(&path).unwrap();
        write!(
            file,
            "[2026-12-10 09:00:00.000] [1] [I] one\r\n[2026-12-10 09:00:01.000] [1] [W] tw"
        )
        .unwrap();
        file.flush().unwrap();

        let mut log = LogFile::open(Some(path.clone()));
        assert!(log.follow(today, true));
        assert_eq!(
            log.entries.len(),
            0,
            "the entry stays open until the next one starts"
        );
        assert_eq!(
            log.writing().unwrap().text,
            "one",
            "the second line is not complete yet"
        );

        write!(file, "o\r\n").unwrap();
        file.flush().unwrap();
        assert!(log.follow(today, true));
        assert_eq!(log.writing().unwrap().text, "two");
        assert!(!log.follow(today, true), "nothing new");
        assert_eq!(
            log.entries.len(),
            1,
            "the second head closed the first entry"
        );

        // Started again: read from the top.
        fs::write(&path, "[2026-12-10 10:00:00.000] [1] [E] x\n").unwrap();
        assert!(log.follow(today, true));
        assert_eq!(log.entries.len(), 0);
        assert_eq!(
            log.writing().unwrap().text,
            "[2026-12-10 10:00:00.000] [1] [E] x",
            "E is not a level the log writes"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_days_log_is_read_once_and_finished() {
        let dir = temp_folder("other-day");
        let path = dir.join("Client_2026-12-01.log");
        fs::write(&path, "[2026-12-01 09:00:00.000] [1] [I] only").unwrap();
        let mut log = LogFile::open(Some(path.clone()));
        assert!(log.follow(day(2026, 12, 10), true));
        assert_eq!(log.entries.len(), 1, "flushed: the last entry is complete");
        fs::write(&path, "[2026-12-01 09:00:00.000] [1] [I] only\nmore\n").unwrap();
        assert!(!log.follow(day(2026, 12, 10), true));
        fs::remove_dir_all(&dir).unwrap();
    }

    // difference: panel-status/log-viewer-reads-split-characters-whole
    #[test]
    fn a_character_cut_by_a_read_is_kept_whole() {
        let dir = temp_folder("split");
        let today = day(2026, 12, 10);
        let path = dir.join(file_name_for(today));
        let line = "[2026-12-10 09:00:00.000] [1] [I] Sent message to 10.0.0.1:5250: PLAY 1-10 \"CAFÉ_ÉTÉ\"\\r\\n\n";
        let bytes = line.as_bytes();
        // The client had written up to the middle of the first É.
        let cut = line.find('É').unwrap() + 1;
        fs::write(&path, &bytes[..cut]).unwrap();
        let mut log = LogFile::open(Some(path.clone()));
        assert!(log.follow(today, true));
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&bytes[cut..]).unwrap();
        file.flush().unwrap();
        assert!(log.follow(today, true));
        assert_eq!(
            log.writing().unwrap().text,
            "Sent message to 10.0.0.1:5250: PLAY 1-10 \"CAFÉ_ÉTÉ\"\\r\\n"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn at_midnight_yesterdays_log_stops_and_today_is_not_listed_until_reopened() {
        // LogViewerDialog::follow decides "today" by the clock each time, and
        // fillDays runs only when the dialog is made: a viewer left open over
        // midnight keeps showing yesterday's file, no longer followed, and the
        // new day's file is not in the Day list until Show Log is opened again.
        let dir = temp_folder("midnight");
        let yesterday = day(2026, 12, 9);
        let today = day(2026, 12, 10);
        let old = dir.join(file_name_for(yesterday));
        fs::write(&old, "[2026-12-09 23:59:59.000] [1] [I] late\n").unwrap();
        let mut viewer = LogViewer::new(dir.clone(), yesterday);
        assert_eq!(viewer.days.len(), 1);
        assert!(!viewer.file.follow(yesterday, true));

        let mut file = fs::OpenOptions::new().append(true).open(&old).unwrap();
        file.write_all(b"[2026-12-09 23:59:59.900] [1] [I] last of the day\n")
            .unwrap();
        fs::write(
            dir.join(file_name_for(today)),
            "[2026-12-10 00:00:00.100] [1] [I] first of the day\n",
        )
        .unwrap();
        assert!(!viewer.file.follow(today, true), "not today's: read once");
        assert_eq!(viewer.days.len(), 1, "the list is the one made at opening");
        assert_eq!(
            LogViewer::new(dir.clone(), today).days[0].0,
            "Today",
            "opened again, today's file is listed first"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;

    struct Host;
    impl LogViewerHost for Host {
        fn now_ms(&self) -> i64 {
            0
        }
        fn today(&self) -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()
        }
        fn open_folder(&mut self, _: &Path) {}
    }

    /// The C++ Client Log's chain (dialog_behaviour.golden): Day, Show,
    /// Search, Follow, the log, Open Folder, Close.
    #[test]
    fn log_viewer_tab_order_is_qts() {
        let dir = std::env::temp_dir().join("caspar-log-viewer-tab-order");
        let mut viewer = LogViewer::new(dir, Host.today());
        let ctx = egui::Context::default();
        let chain =
            caspar_common::focus::tab_chain(&ctx, |ui| viewer.show(ui.ctx(), &mut Host), 20);
        assert_eq!(chain.len(), 7, "{chain:?}");
        assert_eq!(&chain[3..], ["Follow", "Log", "Open Folder", "Close"]);
    }
}
