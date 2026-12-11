//! The locale number fields show and read numbers in (item 277).
//!
//! The C++ client never sets a locale, so every QSpinBox and QDoubleSpinBox
//! follows Qt's system locale: under `nl_NL` an opacity shows `0,500` and
//! takes `0,5`, while the rundown file, the database and AMCP keep `0.5`
//! (they write through `QString::number`, which is always the C locale).
//! Qt reads the system locale from `LC_ALL`, `LC_NUMERIC` and `LANG` on Linux,
//! and from the user's region settings on Windows and macOS.
//!
//! Here Linux reads the same variables. Windows and macOS ask the OS for the
//! region format, as Qt does, and not for the display language (which
//! sys-locale would give): `GetUserDefaultLocaleName` and
//! `GetLocaleInfoEx(LOCALE_SDECIMAL / LOCALE_STHOUSAND)` for the user default
//! locale (Qt's qlocale_win.cpp), and `NSLocale.currentLocale` with its
//! decimal and grouping separators (`CFLocaleCopyCurrent` in qlocale_mac.mm).
//! So separators the user set by hand are followed too. The minus sign and
//! digits come from Qt's table for the region's locale name
//! (crates/caspar-ui/DIFFERENCES.md, ui/number-locale-other-symbols-from-table).
//!
//! `CASPAR_NUMBER_LOCALE` (a locale name such as `de_DE`, or `C`) overrides
//! the system for tests and screenshots.

use qtcompat::locale::NumberLocale;

/// The locale Qt's spin boxes would use on this computer.
pub fn system() -> NumberLocale {
    from(|name| std::env::var(name).ok(), platform::region())
}

/// The OS's region format where Qt asks the OS rather than the environment
/// (Windows and macOS): its locale name and the separators it uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    /// The region format's locale name (`de-DE`, `en_DE`).
    pub name: String,
    /// The decimal separator the OS reports, if it reported one.
    pub decimal: Option<String>,
    /// The group separator the OS reports, if it reported one.
    pub group: Option<String>,
}

/// The rules of [`system`], with the environment and the OS's region format
/// passed in.
pub fn from(var: impl Fn(&str) -> Option<String>, platform: Option<Region>) -> NumberLocale {
    if let Some(name) = var("CASPAR_NUMBER_LOCALE").filter(|n| !n.is_empty()) {
        return NumberLocale::named(&name);
    }
    match platform {
        Some(region) => {
            // `en_US@rg=dezzzz` and the like: the part before the keywords.
            let name = region.name.split('@').next().unwrap_or_default();
            NumberLocale::named(name)
                .with_separators(region.decimal.as_deref(), region.group.as_deref())
        }
        None => NumberLocale::from_environment(var),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // kernel32 locale calls: see docs/unsafe.md
mod platform {
    use super::Region;

    const LOCALE_SDECIMAL: u32 = 0x0000_000E;
    const LOCALE_STHOUSAND: u32 = 0x0000_000F;
    /// LOCALE_NAME_MAX_LENGTH.
    const NAME_MAX: usize = 85;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
        fn GetLocaleInfoEx(locale: *const u16, lc_type: u32, data: *mut u16, len: i32) -> i32;
    }

    /// The text of a call that wrote `n` UTF-16 units including the NUL.
    fn text(buf: &[u16], n: i32) -> Option<String> {
        let n = usize::try_from(n).ok()?.min(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        let s = s.trim_end_matches('\0').to_string();
        Some(s)
    }

    fn info(lc_type: u32) -> Option<String> {
        let mut buf = [0u16; 16];
        // SAFETY: a null locale is LOCALE_NAME_USER_DEFAULT; `buf` holds
        // `buf.len()` units, the length passed, and the call writes no more.
        let n = unsafe {
            GetLocaleInfoEx(
                std::ptr::null(),
                lc_type,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        text(&buf, n)
    }

    /// The user default locale (the region format, not the display language).
    pub fn region() -> Option<Region> {
        let mut buf = [0u16; NAME_MAX];
        // SAFETY: `buf` holds LOCALE_NAME_MAX_LENGTH units, the length passed;
        // the call writes at most that many, NUL included.
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        let name = text(&buf, n).filter(|n| !n.is_empty())?;
        Some(Region {
            name,
            decimal: info(LOCALE_SDECIMAL),
            group: info(LOCALE_STHOUSAND),
        })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::Region;
    use objc2_foundation::NSLocale;

    /// `NSLocale.currentLocale` is `CFLocaleCopyCurrent`: the region format.
    pub fn region() -> Option<Region> {
        let locale = NSLocale::currentLocale();
        Some(Region {
            name: locale.localeIdentifier().to_string(),
            decimal: Some(locale.decimalSeparator().to_string()),
            group: Some(locale.groupingSeparator().to_string()),
        })
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    /// Linux and the other Unixes read the environment, as Qt does.
    pub fn region() -> Option<super::Region> {
        None
    }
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
    fn the_region_wins_on_windows_and_macos() {
        let region = |name: &str| Region {
            name: name.into(),
            ..Region::default()
        };
        let l = from(env(&[("LANG", "en_US.UTF-8")]), Some(region("fr-FR")));
        assert_eq!((l.decimal_point(), l.group_separator()), (",", "\u{202f}"));
        // macOS: English display language, German region format.
        let l = from(env(&[]), Some(region("en_US@rg=dezzzz")));
        assert_eq!(l.decimal_point(), ".");
        // The separators the OS reports win over the table's.
        let l = from(
            env(&[]),
            Some(Region {
                name: "en-US".into(),
                decimal: Some(",".into()),
                group: Some(".".into()),
            }),
        );
        assert_eq!((l.decimal_point(), l.group_separator()), (",", "."));
        assert_eq!(l.to_double("0,5"), Some(0.5));
        // An empty decimal separator is not taken.
        let l = from(
            env(&[]),
            Some(Region {
                name: "de-DE".into(),
                decimal: Some(String::new()),
                group: None,
            }),
        );
        assert_eq!((l.decimal_point(), l.group_separator()), (",", "."));
    }

    #[test]
    fn the_override_wins() {
        let l = from(
            env(&[("CASPAR_NUMBER_LOCALE", "de_CH")]),
            Some(Region {
                name: "nl-NL".into(),
                decimal: Some(",".into()),
                group: Some(".".into()),
            }),
        );
        assert_eq!((l.decimal_point(), l.group_separator()), (".", "’"));
    }
}
