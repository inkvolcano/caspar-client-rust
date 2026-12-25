//! QSettings on macOS: CFPreferences, as `QMacSettingsPrivate` uses them.
//!
//! `QSettings("CasparCG", "TemplatePush")` is the preferences domain
//! `com.casparcg.TemplatePush`, kept by the system in
//! `~/Library/Preferences/com.casparcg.TemplatePush.plist`, with
//! `com.casparcg` (the organisation's suite) as a fallback for reading, then
//! the preferences every application shares (`NSGlobalDomain`), then the same
//! three for every user of the Mac. Qt lists those shared keys too.
//!
//! Keys have `/` and `.` swapped (and `.` in a key becomes a middle dot).
//! Values become property-list types: a byte array is `<data>`, a string is a
//! `<string>`, numbers and booleans are themselves.
//!
//! The mapping is plain functions over `plist::Value`, so a preferences file
//! copied off a Mac can be read anywhere ([`PlistFileSettings`]). On macOS the
//! live domain is read and written through CFPreferences
//! (`PreferencesSettings`), never by editing the file under `cfprefsd`.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use crate::store::{Backend, Status};
use crate::value::{string_to_variant, variant_to_string, Value};

/// `rotateSlashesDotsAndMiddots(key, shift)`.
fn rotate(key: &str, shift: usize) -> String {
    const KNIGHTS: [char; 3] = ['/', '.', '\u{b7}'];
    key.chars()
        .map(|c| match KNIGHTS.iter().position(|&k| k == c) {
            Some(j) => KNIGHTS[(j + shift) % 3],
            None => c,
        })
        .collect()
}

/// `macKey`: a QSettings key as stored in the preferences.
pub fn mac_key(key: &str) -> String {
    rotate(key, 1)
}

/// `qtKey`: a preferences key as QSettings shows it.
pub fn qt_key(key: &str) -> String {
    rotate(key, 2)
}

/// `comify`: an organisation name as a reversed domain's source.
fn comify(organization: &str) -> String {
    let chars: Vec<char> = organization.chars().collect();
    for i in (0..chars.len()).rev() {
        let ch = chars[i];
        if matches!(ch, '.' | '\u{3002}' | '\u{ff0e}' | '\u{ff61}') {
            let suffix: String = chars[i + 1..].iter().collect::<String>().to_lowercase();
            const TLDS: [&str; 13] = [
                "com", "org", "net", "edu", "gov", "mil", "biz", "info", "name", "pro", "aero",
                "coop", "museum",
            ];
            if suffix.chars().count() == 2 || TLDS.contains(&suffix.as_str()) {
                return organization.replace('/', " ");
            }
            break;
        }
        if !ch.is_ascii_alphabetic() {
            break;
        }
    }
    let mut domain = String::new();
    for ch in organization.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            domain.push(ch);
        } else if ch.is_ascii_uppercase() {
            domain.push(ch.to_ascii_lowercase());
        } else {
            domain.push(' ');
        }
    }
    let mut domain = domain.split_whitespace().collect::<Vec<_>>().join("-");
    if !domain.is_empty() {
        domain.push_str(".com");
    }
    domain
}

/// The preferences domains for `QSettings(organization, application)`:
/// (application id, organisation suite id). Without an application there is
/// only the suite.
pub fn domains(organization: &str, application: &str) -> (Option<String>, String) {
    let mut domain = comify(organization);
    if domain.is_empty() {
        // Qt falls back to the main bundle's identifier, then this.
        domain = "unknown-organization.trolltech.com".to_string();
    }
    let parts: Vec<&str> = domain.split('.').collect();
    let mut package = parts.iter().rev().cloned().collect::<Vec<_>>().join(".");
    package = package.to_lowercase();
    if parts.len() == 1 {
        package = format!("com.{package}");
    }
    let suite = package.clone();
    let app = (!application.is_empty()).then(|| format!("{package}.{application}"));
    (app, suite)
}

/// `QMacSettingsPrivate::fileName()` for the user scope.
pub fn preferences_path(home: &str, organization: &str, application: &str) -> PathBuf {
    let (app, suite) = domains(organization, application);
    PathBuf::from(format!(
        "{home}/Library/Preferences/{}.plist",
        app.unwrap_or(suite)
    ))
}

/// `macValue`.
pub fn to_plist(value: &Value) -> plist::Value {
    match value {
        Value::ByteArray(b) => plist::Value::Data(b.clone()),
        Value::StringList(l) => plist::Value::Array(
            l.iter()
                .map(|s| to_plist(&Value::String(s.clone())))
                .collect(),
        ),
        Value::List(l) => plist::Value::Array(l.iter().map(to_plist).collect()),
        Value::Map(m) => {
            let mut dict = plist::Dictionary::new();
            for (k, v) in m {
                dict.insert(k.clone(), to_plist(v));
            }
            plist::Value::Dictionary(dict)
        }
        Value::Bool(b) => plist::Value::Boolean(*b),
        Value::Int(i) => plist::Value::Integer((*i as i64).into()),
        // Qt converts with toInt(): an unsigned value above i32::MAX wraps.
        Value::UInt(i) => plist::Value::Integer((*i as i32 as i64).into()),
        Value::Double(d) => plist::Value::Real(*d),
        Value::LongLong(i) => plist::Value::Integer((*i).into()),
        Value::ULongLong(i) => plist::Value::Integer((*i as i64).into()),
        other => {
            let s = variant_to_string(other);
            if s.contains('\0') {
                plist::Value::Data(s.into_bytes())
            } else {
                plist::Value::String(s)
            }
        }
    }
}

/// `qtValue`.
pub fn from_plist(value: &plist::Value) -> Value {
    match value {
        plist::Value::String(s) => string_to_variant(s),
        plist::Value::Real(d) => Value::Double(*d),
        // Qt asks for an `int` only where CFNumber reports
        // `kCFNumberIntType`, and CFNumber reports the sized type it stored
        // (`kCFNumberSInt32Type`), never that one: every whole number read
        // from the preferences is a `qlonglong`, also one set as an `int`.
        plist::Value::Integer(i) => Value::LongLong(
            i.as_signed()
                .unwrap_or_else(|| i.as_unsigned().unwrap_or(0) as i64),
        ),
        plist::Value::Array(items) => {
            let list: Vec<Value> = items.iter().map(from_plist).collect();
            if list.iter().all(|v| matches!(v, Value::String(_))) {
                Value::StringList(
                    list.into_iter()
                        .map(|v| match v {
                            Value::String(s) => s,
                            _ => unreachable!(),
                        })
                        .collect(),
                )
            } else {
                Value::List(list)
            }
        }
        plist::Value::Boolean(b) => Value::Bool(*b),
        plist::Value::Data(bytes) => {
            if !bytes.starts_with(b"@") {
                return Value::ByteArray(bytes.clone());
            }
            let s = String::from_utf8_lossy(bytes).into_owned();
            let v = string_to_variant(&s);
            if v == Value::String(s) {
                Value::ByteArray(bytes.clone())
            } else {
                v
            }
        }
        plist::Value::Dictionary(dict) => Value::Map(
            dict.iter()
                .map(|(k, v)| {
                    // An array inside a dictionary stays a QVariantList, also
                    // one of nothing but strings.
                    let v = match v {
                        plist::Value::Array(items) => {
                            Value::List(items.iter().map(from_plist).collect())
                        }
                        v => from_plist(v),
                    };
                    (k.clone(), v)
                })
                .collect::<BTreeMap<_, _>>(),
        ),
        // QDateTime::fromCFDate; this crate has no date type, so the ISO 8601
        // text stands in.
        plist::Value::Date(d) => Value::String(date_text(d)),
        _ => Value::Invalid,
    }
}

/// A plist date as ISO 8601 text. `plist::Date::to_xml_format` panics on a
/// year outside 0 to 9999, which a binary plist can hold; such a date is
/// written here with a signed year of five digits or more (ISO 8601's
/// expanded form), to the second.
fn date_text(date: &plist::Date) -> String {
    // 0000-01-01T00:00:00Z and 10000-01-01T00:00:00Z.
    const FIRST: i128 = -62_167_219_200;
    const PAST_LAST: i128 = 253_402_300_800;
    let time = std::time::SystemTime::from(*date);
    let seconds = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i128,
        Err(before) => {
            let before = before.duration();
            -(before.as_secs() as i128) - i128::from(before.subsec_nanos() > 0)
        }
    };
    if (FIRST..PAST_LAST).contains(&seconds) {
        return date.to_xml_format();
    }
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i128::from(month <= 2);
    format!(
        "{}{:05}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        if year < 0 { '-' } else { '+' },
        year.abs(),
        second_of_day / 3600,
        second_of_day / 60 % 60,
        second_of_day % 60
    )
}

/// A preferences property list read from (and written to) a file. Use it for
/// a `.plist` copied from a Mac; on a Mac itself use [`crate::Settings::native`].
pub struct PlistFileSettings {
    path: PathBuf,
    /// Keys as QSettings shows them.
    values: BTreeMap<crate::ini::Key, Value>,
    dirty: bool,
    status: Status,
}

impl PlistFileSettings {
    /// Opens the property list at `path`, reading it if it exists.
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let mut status = Status::NoError;
        let mut values = BTreeMap::new();
        if path.exists() {
            match plist::Value::from_file(&path) {
                Ok(plist::Value::Dictionary(dict)) => {
                    for (k, v) in dict.iter() {
                        values.insert(crate::ini::Key(qt_key(k)), from_plist(v));
                    }
                }
                Ok(_) | Err(_) => status = Status::FormatError,
            }
        }
        Ok(PlistFileSettings {
            path,
            values,
            dirty: false,
            status,
        })
    }

    /// The property list as it would be stored.
    pub fn to_plist(&self) -> plist::Value {
        let mut dict = plist::Dictionary::new();
        for (k, v) in &self.values {
            dict.insert(mac_key(&k.0), to_plist(v));
        }
        plist::Value::Dictionary(dict)
    }
}

impl Backend for PlistFileSettings {
    fn all_keys(&self) -> Vec<String> {
        self.values.keys().map(|k| k.0.clone()).collect()
    }

    fn get(&self, key: &str) -> Option<Value> {
        self.values.get(&crate::ini::Key(key.to_string())).cloned()
    }

    fn set(&mut self, key: &str, value: Value) {
        self.values.insert(crate::ini::Key(key.to_string()), value);
        self.dirty = true;
    }

    fn remove(&mut self, key: &str) {
        let prefix = format!("{key}/");
        self.values
            .retain(|k, _| k.0 != key && !k.0.starts_with(&prefix));
        self.dirty = true;
    }

    fn sync(&mut self) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        self.to_plist()
            .to_file_binary(&self.path)
            .map_err(io::Error::other)?;
        self.dirty = false;
        Ok(())
    }

    fn status(&self) -> Status {
        self.status
    }

    fn location(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

#[cfg(target_os = "macos")]
pub use native::PreferencesSettings;

#[cfg(target_os = "macos")]
mod native {
    //! CFPreferences, reached through property-list bytes so the value mapping
    //! above is the only one.

    use std::io;

    use std::ffi::c_void;

    use core_foundation::array::CFArray;
    use core_foundation::base::TCFType;
    use core_foundation::data::CFData;
    use core_foundation::propertylist::{create_data, create_with_data, CFPropertyList};
    use core_foundation::string::CFString;
    use core_foundation_sys::preferences::{
        kCFPreferencesAnyApplication, kCFPreferencesAnyHost, kCFPreferencesAnyUser,
        kCFPreferencesCurrentHost, kCFPreferencesCurrentUser, CFPreferencesCopyKeyList,
        CFPreferencesCopyValue, CFPreferencesSetValue, CFPreferencesSynchronize,
    };
    use core_foundation_sys::propertylist::kCFPropertyListBinaryFormat_v1_0;
    use core_foundation_sys::string::CFStringRef;

    use super::{domains, from_plist, mac_key, qt_key, to_plist};
    use crate::store::{Backend, Status};
    use crate::value::Value;

    /// The live preferences for `QSettings(organization, application)`.
    pub struct PreferencesSettings {
        /// Application id, then the organisation's suite, then `None` for the
        /// preferences every application shares: the search order.
        ids: Vec<Option<CFString>>,
        /// `ids[0]`, the domain that is written, as text.
        name: String,
        status: Status,
    }

    /// One place Qt looks for a key.
    struct Domain {
        application: CFStringRef,
        user: CFStringRef,
        host: CFStringRef,
    }

    impl PreferencesSettings {
        /// Opens the domains `QSettings(organization, application)` reads.
        pub fn open(organization: &str, application: &str) -> Self {
            let (app, suite) = domains(organization, application);
            let mut names = Vec::new();
            names.extend(app);
            names.push(suite);
            let name = names[0].clone();
            let mut ids: Vec<_> = names.iter().map(|n| Some(CFString::new(n))).collect();
            ids.push(None);
            let mut settings = PreferencesSettings {
                ids,
                name,
                status: Status::NoError,
            };
            // The constructor syncs, so what others saved since is seen.
            let _ = settings.sync();
            settings
        }

        /// `QMacSettingsPrivate::domains` with each of its hosts: the current
        /// user's, then every user's. The first two are the written domain.
        fn domains(&self) -> Vec<Domain> {
            let mut all = Vec::new();
            // SAFETY: constants of the framework, valid for the process's life.
            let (users, hosts, any_application) = unsafe {
                (
                    [kCFPreferencesCurrentUser, kCFPreferencesAnyUser],
                    [kCFPreferencesCurrentHost, kCFPreferencesAnyHost],
                    kCFPreferencesAnyApplication,
                )
            };
            for user in users {
                for id in &self.ids {
                    let application = match id {
                        Some(id) => id.as_concrete_TypeRef(),
                        None => any_application,
                    };
                    for host in hosts {
                        all.push(Domain {
                            application,
                            user,
                            host,
                        });
                    }
                }
            }
            all
        }

        fn copy(domain: &Domain, key: &CFString) -> Option<Value> {
            // SAFETY: the key and the domain's application id (kept alive by
            // `self.ids`) are live CFStrings for the whole call; the user and
            // host constants are the framework's own.
            let raw = unsafe {
                CFPreferencesCopyValue(
                    key.as_concrete_TypeRef(),
                    domain.application,
                    domain.user,
                    domain.host,
                )
            };
            if raw.is_null() {
                return None;
            }
            // SAFETY: a non-null property list from a Copy function, so this
            // owns one reference, which the wrapper releases when dropped.
            let value = unsafe { CFPropertyList::wrap_under_create_rule(raw) };
            cf_to_plist(&value).map(|v| from_plist(&v))
        }

        /// `CFPreferencesSetValue` in the written domain; `None` removes.
        fn write(&self, key: &str, value: Option<&CFPropertyList>) {
            let id = self.ids[0].as_ref().expect("the written domain is named");
            let key = CFString::new(&mac_key(key));
            let value = value.map_or(std::ptr::null(), |v| v.as_concrete_TypeRef());
            // SAFETY: key, value (or null, which removes the key) and id are
            // live CF objects for the call; CFPreferences retains what it keeps.
            unsafe {
                CFPreferencesSetValue(
                    key.as_concrete_TypeRef(),
                    value,
                    id.as_concrete_TypeRef(),
                    kCFPreferencesCurrentUser,
                    kCFPreferencesAnyHost,
                );
            }
        }
    }

    fn cf_to_plist(value: &CFPropertyList) -> Option<plist::Value> {
        // Wrap the value in a one-entry array so a bare string or number is a
        // valid property list document. Binary, as XML cannot hold the control
        // characters a setting may contain.
        let array = CFArray::from_CFTypes(&[value.as_CFType()]);
        let data = create_data(
            array.as_concrete_TypeRef() as *const c_void,
            kCFPropertyListBinaryFormat_v1_0,
        )
        .ok()?;
        match plist::Value::from_reader(io::Cursor::new(data.bytes())).ok()? {
            plist::Value::Array(mut items) if items.len() == 1 => items.pop(),
            _ => None,
        }
    }

    fn plist_to_cf(value: &plist::Value) -> Option<CFPropertyList> {
        let mut bytes = Vec::new();
        plist::Value::Array(vec![value.clone()])
            .to_writer_binary(&mut bytes)
            .ok()?;
        let data = CFData::from_buffer(&bytes);
        let (raw, _) = create_with_data(data, 0).ok()?;
        // SAFETY: `create_with_data` returns a non-null property list from
        // CFPropertyListCreateWithData (a Create function), so this owns its
        // one reference and releases it on drop, whatever happens below.
        let list = unsafe { CFPropertyList::wrap_under_create_rule(raw) };
        // Checked rather than assumed: only an array is read as one.
        let array: CFArray = list.downcast_into()?;
        if array.len() != 1 {
            return None;
        }
        let item = *array.get(0)?;
        // SAFETY: an element of a property-list array is a property list; the
        // array keeps it alive here and the get rule takes a reference of our
        // own, so it outlives the array.
        Some(unsafe { CFPropertyList::wrap_under_get_rule(item) })
    }

    impl Backend for PreferencesSettings {
        fn all_keys(&self) -> Vec<String> {
            let mut keys = Vec::new();
            for domain in self.domains() {
                // SAFETY: the domain's application id is a live CFString (kept
                // alive by `self.ids`), the rest are the framework's constants.
                let raw = unsafe {
                    CFPreferencesCopyKeyList(domain.application, domain.user, domain.host)
                };
                if raw.is_null() {
                    continue;
                }
                // SAFETY: a non-null array from a Copy function (one reference
                // ours, released on drop) whose elements are CFStrings, as
                // CFPreferencesCopyKeyList documents.
                let array: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(raw) };
                for k in array.iter() {
                    keys.push(qt_key(&k.to_string()));
                }
            }
            keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
            keys.dedup();
            keys
        }

        fn get(&self, key: &str) -> Option<Value> {
            let key = CFString::new(&mac_key(key));
            self.domains()
                .iter()
                .find_map(|domain| Self::copy(domain, &key))
        }

        fn set(&mut self, key: &str, value: Value) {
            match plist_to_cf(&to_plist(&value)) {
                Some(cf) => self.write(key, Some(&cf)),
                None => self.status = Status::AccessError,
            }
        }

        fn remove(&mut self, key: &str) {
            let prefix = format!("{key}/");
            self.write(key, None);
            for k in self.all_keys() {
                if k.starts_with(&prefix) {
                    self.write(&k, None);
                }
            }
        }

        fn sync(&mut self) -> io::Result<()> {
            let mut written = true;
            for (i, domain) in self.domains().iter().enumerate() {
                // SAFETY: as in `all_keys`.
                let ok = unsafe {
                    CFPreferencesSynchronize(domain.application, domain.user, domain.host)
                };
                // Only the file that is written counts: (application, current
                // user, any host).
                if i == 1 {
                    written = ok != 0;
                }
            }
            if !written {
                self.status = Status::AccessError;
                return Err(io::Error::other("CFPreferencesSynchronize failed"));
            }
            Ok(())
        }

        fn status(&self) -> Status {
            self.status
        }

        fn location(&self) -> String {
            let home = crate::paths::home_path();
            format!("{home}/Library/Preferences/{}.plist", self.name)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Exercises the reference counting in `plist_to_cf`: every kind of
        /// value comes back the same after a round trip through
        /// CoreFoundation, and the array wrapper is dropped in between.
        #[test]
        fn every_value_kind_survives_core_foundation() {
            let mut dict = plist::Dictionary::new();
            dict.insert("a".into(), plist::Value::Integer(1.into()));
            let values = [
                plist::Value::String("Régie".into()),
                plist::Value::String(String::new()),
                plist::Value::Integer((-5).into()),
                plist::Value::Real(1.5),
                plist::Value::Boolean(true),
                plist::Value::Data(vec![0, 1, 255]),
                plist::Value::Array(vec![plist::Value::String("x".into())]),
                plist::Value::Array(vec![]),
                plist::Value::Dictionary(dict),
            ];
            for value in values {
                let cf = plist_to_cf(&value).expect("converts");
                // A second wrapper on the same object, dropped first: the
                // item must hold a reference of its own.
                let again = cf.clone();
                drop(again);
                assert_eq!(cf_to_plist(&cf), Some(value));
            }
        }
    }
}
