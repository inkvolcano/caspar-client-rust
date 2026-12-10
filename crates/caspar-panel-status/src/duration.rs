//! `src/Widgets/DurationWidget`: counts down the duration of the item just
//! played, on an LCD and a bar.

use egui::Color32;

use caspar_common::timecode::{from_time_of_day, TimeOfDay};

use crate::lcd;
use crate::osc_time::zero_time;
use caspar_core::events::DurationChangedEvent as DurationChanged;

/// The countdown redraws this often.
pub const UPDATE_MS: i64 = 50;

/// `QTime(0, 0).addMSecs(ms)`: wraps at a day.
pub fn time_of_day(ms: i64) -> TimeOfDay {
    let ms = ms.rem_euclid(86_400_000) as u32;
    TimeOfDay {
        hour: ms / 3_600_000,
        minute: ms / 60_000 % 60,
        second: ms / 1000 % 60,
        msec: ms % 1000,
    }
}

/// The countdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duration {
    /// Whether timecodes use drop-frame notation.
    pub use_drop_frame_notation: bool,
    duration: i64,
    started: Option<i64>,
}

impl Duration {
    /// A countdown that is not running.
    pub fn new(use_drop_frame_notation: bool) -> Self {
        Duration {
            use_drop_frame_notation,
            duration: 0,
            started: None,
        }
    }

    /// `durationChanged`: a new item's duration in milliseconds, 0 for none.
    pub fn duration_changed(&mut self, event: DurationChanged, now: i64) {
        self.reset();
        if event.duration == 0 {
            return;
        }
        self.duration = event.duration as i64;
        self.started = Some(now);
        log::debug!("DurationWidget::durationChanged {}", self.total_text());
    }

    /// Stop, Clear, Clear videolayer and Clear channel end the countdown.
    pub fn reset(&mut self) {
        self.started = None;
    }

    /// The milliseconds left at `now`, `None` when nothing counts down. The
    /// countdown ends itself once the duration has passed.
    pub fn remaining(&mut self, now: i64) -> Option<i64> {
        let started = self.started?;
        let elapsed = now - started;
        if elapsed > self.duration {
            self.reset();
            return None;
        }
        Some(self.duration - elapsed)
    }

    /// The LCD's text at `now`.
    pub fn display(&mut self, now: i64) -> String {
        match self.remaining(now) {
            Some(ms) => from_time_of_day(time_of_day(ms), self.use_drop_frame_notation),
            None => zero_time(self.use_drop_frame_notation),
        }
    }

    /// The label under the bar: the full duration while counting.
    pub fn total_text(&self) -> String {
        if self.started.is_some() {
            from_time_of_day(time_of_day(self.duration), self.use_drop_frame_notation)
        } else {
            zero_time(self.use_drop_frame_notation)
        }
    }

    /// How full the bar is, 1 at the start.
    pub fn fraction(&mut self, now: i64) -> f32 {
        match self.remaining(now) {
            Some(ms) if self.duration > 0 => ms as f32 / self.duration as f32,
            _ => 0.0,
        }
    }

    /// Draws the panel as `DurationWidget.ui` lays it out: the fixed 451x120
    /// `frameDuration` holding the 430x100 11-digit LCD at (9, 10) over four
    /// two-digit "88" shadows (84x84 at x 11, 125, 239 and 353, y 18), and
    /// under it a row of the zero label, a fixed 20 px spacer, a progress bar
    /// at most 4 px tall, a 20 px spacer and the duration label. Spacers
    /// either side of the block share the spare width and height
    /// ([`block_layout`]); in a column narrower than the frame the block
    /// starts at the left, the frame is clipped and the row fits the column
    /// ([`row_layout`]).
    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64, style: &DurationStyle) {
        let display = self.display(now);
        let fraction = self.fraction(now);
        let zero = zero_time(self.use_drop_frame_notation);
        let total = self.total_text();

        // The panel's height is fixed at 190 in the main window.
        let mut avail = ui.available_rect_before_wrap();
        avail.set_height(avail.height().min(PANEL_MIN_SIZE.y));
        let block = block_layout(avail.width(), avail.height());
        ui.allocate_rect(avail, egui::Sense::hover());
        let painter = ui.painter_at(avail);
        let origin = avail.min + block.min.to_vec2();

        let frame = egui::Rect::from_min_size(origin, FRAME_SIZE);
        let frame_painter = painter.with_clip_rect(
            frame
                .intersect(egui::Rect::from_min_size(origin, block.size()))
                .intersect(painter.clip_rect()),
        );
        for x in SHADOW_X {
            let rect = egui::Rect::from_min_size(origin + egui::vec2(x, SHADOW_Y), SHADOW_SIZE);
            lcd::qt_number(&frame_painter, rect, "88", 2, style.shadow);
        }
        let lcd_rect = egui::Rect::from_min_size(origin + LCD_OFFSET, LCD_SIZE);
        lcd::qt_number(&frame_painter, lcd_rect, &display, 11, style.digits);

        let font = egui::FontId::proportional(style.label_size);
        let label_width = |text: &str| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(text.to_string(), font.clone(), style.label)
                    .size()
                    .x
            })
            .ceil()
        };
        let row_top = origin.y + FRAME_SIZE.y;
        let row = row_layout(block.width(), label_width(&zero), label_width(&total));
        let label = |x: f32, width: f32, text: String| {
            let rect = egui::Rect::from_min_size(
                egui::pos2(origin.x + x, row_top),
                egui::vec2(width, ROW_HEIGHT),
            );
            painter
                .with_clip_rect(rect.intersect(painter.clip_rect()))
                .text(
                    egui::pos2(rect.left(), rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    text,
                    font.clone(),
                    style.label,
                );
        };
        label(row[0].0, row[0].1, zero);
        label(row[2].0, row[2].1, total);
        let bar = egui::Rect::from_min_size(
            egui::pos2(
                origin.x + row[1].0,
                row_top + ((ROW_HEIGHT - BAR_MAX_HEIGHT) / 2.0).floor(),
            ),
            egui::vec2(row[1].1, BAR_MAX_HEIGHT),
        );
        if bar.width() > 0.0 {
            painter.rect_filled(bar, 0.0, style.bar);
            painter.rect_stroke(
                bar.shrink(0.5),
                0.0,
                egui::Stroke::new(1.0, style.bar_border),
                egui::StrokeKind::Middle,
            );
            let inside = bar.shrink(1.0);
            // QProgressBar rounds the chunk to whole pixels.
            let filled = (inside.width() * fraction.clamp(0.0, 1.0)).round();
            if filled > 0.0 {
                let chunk =
                    egui::Rect::from_min_size(inside.min, egui::vec2(filled, inside.height()));
                horizontal_gradient(&painter, chunk, style.chunk);
            }
        }
        if self.started.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(UPDATE_MS as u64));
        }
    }
}

/// `qlineargradient(x1:0, y1:0, x2:1, y2:0, ...)` across `rect`.
fn horizontal_gradient(painter: &egui::Painter, rect: egui::Rect, (from, to): (Color32, Color32)) {
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.left_top(), from);
    mesh.colored_vertex(rect.right_top(), to);
    mesh.colored_vertex(rect.right_bottom(), to);
    mesh.colored_vertex(rect.left_bottom(), from);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// The Duration panel's colours and label size, from the theme's style
/// sheet (`#lcdNumber`, `#lcdNumberShadow*`, `#labelZero`, `QProgressBar`,
/// `#progressBarDuration`); the default is Flat's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DurationStyle {
    /// The digits' colour.
    pub digits: Color32,
    /// The "88" shadows' colour.
    pub shadow: Color32,
    /// The labels' colour.
    pub label: Color32,
    /// The labels' font size in pixels.
    pub label_size: f32,
    /// The bar's background.
    pub bar: Color32,
    /// The bar's 1 px border.
    pub bar_border: Color32,
    /// The chunk's left and right colours.
    pub chunk: (Color32, Color32),
}

impl Default for DurationStyle {
    fn default() -> Self {
        let rgba = crate::style::rgba;
        DurationStyle {
            digits: rgba(200, 65, 65, 255),
            shadow: rgba(35, 35, 35, 255),
            label: rgba(190, 190, 190, 255),
            label_size: 13.0,
            bar: rgba(28, 28, 28, 255),
            bar_border: rgba(65, 65, 65, 255),
            chunk: (Color32::from_rgb(0, 128, 0), Color32::from_rgb(0, 255, 0)),
        }
    }
}

/// Where two expanding spacers either side of a fixed block leave it: Qt's
/// `qGeomCalc` gives each spacer half the spare room, the first spacer the
/// smaller half while the room is under the spacers' 20 px hints and the
/// larger half once it is over them (measured: 9 spare px put the block at
/// 4, 189 at 95).
fn spacer_lead(spare: f32, hints: f32) -> f32 {
    if spare <= 0.0 {
        0.0
    } else if spare < hints {
        (spare / 2.0).floor()
    } else {
        (spare / 2.0).ceil()
    }
}

/// The block (frame and row) inside a `width` x `height` panel, relative to
/// the panel: `gridLayout`'s spacers (20 px wide, 2 px high hints) centre
/// it; narrower than the frame, it takes the panel's width from the left.
pub fn block_layout(width: f32, height: f32) -> egui::Rect {
    let block_width = width.min(FRAME_SIZE.x);
    let block_height = FRAME_SIZE.y + ROW_HEIGHT;
    egui::Rect::from_min_size(
        egui::pos2(
            spacer_lead(width - block_width, 40.0),
            spacer_lead(height - block_height, 4.0),
        ),
        egui::vec2(block_width, block_height),
    )
}

/// `horizontalLayout` across a `width` px row: (x, width) of the zero label,
/// the bar and the duration label, with the fixed 20 px spacers either side
/// of the bar. When the five items' minimums do not fit, `qGeomCalc` takes
/// the room from the biggest first, so the labels and the bar end up the
/// same width (at the 200 px minimum: 54, 53 and 53).
pub fn row_layout(width: f32, zero: f32, total: f32) -> [(f32, f32); 3] {
    let mins = [zero, BAR_SPACER, BAR_MIN_WIDTH, BAR_SPACER, total].map(|m| m as i32);
    let space = width.max(0.0) as i32;
    let sizes: [i32; 5] = if mins.iter().sum::<i32>() <= space {
        let bar = space - mins[0] - mins[1] - mins[3] - mins[4];
        [mins[0], mins[1], bar, mins[3], mins[4]]
    } else {
        squeeze(&mins, space)
    };
    let x = |i: usize| sizes[..i].iter().sum::<i32>() as f32;
    [
        (x(0), sizes[0] as f32),
        (x(2), sizes[2] as f32),
        (x(4), sizes[4] as f32),
    ]
}

/// Qt's `qGeomCalc` when `space` is under the items' minimums (no spacing):
/// every item is cut to a common `maxval`, and the pixels that leaves over
/// are taken one at a time from the items, spread across the whole chain.
fn squeeze<const N: usize>(mins: &[i32; N], space: i32) -> [i32; N] {
    let n = N as i32;
    let mut list = *mins;
    list.sort_unstable();
    let (mut sum, mut idx, mut used, mut current) = (0, 0usize, 0, 0);
    while idx < N && used < space {
        current = list[idx];
        used = sum + current * (n - idx as i32);
        sum += current;
        idx += 1;
    }
    let idx = idx as i32 - 1;
    let deficit = used - space;
    let items = n - idx;
    let maxval = current - deficit / items;
    let remainder = deficit % items;
    let mut rest = 0;
    mins.map(|min| {
        let mut maxv = maxval;
        rest += remainder;
        if rest >= items {
            maxv -= 1;
            rest -= items;
        }
        min.min(maxv)
    })
}

/// `frameDuration`'s fixed size.
pub const FRAME_SIZE: egui::Vec2 = egui::vec2(451.0, 120.0);
/// `lcdNumber`'s geometry inside the frame.
pub const LCD_OFFSET: egui::Vec2 = egui::vec2(9.0, 10.0);
/// `lcdNumber`'s size.
pub const LCD_SIZE: egui::Vec2 = egui::vec2(430.0, 100.0);
/// The four shadow LCDs' x inside the frame (hours, minutes, seconds,
/// frames).
pub const SHADOW_X: [f32; 4] = [11.0, 125.0, 239.0, 353.0];
/// The shadow LCDs' y inside the frame.
pub const SHADOW_Y: f32 = 18.0;
/// The shadow LCDs' size.
pub const SHADOW_SIZE: egui::Vec2 = egui::vec2(84.0, 84.0);
/// The label row's height: a 13 px label.
pub const ROW_HEIGHT: f32 = 20.0;
/// `progressBarDuration`'s maximum height.
pub const BAR_MAX_HEIGHT: f32 = 4.0;
/// `QProgressBar::minimumSizeHint`'s width with the style sheet's border
/// (seven 9 px chunks and four digits, plus the border): where the row
/// starts to squeeze.
pub const BAR_MIN_WIDTH: f32 = 93.0;
/// The fixed spacers either side of the bar.
pub const BAR_SPACER: f32 = 20.0;
/// MainWindow.ui gives the Duration panel this minimum size and a fixed
/// vertical policy, so the host should keep it at this height.
pub const PANEL_MIN_SIZE: egui::Vec2 = egui::vec2(200.0, 190.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_duration_is_logged_as_the_original() {
        caspar_log::capture::start();
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 0 }, 0);
        d.duration_changed(DurationChanged { duration: 65_000 }, 0);
        assert_eq!(
            caspar_log::capture::taken(),
            ["[D] DurationWidget::durationChanged 00:01:05:00"]
        );
    }

    #[test]
    fn counts_down_and_stops() {
        let mut d = Duration::new(true);
        d.duration_changed(DurationChanged { duration: 65_430 }, 1000);
        assert_eq!(d.total_text(), "00:01:05.43");
        assert_eq!(d.display(1000), "00:01:05.43");
        assert_eq!(d.display(1000 + 5_430), "00:01:00.00");
        assert_eq!(d.fraction(1000), 1.0);
        assert_eq!(d.display(1000 + 65_431), "00:00:00.00");
        assert_eq!(d.remaining(1000 + 70_000), None);
    }

    // difference: panel-status/duration-countdown-without-drop-frame-notation
    #[test]
    fn non_drop_frame_counts_down_too() {
        // The original parsed "00:00:00:00" with QTime::fromString, which is
        // invalid, so it showed ":00"; see PORTING.md.
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 2_500 }, 0);
        assert_eq!(d.display(0), "00:00:02:50");
    }

    #[test]
    fn zero_means_nothing_to_count() {
        let mut d = Duration::new(false);
        d.duration_changed(DurationChanged { duration: 1000 }, 0);
        d.duration_changed(DurationChanged { duration: 0 }, 10);
        assert_eq!(d.remaining(10), None);
        assert_eq!(d.display(10), "00:00:00:00");
    }

    #[test]
    fn a_narrow_panel_clips_instead_of_painting_over_its_neighbours() {
        let ctx = egui::Context::default();
        let mut d = Duration::new(false);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            ui.allocate_ui(egui::vec2(250.0, 190.0), |ui| {
                ui.set_max_width(250.0);
                d.ui(ui, 0, &DurationStyle::default());
            });
        });
        out.textures_delta.clear();
        assert!(!out.shapes.is_empty());
        for shape in &out.shapes {
            assert!(
                shape.clip_rect.right() <= 250.0 + 0.5,
                "{:?}",
                shape.clip_rect
            );
        }
    }

    #[test]
    fn the_block_and_row_sit_where_the_cpp_form_puts_them() {
        // tests/visual/status/golden/duration-*.txt: the zero label's and
        // the total label's x and width, in panels 200, 300, 460 and 640
        // px wide (190 high: the frame's top at 25).
        for (width, zero, total) in [
            (200.0, (0.0, 54.0), (147.0, 53.0)),
            // qGeomCalc's remainder: the pixel comes off the bar.
            (201.0, (0.0, 54.0), (147.0, 54.0)),
            (300.0, (0.0, 70.0), (230.0, 70.0)),
            (460.0, (4.0, 70.0), (385.0, 70.0)),
            (640.0, (95.0, 70.0), (476.0, 70.0)),
        ] {
            let block = block_layout(width, 190.0);
            assert_eq!(block.top(), 25.0, "{width}");
            let row = row_layout(block.width(), 70.0, 70.0);
            assert_eq!(
                (block.left() + row[0].0, row[0].1),
                zero,
                "{width}: zero label"
            );
            assert_eq!(
                (block.left() + row[2].0, row[2].1),
                total,
                "{width}: total label"
            );
        }
    }

    #[test]
    fn a_day_wraps() {
        assert_eq!(
            time_of_day(86_400_000 + 1_000),
            TimeOfDay {
                hour: 0,
                minute: 0,
                second: 1,
                msec: 0
            }
        );
    }
}
