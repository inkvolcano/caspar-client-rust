//! QSettings on Windows: the registry, as `QWinSettingsPrivate` uses it.
//!
//! `QSettings("CasparCG", "TemplatePush")` reads, in order,
//! `HKCU\Software\CasparCG\TemplatePush`, `HKCU\Software\CasparCG\OrganizationDefaults`,
//! `HKLM\Software\CasparCG\TemplatePush` and `HKLM\Software\CasparCG\OrganizationDefaults`,
//! and writes only the first.
//!
//! The encoding (which registry type each value becomes, and how a registry
//! value is read back) is plain functions here so it can be tested on any
//! platform; the registry access itself is Windows-only.

use crate::value::{
    string_list_to_variant_list, string_to_variant, variant_list_to_string_list, variant_to_string,
    Value,
};

/// Registry value types Qt reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegType {
    /// `REG_NONE`.
    None,
    /// `REG_SZ`.
    Sz,
    /// `REG_EXPAND_SZ`.
    ExpandSz,
    /// `REG_BINARY`.
    Binary,
    /// `REG_DWORD`.
    Dword,
    /// `REG_DWORD_BIG_ENDIAN`.
    DwordBigEndian,
    /// `REG_MULTI_SZ`.
    MultiSz,
    /// `REG_QWORD`.
    Qword,
    /// A type Qt does not read ("Unknown data type in Windows registry").
    Other(u32),
}

impl RegType {
    /// Builds it from raw.
    pub fn from_raw(raw: u32) -> RegType {
        match raw {
            0 => RegType::None,
            1 => RegType::Sz,
            2 => RegType::ExpandSz,
            3 => RegType::Binary,
            4 => RegType::Dword,
            5 => RegType::DwordBigEndian,
            7 => RegType::MultiSz,
            11 => RegType::Qword,
            n => RegType::Other(n),
        }
    }

    /// The raw.
    pub fn raw(self) -> u32 {
        match self {
            RegType::None => 0,
            RegType::Sz => 1,
            RegType::ExpandSz => 2,
            RegType::Binary => 3,
            RegType::Dword => 4,
            RegType::DwordBigEndian => 5,
            RegType::MultiSz => 7,
            RegType::Qword => 11,
            RegType::Other(n) => n,
        }
    }
}

/// `escapedKey`: QSettings' `/` and the registry's `\` swap places.
pub fn escaped_key(key: &str) -> String {
    key.chars()
        .map(|c| match c {
            '\\' => '/',
            '/' => '\\',
            c => c,
        })
        .collect()
}

/// `keyPath` and `keyName`: the subkey a value lives in (with its trailing
/// backslash, or empty) and the value's name. A name of `Default` or `.` is the
/// key's default value, whose name is empty.
pub fn split_key(registry_key: &str) -> (String, String) {
    let (path, name) = match registry_key.rfind('\\') {
        Some(idx) => (
            registry_key[..=idx].to_string(),
            registry_key[idx + 1..].to_string(),
        ),
        None => (String::new(), registry_key.to_string()),
    };
    let name = if name == "Default" || name == "." {
        String::new()
    } else {
        name
    };
    (path, name)
}

/// The keys `QSettings(organization, application)` searches, under
/// `HKEY_CURRENT_USER` then `HKEY_LOCAL_MACHINE`; the first is written.
pub fn search_paths(organization: &str, application: &str) -> Vec<(Hive, String)> {
    let mut list = Vec::new();
    if organization.is_empty() {
        return list;
    }
    let prefix = format!("Software\\{organization}");
    let org = format!("{prefix}\\OrganizationDefaults");
    let app = format!("{prefix}\\{application}");
    if !application.is_empty() {
        list.push((Hive::CurrentUser, app.clone()));
    }
    list.push((Hive::CurrentUser, org.clone()));
    if !application.is_empty() {
        list.push((Hive::LocalMachine, app));
    }
    list.push((Hive::LocalMachine, org));
    list
}

/// A registry root key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    /// `HKEY_CURRENT_USER`.
    CurrentUser,
    /// `HKEY_LOCAL_MACHINE`.
    LocalMachine,
}

fn utf16le(s: &str, terminator: bool) -> Vec<u8> {
    let mut out: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    if terminator {
        out.extend([0, 0]);
    }
    out
}

/// `QWinSettingsPrivate::set`: the type and bytes a value is stored as.
pub fn encode(value: &Value) -> (RegType, Vec<u8>) {
    match value {
        Value::List(_) | Value::StringList(_) => {
            let list = match value {
                Value::List(l) => variant_list_to_string_list(l),
                Value::StringList(l) => {
                    let values: Vec<Value> = l.iter().map(|s| Value::String(s.clone())).collect();
                    variant_list_to_string_list(&values)
                }
                _ => unreachable!(),
            };
            // REG_MULTI_SZ cannot hold an empty string or a NUL.
            if list.iter().any(|s| s.is_empty() || s.contains('\0')) {
                (RegType::Binary, utf16le(&variant_to_string(value), false))
            } else {
                let mut out = Vec::new();
                for s in &list {
                    out.extend(utf16le(s, true));
                }
                out.extend([0, 0]);
                (RegType::MultiSz, out)
            }
        }
        Value::Int(i) => (RegType::Dword, i.to_le_bytes().to_vec()),
        Value::UInt(i) => (RegType::Dword, (*i as i32).to_le_bytes().to_vec()),
        Value::LongLong(i) => (RegType::Qword, i.to_le_bytes().to_vec()),
        Value::ULongLong(i) => (RegType::Qword, (*i as i64).to_le_bytes().to_vec()),
        other => {
            let s = variant_to_string(other);
            if s.contains('\0') {
                (RegType::Binary, utf16le(&s, false))
            } else {
                (RegType::Sz, utf16le(&s, true))
            }
        }
    }
}

fn units(data: &[u8]) -> Vec<u16> {
    data.as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect()
}

/// `QString::fromWCharArray`: Qt decodes the text, so a byte order mark at its
/// start is dropped, and a swapped one has the rest read with its bytes
/// swapped.
fn from_wchar_array(text: &[u16]) -> Vec<u16> {
    match text {
        [0xfeff, rest @ ..] => rest.to_vec(),
        [0xfffe, rest @ ..] => rest.iter().map(|u| u.swap_bytes()).collect(),
        _ => text.to_vec(),
    }
}

/// The name of a value or a subkey as Qt lists it (`childKeysOrGroups`).
#[cfg_attr(not(windows), allow(dead_code))]
fn listed_name(name: &str) -> String {
    let text: Vec<u16> = name.encode_utf16().collect();
    String::from_utf16_lossy(&from_wchar_array(&text))
}

/// The name of a subkey as Qt lists it: one that decodes to nothing is `.`.
#[cfg_attr(not(windows), allow(dead_code))]
fn listed_group(name: &str) -> String {
    let name = listed_name(name);
    if name.is_empty() {
        ".".to_string()
    } else {
        name
    }
}

/// `QWinSettingsPrivate::readKey`: the value a registry value is read as, or
/// `None` for a type Qt does not read.
pub fn decode(kind: RegType, data: &[u8]) -> Option<Value> {
    match kind {
        RegType::Sz | RegType::ExpandSz => {
            // Read up to the first NUL; a missing terminator is tolerated.
            let u = units(data);
            let end = u.iter().position(|&c| c == 0).unwrap_or(u.len());
            Some(string_to_variant(&String::from_utf16_lossy(
                &from_wchar_array(&u[..end]),
            )))
        }
        RegType::MultiSz => {
            let mut u = units(data);
            u.extend([0, 0]);
            let mut list = Vec::new();
            // Qt steps on by the length of the decoded text. A dropped byte
            // order mark leaves it one short, on the terminator: the list ends
            // there.
            let mut at = 0;
            while let Some(rest) = u.get(at..) {
                let end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
                let part = from_wchar_array(&rest[..end]);
                if part.is_empty() {
                    break;
                }
                at += part.len() + 1;
                list.push(String::from_utf16_lossy(&part));
            }
            Some(string_list_to_variant_list(&list))
        }
        RegType::None | RegType::Binary => Some(string_to_variant(&String::from_utf16_lossy(
            &from_wchar_array(&units(data)),
        ))),
        RegType::Dword | RegType::DwordBigEndian => {
            // Qt copies the four bytes as they are, whatever the declared
            // endianness.
            let b: [u8; 4] = data.get(..4)?.try_into().ok()?;
            Some(Value::Int(i32::from_le_bytes(b)))
        }
        RegType::Qword => {
            let b: [u8; 8] = data.get(..8)?.try_into().ok()?;
            Some(Value::LongLong(i64::from_le_bytes(b)))
        }
        RegType::Other(_) => None,
    }
}

#[cfg(windows)]
pub use backend::RegistrySettings;

#[cfg(windows)]
mod backend {
    use std::io;

    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};
    use winreg::{RegKey, RegValue};

    use super::{
        decode, encode, escaped_key, listed_group, listed_name, search_paths, split_key, Hive,
        RegType,
    };
    use crate::store::{Backend, Status};
    use crate::value::Value;

    fn to_winreg(kind: RegType) -> winreg::enums::RegType {
        use winreg::enums::RegType as W;
        match kind {
            RegType::None | RegType::Other(_) => W::REG_NONE,
            RegType::Sz => W::REG_SZ,
            RegType::ExpandSz => W::REG_EXPAND_SZ,
            RegType::Binary => W::REG_BINARY,
            RegType::Dword => W::REG_DWORD,
            RegType::DwordBigEndian => W::REG_DWORD_BIG_ENDIAN,
            RegType::MultiSz => W::REG_MULTI_SZ,
            RegType::Qword => W::REG_QWORD,
        }
    }

    fn from_winreg(kind: &winreg::enums::RegType) -> RegType {
        use winreg::enums::RegType as W;
        match kind {
            W::REG_NONE => RegType::None,
            W::REG_SZ => RegType::Sz,
            W::REG_EXPAND_SZ => RegType::ExpandSz,
            W::REG_BINARY => RegType::Binary,
            W::REG_DWORD => RegType::Dword,
            W::REG_DWORD_BIG_ENDIAN => RegType::DwordBigEndian,
            W::REG_MULTI_SZ => RegType::MultiSz,
            W::REG_QWORD => RegType::Qword,
            W::REG_LINK => RegType::Other(6),
            W::REG_RESOURCE_LIST => RegType::Other(8),
            W::REG_FULL_RESOURCE_DESCRIPTOR => RegType::Other(9),
            W::REG_RESOURCE_REQUIREMENTS_LIST => RegType::Other(10),
        }
    }

    /// The registry as `QSettings(organization, application)` uses it.
    pub struct RegistrySettings {
        paths: Vec<(Hive, String)>,
        status: Status,
    }

    fn hive(h: Hive) -> RegKey {
        RegKey::predef(match h {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        })
    }

    impl RegistrySettings {
        /// The keys `QSettings(organization, application)` reads, in its
        /// order; fails without an organization, as `QSettings` has no path then.
        pub fn open(organization: &str, application: &str) -> io::Result<Self> {
            let paths = search_paths(organization, application);
            if paths.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "no organization",
                ));
            }
            Ok(RegistrySettings {
                paths,
                status: Status::NoError,
            })
        }

        fn read(root: &RegKey, registry_key: &str) -> Option<Value> {
            let (path, name) = split_key(registry_key);
            let key = if path.is_empty() {
                root.open_subkey_with_flags("", KEY_READ).ok()?
            } else {
                root.open_subkey_with_flags(path.trim_end_matches('\\'), KEY_READ)
                    .ok()?
            };
            let raw = key.get_raw_value(&name).ok()?;
            decode(from_winreg(&raw.vtype), &raw.bytes)
        }

        fn collect(key: &RegKey, prefix: &str, out: &mut Vec<String>) {
            for (name, _) in key.enum_values().flatten() {
                let name = listed_name(&name);
                let name = if name.is_empty() {
                    "Default".to_string()
                } else {
                    name
                };
                out.push(format!("{prefix}{}", escaped_key(&name)));
            }
            for sub in key.enum_keys().flatten() {
                let sub = listed_group(&sub);
                if let Ok(child) = key.open_subkey_with_flags(&sub, KEY_READ) {
                    Self::collect(&child, &format!("{prefix}{}/", escaped_key(&sub)), out);
                }
            }
        }
    }

    impl Backend for RegistrySettings {
        fn all_keys(&self) -> Vec<String> {
            let mut keys = Vec::new();
            for (h, path) in &self.paths {
                if let Ok(root) = hive(*h).open_subkey_with_flags(path, KEY_READ) {
                    Self::collect(&root, "", &mut keys);
                }
            }
            keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
            keys.dedup();
            keys
        }

        fn get(&self, key: &str) -> Option<Value> {
            let registry_key = escaped_key(key);
            for (h, path) in &self.paths {
                if let Ok(root) = hive(*h).open_subkey_with_flags(path, KEY_READ) {
                    if let Some(v) = Self::read(&root, &registry_key) {
                        return Some(v);
                    }
                }
            }
            None
        }

        fn set(&mut self, key: &str, value: Value) {
            let (h, path) = &self.paths[0];
            let registry_key = escaped_key(key);
            let (sub, name) = split_key(&registry_key);
            let full = format!("{path}\\{}", sub.trim_end_matches('\\'));
            let full = full.trim_end_matches('\\');
            match hive(*h).create_subkey(full) {
                Ok((k, _)) => {
                    let (kind, bytes) = encode(&value);
                    let raw = RegValue {
                        bytes: bytes.into(),
                        vtype: to_winreg(kind),
                    };
                    if k.set_raw_value(&name, &raw).is_err() {
                        self.status = Status::AccessError;
                    }
                }
                Err(_) => self.status = Status::AccessError,
            }
        }

        fn remove(&mut self, key: &str) {
            let (h, path) = &self.paths[0];
            let Ok(root) = hive(*h).open_subkey_with_flags(path, KEY_READ | KEY_WRITE) else {
                return;
            };
            let registry_key = escaped_key(key);
            // A group: delete the subkey tree.
            let _ = root.delete_subkey_all(&registry_key);
            let (sub, name) = split_key(&registry_key);
            let target = if sub.is_empty() {
                root.open_subkey_with_flags("", KEY_READ | KEY_WRITE)
            } else {
                root.open_subkey_with_flags(sub.trim_end_matches('\\'), KEY_READ | KEY_WRITE)
            };
            if let Ok(k) = target {
                let _ = k.delete_value(&name);
            }
        }

        /// The subkeys themselves: a group whose last value was removed is
        /// still a (now empty) registry key, and Qt lists it.
        fn child_groups(&self) -> Vec<String> {
            let mut groups: Vec<String> = Vec::new();
            for (h, path) in &self.paths {
                if let Ok(root) = hive(*h).open_subkey_with_flags(path, KEY_READ) {
                    groups.extend(
                        root.enum_keys()
                            .flatten()
                            .map(|name| escaped_key(&listed_group(&name))),
                    );
                }
            }
            groups.sort_by(|a, b| qtcompat::compare_utf16(a, b));
            groups.dedup();
            groups
        }

        /// `QWinSettingsPrivate::clear`: every value and every subkey, the
        /// empty ones included.
        fn clear(&mut self) {
            let (h, path) = &self.paths[0];
            let Ok(root) = hive(*h).open_subkey_with_flags(path, KEY_READ | KEY_WRITE) else {
                return;
            };
            let groups: Vec<String> = root.enum_keys().flatten().collect();
            for group in groups {
                let _ = root.delete_subkey_all(group);
            }
            let names: Vec<String> = root.enum_values().flatten().map(|(name, _)| name).collect();
            for name in names {
                let _ = root.delete_value(name);
            }
        }

        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }

        fn status(&self) -> Status {
            self.status
        }

        fn location(&self) -> String {
            format!("\\HKEY_CURRENT_USER\\{}", self.paths[0].1)
        }
    }
}
