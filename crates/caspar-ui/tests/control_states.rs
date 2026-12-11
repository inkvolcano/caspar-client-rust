//! Item 410: every control kind in every state, as `caspar_ui::theme::states`
//! reads it from the theme's sheets, against what Qt 6.4 draws with the
//! client's sheets (`oracle/control_states`, goldens in
//! `tests/golden/control_states`): background, top border and text colour
//! of push and tool buttons, combo and spin boxes, line edits, check and
//! radio indicators, spin buttons, tabs, tool box tabs, menu and menu bar
//! entries, header sections, slider handles and labels, normal, hovered,
//! pressed, disabled and checked or selected, in Curve, Flat and Light.
//!
//! The goldens sample pictures: the background 3 px in from the left edge
//! half way down (a gradient's middle), the border at the top edge half way
//! across, and the text as the glyph pixel furthest from the background.

use caspar_ui::color::Rgba;
use caspar_ui::theme::qss::Fill;
use caspar_ui::theme::states::{look, Kind, State};
use caspar_ui::theme::Theme;

struct Line {
    key: String,
    bg: Rgba,
    border: Rgba,
    text: Rgba,
    /// The sampled rectangle's height and the row the background was read
    /// on (where a gradient is sampled).
    height: f32,
    bg_row: f32,
}

fn rgb(parts: &[&str]) -> Rgba {
    let n = |s: &str| s.parse::<u8>().unwrap();
    Rgba::opaque(n(parts[0]), n(parts[1]), n(parts[2]))
}

/// The `<kind>.<state> label R G B` samples: a check box's or radio
/// button's text beside its indicator.
fn labels(theme: Theme) -> Vec<(String, Rgba)> {
    let path = format!(
        "{}/tests/golden/control_states/{}.golden",
        env!("CARGO_MANIFEST_DIR"),
        theme.name()
    );
    let text = std::fs::read_to_string(&path).unwrap();
    text.lines()
        .filter_map(
            |line| match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                [key, "label", r, g, b] => Some((key.to_string(), rgb(&[r, g, b]))),
                _ => None,
            },
        )
        .collect()
}

fn golden(theme: Theme) -> (Rgba, Vec<Line>) {
    let path = format!(
        "{}/tests/golden/control_states/{}.golden",
        env!("CARGO_MANIFEST_DIR"),
        theme.name()
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut window = Rgba::opaque(0, 0, 0);
    let mut lines = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["window", rest @ ..] => window = rgb(rest),
            [key, "bg", r, g, b, "border", r2, g2, b2, "text", r3, g3, b3, "height", h, "bg_row", row] => {
                lines.push(Line {
                    key: key.to_string(),
                    bg: rgb(&[r, g, b]),
                    border: rgb(&[r2, g2, b2]),
                    text: rgb(&[r3, g3, b3]),
                    height: h.parse().unwrap(),
                    bg_row: row.parse().unwrap(),
                })
            }
            _ => {}
        }
    }
    assert!(lines.len() >= 80, "{path}: {} lines", lines.len());
    (window, lines)
}

/// The kind and state an oracle key names, and whether its text sample is
/// text (not a tick, an arrow or nothing).
fn parse_key(key: &str) -> (Kind, State, bool) {
    let (kind, state) = key.split_once('.').unwrap();
    let kind = match kind {
        "push_button" => Kind::PushButton,
        "tool_button" => Kind::ToolButton,
        "combo_box" => Kind::ComboBox,
        "spin_box" => Kind::SpinBox,
        "line_edit" => Kind::LineEdit,
        "check_box" => Kind::CheckIndicator,
        "radio_button" => Kind::RadioIndicator,
        "spin_button" => Kind::SpinButton,
        "tab" => Kind::Tab,
        "toolbox_tab" => Kind::ToolBoxTab,
        "menu_item" => Kind::MenuItem,
        "menubar_item" => Kind::MenuBarItem,
        "header_section" => Kind::HeaderSection,
        "slider_handle" => Kind::SliderHandle,
        "label" | "link" => Kind::Label,
        other => panic!("unknown kind {other}"),
    };
    let mut s = State::NORMAL;
    let mut text = !matches!(
        kind,
        Kind::CheckIndicator | Kind::RadioIndicator | Kind::SpinButton | Kind::SliderHandle
    );
    for part in state.split('_') {
        s = match part {
            "normal" | "unchecked" => s,
            "hover" => s.hovered(),
            "pressed" => s.pressed(),
            "disabled" => s.disabled(),
            "selected" => s.on(),
            // A checked menu entry: its text sample is the white tick.
            "checked" if kind == Kind::MenuItem => {
                text = false;
                s
            }
            "checked" => s.on(),
            // A combo box with its list open.
            "open" => s.on(),
            other => panic!("unknown state {other} in {key}"),
        };
    }
    if matches!(kind, Kind::Tab | Kind::ToolBoxTab) {
        // Tab 0 (first) is selected, tab 1 (middle) is the plain one, tab 2
        // (last) the disabled one.
        s.position = Some(match state {
            "normal" | "hover" => "middle",
            "disabled" => "last",
            _ => "first",
        });
    }
    // Qt menus never highlight a disabled entry.
    if kind == Kind::MenuItem && s.disabled {
        s.on = false;
    }
    (kind, s, text)
}

fn over(top: Rgba, under: Rgba) -> Rgba {
    let a = f32::from(top.a) / 255.0;
    let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
    Rgba::opaque(
        mix(top.r, under.r),
        mix(top.g, under.g),
        mix(top.b, under.b),
    )
}

fn fill_middle(fill: &Fill) -> Rgba {
    fill_at(fill, 0.5)
}

/// A brush's colour `y` (0 top, 1 bottom) down the control: a
/// `qlineargradient` projected onto its axis, as `QLinearGradient` does.
fn fill_at(fill: &Fill, y: f32) -> Rgba {
    match fill {
        Fill::Solid(c) => *c,
        Fill::Linear { start, end, .. } => {
            let axis = [end[0] - start[0], end[1] - start[1]];
            let len2 = axis[0] * axis[0] + axis[1] * axis[1];
            let t = if len2 <= f32::EPSILON {
                0.0
            } else {
                ((0.5 - start[0]) * axis[0] + (y - start[1]) * axis[1]) / len2
            };
            fill.at(t.clamp(0.0, 1.0))
        }
    }
}

/// What is behind a control's own background: the host window for a
/// widget, the widget for a sub-control.
fn behind(theme: Theme, kind: Kind, state: State, window: Rgba) -> Rgba {
    let _ = fill_middle;
    let Some(_) = kind.sub() else {
        return window;
    };
    let widget_state = State {
        disabled: state.disabled,
        ..State::NORMAL
    };
    let sheet = theme.stylesheet();
    match kind {
        Kind::SpinButton => {
            let field = look(sheet, Kind::SpinBox, widget_state);
            field
                .background
                .map_or(window, |f| over(fill_middle(&f), window))
        }
        _ => sheet
            .resolve_fill(
                kind.types(),
                None,
                &widget_state.pseudo(kind),
                "background-color",
            )
            .map_or(window, |f| over(fill_middle(&f), window)),
    }
}

fn close(a: Rgba, b: Rgba, tolerance: i32) -> bool {
    (i32::from(a.r) - i32::from(b.r)).abs() <= tolerance
        && (i32::from(a.g) - i32::from(b.g)).abs() <= tolerance
        && (i32::from(a.b) - i32::from(b.b)).abs() <= tolerance
}

fn show(c: Rgba) -> String {
    format!("{} {} {}", c.r, c.g, c.b)
}

/// Where the Rust client differs from Qt on purpose (DIFFERENCES.md).
fn known_difference(key: &str, what: &str) -> Option<&'static str> {
    match (key.split_once('.').map(|k| k.0), what) {
        // Qt's default link blue; ours reads on every theme.
        (Some("link"), "text") => Some("ui/links-read-every-theme"),
        _ => None,
    }
}

#[test]
fn every_control_state_matches_qt() {
    let mut bad = Vec::new();
    let mut checked = 0;
    for theme in [Theme::Curve, Theme::Flat, Theme::Light] {
        let (window, lines) = golden(theme);
        for line in &lines {
            let (kind, state, has_text) = parse_key(&line.key);
            let l = look(theme.stylesheet(), kind, state);
            let under = behind(theme, kind, state, window);
            // Pixel centres: the sample row, and the top row for the border.
            let at = |row: f32| {
                l.background.as_ref().map_or(under, |f| {
                    over(fill_at(f, (row + 0.5) / line.height), under)
                })
            };
            let bg = at(line.bg_row);
            let border = l.border.map_or(at(0.0), |b| over(b, at(0.0)));
            let mut check = |what: &str, ours: Rgba, qt: Rgba, tolerance: i32| {
                checked += 1;
                if !close(ours, qt, tolerance) && known_difference(&line.key, what).is_none() {
                    bad.push(format!(
                        "{} {} {what}: ours {} qt {}",
                        theme.name(),
                        line.key,
                        show(ours),
                        show(qt)
                    ));
                }
            };
            // Indicators and the checked bg of an indicator: the tick image
            // covers the middle.
            let tick = matches!(kind, Kind::CheckIndicator | Kind::RadioIndicator) && state.on;
            if !tick {
                check("bg", bg, line.bg, 3);
            }
            check("border", border, line.border, 3);
            if has_text && line.text != line.bg {
                check("text", l.text, line.text, 28);
            }
        }
    }
    // Check box and radio button labels: the cascade's text colour, and
    // what the Qt-style check box paints (the palette's text, or the
    // style's disabled text).
    for theme in [Theme::Curve, Theme::Flat, Theme::Light] {
        let style = caspar_ui::theme::controls::control_style(theme);
        let labels = labels(theme);
        assert_eq!(labels.len(), 16, "{}", theme.name());
        for (key, qt) in labels {
            let (kind, state, _) = parse_key(&key);
            let cascade = look(theme.stylesheet(), kind, state).text;
            let painted = if state.disabled {
                let c = style.disabled_text;
                Rgba::opaque(c.r(), c.g(), c.b())
            } else {
                theme.palette().text
            };
            for (what, ours) in [("label", cascade), ("painted label", painted)] {
                checked += 1;
                if !close(ours, qt, 28) {
                    bad.push(format!(
                        "{} {key} {what}: ours {} qt {}",
                        theme.name(),
                        show(ours),
                        show(qt)
                    ));
                }
            }
        }
    }
    assert!(checked > 600, "{checked}");
    assert!(
        bad.is_empty(),
        "{} differences:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
