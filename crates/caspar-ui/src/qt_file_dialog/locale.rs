//! The two `QLocale::system()` strings the file list shows: the Size column
//! (`formattedDataSize`) and the Date Modified column (`toString(dateTime,
//! QLocale::ShortFormat)`), for the locales measured from Qt 6.4.2
//! (`tests` below hold Qt's own output). Other locales read as `C`, which is
//! what Qt shows in a `C.UTF-8` session.

/// The locale facts the two columns need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locale {
    /// Decimal separator.
    decimal: char,
    /// Thousands separator, if `formattedDataSize` groups the byte count.
    group: Option<char>,
    /// The word after a byte count below 1 KiB.
    bytes: &'static str,
    /// `KiB`, `MiB`, ... (`Kio` in French).
    units: [&'static str; 6],
    /// The short date-time pattern.
    pattern: DatePattern,
}

/// `QLocale::ShortFormat` date-time patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DatePattern {
    /// `d MMM yyyy HH:mm:ss`
    C,
    /// `M/d/yy h:mm AP`
    Us,
    /// `d/M/yy h:mm AP`
    Au,
    /// `dd/MM/yyyy HH:mm`
    Gb,
    /// `dd-MM-yyyy HH:mm`
    Nl,
    /// `dd.MM.yy HH:mm`
    De,
    /// `yyyy-MM-dd HH:mm`
    Iso,
}

const IEC: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

impl Locale {
    /// The `C` locale.
    pub const C: Locale = Locale {
        decimal: '.',
        group: None,
        bytes: "bytes",
        units: IEC,
        pattern: DatePattern::C,
    };

    /// The locale Qt takes from the environment, as `QSystemLocale` reads it:
    /// `LC_ALL`, then `LC_TIME`/`LC_NUMERIC`, then `LANG`.
    pub fn system() -> Locale {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let name = var("LC_ALL")
            .or_else(|| var("LC_TIME"))
            .or_else(|| var("LC_NUMERIC"))
            .or_else(|| var("LANG"))
            .unwrap_or_default();
        Locale::named(&name)
    }

    /// The locale for a POSIX locale name such as `nl_NL.UTF-8`.
    pub fn named(name: &str) -> Locale {
        let name = name.split(['.', '@']).next().unwrap_or("");
        let (language, territory) = name.split_once('_').unwrap_or((name, ""));
        let english = |pattern| Locale {
            decimal: '.',
            group: Some(','),
            bytes: "bytes",
            units: IEC,
            pattern,
        };
        match (language, territory) {
            ("en", "US") | ("en", "") => english(DatePattern::Us),
            ("en", "AU") => english(DatePattern::Au),
            ("en", _) => english(DatePattern::Gb),
            ("nl", _) => Locale {
                decimal: ',',
                group: Some('.'),
                bytes: "byte",
                units: IEC,
                pattern: DatePattern::Nl,
            },
            ("de", _) => Locale {
                decimal: ',',
                group: Some('.'),
                bytes: "Bytes",
                units: IEC,
                pattern: DatePattern::De,
            },
            ("fr", _) => Locale {
                decimal: ',',
                group: Some('\u{202f}'),
                bytes: "octets",
                units: ["Kio", "Mio", "Gio", "Tio", "Pio", "Eio"],
                pattern: DatePattern::Gb,
            },
            ("sv", _) => Locale {
                decimal: ',',
                group: Some('\u{a0}'),
                bytes: "byte",
                units: IEC,
                pattern: DatePattern::Iso,
            },
            _ => Locale::C,
        }
    }

    /// `QLocale::formattedDataSize(bytes)`: IEC units, two decimals.
    pub fn data_size(&self, bytes: u64) -> String {
        if bytes < 1024 {
            return format!("{} {}", self.group_digits(bytes), self.bytes);
        }
        // Qt: power = log2(bytes) / 10, value = bytes / 2^(10 * power).
        let power = ((63 - bytes.leading_zeros()) / 10).min(6) as usize;
        let value = bytes as f64 / (1u64 << (10 * power)) as f64;
        let text = format!("{value:.2}").replace('.', &self.decimal.to_string());
        format!("{text} {}", self.units[power - 1])
    }

    fn group_digits(&self, n: u64) -> String {
        let digits = n.to_string();
        let Some(group) = self.group else {
            return digits;
        };
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(group);
            }
            out.push(c);
        }
        out
    }

    /// `QLocale::toString(dateTime, QLocale::ShortFormat)` of a local time.
    pub fn short_date_time(&self, t: &chrono::NaiveDateTime) -> String {
        use chrono::{Datelike, Timelike};
        let (y, mo, d) = (t.year(), t.month(), t.day());
        let (h, mi, s) = (t.hour(), t.minute(), t.second());
        let ampm = || {
            let h12 = match h % 12 {
                0 => 12,
                h => h,
            };
            (h12, if h < 12 { "AM" } else { "PM" })
        };
        match self.pattern {
            DatePattern::C => {
                const MONTHS: [&str; 12] = [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ];
                format!("{d} {} {y} {h:02}:{mi:02}:{s:02}", MONTHS[mo as usize - 1])
            }
            DatePattern::Us => {
                let (h12, ap) = ampm();
                format!("{mo}/{d}/{:02} {h12}:{mi:02} {ap}", y % 100)
            }
            DatePattern::Au => {
                let (h12, ap) = ampm();
                format!("{d}/{mo}/{:02} {h12}:{mi:02} {ap}", y % 100)
            }
            DatePattern::Gb => format!("{d:02}/{mo:02}/{y} {h:02}:{mi:02}"),
            DatePattern::Nl => format!("{d:02}-{mo:02}-{y} {h:02}:{mi:02}"),
            DatePattern::De => format!("{d:02}.{mo:02}.{:02} {h:02}:{mi:02}", y % 100),
            DatePattern::Iso => format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Qt 6.4.2's own output (a QLocale probe): 3 Dec 2026 09:05:07, then
    /// formattedDataSize of each byte count below.
    const QT: &[(&str, &str, &str)] = &[
        ("C", "3 Dec 2026 09:05:07", "0 bytes ; 1 bytes ; 4 bytes ; 1023 bytes ; 1.00 KiB ; 8.41 KiB ; 1.00 MiB ; 1.43 MiB ; 114.98 GiB"),
        ("en_US", "12/3/26 9:05 AM", "0 bytes ; 1 bytes ; 4 bytes ; 1,023 bytes ; 1.00 KiB ; 8.41 KiB ; 1.00 MiB ; 1.43 MiB ; 114.98 GiB"),
        ("en_GB", "03/12/2026 09:05", "0 bytes ; 1 bytes ; 4 bytes ; 1,023 bytes ; 1.00 KiB ; 8.41 KiB ; 1.00 MiB ; 1.43 MiB ; 114.98 GiB"),
        ("nl_NL", "03-12-2026 09:05", "0 byte ; 1 byte ; 4 byte ; 1.023 byte ; 1,00 KiB ; 8,41 KiB ; 1,00 MiB ; 1,43 MiB ; 114,98 GiB"),
        ("de_DE", "03.12.26 09:05", "0 Bytes ; 1 Bytes ; 4 Bytes ; 1.023 Bytes ; 1,00 KiB ; 8,41 KiB ; 1,00 MiB ; 1,43 MiB ; 114,98 GiB"),
        ("fr_FR", "03/12/2026 09:05", "0 octets ; 1 octets ; 4 octets ; 1\u{202f}023 octets ; 1,00 Kio ; 8,41 Kio ; 1,00 Mio ; 1,43 Mio ; 114,98 Gio"),
        ("en_AU", "3/12/26 9:05 AM", "0 bytes ; 1 bytes ; 4 bytes ; 1,023 bytes ; 1.00 KiB ; 8.41 KiB ; 1.00 MiB ; 1.43 MiB ; 114.98 GiB"),
        ("sv_SE", "2026-12-03 09:05", "0 byte ; 1 byte ; 4 byte ; 1\u{a0}023 byte ; 1,00 KiB ; 8,41 KiB ; 1,00 MiB ; 1,43 MiB ; 114,98 GiB"),
    ];

    #[test]
    fn sizes_and_dates_are_qts() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 12, 3)
            .unwrap()
            .and_hms_opt(9, 5, 7)
            .unwrap();
        let sizes = [
            0,
            1,
            4,
            1023,
            1024,
            8612,
            1_048_576,
            1_500_000,
            123_456_789_012,
        ];
        for (name, date, size) in QT {
            let locale = Locale::named(&format!("{name}.UTF-8"));
            assert_eq!(locale.short_date_time(&t), *date, "{name}");
            let ours: Vec<String> = sizes.iter().map(|b| locale.data_size(*b)).collect();
            assert_eq!(ours.join(" ; "), *size, "{name}");
        }
    }

    #[test]
    fn c_utf8_and_posix_are_c() {
        assert_eq!(Locale::named("C.UTF-8"), Locale::C);
        assert_eq!(Locale::named("POSIX"), Locale::C);
        assert_eq!(Locale::named(""), Locale::C);
    }
}
