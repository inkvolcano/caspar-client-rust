//! The locale number fields show and read numbers in (item 277).
//!
//! The C++ client never sets a locale, so every QSpinBox and QDoubleSpinBox
//! follows Qt's system locale: under `nl_NL` an opacity shows `0,500` and
//! takes `0,5`, while the rundown file, the database and AMCP keep `0.5`
//! (they write through `QString::number`, which is always the C locale).
//! Qt reads the system locale from `LC_ALL`, `LC_NUMERIC` and `LANG` on Linux,
//! and from the user's region settings on Windows and macOS.
//!
//! Here Linux reads the same variables; Windows and macOS take the region's
//! locale name (sys-locale) and its separators from Qt's own table
//! (qtcompat::locale). Separators the user changed by hand in the region
//! settings are not followed (crates/caspar-ui/DIFFERENCES.md,
//! ui/number-locale-custom-separators).
//!
//! `CASPAR_NUMBER_LOCALE` (a locale name such as `de_DE`, or `C`) overrides
//! the system for tests and screenshots.

use qtcompat::locale::NumberLocale;

/// The locale Qt's spin boxes would use on this computer.
pub fn system() -> NumberLocale {
    from(|name| std::env::var(name).ok(), platform_locale())
}

/// The rules of [`system`], with the environment and the platform's locale
/// name passed in.
pub fn from(var: impl Fn(&str) -> Option<String>, platform: Option<String>) -> NumberLocale {
    if let Some(name) = var("CASPAR_NUMBER_LOCALE").filter(|n| !n.is_empty()) {
        return NumberLocale::named(&name);
    }
    match platform {
        Some(name) => NumberLocale::named(&name),
        None => NumberLocale::from_environment(var),
    }
}

/// The region's locale name where Qt asks the OS rather than the
/// environment (Windows and macOS).
#[cfg(any(target_os = "macos", not(unix)))]
fn platform_locale() -> Option<String> {
    sys_locale::get_locale()
}

#[cfg(not(any(target_os = "macos", not(unix))))]
fn platform_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn linux_reads_the_variables_qt_reads() {
        let l = from(env(&[("LANG", "nl_NL.UTF-8")]), None);
        assert_eq!((l.decimal_point(), l.group_separator()), (",", "."));
        let l = from(
            env(&[("LANG", "nl_NL.UTF-8"), ("LC_NUMERIC", "en_US.UTF-8")]),
            None,
        );
        assert_eq!(l.decimal_point(), ".");
        let l = from(
            env(&[("LC_NUMERIC", "en_US.UTF-8"), ("LC_ALL", "de_DE.UTF-8")]),
            None,
        );
        assert_eq!(l.decimal_point(), ",");
        assert_eq!(from(env(&[]), None).decimal_point(), ".");
    }

    #[test]
    fn the_region_name_wins_on_windows_and_macos() {
        let l = from(env(&[("LANG", "en_US.UTF-8")]), Some("fr-FR".into()));
        assert_eq!((l.decimal_point(), l.group_separator()), (",", "\u{202f}"));
    }

    #[test]
    fn the_override_wins() {
        let l = from(
            env(&[("CASPAR_NUMBER_LOCALE", "de_CH")]),
            Some("nl-NL".into()),
        );
        assert_eq!((l.decimal_point(), l.group_separator()), (".", "’"));
    }
}
