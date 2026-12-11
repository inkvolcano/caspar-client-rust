//! The subset of Qt Style Sheets the client's stylesheets use, read as data.
//!
//! `Shell/Main.cpp` concatenates `Default.css`, `Extended.css` and the platform
//! file of the chosen theme and hands the text to `QApplication::setStyleSheet`.
//! egui has no stylesheet engine, so instead of copying colours out by hand the
//! port parses the same files and lets the UI ask "what does the original say
//! `#treeWidgetRundown::item:selected` is painted with". The files are the
//! originals, byte for byte, under `assets/stylesheets/`.
//!
//! Lookups are by selector text, not by matching widgets: the caller names the
//! rule it is drawing (most specific first, see [`Stylesheet::first`]). Within
//! one selector the cascade is Qt's: a later declaration of the same property
//! wins, whether it is later in the same rule (`QScrollBar:horizontal` in
//! Flat says `background-color` twice) or in a later rule or file.

use crate::color::Rgba;
use qtcompat::color::from_style_sheet;

/// One `selector, selector { property: value; ... }` block.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Each selector of the comma list, whitespace collapsed to single spaces.
    pub selectors: Vec<String>,
    /// Declarations in source order; values are trimmed but otherwise raw.
    pub declarations: Vec<(String, String)>,
}

/// A parsed stylesheet: the rules of every file, in the order Qt reads them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stylesheet {
    /// The rules.
    pub rules: Vec<Rule>,
}

/// A `background-color` (or other brush) value.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// One colour.
    Solid(Rgba),
    /// `qlineargradient(x1:, y1:, x2:, y2:, stop:p color, ...)`, coordinates in
    /// the 0..1 box of the widget (Qt's `ObjectBoundingMode`).
    Linear {
        /// Where the gradient starts.
        start: [f32; 2],
        /// Where it ends.
        end: [f32; 2],
        /// Its stops: position and colour.
        stops: Vec<(f32, Rgba)>,
    },
}

impl Fill {
    /// The colour at position `t` (0..1) along the gradient, as `QGradient`
    /// interpolates it: linearly per channel between the surrounding stops.
    pub fn at(&self, t: f32) -> Rgba {
        match self {
            Fill::Solid(c) => *c,
            Fill::Linear { stops, .. } => sample_stops(stops, t),
        }
    }

    /// What a flat egui fill stands in for this brush: the colour in the
    /// middle of the widget, which is what the eye reads a two-stop button
    /// gradient as and what the oracle samples.
    pub fn representative(&self) -> Rgba {
        self.at(0.5)
    }

    /// Whether it is a gradient.
    pub fn is_gradient(&self) -> bool {
        matches!(self, Fill::Linear { .. })
    }
}

fn sample_stops(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    let Some(first) = stops.first() else {
        return Rgba::new(0, 0, 0, 0);
    };
    if t <= first.0 {
        return first.1;
    }
    for pair in stops.windows(2) {
        let (p0, c0) = pair[0];
        let (p1, c1) = pair[1];
        if t <= p1 {
            let f = if p1 > p0 { (t - p0) / (p1 - p0) } else { 1.0 };
            let mix =
                |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8;
            return Rgba::new(
                mix(c0.r, c1.r),
                mix(c0.g, c1.g),
                mix(c0.b, c1.b),
                mix(c0.a, c1.a),
            );
        }
    }
    stops[stops.len() - 1].1
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Splits on `sep` outside parentheses.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

impl Stylesheet {
    /// Parses stylesheet text. Like Qt, a malformed block is skipped rather
    /// than failing the whole sheet.
    pub fn parse(text: &str) -> Self {
        let mut sheet = Stylesheet::default();
        sheet.append(text);
        sheet
    }

    /// Adds the rules of another file after the existing ones, as Main.cpp's
    /// string concatenation does.
    pub fn append(&mut self, text: &str) {
        let text = strip_comments(text);
        let mut rest = text.as_str();
        while let Some(open) = rest.find('{') {
            let selector_text = &rest[..open];
            let Some(close) = rest[open..].find('}') else {
                break;
            };
            let body = &rest[open + 1..open + close];
            rest = &rest[open + close + 1..];

            let selectors: Vec<String> = selector_text
                .split(',')
                .map(collapse)
                .filter(|s| !s.is_empty())
                .collect();
            if selectors.is_empty() {
                continue;
            }
            let declarations = split_top(body, ';')
                .into_iter()
                .filter_map(|decl| {
                    let (name, value) = decl.split_once(':')?;
                    let name = name.trim();
                    let value = collapse(value);
                    (!name.is_empty() && !value.is_empty())
                        .then(|| (name.to_ascii_lowercase(), value))
                })
                .collect();
            self.rules.push(Rule {
                selectors,
                declarations,
            });
        }
    }

    /// The value the cascade ends on for `property` in rules written for
    /// exactly `selector` (whitespace-insensitive).
    pub fn get(&self, selector: &str, property: &str) -> Option<&str> {
        let selector = collapse(selector);
        self.rules
            .iter()
            .rev()
            .filter(|rule| rule.selectors.contains(&selector))
            .flat_map(|rule| rule.declarations.iter().rev())
            .find(|(name, _)| name == property)
            .map(|(_, value)| value.as_str())
    }

    /// The first of `selectors` (most specific first) that sets `property`.
    pub fn first(&self, selectors: &[&str], property: &str) -> Option<&str> {
        selectors.iter().find_map(|s| self.get(s, property))
    }

    /// Whether any rule is written for `selector`.
    pub fn has(&self, selector: &str) -> bool {
        let selector = collapse(selector);
        self.rules
            .iter()
            .any(|rule| rule.selectors.contains(&selector))
    }

    /// The colour `property` of `selector` has, if any.
    pub fn color(&self, selector: &str, property: &str) -> Option<Rgba> {
        self.get(selector, property).and_then(from_style_sheet)
    }

    /// The fill `property` of `selector` has, if any.
    pub fn fill(&self, selector: &str, property: &str) -> Option<Fill> {
        self.get(selector, property).and_then(parse_fill)
    }

    /// A `px` length (`4px`, `0`, `-1px`).
    pub fn px(&self, selector: &str, property: &str) -> Option<f32> {
        self.get(selector, property).and_then(parse_px)
    }

    /// The value Qt's cascade gives `property` for a widget of class
    /// `types[0]` (its base classes after it, ending in `QWidget`), or for
    /// its sub-control `sub` (`tab`, `indicator`, `item`...), while the
    /// pseudo-states `states` hold (`hover`, `pressed`, `disabled`,
    /// `checked`, `selected`, `on`, `first`, `horizontal`...).
    ///
    /// As `QStyleSheetStyle` matches it: every simple selector `Type[::sub][:p][:!q]...`
    /// whose type is one of `types` or `*`, whose sub-control is `sub` and
    /// whose pseudo-states all hold (a negated one must not); of those that
    /// set `property`, the most specific wins (pseudo-states count ten, a
    /// type or sub-control one), a later rule among equals. Selectors with
    /// ids, classes, attributes or descendants never match here: the caller
    /// asks about a plain widget.
    pub fn resolve(
        &self,
        types: &[&str],
        sub: Option<&str>,
        states: &[&str],
        property: &str,
    ) -> Option<&str> {
        let mut best: Option<(u32, &str)> = None;
        for rule in &self.rules {
            let Some((_, value)) = rule.declarations.iter().rev().find(|(n, _)| n == property)
            else {
                continue;
            };
            for selector in &rule.selectors {
                let Some(spec) = match_simple(selector, types, sub, states) else {
                    continue;
                };
                if best.is_none_or(|(b, _)| spec >= b) {
                    best = Some((spec, value.as_str()));
                }
            }
        }
        best.map(|(_, v)| v)
    }

    /// [`Stylesheet::resolve`] read as a colour.
    pub fn resolve_color(
        &self,
        types: &[&str],
        sub: Option<&str>,
        states: &[&str],
        property: &str,
    ) -> Option<Rgba> {
        self.resolve(types, sub, states, property)
            .and_then(from_style_sheet)
    }

    /// [`Stylesheet::resolve`] read as a brush.
    pub fn resolve_fill(
        &self,
        types: &[&str],
        sub: Option<&str>,
        states: &[&str],
        property: &str,
    ) -> Option<Fill> {
        self.resolve(types, sub, states, property)
            .and_then(parse_fill)
    }

    /// [`Stylesheet::resolve`] read as a `px` length.
    pub fn resolve_px(
        &self,
        types: &[&str],
        sub: Option<&str>,
        states: &[&str],
        property: &str,
    ) -> Option<f32> {
        self.resolve(types, sub, states, property)
            .and_then(parse_px)
    }

    /// Every distinct selector, in first-seen order: the vocabulary panels can
    /// look colours up by.
    pub fn selectors(&self) -> Vec<&str> {
        let mut seen: Vec<&str> = Vec::new();
        for rule in &self.rules {
            for s in &rule.selectors {
                if !seen.contains(&s.as_str()) {
                    seen.push(s);
                }
            }
        }
        seen
    }
}

/// The specificity `selector` matches with, if it is a simple selector for
/// one of `types` (or `*`) and sub-control `sub` whose pseudo-states all
/// hold in `states`.
fn match_simple(selector: &str, types: &[&str], sub: Option<&str>, states: &[&str]) -> Option<u32> {
    if selector.contains([' ', '#', '.', '[', '>']) {
        return None;
    }
    // Type, then `::sub`, then `:state`s.
    let (head, pseudo) = match selector.find(':') {
        Some(at) => selector.split_at(at),
        None => (selector, ""),
    };
    let (sel_sub, pseudo) = match pseudo.strip_prefix("::") {
        Some(rest) => match rest.find(':') {
            Some(at) => (Some(&rest[..at]), &rest[at..]),
            None => (Some(rest), ""),
        },
        None => (None, pseudo),
    };
    // Qt's parser reads every later `:` or `::` as one more pseudo, and only
    // the first one names the sub-control (`Selector::pseudoElement`), so
    // `QRadioButton::indicator::unchecked` is `::indicator:unchecked`.
    if sel_sub != sub {
        return None;
    }
    let pseudo = pseudo.replace("::", ":");
    let pseudo = pseudo.as_str();
    let mut spec = 0;
    if head != "*" {
        if !types.contains(&head) {
            return None;
        }
        spec += 1;
    }
    if sel_sub.is_some() {
        spec += 1;
    }
    for p in pseudo.split(':').filter(|p| !p.is_empty()) {
        let holds = match p.strip_prefix('!') {
            Some(name) => !states.contains(&name),
            None => states.contains(&p),
        };
        if !holds {
            return None;
        }
        spec += 10;
    }
    Some(spec)
}

/// `12px`, `0`, `-2px`; Qt's other units never appear in the client's sheets.
pub fn parse_px(value: &str) -> Option<f32> {
    let v = value.trim();
    let number = v.strip_suffix("px").unwrap_or(v).trim();
    number.parse().ok()
}

/// A solid colour or a `qlineargradient(...)`.
pub fn parse_fill(value: &str) -> Option<Fill> {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    if let Some(args) = lower
        .strip_prefix("qlineargradient(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let mut start = [0.0, 0.0];
        let mut end = [0.0, 0.0];
        let mut stops = Vec::new();
        for part in split_top(args, ',') {
            let Some((key, val)) = part.split_once(':') else {
                continue;
            };
            let val = val.trim();
            match key.trim() {
                "x1" => start[0] = val.parse().ok()?,
                "y1" => start[1] = val.parse().ok()?,
                "x2" => end[0] = val.parse().ok()?,
                "y2" => end[1] = val.parse().ok()?,
                "stop" => {
                    let (pos, colour) = val.split_once(char::is_whitespace)?;
                    stops.push((pos.trim().parse().ok()?, from_style_sheet(colour.trim())?));
                }
                _ => {}
            }
        }
        if stops.is_empty() {
            return None;
        }
        stops.sort_by(|a: &(f32, Rgba), b| a.0.total_cmp(&b.0));
        return Some(Fill::Linear { start, end, stops });
    }
    from_style_sheet(v).map(Fill::Solid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_double_colon_is_a_pseudo_state() {
        // Qt 6.4 qcssparser: only the first pseudo names the sub-control.
        let sheet = Stylesheet::parse(
            "QRadioButton::indicator { color: #010101; }\n\
             QRadioButton::indicator::unchecked { color: #020202; }",
        );
        let r =
            |states: &[&str]| sheet.resolve(&["QRadioButton"], Some("indicator"), states, "color");
        assert_eq!(r(&["unchecked"]), Some("#020202"));
        assert_eq!(r(&["checked"]), Some("#010101"));
    }

    #[test]
    fn comments_and_selector_lists() {
        let sheet = Stylesheet::parse(
            "/* x { color: red; } */\n#a, #b  QLabel\n{\n  color: rgba(1, 2, 3, 4);\n}",
        );
        assert_eq!(sheet.rules.len(), 1);
        assert_eq!(
            sheet.color("#b QLabel", "color"),
            Some(Rgba::new(1, 2, 3, 4))
        );
        assert_eq!(sheet.color("#a", "color"), Some(Rgba::new(1, 2, 3, 4)));
        assert_eq!(sheet.color("x", "color"), None);
    }

    #[test]
    fn later_declarations_win() {
        let sheet = Stylesheet::parse(
            "QScrollBar:horizontal { background-color: rgba(28, 28, 28, 255); background-color: blue; }\
             QWidget { color: red; } QWidget { color: white; }",
        );
        assert_eq!(
            sheet.color("QScrollBar:horizontal", "background-color"),
            Some(Rgba::opaque(0, 0, 255))
        );
        assert_eq!(
            sheet.color("QWidget", "color"),
            Some(Rgba::opaque(255, 255, 255))
        );
    }

    #[test]
    fn gradients_keep_their_stops() {
        let fill = parse_fill(
            "qlineargradient(spread:pad, x1:0, y1:1, x2:0, y2:0, stop:0 rgba(60, 60, 60, 255), stop:1 rgba(90, 90, 90, 255))",
        )
        .unwrap();
        assert!(fill.is_gradient());
        assert_eq!(fill.at(0.0), Rgba::opaque(60, 60, 60));
        assert_eq!(fill.representative(), Rgba::opaque(75, 75, 75));
        let named = parse_fill(
            "qlineargradient(spread:pad, x1:0, y1:0, x2:1, y2:0, stop:0 green, stop: 1 lime)",
        )
        .unwrap();
        assert_eq!(named.at(1.0), Rgba::opaque(0, 255, 0));
    }

    #[test]
    fn lengths() {
        assert_eq!(parse_px("4px"), Some(4.0));
        assert_eq!(parse_px("-1px"), Some(-1.0));
        assert_eq!(parse_px("0"), Some(0.0));
        assert_eq!(parse_px("auto"), None);
    }
}
