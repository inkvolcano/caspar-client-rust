//! `QSpinBox` and `QDoubleSpinBox` without the widget: what a typed text
//! means, which key presses the line edit refuses, what the box shows, and
//! how the arrows, the arrow keys, Page Up/Down and the wheel step it.
//!
//! A port of Qt 6.4's `QAbstractSpinBox`, `QSpinBox`, `QDoubleSpinBox` and
//! `QSpinBoxValidator` (`qabstractspinbox.cpp`, `qspinbox.cpp`) with the
//! defaults the C++ client keeps on every field: keyboard tracking on,
//! `CorrectToPreviousValue`, no wrapping, the default step type, no group
//! separators shown. The numbers are read and written in a [`NumberLocale`],
//! the system's in the original (which never sets a `QLocale`).
//!
//! Positions (`pos`) count characters, where Qt counts UTF-16 units; they
//! differ only for digits outside the Basic Multilingual Plane.
//!
//! `crates/caspar-widgets/tests/spin_oracle.rs` replays typing, keys and the
//! wheel on a real `QSpinBox` (`oracle/number_fields/spin_oracle.cpp`) through
//! the egui spin box that uses this.

use crate::locale::NumberLocale;

/// `QValidator::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The text can never become a value: the line edit refuses the key.
    Invalid,
    /// Not a value yet, but typing more may make it one.
    Intermediate,
    /// A value in range.
    Acceptable,
}

/// A spin box's settings: what `setRange`, `setSingleStep`, `setDecimals`,
/// `setPrefix`, `setSuffix` and `setSpecialValueText` set.
#[derive(Clone, Debug, PartialEq)]
pub struct SpinConfig {
    /// `None` for a `QSpinBox`, the decimals for a `QDoubleSpinBox`.
    pub decimals: Option<usize>,
    /// `minimum`.
    pub min: f64,
    /// `maximum`.
    pub max: f64,
    /// `singleStep`.
    pub step: f64,
    /// `prefix`.
    pub prefix: String,
    /// `suffix`.
    pub suffix: String,
    /// `specialValueText` (empty: none).
    pub special: String,
}

impl SpinConfig {
    /// A `QSpinBox` with Qt's defaults (0 to 99, step 1).
    pub fn int(min: i32, max: i32) -> Self {
        Self {
            decimals: None,
            min: f64::from(min),
            max: f64::from(max.max(min)),
            step: 1.0,
            prefix: String::new(),
            suffix: String::new(),
            special: String::new(),
        }
    }

    /// A `QDoubleSpinBox` with `decimals` places: `setRange` rounds the ends
    /// to them, as Qt does.
    pub fn double(min: f64, max: f64, decimals: usize) -> Self {
        let mut c = Self {
            decimals: Some(decimals),
            min: 0.0,
            max: 0.0,
            step: 1.0,
            prefix: String::new(),
            suffix: String::new(),
            special: String::new(),
        };
        c.min = c.round(min);
        c.max = c.round(max).max(c.min);
        c
    }

    /// `QDoubleSpinBoxPrivate::round`: `QString::number(value, 'f',
    /// decimals).toDouble()`. Integers are kept (a `QSpinBox` holds ints).
    pub fn round(&self, value: f64) -> f64 {
        match self.decimals {
            Some(d) => NumberLocale::c()
                .format_fixed(value, d)
                .parse()
                .unwrap_or(value),
            None => value.trunc(),
        }
    }

    /// `textFromValue`: the number alone, in `locale`, without digit groups.
    pub fn text_from_value(&self, locale: &NumberLocale, value: f64) -> String {
        let mut text = match self.decimals {
            None => locale.format_int(value as i64),
            Some(d) => locale.format_fixed(value, d),
        };
        let group = locale.group_separator();
        let grouped = match self.decimals {
            None => value.abs() >= 1000.0 || value == f64::from(i32::MIN),
            Some(_) => value.abs() >= 1000.0,
        };
        if grouped && !group.is_empty() {
            text = text.replace(group, "");
        }
        text
    }

    /// What the box shows for `value`: the special value text at the
    /// minimum, else prefix, number and suffix (`updateEdit`).
    pub fn display_text(&self, locale: &NumberLocale, value: f64) -> String {
        if !self.special.is_empty() && value == self.min {
            return self.special.clone();
        }
        format!(
            "{}{}{}",
            self.prefix,
            self.text_from_value(locale, value),
            self.suffix
        )
    }

    /// `QAbstractSpinBoxPrivate::stripped`: the text without prefix, suffix
    /// and the white space around the number; `pos` moves with it.
    fn stripped(&self, text: &str, pos: &mut usize) -> String {
        let mut t = text;
        if self.special.is_empty() || t != self.special {
            let mut from = 0;
            let mut changed = false;
            if !self.prefix.is_empty() && t.starts_with(&self.prefix) {
                from = self.prefix.len();
                changed = true;
            }
            let mut to = t.len();
            if !self.suffix.is_empty() && t.ends_with(&self.suffix) {
                to -= self.suffix.len();
                changed = true;
            }
            if changed {
                t = if from <= to { &t[from..to] } else { "" };
            }
        }
        let before = t.chars().count();
        let trimmed = crate::string::trimmed(t);
        *pos = pos.saturating_sub(before - trimmed.chars().count());
        trimmed.to_string()
    }

    /// `QSpinBoxValidator::validate` then `QSpinBox::validate` or
    /// `QDoubleSpinBox::validate`: the state of `input`, which this may
    /// change (a missing prefix or suffix put back, white space trimmed),
    /// and the value it stands for (the minimum, or the maximum when that
    /// is not above zero, if it is not acceptable).
    pub fn validate(
        &self,
        locale: &NumberLocale,
        input: &mut String,
        pos: &mut usize,
    ) -> (State, f64) {
        if !self.special.is_empty() && *input == self.special {
            // valueFromText of the special text: never a number.
            return (State::Acceptable, self.fallback());
        }
        if !self.prefix.is_empty() && !input.starts_with(&self.prefix) {
            input.insert_str(0, &self.prefix);
            *pos += self.prefix.chars().count();
        }
        if !self.suffix.is_empty() && !input.ends_with(&self.suffix) {
            input.push_str(&self.suffix);
        }
        match self.decimals {
            None => self.validate_int(locale, input, pos),
            Some(d) => self.validate_double(locale, input, pos, d),
        }
    }

    fn fallback(&self) -> f64 {
        if self.max > 0.0 {
            self.min
        } else {
            self.max
        }
    }

    fn finish(&self, input: &mut String, copy: &str, state: State, num: f64) -> (State, f64) {
        *input = format!("{}{}{}", self.prefix, copy, self.suffix);
        let num = if state == State::Acceptable {
            num
        } else {
            self.fallback()
        };
        (state, num)
    }

    fn validate_int(
        &self,
        locale: &NumberLocale,
        input: &mut String,
        pos: &mut usize,
    ) -> (State, f64) {
        let (min, max) = (self.min as i64, self.max as i64);
        let copy = self.stripped(input, pos);
        let state;
        let mut num = min;
        if max != min && (copy.is_empty() || (min < 0 && copy == "-") || (max >= 0 && copy == "+"))
        {
            state = State::Intermediate;
        } else if copy.starts_with('-') && min >= 0 {
            state = State::Invalid;
        } else {
            let mut parsed = locale.to_int(&copy);
            if parsed.is_none() && (max >= 1000 || min <= -1000) {
                let sep = locale.group_separator();
                if !sep.is_empty() && copy.contains(sep) && !copy.contains(&format!("{sep}{sep}")) {
                    parsed = locale.to_int(&copy.replace(sep, ""));
                }
            }
            state = match parsed {
                None => State::Invalid,
                Some(n) => {
                    let n = i64::from(n);
                    num = n;
                    if n >= min && n <= max {
                        State::Acceptable
                    } else if max == min || (n >= 0 && n > max) || (n < 0 && n < min) {
                        State::Invalid
                    } else {
                        State::Intermediate
                    }
                }
            };
        }
        self.finish(input, &copy, state, num as f64)
    }

    fn validate_double(
        &self,
        locale: &NumberLocale,
        input: &mut String,
        pos: &mut usize,
        decimals: usize,
    ) -> (State, f64) {
        let (min, max) = (self.min, self.max);
        let mut copy = self.stripped(input, pos);
        let plus = max >= 0.0;
        let minus = min <= 0.0;
        let dp = locale.decimal_point();
        let group = locale.group_separator();
        let chars: Vec<char> = copy.chars().collect();
        let len = chars.len();
        let is = |c: char, s: &str| {
            let mut b = [0u8; 4];
            c.encode_utf8(&mut b) == s
        };
        match len {
            0 => {
                let state = if max != min {
                    State::Intermediate
                } else {
                    State::Invalid
                };
                return self.finish(input, &copy, state, min);
            }
            1 if is(chars[0], dp) || (plus && chars[0] == '+') || (minus && chars[0] == '-') => {
                return self.finish(input, &copy, State::Intermediate, min);
            }
            2 if is(chars[1], dp) && ((plus && chars[0] == '+') || (minus && chars[0] == '-')) => {
                return self.finish(input, &copy, State::Intermediate, min);
            }
            _ => {}
        }
        if !group.is_empty() && copy.starts_with(group) {
            return self.finish(input, &copy, State::Invalid, min);
        }
        if len > 1 {
            // The decimal point by character index (Qt's indexOf).
            let dec = chars.iter().position(|&c| is(c, dp));
            if let Some(dec) = dec {
                let mut chars = chars.clone();
                if dec + 1 < chars.len() && is(chars[dec + 1], dp) && *pos == dec + 1 {
                    // Typing the decimal point on the decimal point moves past it.
                    chars.remove(dec + 1);
                    copy = chars.iter().collect();
                }
                if chars.len() - dec > decimals + 1 {
                    return self.finish(input, &copy, State::Invalid, min);
                }
                let tail: String = chars[dec + 1..].iter().collect();
                for (i, c) in tail.char_indices() {
                    if crate::qchar::is_space(c)
                        || (!group.is_empty() && tail[i..].starts_with(group))
                    {
                        return self.finish(input, &copy, State::Invalid, min);
                    }
                }
            } else {
                let last = *chars.last().unwrap_or(&' ');
                let group_end = !group.is_empty() && copy.ends_with(group);
                let head: String = if group_end {
                    copy[..copy.len() - group.len()].to_string()
                } else {
                    chars[..len - 1].iter().collect()
                };
                let second_last = head.chars().last().unwrap_or('\0');
                let group_is_space = group.chars().count() == 1
                    && group.chars().next().is_some_and(crate::qchar::is_space);
                let doubled = (group_end || crate::qchar::is_space(last))
                    && ((!group.is_empty() && head.ends_with(group))
                        || crate::qchar::is_space(second_last));
                let stray_space = crate::qchar::is_space(last)
                    && (!group_is_space || crate::qchar::is_space(second_last));
                if doubled || stray_space {
                    return self.finish(input, &copy, State::Invalid, min);
                }
            }
        }
        let mut num = locale.to_double(&copy);
        if num.is_none() {
            let printable = group
                .chars()
                .next()
                .is_some_and(|g| !g.is_control() && g != '\u{0}');
            if printable {
                if max < 1000.0 && min > -1000.0 && !group.is_empty() && copy.contains(group) {
                    return self.finish(input, &copy, State::Invalid, min);
                }
                if !group.is_empty() {
                    let cs: Vec<char> = copy.chars().collect();
                    let g: Vec<char> = group.chars().collect();
                    let mut i = 0;
                    while i + 1 < cs.len() {
                        if cs[i..].starts_with(&g) {
                            if cs[i + g.len()..].starts_with(&g) {
                                return self.finish(input, &copy, State::Invalid, min);
                            }
                            i += g.len();
                        } else {
                            i += 1;
                        }
                    }
                }
                let copy2 = if group.is_empty() {
                    copy.clone()
                } else {
                    copy.replace(group, "")
                };
                num = locale.to_double(&copy2);
                if num.is_none() {
                    return self.finish(input, &copy, State::Invalid, min);
                }
            }
        }
        let (state, value) = match num {
            None => (State::Invalid, min),
            Some(n) if n >= min && n <= max => (State::Acceptable, n),
            Some(n) if max == min => (State::Invalid, n),
            Some(n) if (n >= 0.0 && n > max) || (n < 0.0 && n < min) => (State::Invalid, n),
            // NaN lands here, as in Qt.
            Some(n) => (State::Intermediate, n),
        };
        self.finish(input, &copy, state, value)
    }

    /// `fixup`: group separators out (`QDoubleSpinBox` always,
    /// `QSpinBox` when they are not shown, which the client never does).
    pub fn fixup(&self, locale: &NumberLocale, input: &mut String) {
        let g = locale.group_separator();
        if !g.is_empty() {
            *input = input.replace(g, "");
        }
    }

    /// `bound` without wrapping.
    pub fn bound(&self, value: f64) -> f64 {
        if value < self.min {
            self.min
        } else if value > self.max {
            self.max
        } else {
            value
        }
    }

    /// `stepEnabled`: (up, down).
    pub fn step_enabled(&self, value: f64) -> (bool, bool) {
        (value < self.max, value > self.min)
    }
}

/// One spin box's editing state: the value and the text of its line edit,
/// as `QAbstractSpinBoxPrivate` keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct SpinEdit {
    /// `value()`.
    pub value: f64,
    /// The line edit's text.
    pub text: String,
    /// The cursor in the text, in characters.
    pub cursor: usize,
    /// `pendingEmit`: typed text that has not become the value yet.
    pub pending: bool,
    /// `QWidgetLineControl::m_validInput`: whether the text was not
    /// `Invalid` the last time it changed. The line edit undoes an invalid
    /// change only from a valid text: when the box's own text is invalid
    /// (a negative number in `ar_EG`, whose minus sign Qt cannot read
    /// back), anything can be typed until the text is valid again.
    pub valid_input: bool,
    /// The wheel's angle not yet turned into a step (`wheelDeltaRemainder`;
    /// it outlives the focus, so keep it with the widget).
    pub wheel_remainder: i32,
}

impl SpinEdit {
    /// A box set to `value` by `setValue` (bounded, and rounded for a double
    /// box).
    pub fn new(config: &SpinConfig, locale: &NumberLocale, value: f64) -> Self {
        Self::showing(config, locale, config.bound(config.round(value)))
    }

    /// A box that holds `value` as it is (a value a step made need not be
    /// on the decimals: 0.1 - 0.01 is 0.09000000000000001 in Qt too).
    pub fn showing(config: &SpinConfig, locale: &NumberLocale, value: f64) -> Self {
        let text = config.display_text(locale, value);
        let mut e = Self {
            value,
            cursor: text.chars().count(),
            text,
            pending: false,
            valid_input: true,
            wheel_remainder: 0,
        };
        e.valid_input = e.validates(config, locale);
        e
    }

    fn validates(&self, config: &SpinConfig, locale: &NumberLocale) -> bool {
        let mut t = self.text.clone();
        let mut p = self.cursor;
        config.validate(locale, &mut t, &mut p).0 != State::Invalid
    }

    fn update_edit(&mut self, config: &SpinConfig, locale: &NumberLocale) {
        let text = config.display_text(locale, self.value);
        if text != self.text {
            self.text = text;
            self.valid_input = self.validates(config, locale);
            let len = self.text.chars().count();
            if self.text == config.special {
                self.cursor = self.cursor.min(len);
            } else {
                let lo = config.prefix.chars().count();
                let hi = len.saturating_sub(config.suffix.chars().count());
                self.cursor = self.cursor.clamp(lo, hi.max(lo));
            }
        }
    }

    /// The line edit's text changed to `new_text` with the cursor at
    /// `cursor` (a key typed, a paste, a delete). Returns false when Qt's
    /// line edit refuses the change (the validator says `Invalid`): the text
    /// and cursor stay as they were. Otherwise the text may come back
    /// changed (prefix or suffix put back), and with keyboard tracking an
    /// acceptable text becomes the value at once.
    pub fn edited(
        &mut self,
        config: &SpinConfig,
        locale: &NumberLocale,
        new_text: &str,
        cursor: usize,
    ) -> bool {
        let mut text = new_text.to_string();
        let mut pos = cursor;
        let (state, _) = config.validate(locale, &mut text, &mut pos);
        let was_valid = self.valid_input;
        if state == State::Invalid {
            if was_valid {
                return false;
            }
            // From an invalid text the change stands, as typed.
            text = new_text.to_string();
            pos = cursor;
        }
        self.valid_input = state != State::Invalid;
        // QWidgetLineControl::finishChange takes the validator's text.
        let changed = text != new_text;
        self.text = text;
        self.cursor = if changed {
            pos.min(self.text.chars().count())
        } else {
            cursor
        };
        // _q_editorTextChanged with keyboard tracking.
        let mut tmp = self.text.clone();
        let mut p = self.cursor;
        let (state, value) = config.validate(locale, &mut tmp, &mut p);
        if state == State::Acceptable {
            self.value = config.bound(value);
            if tmp != self.text {
                self.update_edit(config, locale);
            }
            self.pending = false;
        } else {
            self.pending = true;
        }
        true
    }

    /// `QAbstractSpinBoxPrivate::interpret`: Enter, or the focus leaving.
    /// An unacceptable text goes back to the value it had
    /// (`CorrectToPreviousValue`).
    pub fn interpret(&mut self, config: &SpinConfig, locale: &NumberLocale) {
        let mut tmp = self.text.clone();
        let mut pos = self.cursor;
        let mut v = None;
        let (state, value) = config.validate(locale, &mut tmp, &mut pos);
        let mut do_interpret = true;
        let mut chosen = value;
        if state != State::Acceptable {
            let copy = tmp.clone();
            config.fixup(locale, &mut tmp);
            let (state2, value2) = config.validate(locale, &mut tmp, &mut pos);
            do_interpret = tmp != copy && state2 == State::Acceptable;
            if do_interpret {
                chosen = value2;
            } else {
                v = Some(self.value);
            }
        }
        if do_interpret {
            v = Some(chosen);
        }
        self.value = config.bound(v.unwrap_or(self.value));
        self.pending = false;
        self.update_edit(config, locale);
    }

    /// Enter: interpret, and the text is selected (the caller selects it).
    pub fn enter(&mut self, config: &SpinConfig, locale: &NumberLocale) {
        self.interpret(config, locale);
    }

    /// The focus leaves: interpret a pending text, show the value.
    pub fn focus_out(&mut self, config: &SpinConfig, locale: &NumberLocale) {
        if self.pending {
            self.interpret(config, locale);
        }
        self.update_edit(config, locale);
    }

    /// `QAbstractSpinBox::stepBy`: a pending text that is not acceptable is
    /// put back to the value and no step is taken; else the value moves by
    /// `steps` single steps, kept in range. Returns true: Qt selects the
    /// number after every `stepBy`, stepped or not.
    pub fn step_by(&mut self, config: &SpinConfig, locale: &NumberLocale, steps: i32) -> bool {
        let mut dont_step = false;
        if self.pending {
            let mut tmp = self.text.clone();
            let mut pos = self.cursor;
            dont_step = config.validate(locale, &mut tmp, &mut pos).0 != State::Acceptable;
            self.interpret(config, locale);
        }
        if dont_step {
            return true;
        }
        let next = config.bound(self.value + config.step * f64::from(steps));
        self.value = match config.decimals {
            // int arithmetic in QVariant
            None => next.trunc(),
            Some(_) => next,
        };
        self.update_edit(config, locale);
        true
    }

    /// Up/Down (`steps` ±1) or Page Up/Down (±10) from `keyPressEvent`:
    /// nothing when that way is at its end; Ctrl with Up/Down is ten steps.
    pub fn key_step(
        &mut self,
        config: &SpinConfig,
        locale: &NumberLocale,
        steps: i32,
        ctrl: bool,
    ) -> bool {
        let (up_ok, down_ok) = config.step_enabled(self.value);
        if !(if steps > 0 { up_ok } else { down_ok }) {
            return false;
        }
        let steps = if ctrl && steps.abs() == 1 {
            steps * 10
        } else {
            steps
        };
        self.step_by(config, locale, steps)
    }

    /// `wheelEvent`: `angle` in eighths of a degree (120 a notch); Ctrl
    /// steps ten times.
    pub fn wheel(
        &mut self,
        config: &SpinConfig,
        locale: &NumberLocale,
        angle: i32,
        ctrl: bool,
    ) -> bool {
        self.wheel_remainder += angle;
        let steps = self.wheel_remainder / 120;
        self.wheel_remainder -= steps * 120;
        let (up_ok, down_ok) = config.step_enabled(self.value);
        if if steps > 0 { up_ok } else { down_ok } {
            return self.step_by(config, locale, if ctrl { steps * 10 } else { steps });
        }
        false
    }

    /// The value was set from outside (`setValue`): rounded, bounded, shown.
    pub fn set_value(&mut self, config: &SpinConfig, locale: &NumberLocale, value: f64) {
        self.value = config.bound(config.round(value));
        self.pending = false;
        self.update_edit(config, locale);
    }

    /// The part `selectAll` selects: the number between prefix and suffix
    /// (all of the special value text), in characters.
    pub fn select_all_range(&self, config: &SpinConfig) -> (usize, usize) {
        let len = self.text.chars().count();
        if !config.special.is_empty() && self.text == config.special {
            return (0, len);
        }
        let lo = if self.text.starts_with(&config.prefix) {
            config.prefix.chars().count()
        } else {
            0
        };
        let hi = if self.text.ends_with(&config.suffix) {
            len.saturating_sub(config.suffix.chars().count())
        } else {
            len
        };
        (lo.min(hi), hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dutch_opacity_field_takes_a_comma_and_refuses_a_dot() {
        let nl = NumberLocale::named("nl_NL");
        let c = SpinConfig::double(0.0, 1.0, 2);
        let mut e = SpinEdit::new(&c, &nl, 0.5);
        assert_eq!(e.text, "0,50");
        assert!(e.edited(&c, &nl, "0,7", 3));
        assert_eq!(e.value, 0.7);
        assert!(!e.edited(&c, &nl, "0.", 2), "the dot is a group separator");
        e.focus_out(&c, &nl);
        assert_eq!(e.text, "0,70");
    }

    #[test]
    fn out_of_range_keys_are_refused() {
        let l = NumberLocale::c();
        let c = SpinConfig::int(0, 100);
        let mut e = SpinEdit::new(&c, &l, 5.0);
        assert!(e.edited(&c, &l, "14", 2));
        assert!(!e.edited(&c, &l, "142", 3));
        assert_eq!(e.value, 14.0);
    }
}
