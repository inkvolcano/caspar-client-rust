//! Stand-ins for rules other threads are porting, so this crate builds before
//! they merge. Each names the crate it stands in for; at merge each is
//! replaced by a `use` of the real one and its tests go with it.

/// Stands in for `caspar_common::log_lines` (wave 1, item 3):
/// `src/Common/LogLines.h`.
pub mod log_lines {
    use regex::Regex;
    use std::sync::OnceLock;

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    /// One log entry.
    pub struct Entry {
        /// "2026-11-15 09:38:20.246", empty for text before the first entry.
        pub time: String,
        /// D, I, W, C, F; '?' when the line has none.
        pub level: char,
        /// The message, continuation lines included.
        pub text: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    /// Which entries the log viewer shows.
    pub enum Filter {
        #[default]
        /// Every entry.
        Everything,
        /// Warnings, criticals and fatals.
        WarningsAndErrors,
        /// Criticals and fatals.
        Errors,
    }

    /// Whether `entry` passes `filter` and contains `search` (case-insensitive).
    pub fn passes(entry: &Entry, filter: Filter, search: &str) -> bool {
        let level = entry.level;
        if filter == Filter::WarningsAndErrors && !matches!(level, 'W' | 'C' | 'F') {
            return false;
        }
        if filter == Filter::Errors && !matches!(level, 'C' | 'F') {
            return false;
        }
        let search = search.trim();
        search.is_empty() || crate::qt::contains_case_insensitive(&entry.text, search)
    }

    fn head() -> &'static Regex {
        static HEAD: OnceLock<Regex> = OnceLock::new();
        HEAD.get_or_init(|| {
            Regex::new(
                r"^\[(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d+)\]\s+\[[^\]]*\]\s+\[([DIWCF])\]\s?(.*)$",
            )
            .expect("log head pattern")
        })
    }

    /// Reads log text into entries, in pieces as a growing file is followed.
    #[derive(Debug, Clone, Default)]
    pub struct Reader {
        rest: String,
        open: Entry,
        has_open: bool,
    }

    impl Reader {
        /// Reads `piece`, returning the entries it completes.
        pub fn feed(&mut self, piece: &str) -> Vec<Entry> {
            let mut done = Vec::new();
            self.rest.push_str(piece);

            let mut from = 0;
            while let Some(offset) = self.rest[from..].find('\n') {
                let newline = from + offset;
                let mut line = &self.rest[from..newline];
                from = newline + 1;
                if let Some(stripped) = line.strip_suffix('\r') {
                    line = stripped;
                }

                if let Some(m) = head().captures(line) {
                    if self.has_open {
                        done.push(std::mem::take(&mut self.open));
                    }
                    self.open = Entry {
                        time: m[1].to_string(),
                        level: m[2].chars().next().unwrap_or('?'),
                        text: m[3].to_string(),
                    };
                    self.has_open = true;
                } else if self.has_open {
                    self.open.text.push('\n');
                    self.open.text.push_str(line);
                } else {
                    self.open = Entry {
                        time: String::new(),
                        level: '?',
                        text: line.to_string(),
                    };
                    self.has_open = true;
                }
            }

            self.rest.drain(..from);
            done
        }

        /// The entry still open (more lines may follow).
        pub fn peek(&self) -> Option<Entry> {
            self.has_open.then(|| self.open.clone())
        }

        /// Ends the open entry and returns it.
        pub fn flush(&mut self) -> Vec<Entry> {
            let mut done = Vec::new();
            if !self.rest.is_empty() {
                done.extend(self.feed("\n"));
            }
            if self.has_open {
                done.push(std::mem::take(&mut self.open));
            }
            self.has_open = false;
            done
        }
    }

    /// Every entry in `text`.
    pub fn parse(text: &str) -> Vec<Entry> {
        let mut reader = Reader::default();
        let mut entries = reader.feed(text);
        entries.extend(reader.flush());
        entries
    }

    /// The entry as the log file writes it.
    pub fn format(entry: &Entry) -> String {
        if entry.time.is_empty() {
            return entry.text.clone();
        }
        let time = entry.time.get(11..).unwrap_or("");
        format!("{}  {}  {}", time, entry.level, entry.text)
    }

    /// tools/test-loglines.cpp
    #[cfg(test)]
    mod tests {
        use super::*;

        const LOG: &str = "[2026-11-15 09:38:20.246] [8990] [D] Starting CasparCG Client 2.3.1.fc570e46a6\r\n\
[2026-11-15 09:38:23.785] [8990] [W] QObject::connect: No such slot RundownWidget::tabCloseRequested(int)\r\n\
[2026-11-15 09:38:24.595] [8990] [I] libpng warning: iCCP: known incorrect sRGB profile\r\n\
[2026-11-15 09:38:25.001] [8990] [C] Failed to execute sql query: SELECT 1\r\n    second line of the same message\r\n\
[2026-11-15 09:38:27.314] [8990] [D] Starting the client took 7061 ms\r\n";

        #[test]
        fn log_lines() {
            let entries = parse(LOG);
            assert_eq!(entries.len(), 5, "five entries");
            assert!(
                entries[1].level == 'W'
                    && entries[1].time == "2026-11-15 09:38:23.785"
                    && entries[1].text.starts_with("QObject::connect"),
                "time, level and message read"
            );
            assert_eq!(
                entries[3].text,
                "Failed to execute sql query: SELECT 1\n    second line of the same message",
                "a line without a head belongs to the entry before it"
            );

            let warnings = entries
                .iter()
                .filter(|e| passes(e, Filter::WarningsAndErrors, ""))
                .count();
            let errors = entries
                .iter()
                .filter(|e| passes(e, Filter::Errors, ""))
                .count();
            let matching = entries
                .iter()
                .filter(|e| passes(e, Filter::Everything, "  STARTING "))
                .count();
            assert!(
                warnings == 2 && errors == 1,
                "warnings and errors: 2; errors only: 1"
            );
            assert_eq!(matching, 2, "search ignores case and the spaces around it");
            assert!(
                passes(&entries[3], Filter::Errors, "second line"),
                "and finds a word on a continuation line"
            );

            let mut reader = Reader::default();
            let mut followed = reader.feed(&LOG[..140]);
            assert!(
                followed.is_empty(),
                "an entry is finished only once the next one has fully arrived"
            );
            followed.extend(reader.feed(&LOG[140..290]));
            followed.extend(reader.feed(&LOG[290..]));
            let writing = reader.peek();
            assert!(
                writing.is_some_and(|w| w.text.starts_with("Starting the client took")),
                "the entry still being written can be seen before it is finished"
            );
            followed.extend(reader.flush());
            assert!(
                followed.len() == entries.len()
                    && followed[1].text == entries[1].text
                    && followed[3].text == entries[3].text,
                "and the pieces read the same as the whole, no message cut in two"
            );

            assert!(
                format(&entries[1]).starts_with("09:38:23.785  W  QObject::connect"),
                "shown with its time, level and message"
            );
            assert_eq!(
                parse("not a log line\n")[0].level,
                '?',
                "text that is not an entry is still shown"
            );
        }
    }
}

/// Stands in for `caspar_common::channel_badge` and `Global.h`'s
/// `ChannelColor` (wave 1, item 3).
pub mod channel_badge {
    /// Golden angle between channel hues, in degrees.
    pub const DEFAULT_ANGLE: f64 = 137.508;
    /// Hue of channel 1, in degrees.
    pub const DEFAULT_OFFSET: f64 = 120.0;
    /// Badge saturation.
    pub const DEFAULT_SATURATION: f64 = 0.65;
    /// Badge lightness.
    pub const DEFAULT_LIGHTNESS: f64 = 0.30;

    /// `ChannelColor::hue`: degrees in [0, 360).
    pub fn hue(channel: i32) -> f64 {
        let h = channel as f64 * DEFAULT_ANGLE + DEFAULT_OFFSET;
        h - ((h / 360.0) as i32) as f64 * 360.0
    }

    /// `QColor::fromHslF(...).name()` as RGB bytes.
    pub fn colour(channel: i32) -> [u8; 3] {
        hsl_to_rgb(hue(channel) / 360.0, DEFAULT_SATURATION, DEFAULT_LIGHTNESS)
    }

    /// `ChannelBadge::style`'s font size.
    pub fn font_size(big_bold: bool) -> f32 {
        if big_bold {
            14.0
        } else {
            10.0
        }
    }

    // QColor::fromHslF, then the 16-bit components rounded to 8 bits.
    fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
        if s == 0.0 {
            let v = (l * 255.0).round() as u8;
            return [v, v, v];
        }
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        let channel = |mut t: f64| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            let v = if 6.0 * t < 1.0 {
                p + (q - p) * 6.0 * t
            } else if 2.0 * t < 1.0 {
                q
            } else if 3.0 * t < 2.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            };
            // QColor stores 16 bits per component; name() takes the top byte.
            let wide = (v * 65535.0).round() as u32;
            ((wide - (wide >> 8) + 0x80) >> 8) as u8
        };
        [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
    }
}

/// Stands in for `caspar_common::reference_image` (wave 1, item 2):
/// `ReferenceImage::markGlyphs`.
pub mod reference_image {
    /// The small mark on a key or a row that has something to hover: a
    /// framed picture, a pencil, both, or nothing.
    pub fn mark_glyphs(data_uri: &str, note: &str) -> String {
        let mut glyphs = String::new();
        if data_uri.starts_with("data:image/") {
            glyphs.push('\u{1F5BC}');
        }
        if !note.trim().is_empty() {
            glyphs.push('\u{270E}');
        }
        glyphs
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn glyphs() {
            assert_eq!(super::mark_glyphs("", ""), "");
            assert_eq!(
                super::mark_glyphs("data:image/png;base64,x", " "),
                "\u{1F5BC}"
            );
            assert_eq!(
                super::mark_glyphs("data:image/png;base64,x", "hi"),
                "\u{1F5BC}\u{270E}"
            );
            assert_eq!(super::mark_glyphs("file.png", "hi"), "\u{270E}");
        }
    }
}

/// Stands in for `caspar-updater`'s `ServerProcessControl` (wave 2, item 23):
/// finding, stopping and starting a server's processes.
pub mod process_control {
    /// A running process whose executable has a given file name. `path` is
    /// empty when this client may not read it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    /// A running process.
    pub struct Running {
        /// Its process id.
        pub pid: u32,
        /// Its executable's path.
        pub path: String,
    }

    /// What the menu may offer for one executable, and what to say about it.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Availability {
        /// Whether Start may be offered.
        pub can_start: bool,
        /// Whether Stop may be offered.
        pub can_stop: bool,
        /// What to say about it.
        pub note: String,
    }

    /// `ServerProcessControl::availabilityFor`.
    pub fn availability_for(
        what: &str,
        executable_exists: bool,
        can_find: bool,
        running: usize,
        unreadable: usize,
    ) -> Availability {
        let mut state = Availability::default();
        if !executable_exists {
            state.note = format!("{what} was not found where this server says it is");
            return state;
        }
        if !can_find {
            state.can_start = true;
            state.note = "Stopping and restarting work on Windows only, for now".to_string();
            return state;
        }
        if running > 0 {
            state.can_stop = true;
            state.note = if running > 1 {
                format!("{what} is running ({running} of them)")
            } else {
                format!("{what} is running")
            };
            return state;
        }
        if unreadable > 0 {
            state.note = format!("{what} is running as another user or as a service, and cannot be controlled from here");
            return state;
        }
        state.can_start = true;
        state.note = format!("{what} is not running");
        state
    }

    /// The process functions the Server Status panel calls.
    pub trait ProcessControl {
        /// Whether processes can be found and stopped here.
        fn supported(&self) -> bool;
        /// The scanner next to `server_executable`.
        fn scanner_path_for(&self, server_executable: &str) -> String;
        /// Processes whose executable is called `file_name`.
        fn running_named(&self, file_name: &str) -> Vec<Running>;
        /// The ids of the processes running `executable`.
        fn running_from(&self, executable: &str) -> Vec<u32>;
        /// Whether two paths name the same file.
        fn same_path(&self, left: &str, right: &str) -> bool;
        /// Whether `path` is a file.
        fn is_file(&self, path: &str) -> bool;
        /// Whether process `pid` is running.
        fn is_running(&self, pid: u32) -> bool;
        /// Asks process `pid` to end; false when it could not be asked.
        fn terminate(&self, pid: u32) -> bool;
        /// Starts `executable` on its own; false when it did not start.
        fn start_detached(&self, executable: &str) -> bool;
        /// `QDir::toNativeSeparators`.
        fn native_separators(&self, path: &str) -> String {
            if cfg!(windows) {
                path.replace('/', "\\")
            } else {
                path.to_string()
            }
        }
    }
}

/// Stands in for `caspar-core`'s event types (wave 2, item 12):
/// `src/Core/Events`. Plain data, as the bus will carry them.
pub mod events {
    /// `ChannelActivityEvent`: an item was played (active) or taken off.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct ChannelActivity {
        /// The channel.
        pub channel: i32,
        /// The video layer.
        pub videolayer: i32,
        /// The item's label.
        pub label: String,
        /// The item type.
        pub item_type: String,
        /// Played (true) or taken off (false).
        pub active: bool,
    }

    /// `PlaybackProgressEvent`: one per playing layer at the OSC rate.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct PlaybackProgress {
        /// The channel.
        pub channel: i32,
        /// The video layer.
        pub videolayer: i32,
        /// The item's label.
        pub label: String,
        /// The item type.
        pub item_type: String,
        /// Seconds played of the whole item.
        pub time: f64,
        /// The item's length in seconds.
        pub total_time: f64,
        /// Seconds played of the clip.
        pub clip: f64,
        /// The clip's length in seconds.
        pub total_clip: f64,
        /// The clip's frame rate.
        pub fps: f64,
        /// Whether it is paused.
        pub paused: bool,
        /// Whether it loops.
        pub looping: bool,
    }

    /// `AutoLoopCountdownEvent`.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct AutoLoopCountdown {
        /// The channel.
        pub channel: i32,
        /// The video layer.
        pub videolayer: i32,
        /// The item's label.
        pub label: String,
        /// The item type.
        pub item_type: String,
        /// Seconds to the next go.
        pub remaining_seconds: i32,
        /// The loop's length in seconds.
        pub total_seconds: i32,
        /// Whether the loop is running.
        pub active: bool,
    }

    /// `StatusbarEvent`. `timeout` is in milliseconds; 0 keeps the message.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Statusbar {
        /// The message.
        pub message: String,
        /// How long it shows, in milliseconds.
        pub timeout: i32,
        /// Whether it is an error.
        pub is_error: bool,
    }

    /// `DurationChangedEvent`, in milliseconds.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct DurationChanged {
        /// The duration, in milliseconds.
        pub duration: i32,
    }
}
