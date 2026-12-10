//! How each kind of control looks in each of its states (normal, hover,
//! pressed, disabled, checked or selected), read from the theme's style
//! sheet with Qt's cascade ([`Stylesheet::resolve`]) rather than by naming
//! rules one by one.
//!
//! `oracle/control_states` has Qt draw every kind in every state with the
//! client's sheets and samples the background, the top border and the text;
//! `tests/control_states.rs` checks [`look`] against those samples, and the
//! controls (egui's visuals, `caspar_widgets`, tabs, menus) paint from it.
//! Scroll bars, tooltips and item-view rows are item 385's
//! (`caspar_common::qt_chrome`).

use super::qss::{Fill, Stylesheet};
use crate::color::Rgba;

/// A kind of control, as the class (and sub-control) its rules are written
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `QPushButton`.
    PushButton,
    /// `QToolButton`.
    ToolButton,
    /// `QComboBox` (not editable).
    ComboBox,
    /// `QSpinBox`.
    SpinBox,
    /// `QLineEdit`.
    LineEdit,
    /// `QCheckBox::indicator`.
    CheckIndicator,
    /// `QRadioButton::indicator`.
    RadioIndicator,
    /// `QSpinBox::up-button` (the down button has the same rules).
    SpinButton,
    /// `QTabBar::tab` (top tabs).
    Tab,
    /// `QToolBox::tab`.
    ToolBoxTab,
    /// `QMenu::item`.
    MenuItem,
    /// `QMenuBar::item`.
    MenuBarItem,
    /// `QHeaderView::section` (horizontal).
    HeaderSection,
    /// `QSlider::handle` (horizontal).
    SliderHandle,
    /// `QLabel`.
    Label,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 15] = [
        Kind::PushButton,
        Kind::ToolButton,
        Kind::ComboBox,
        Kind::SpinBox,
        Kind::LineEdit,
        Kind::CheckIndicator,
        Kind::RadioIndicator,
        Kind::SpinButton,
        Kind::Tab,
        Kind::ToolBoxTab,
        Kind::MenuItem,
        Kind::MenuBarItem,
        Kind::HeaderSection,
        Kind::SliderHandle,
        Kind::Label,
    ];

    /// The class and its bases, as a type selector matches them.
    pub fn types(self) -> &'static [&'static str] {
        match self {
            Kind::PushButton => &["QPushButton", "QAbstractButton", "QWidget"],
            Kind::ToolButton => &["QToolButton", "QAbstractButton", "QWidget"],
            Kind::ComboBox => &["QComboBox", "QWidget"],
            Kind::SpinBox | Kind::SpinButton => &["QSpinBox", "QAbstractSpinBox", "QWidget"],
            Kind::LineEdit => &["QLineEdit", "QWidget"],
            Kind::CheckIndicator => &["QCheckBox", "QAbstractButton", "QWidget"],
            Kind::RadioIndicator => &["QRadioButton", "QAbstractButton", "QWidget"],
            Kind::Tab => &["QTabBar", "QWidget"],
            Kind::ToolBoxTab => &["QToolBox", "QFrame", "QWidget"],
            Kind::MenuItem => &["QMenu", "QWidget"],
            Kind::MenuBarItem => &["QMenuBar", "QWidget"],
            Kind::HeaderSection => &[
                "QHeaderView",
                "QAbstractItemView",
                "QAbstractScrollArea",
                "QFrame",
                "QWidget",
            ],
            Kind::SliderHandle => &["QSlider", "QAbstractSlider", "QWidget"],
            Kind::Label => &["QLabel", "QFrame", "QWidget"],
        }
    }

    /// The sub-control, for kinds that are one.
    pub fn sub(self) -> Option<&'static str> {
        match self {
            Kind::CheckIndicator | Kind::RadioIndicator => Some("indicator"),
            Kind::SpinButton => Some("up-button"),
            Kind::Tab | Kind::ToolBoxTab => Some("tab"),
            Kind::MenuItem | Kind::MenuBarItem => Some("item"),
            Kind::HeaderSection => Some("section"),
            Kind::SliderHandle => Some("handle"),
            _ => None,
        }
    }

    /// Pseudo-states that always hold for the control as the client uses
    /// it (orientation, a non-editable combo).
    fn fixed(self) -> &'static [&'static str] {
        match self {
            Kind::Tab => &["top"],
            Kind::HeaderSection | Kind::SliderHandle => &["horizontal"],
            _ => &[],
        }
    }
}

/// A state, as the pseudo-states Qt sets for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct State {
    /// The mouse is over it (`:hover`).
    pub hover: bool,
    /// A mouse button is held on it (`:pressed`).
    pub pressed: bool,
    /// `:disabled` (else `:enabled`).
    pub disabled: bool,
    /// `:checked`/`:on` for buttons and indicators, `:selected` for tabs,
    /// menu entries and menu bar entries (else `:unchecked`/`:off`,
    /// `:!selected`).
    pub on: bool,
    /// The tab's place in its bar: `first`, `middle`, `last` or `only-one`.
    pub position: Option<&'static str>,
}

impl State {
    /// Nothing held: enabled, not hovered, not checked.
    pub const NORMAL: State = State {
        hover: false,
        pressed: false,
        disabled: false,
        on: false,
        position: None,
    };

    /// With `:hover`.
    pub const fn hovered(mut self) -> State {
        self.hover = true;
        self
    }

    /// With `:pressed` (and `:hover`: the pointer is on it).
    pub const fn pressed(mut self) -> State {
        self.hover = true;
        self.pressed = true;
        self
    }

    /// With `:disabled`.
    pub const fn disabled(mut self) -> State {
        self.disabled = true;
        self
    }

    /// Checked or selected.
    pub const fn on(mut self) -> State {
        self.on = true;
        self
    }

    /// The pseudo-states that hold for `kind` in this state.
    pub fn pseudo(self, kind: Kind) -> Vec<&'static str> {
        let mut p: Vec<&'static str> = kind.fixed().to_vec();
        // A disabled widget gets no hover or press in Qt.
        if self.disabled {
            p.push("disabled");
        } else {
            p.push("enabled");
            if self.hover {
                p.push("hover");
            }
            if self.pressed {
                p.push("pressed");
            }
        }
        match kind {
            // A menu bar entry under the mouse is `:selected`, disabled or
            // not (Qt highlights a disabled title too).
            Kind::MenuBarItem => {
                if self.on || self.hover {
                    p.push("selected");
                }
            }
            Kind::Tab | Kind::ToolBoxTab | Kind::MenuItem => {
                if self.on {
                    p.push("selected");
                }
            }
            _ => {
                if self.on {
                    p.extend(["checked", "on"]);
                } else {
                    p.extend(["unchecked", "off"]);
                }
            }
        }
        if let Some(pos) = self.position {
            p.push(pos);
        }
        p
    }

    /// The state of the widget a sub-control belongs to: its enabled state
    /// (a tab's colour falls back to the tab bar's).
    fn of_widget(self) -> State {
        State {
            disabled: self.disabled,
            ..State::NORMAL
        }
    }
}

/// What a control paints in one state.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// `background-color`; `None` lets what is behind show.
    pub background: Option<Fill>,
    /// The top border's colour where it has one: `border-top-color` or
    /// `border-color` with a `border-top-width`/`border-width` above 0 and a
    /// `border-style` other than `none`.
    pub border: Option<Rgba>,
    /// `color`: the text (a sub-control without one takes its widget's).
    pub text: Rgba,
}

fn transparent(c: Rgba) -> bool {
    c.a == 0
}

/// How `kind` looks in `state` under `sheet`.
pub fn look(sheet: &Stylesheet, kind: Kind, state: State) -> Look {
    let types = kind.types();
    let sub = kind.sub();
    let pseudo = state.pseudo(kind);
    let background = sheet
        .resolve_fill(types, sub, &pseudo, "background-color")
        .filter(|f| !matches!(f, Fill::Solid(c) if transparent(*c)));
    let width = sheet
        .resolve_px(types, sub, &pseudo, "border-top-width")
        .or_else(|| sheet.resolve_px(types, sub, &pseudo, "border-width"))
        .unwrap_or(0.0);
    let style = sheet
        .resolve(types, sub, &pseudo, "border-top-style")
        .or_else(|| sheet.resolve(types, sub, &pseudo, "border-style"))
        .unwrap_or("none");
    let border = (width > 0.0 && style != "none")
        .then(|| {
            sheet
                .resolve_color(types, sub, &pseudo, "border-top-color")
                .or_else(|| sheet.resolve_color(types, sub, &pseudo, "border-color"))
        })
        .flatten()
        .filter(|c| !transparent(*c));
    let widget_pseudo = state.of_widget().pseudo(kind);
    let text = sheet
        .resolve_color(types, sub, &pseudo, "color")
        .or_else(|| sub.and_then(|_| sheet.resolve_color(types, None, &widget_pseudo, "color")))
        .unwrap_or(Rgba::opaque(0, 0, 0));
    Look {
        background,
        border,
        text,
    }
}

/// `look` for a theme's own sheets.
pub fn theme_look(theme: super::Theme, kind: Kind, state: State) -> Look {
    look(theme.stylesheet(), kind, state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    #[test]
    fn flat_push_buttons_hover_blue_and_go_transparent_disabled() {
        let normal = theme_look(Theme::Flat, Kind::PushButton, State::NORMAL);
        assert_eq!(normal.border, Some(Rgba::opaque(65, 65, 65)));
        let hover = theme_look(Theme::Flat, Kind::PushButton, State::NORMAL.hovered());
        assert_eq!(hover.border, Some(Rgba::opaque(70, 115, 195)));
        let off = theme_look(Theme::Flat, Kind::PushButton, State::NORMAL.disabled());
        assert_eq!(off.background, None);
        assert_eq!(off.text, Rgba::opaque(128, 128, 128));
    }

    #[test]
    fn a_tab_keeps_its_unselected_colour_when_disabled() {
        // `QTabBar::tab:!selected { color }` is more specific than
        // `QWidget:disabled { color }`, as Qt draws it.
        let off = theme_look(Theme::Flat, Kind::Tab, State::NORMAL.disabled());
        assert_eq!(off.text, Rgba::opaque(190, 190, 190));
        let sel_off = theme_look(Theme::Flat, Kind::Tab, State::NORMAL.on().disabled());
        assert_eq!(sel_off.text, Rgba::opaque(128, 128, 128));
    }

    // difference: ui/egui-disabled-widgets-faded
    /// egui's own buttons (and every widget drawn with its visuals) take
    /// the push button's states: normal, hovered, pressed; a disabled one is
    /// faded until its text reads as `QWidget:disabled { color }`.
    #[test]
    fn egui_visuals_are_the_push_button_states() {
        use crate::color::ToColor32;
        for theme in [Theme::Curve, Theme::Flat, Theme::Light] {
            let palette = theme.palette();
            let v = palette.visuals();
            let w = &v.widgets;
            let name = theme.name();
            let mid = |l: &Look| {
                l.background
                    .as_ref()
                    .map(|f| f.representative().to_color32())
            };
            for (visuals, state) in [
                (&w.inactive, State::NORMAL),
                (&w.hovered, State::NORMAL.hovered()),
                // egui paints a focused widget `active`; Qt has no
                // `:focus` rule here, so a focused button looks normal.
                (&w.active, State::NORMAL),
            ] {
                let l = theme_look(theme, Kind::PushButton, state);
                assert_eq!(Some(visuals.bg_fill), mid(&l), "{name} {state:?}");
                assert_eq!(
                    Some(visuals.bg_stroke.color),
                    l.border.map(|c| c.to_color32()),
                    "{name} {state:?}"
                );
            }
            let pressed = theme_look(theme, Kind::PushButton, State::NORMAL.pressed());
            assert_eq!(
                Some(palette.button_pressed.to_color32()),
                mid(&pressed),
                "{name}"
            );
            // Text at the disabled fade, over the window.
            let a = v.disabled_alpha;
            let disabled = theme_look(theme, Kind::PushButton, State::NORMAL.disabled()).text;
            let faded = |t: u8, w: u8| f32::from(t) * a + f32::from(w) * (1.0 - a);
            for (t, w, d) in [
                (palette.text.r, palette.window.r, disabled.r),
                (palette.text.g, palette.window.g, disabled.g),
                (palette.text.b, palette.window.b, disabled.b),
            ] {
                assert!((faded(t, w) - f32::from(d)).abs() <= 2.0, "{name}: {a}");
            }
        }
    }
}
