//! Tooltips the way Qt shows them (item 402).
//!
//! Every tooltip in the client goes through [`QtToolTip`] instead of egui's
//! `on_hover_text`/`on_hover_ui`, because the two differ in ways an operator
//! sees. Measured against Qt 6.4 (Fusion, offscreen) and read from Qt 6.5's
//! `qtooltip.cpp`, `qapplication.cpp` and the styles; the probe is
//! `oracle/tooltips/build.sh`:
//!
//! * A **disabled** widget shows its tooltip (egui's `on_hover_text` does
//!   not). The client relies on that: "Use cache" in Settings > Sheets is
//!   disabled exactly when its tooltip explains why.
//! * It appears at the pointer, 2 px right and one cursor height below
//!   (16 px; 32 px on Windows, the system cursor's height), where the
//!   pointer came to rest, and stays put while the pointer moves inside the
//!   widget. Near the window's right or bottom edge it flips to the
//!   pointer's left or above it, as `QTipLabel::placeTip` does.
//! * When it comes and goes (700 ms rest, 20 ms while awake for 2 s, an
//!   expiry of 10 s plus 40 ms per character over 100, 300 ms lingering
//!   after the pointer leaves) is the window's gate, `caspar_ui::qt_timing`
//!   over `caspar_common::qt_timing::TooltipClock`. This module gives the
//!   gate each tip's C++ text length ([`tip_chars`]) and places the tip
//!   where the pointer was when the gate showed it ([`set_gate`]). Without a
//!   gate it waits Qt's wake-up delay itself.
//! * Plain text is not wrapped (only at `\n`), unlike egui's 500 px wrap.
//! * It is drawn by the platform style, not the client's stylesheet, which
//!   sets only its font size (11 px; 12 px for Curve on Linux and Flat on
//!   macOS), and that wins over `QWidget { font-size }` from Settings:
//!   Fusion paints `#ffffdc` with a 1 px black frame and black text in every
//!   theme, the Windows style its themed white tooltip.
//! * A widget without a tooltip shows its nearest parent's; one transparent
//!   for the mouse never shows its own (the widget under it gets the hover).
//! * Menu entries never show their tooltip (`QMenu::toolTipsVisible` is
//!   off), so menus must not call this.
//!
//! Qt's status tips (`QAction::statusTip`, `QWidget::statusTip`) are not
//! ported: the client sets none, and `MainWindow` hides the `QStatusBar`
//! they would be shown in, so hovering a menu never writes to the client's
//! own status bar either.

use egui::containers::{PopupAnchor, Tooltip};
use egui::{
    Align2, Color32, Context, Frame, Id, Margin, Pos2, RectAlign, Response, Stroke, Ui, Vec2,
    WidgetText,
};

/// How long the pointer rests before Qt can show a tooltip at all: the
/// wake-up timer's shortest interval (20 ms, while tooltips are awake).
/// The tooltip is placed where the pointer rested that long.
pub const REST_S: f32 = 0.02;

/// How long the pointer rests before the first tooltip shows
/// (`QApplication::toolTipWakeUpDelay`, 700 ms).
pub const WAKE_UP_S: f32 = 0.7;

/// How long tooltips stay awake after one was shown
/// (`toolTipFallAsleepDelay`, 2000 ms): while awake the next one shows after
/// [`REST_S`].
pub const FALL_ASLEEP_S: f64 = 2.0;

fn last_shown_id() -> Id {
    Id::unique("caspar_common::tool_tip::last_shown")
}

/// The tooltip's offset from the pointer: 2 px right, one cursor height down.
pub const CURSOR_OFFSET: Vec2 = if cfg!(windows) {
    Vec2::new(2.0, 32.0)
} else {
    Vec2::new(2.0, 16.0)
};

/// How a tooltip is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TipLook {
    /// `QPalette::ToolTipBase`.
    pub fill: Color32,
    /// The frame.
    pub border: Color32,
    /// `QPalette::ToolTipText`.
    pub text: Color32,
    /// From the frame's outer edge to the text: left, right, top, bottom.
    pub padding: [i8; 4],
    /// The font size in pixels: the stylesheet's `QToolTip { font-size }`.
    pub font_px: f32,
}

impl TipLook {
    /// Fusion (Linux and macOS builds), measured: `#ffffdc`, a 1 px black
    /// frame, black text, `margin 3` + `indent 1` + the size hint's extra pixel.
    pub const FUSION: TipLook = TipLook {
        fill: Color32::from_rgb(0xff, 0xff, 0xdc),
        border: Color32::BLACK,
        text: Color32::BLACK,
        padding: [4, 4, 3, 3],
        font_px: 12.0,
    };

    /// The Windows (`windowsvista`) style: the themed `TOOLTIP` part, with
    /// contents margins 3/4 and `margin 2`. Colours are those of the
    /// Windows 10/11 theme; not yet measured on a Windows machine.
    pub const WINDOWS: TipLook = TipLook {
        fill: Color32::WHITE,
        border: Color32::from_rgb(0x76, 0x76, 0x76),
        text: Color32::from_rgb(0x57, 0x57, 0x57),
        padding: [6, 7, 2, 2],
        font_px: 12.0,
    };

    /// The look of this platform's build.
    pub const fn platform() -> TipLook {
        if cfg!(windows) {
            Self::WINDOWS
        } else {
            Self::FUSION
        }
    }

    fn frame(&self) -> Frame {
        // The 1 px frame is part of the padding Qt measures from the edge.
        let [l, r, t, b] = self.padding;
        Frame::new()
            .fill(self.fill)
            .stroke(Stroke::new(1.0, self.border))
            .inner_margin(Margin {
                left: l - 1,
                right: r - 1,
                top: t - 1,
                bottom: b - 1,
            })
    }
}

fn look_id() -> Id {
    Id::unique("caspar_common::tool_tip::look")
}

/// Stores the tooltip look for [`QtToolTip`] at the theme's tooltip font
/// size; the shell calls it whenever the theme changes.
pub fn install(ctx: &Context, font_px: f32) {
    let look = TipLook {
        font_px,
        ..TipLook::platform()
    };
    ctx.data_mut(|d| d.insert_temp(look_id(), look));
}

/// The stored look, or this platform's at 12 px.
pub fn look(ctx: &Context) -> TipLook {
    ctx.data(|d| d.get_temp(look_id()))
        .unwrap_or_else(TipLook::platform)
}

/// Where a tooltip sits.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TipState {
    /// The pointer where it came to rest.
    at: Pos2,
    /// Whether it has rested there (then the tooltip stays put).
    rested: bool,
}

/// Tooltips that behave like Qt's. See the module documentation.
pub trait QtToolTip: Sized {
    /// `setToolTip(text)`: a plain-text tooltip, shown on enabled and
    /// disabled widgets alike.
    fn qt_tooltip(self, text: impl Into<WidgetText>) -> Self;

    /// A rich-text tooltip (`Qt::mightBeRichText`), given as the text it
    /// shows (`<br/>` as `\n`, entities decoded): Qt wraps it at the width
    /// `QTextDocument::adjustSize` picks ([`rich_text_width`]).
    /// `qt_text` is the string the C++ passes to `setToolTip` (the HTML):
    /// its length sets how long the tip stays up.
    fn qt_tooltip_rich(self, text: &str, qt_text: &str) -> Self;

    /// A tooltip with its own contents (rich text, pictures), placed and
    /// painted like [`QtToolTip::qt_tooltip`]. `qt_text` is the string the
    /// C++ passes to `setToolTip` (its HTML): its length sets how long the
    /// tip stays up (`QTipLabel::restartExpireTimer`).
    fn qt_tooltip_ui(self, qt_text: &str, add_contents: impl FnOnce(&mut Ui)) -> Self;
}

impl QtToolTip for Response {
    fn qt_tooltip(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        let plain = text.text().to_string();
        if plain.is_empty() {
            // An empty tooltip is no tooltip (QToolTip::showText hides).
            return self;
        }
        describe(&self, &plain);
        show(&self, utf16_len(&plain), |ui| {
            // Plain text is laid out on one line per `\n`, as wide as it
            // is; Qt wraps it only when it is wider than the screen.
            let [l, r, _, _] = look(ui.ctx()).padding;
            ui.set_max_width(ui.ctx().content_rect().width() - f32::from(l + r));
            let wrap = egui::TextWrapMode::Wrap;
            ui.add(egui::Label::new(text).wrap_mode(wrap));
        });
        self
    }

    fn qt_tooltip_rich(self, text: &str, qt_text: &str) -> Self {
        if text.is_empty() {
            return self;
        }
        describe(&self, text);
        show(&self, utf16_len(qt_text), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let width = rich_text_width(ui.ctx(), text, &font);
            ui.set_max_width(width);
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Wrap));
        });
        self
    }

    fn qt_tooltip_ui(self, qt_text: &str, add_contents: impl FnOnce(&mut Ui)) -> Self {
        show(&self, utf16_len(qt_text), add_contents);
        self
    }
}

/// `QTextDocument::adjustSize`, which a rich-text `QLabel` (and so a rich
/// tooltip) uses to pick its width: lay out 80 `x` wide; then try a width
/// of `sqrt(5/3 * area)`, and `sqrt(2 * area)` if that came out too tall;
/// then shrink to the widest line.
pub fn rich_text_width(ctx: &Context, text: &str, font: &egui::FontId) -> f32 {
    ctx.fonts_mut(|f| {
        let x = f
            .layout_no_wrap("x".to_owned(), font.clone(), Color32::BLACK)
            .size()
            .x;
        let mut layout = |w: f32| {
            f.layout(text.to_owned(), font.clone(), Color32::BLACK, w)
                .size()
        };
        let most = (x * 80.0).floor();
        let size = layout(most);
        let mut width = most;
        if size.x > 0.0 {
            // documentSize().width() is the text width it was laid out at.
            let w = (5.0 * size.y * most / 3.0).sqrt().floor();
            width = w.min(most);
            let size = layout(width);
            if w * 3.0 < 5.0 * size.y {
                let w = (2.0 * size.y * width).sqrt().floor();
                width = w.min(most);
            }
        }
        // idealWidth: the widest line at that width.
        layout(width).x.ceil()
    })
}

/// `ReferenceImage::hoverWithHint` without a picture, as Qt lays out its
/// rich text: "**Note:** text" (at most 384 px wide), then the host's own
/// hint in `#9aa0a6`. Used where a key or row's tooltip is replaced by
/// `HoverNote::attach`.
pub fn note_hover(ui: &mut Ui, note: &str, hint: &str) {
    let note = note.trim();
    if !note.is_empty() {
        ui.set_max_width(384.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(egui::RichText::new("Note:").strong());
            ui.label(format!(" {note}"));
        });
    }
    if !hint.is_empty() {
        if !note.is_empty() {
            ui.add_space(6.0);
        }
        ui.label(egui::RichText::new(hint).color(Color32::from_rgb(0x9a, 0xa0, 0xa6)));
    }
}

/// The tooltip is the widget's accessible description (QAccessibleWidget
/// falls back to `toolTip()`), and its name when it has none, exactly as
/// egui's `on_hover_text` does (its helper is private).
fn describe(response: &Response, text: &str) {
    if response.ctx.has_accesskit_node(response.id) {
        response.ctx.accesskit_node_builder(response.id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
            if node.role() != egui::accesskit::Role::Label
                && node.labelled_by().is_empty()
                && node.label().is_none_or(str::is_empty)
            {
                node.set_label(text);
            }
        });
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// What the window's tooltip gate (`caspar_ui::qt_timing`, Qt's tooltip
/// timers) told this context at the end of the last pass.
#[derive(Clone, Copy, Debug, Default)]
struct Gate {
    /// The tooltip layer Qt shows now, if any.
    revealed: Option<Id>,
}

/// One gate per window: each viewport's `QtTiming` sets its own at the end
/// of its pass, and a dialog drawn as its own OS window (an immediate
/// viewport, run inside the main window's pass) must not read the main
/// window's answer.
fn gate_id(ctx: &Context) -> Id {
    Id::unique("caspar_common::tool_tip::gate").with(ctx.viewport_id())
}

fn chars_id(layer: Id) -> Id {
    Id::unique("caspar_common::tool_tip::chars").with(layer)
}

/// Called by the window's tooltip gate at the end of every pass with the
/// tooltip layer it shows (`None` while Qt would show none). With a gate,
/// the gate decides when a tip comes and goes and this module places it
/// where the pointer was when it came; without one (bare contexts in tests)
/// this module waits Qt's wake-up delay itself.
pub fn set_gate(ctx: &Context, revealed: Option<Id>) {
    ctx.data_mut(|d| d.insert_temp(gate_id(ctx), Gate { revealed }));
}

/// The length in UTF-16 units of the text the C++ sets on the tooltip in
/// layer `layer` this pass, for its expiry
/// (`10 s + 40 ms per character over 100`).
pub fn tip_chars(ctx: &Context, layer: Id) -> Option<usize> {
    ctx.data(|d| d.get_temp(chars_id(layer)))
}

fn show(response: &Response, chars: usize, add_contents: impl FnOnce(&mut Ui)) {
    let ctx = &response.ctx;
    let id = response.id.with("qt_tooltip");
    let state: Option<TipState> = ctx.data(|d| d.get_temp(id));
    // Shown on enabled and disabled widgets alike.
    if !Tooltip::should_show_tooltip(response, false) {
        if state.is_some() {
            ctx.data_mut(|d| d.remove::<TipState>(id));
        }
        return;
    }
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return;
    };
    // Qt sends the tooltip event to the visible widget under the pointer
    // only. For a disabled widget egui tests the whole, unclipped rect, so a
    // row scrolled out of view would still own the strip beside its scroll
    // area: test the clipped rect too.
    if !response.interact_rect.contains(pointer) {
        if state.is_some() {
            ctx.data_mut(|d| d.remove::<TipState>(id));
        }
        return;
    }
    let layer = Tooltip::tooltip_id(response.id, 0);
    let gate: Option<Gate> = ctx.data(|d| d.get_temp(gate_id(ctx)));
    let tip = if let Some(gate) = gate {
        // The gate reveals the tip at the end of a pass; it was drawn at the
        // pointer of that pass, and stays there while it is shown. While it
        // is hidden (not yet, or after a click) it follows the pointer.
        match state {
            Some(tip) if gate.revealed == Some(layer) => TipState {
                at: tip.at,
                rested: true,
            },
            _ => TipState {
                at: pointer,
                rested: false,
            },
        }
    } else {
        // No gate: the wake-up timer here. The tip shows, where the pointer
        // is, once it has rested 700 ms (20 ms while tooltips are awake).
        // Until then it follows the pointer, so a brief pause on the way
        // does not pin it.
        let (now, still_for) = ctx.input(|i| (i.time, i.pointer.time_since_last_movement()));
        let awake = ctx
            .data(|d| d.get_temp::<f64>(last_shown_id()))
            .is_some_and(|t| now - t <= FALL_ASLEEP_S);
        let delay = if awake { REST_S } else { WAKE_UP_S };
        let tip = match state {
            Some(tip) if tip.rested => tip,
            _ => TipState {
                at: pointer,
                rested: still_for >= delay,
            },
        };
        if !tip.rested {
            ctx.request_repaint_after_secs((delay - still_for).max(0.0));
            ctx.data_mut(|d| d.insert_temp(id, tip));
            return;
        }
        if !state.is_some_and(|s| s.rested) {
            // toolTipFallAsleep starts when the tip is shown.
            ctx.data_mut(|d| d.insert_temp(last_shown_id(), now));
        }
        tip
    };
    if state != Some(tip) {
        ctx.data_mut(|d| d.insert_temp(id, tip));
    }
    ctx.data_mut(|d| d.insert_temp(chars_id(layer), chars));

    let look = look(ctx);
    let pos = place(ctx, response.id, tip.at);
    let mut tooltip = Tooltip::for_widget(response);
    tooltip.popup = tooltip
        .popup
        .open(true)
        .anchor(PopupAnchor::Position(pos))
        .align(RectAlign {
            parent: Align2::LEFT_TOP,
            child: Align2::LEFT_TOP,
        })
        .align_alternatives(&[])
        .gap(0.0)
        .frame(look.frame());
    tooltip.show(|ui| {
        let style = ui.style_mut();
        style.visuals.override_text_color = Some(look.text);
        for font in style.text_styles.values_mut() {
            font.size = look.font_px;
        }
        add_contents(ui);
    });
}

/// `Qt::mightBeRichText` (Qt 6.4): whether a tooltip's text is shown as rich
/// text. Only the first line counts: a leading `<!doctype`, an `&lt;`
/// before the first tag, or a first tag Qt's HTML parser knows.
pub fn might_be_rich_text(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    while start < chars.len() && chars[start].is_whitespace() {
        start += 1;
    }
    let from = |i: usize, n: usize| -> String { chars.iter().skip(i).take(n).collect() };
    if from(start, 5) == "<?xml" {
        while start < chars.len() {
            if chars[start] == '?' && chars.get(start + 1) == Some(&'>') {
                start += 2;
                break;
            }
            start += 1;
        }
        while start < chars.len() && chars[start].is_whitespace() {
            start += 1;
        }
    }
    if from(start, 5).to_lowercase() == "<!doc" {
        return true;
    }
    let mut open = start;
    while open < chars.len() && chars[open] != '<' && chars[open] != '\n' {
        if chars[open] == '&' && from(open + 1, 3) == "lt;" {
            return true;
        }
        open += 1;
    }
    if open < chars.len() && chars[open] == '<' {
        let Some(close) = chars[open..]
            .iter()
            .position(|&c| c == '>')
            .map(|p| p + open)
        else {
            return false;
        };
        let mut tag = String::new();
        for (i, &c) in chars.iter().enumerate().take(close).skip(open + 1) {
            if c.is_alphanumeric() {
                tag.push(c);
            } else if !tag.is_empty() && (c.is_whitespace() || (c == '/' && i + 1 == close)) {
                break;
            } else if !c.is_whitespace() && (!tag.is_empty() || c != '!') {
                return false;
            }
        }
        return HTML_ELEMENTS.contains(&tag.to_lowercase().as_str());
    }
    false
}

/// The element names `QTextHtmlParser::lookupElement` knows (Qt 6.4
/// qtexthtmlparser.cpp `elements[]`).
const HTML_ELEMENTS: &[&str] = &[
    "a",
    "address",
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "dd",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "html",
    "i",
    "img",
    "kbd",
    "li",
    "link",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "qt",
    "s",
    "samp",
    "script",
    "small",
    "span",
    "strong",
    "style",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
];

/// `QTipLabel::placeTip`: the pointer plus the cursor offset, flipped to the
/// pointer's left or above it when the tooltip would leave the window (its
/// size is last frame's), then kept inside.
fn place(ctx: &Context, widget: Id, pointer: Pos2) -> Pos2 {
    let mut p = pointer + CURSOR_OFFSET;
    let screen = ctx.content_rect();
    let size = egui::AreaState::load(ctx, Tooltip::tooltip_id(widget, 0))
        .and_then(|a| a.size)
        .unwrap_or(Vec2::ZERO);
    if p.x + size.x > screen.right() {
        p.x -= 4.0 + size.x;
    }
    if p.y + size.y > screen.bottom() {
        p.y -= 24.0 + size.y;
    }
    p.y = p.y.max(screen.top());
    if p.x + size.x > screen.right() {
        p.x = screen.right() - size.x;
    }
    p.x = p.x.max(screen.left());
    if p.y + size.y > screen.bottom() {
        p.y = screen.bottom() - size.y;
    }
    p
}

#[cfg(test)]
mod tests;
