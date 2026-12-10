//! Qt behaviour the settings dialogs depend on, where it reaches the database
//! or decides what is shown. Qt itself comes from `qtcompat`.

use std::collections::BTreeMap;

/// A colour as `QColor` holds it for the comparisons here: 8 bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Argb {
    /// Alpha.
    pub a: u8,
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Argb {
    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Argb { a: 255, r, g, b }
    }

    /// A colour with alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Argb { a, r, g, b }
    }

    /// `QColor::name(QColor::HexArgb)`: `#aarrggbb`, lower case.
    pub fn name_argb(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.a, self.r, self.g, self.b)
    }

    /// `QColor::name()`: `#rrggbb`, lower case.
    pub fn name_rgb(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// `QColor(const QString&)` for the `#` forms Qt accepts: `#RGB`, `#RRGGBB`,
/// `#AARRGGBB`, `#RRRGGGBBB` and `#RRRRGGGGBBBB`, rounded to 8 bits as Qt
/// does. `None` is an invalid colour, and so is anything not starting with `#`
/// (the only caller compares two values that both do).
pub fn parse_hex_color(text: &str) -> Option<Argb> {
    if !text.starts_with('#') {
        return None;
    }
    qtcompat::color::from_string(text).map(|c| Argb::rgba(c.r, c.g, c.b, c.a))
}

/// `sameSetting` in SettingsDialog.cpp: two stored values that mean the same.
/// Colours by colour, numbers by value, anything else by its trimmed text
/// ignoring case.
pub fn same_setting(a: &str, b: &str) -> bool {
    if a.starts_with('#') && b.starts_with('#') {
        // QColor == QColor: two invalid colours are equal too.
        return parse_hex_color(a) == parse_hex_color(b);
    }
    if let (Some(x), Some(y)) = (qtcompat::to_double(a), qtcompat::to_double(b)) {
        return (x - y).abs() < 1e-6;
    }
    qtcompat::compare_case_insensitive(qtcompat::string::trimmed(a), qtcompat::string::trimmed(b))
        == std::cmp::Ordering::Equal
}

/// `freshDefaults` in SettingsDialog.cpp: every
/// `INSERT INTO Configuration (Name, Value) VALUES('name', 'value')` in
/// Schema.sql. A later insert of the same name wins, as `QMap::insert` does.
pub fn schema_defaults(sql: &str) -> BTreeMap<String, String> {
    const PREFIX: &str = "INSERT INTO Configuration (Name, Value) VALUES('";
    let mut values = BTreeMap::new();
    let mut rest = sql;
    while let Some(at) = rest.find(PREFIX) {
        let after = &rest[at + PREFIX.len()..];
        // The regex is ([^']+)', '([^']*)'\) - anything else is not a match and
        // the search carries on from the next character.
        let parsed = (|| {
            let name_end = after.find('\'')?;
            if name_end == 0 {
                return None;
            }
            let name = &after[..name_end];
            let tail = after[name_end..].strip_prefix("', '")?;
            let value_end = tail.find('\'')?;
            let value = &tail[..value_end];
            tail[value_end..].strip_prefix("')")?;
            Some((name.to_string(), value.to_string()))
        })();
        if let Some((name, value)) = parsed {
            values.insert(name, value);
        }
        rest = &rest[at + 1..];
    }
    values
}

/// `QColor::fromHslF(h, s, l)` converted to RGB, 8 bits a channel, with Qt's
/// own arithmetic (`qtcompat::color::from_hsl_f`). A negative hue is
/// achromatic, as Qt's -1.
pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> Argb {
    let c = qtcompat::color::from_hsl_f(if h < 0.0 { -1.0 } else { h }, s, l);
    Argb::rgba(c.r, c.g, c.b, c.a)
}

/// The offset text in the Clock time zone combos: `GMT+1`, `GMT-3:30`, `GMT+0`.
pub fn gmt_offset_text(offset_seconds: i32) -> String {
    let sign = if offset_seconds >= 0 { "+" } else { "-" };
    let abs = offset_seconds.abs();
    let h = abs / 3600;
    let m = (abs % 3600) / 60;
    if m > 0 {
        format!("GMT{sign}{h}:{m:02}")
    } else {
        format!("GMT{sign}{h}")
    }
}

/// `QString::simplified()`: whitespace runs to one space, trimmed.
pub fn simplified(text: &str) -> String {
    text.split(qtcompat::qchar::is_space)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `QString::number(double)`: `%g` with six significant digits.
pub fn number(value: f64) -> String {
    qtcompat::fmt_g(value)
}

/// `QString::contains(needle, Qt::CaseInsensitive)`.
pub fn contains_ci(haystack: &str, needle: &str) -> bool {
    qtcompat::string::contains_case_insensitive(haystack, needle)
}

/// `QStringList::contains(text, Qt::CaseInsensitive)`.
pub fn list_contains_ci(list: &[String], text: &str) -> bool {
    list.iter()
        .any(|item| qtcompat::compare_case_insensitive(item, text) == std::cmp::Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colours_parse_as_qcolor_does() {
        assert_eq!(parse_hex_color("#c89600"), Some(Argb::rgb(200, 150, 0)));
        assert_eq!(parse_hex_color("#ffc89600"), Some(Argb::rgb(200, 150, 0)));
        assert_eq!(
            parse_hex_color("#dce6c828"),
            Some(Argb::rgba(230, 200, 40, 220))
        );
        assert_eq!(parse_hex_color("#fff"), Some(Argb::rgb(255, 255, 255)));
        assert_eq!(parse_hex_color("#12"), None);
        assert_eq!(parse_hex_color("#gg0000"), None);
    }

    // difference: panel-settings/colour-pickers-egui-s-not-qcolordialog
    #[test]
    fn hex_argb_names_match_qt() {
        assert_eq!(Argb::rgb(200, 150, 0).name_argb(), "#ffc89600");
        assert_eq!(Argb::rgba(0, 0, 0, 0).name_argb(), "#00000000");
        assert_eq!(Argb::rgba(100, 60, 160, 40).name_argb(), "#28643ca0");
    }

    #[test]
    fn same_setting_compares_colours_numbers_and_text() {
        assert!(same_setting("#c89600", "#FFC89600"));
        assert!(!same_setting("#c89600", "#80c89600"));
        assert!(same_setting("137.5", "137.500"));
        assert!(same_setting("-23", "-23.0"));
        assert!(!same_setting("30", "31"));
        assert!(same_setting(" True", "true"));
        assert!(!same_setting("grow", "fit"));
        assert!(same_setting("", ""));
        // Two invalid colours are the same colour to QColor.
        assert!(same_setting("#xyz", "#nope"));
    }

    #[test]
    fn schema_defaults_reads_configuration_inserts() {
        let sql = "CREATE TABLE Configuration (Id INTEGER);\n\
            INSERT INTO Configuration (Name, Value) VALUES('Theme', 'Curve');\n\
            INSERT INTO Configuration (Name, Value) VALUES('FontSize', '12');\n\
            INSERT INTO Configuration (Name, Value) VALUES('Empty', '');\n\
            INSERT INTO Configuration (Name, Value) VALUES('', 'skipped');\n\
            INSERT INTO Device (Name) VALUES('x');\n\
            INSERT INTO Configuration (Name, Value) VALUES('Theme', 'Flat');";
        let values = schema_defaults(sql);
        assert_eq!(values.get("Theme").map(String::as_str), Some("Flat"));
        assert_eq!(values.get("FontSize").map(String::as_str), Some("12"));
        assert_eq!(values.get("Empty").map(String::as_str), Some(""));
        assert_eq!(values.len(), 3);
    }

    #[test]
    fn channel_preview_colours_follow_hsl() {
        assert_eq!(hsl_to_rgb(0.0, 1.0, 0.5), Argb::rgb(255, 0, 0));
        assert_eq!(hsl_to_rgb(120.0 / 360.0, 1.0, 0.5), Argb::rgb(0, 255, 0));
        assert_eq!(hsl_to_rgb(0.5, 0.0, 0.3), Argb::rgb(77, 77, 77));
    }

    #[test]
    fn gmt_offsets_are_written_like_the_clock_combo() {
        assert_eq!(gmt_offset_text(3600), "GMT+1");
        assert_eq!(gmt_offset_text(0), "GMT+0");
        assert_eq!(gmt_offset_text(-12600), "GMT-3:30");
        assert_eq!(gmt_offset_text(20700), "GMT+5:45");
    }
}
