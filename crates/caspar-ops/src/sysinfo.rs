//! `QSysInfo::prettyProductName()` as Qt 6.4 builds it, for the as-run
//! header and the template installer's `identify` answer.
//!
//! The rules are pure functions over what each platform reports, so every
//! branch is tested on every platform; only reading the version is
//! platform code.

use std::path::Path;

/// What `QSysInfo::prettyProductName()` says on this machine.
pub fn pretty_product_name() -> String {
    #[cfg(windows)]
    {
        let v = windows::version();
        windows_pretty_name(&v, || windows::display_version(&v))
    }
    #[cfg(target_os = "macos")]
    {
        let (major, minor) = mac::version();
        mac_pretty_name(major, minor)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        unix_pretty_name(Path::new("/"), uname_sysname(), release.trim())
    }
    #[cfg(not(any(windows, unix)))]
    {
        "unknown".to_string()
    }
}

/// `utsname.sysname` for the systems the client builds on.
#[cfg(all(unix, not(target_os = "macos")))]
fn uname_sysname() -> &'static str {
    if cfg!(target_os = "linux") {
        "Linux"
    } else if cfg!(target_os = "freebsd") {
        "FreeBSD"
    } else {
        std::env::consts::OS
    }
}

/// What `RtlGetVersion` reports (`qWindowsVersionInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsVersion {
    /// `dwMajorVersion`.
    pub major: u32,
    /// `dwMinorVersion`.
    pub minor: u32,
    /// `dwBuildNumber`.
    pub build: u32,
    /// `wProductType == VER_NT_WORKSTATION`.
    pub workstation: bool,
}

/// Windows: "Windows 11 Version 23H2", "Windows Server 2022 Version 21H2",
/// or "Windows 6.1" for a version Qt has no name for. `display_version`
/// reads the registry (`DisplayVersion` from 20H2 on, `ReleaseId` before);
/// it is only asked when the version has a name.
pub fn windows_pretty_name(v: &WindowsVersion, display_version: impl FnOnce() -> String) -> String {
    let version = format!("{}.{}", v.major, v.minor);
    let mut result = "Windows ".to_string();
    let name = if v.major == 10 && v.minor == 0 {
        Some(if v.workstation {
            if v.build >= 22000 {
                "11"
            } else {
                "10"
            }
        } else if v.build >= 20348 {
            "Server 2022"
        } else if v.build >= 17763 {
            "Server 2019"
        } else {
            "Server 2016"
        })
    } else {
        None
    };
    let Some(name) = name else {
        return result + &version;
    };
    result.push_str(name);
    let display = display_version();
    if !display.is_empty() {
        result.push_str(" Version ");
        result.push_str(&display);
    }
    result
}

/// Which registry value names the release: `DisplayVersion` from Windows
/// 10 20H2 (10.0.19042) on, `ReleaseId` before (`windowsDisplayVersion`).
pub fn windows_display_version_value(v: &WindowsVersion) -> &'static str {
    if (v.major, v.minor, v.build) >= (10, 0, 19042) {
        "DisplayVersion"
    } else {
        "ReleaseId"
    }
}

/// macOS: "macOS Monterey (12.6)" for the versions Qt 6.4 names, else
/// "macOS 14.5". Big Sur is named for 11.0 itself only (Qt compares with
/// `isPrefixOf` against 11.0, so 11.7 is "macOS 11.7").
pub fn mac_pretty_name(major: i64, minor: i64) -> String {
    let version = format!("{major}.{minor}");
    let name = match (major, minor) {
        (12, _) => Some("Monterey"),
        // `QOperatingSystemVersion::MacOSBigSur` is 10.16 or 11.0,
        // whichever the SDK reports.
        (11, 0) | (10, 16) => Some("Big Sur"),
        (10, 9) => Some("Mavericks"),
        (10, 10) => Some("Yosemite"),
        (10, 11) => Some("El Capitan"),
        (10, 12) => Some("Sierra"),
        (10, 13) => Some("High Sierra"),
        (10, 14) => Some("Mojave"),
        (10, 15) => Some("Catalina"),
        _ => None,
    };
    match name {
        Some(name) => format!("macOS {name} ({version})"),
        None => format!("macOS {version}"),
    }
}

/// Linux and the BSDs: `PRETTY_NAME` from os-release (or the older files
/// Qt falls back to) under `root`, else `"<sysname> <release>"` as `uname`
/// gives them.
pub fn unix_pretty_name(root: &Path, sysname: &str, release: &str) -> String {
    let v = find_unix_os_version(root);
    if !v.pretty_name.is_empty() {
        return v.pretty_name;
    }
    format!("{sysname} {release}")
}

/// `QUnixOSVersion`.
#[derive(Debug, Default)]
struct UnixOsVersion {
    product_type: String,
    product_version: String,
    pretty_name: String,
}

/// `unquote`: a value in double quotes loses them; nothing else is undone.
/// `bytes` runs to `eol`, which on a last line without a newline is one byte
/// short (Qt's `eol = end - 1`), so such a value loses its last character.
fn unquote(bytes: &[u8]) -> String {
    if bytes.first() == Some(&b'"') {
        let inner = bytes.get(1..bytes.len().saturating_sub(1)).unwrap_or(&[]);
        return String::from_utf8_lossy(inner).into_owned();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// `readEtcFile`: false when the file is missing or empty.
fn read_etc_file(
    v: &mut UnixOsVersion,
    path: &Path,
    id: &str,
    version: &str,
    pretty: &str,
) -> bool {
    let Ok(buffer) = std::fs::read(path) else {
        return false;
    };
    if buffer.is_empty() {
        return false;
    }
    let end = buffer.len();
    let mut ptr = 0;
    while ptr != end {
        let eol = match buffer[ptr..].iter().position(|&b| b == b'\n') {
            Some(i) => ptr + i,
            // Qt's `eol = end - 1`: the last byte is left off the line.
            None => end - 1,
        };
        let line = &buffer[ptr..eol.max(ptr)];
        if let Some(rest) = line.strip_prefix(id.as_bytes()) {
            v.product_type = unquote(rest);
        } else if let Some(rest) = line.strip_prefix(pretty.as_bytes()) {
            v.pretty_name = unquote(rest);
        } else if let Some(rest) = line.strip_prefix(version.as_bytes()) {
            v.product_version = unquote(rest);
        }
        ptr = eol + 1;
    }
    true
}

/// `readOsRelease`: /etc/os-release, or /usr/lib/os-release when the first
/// is missing.
fn read_os_release(v: &mut UnixOsVersion, root: &Path) -> bool {
    let read = |v: &mut UnixOsVersion, file: &str| {
        read_etc_file(v, &root.join(file), "ID=", "VERSION_ID=", "PRETTY_NAME=")
    };
    read(v, "etc/os-release") || read(v, "usr/lib/os-release")
}

/// `readEtcLsbRelease`, with its look at /etc/<id>-release when the
/// description says no more than the id.
fn read_etc_lsb_release(v: &mut UnixOsVersion, root: &Path) -> bool {
    let ok = read_etc_file(
        v,
        &root.join("etc/lsb-release"),
        "DISTRIB_ID=",
        "DISTRIB_RELEASE=",
        "DISTRIB_DESCRIPTION=",
    );
    if ok && (v.pretty_name.is_empty() || v.pretty_name == v.product_type) {
        let distro = root.join(format!(
            "etc/{}-release",
            v.product_type.to_ascii_lowercase()
        ));
        if let Ok(buffer) = std::fs::read(&distro) {
            // `sbuf.st_size > v.prettyName.size()`: UTF-16 units.
            if buffer.len() > v.pretty_name.encode_utf16().count() {
                v.pretty_name = latin1(buffer.trim_ascii());
            }
        }
    }
    ok && !(v.product_type.is_empty() && v.product_version.is_empty())
}

/// `QString::fromLatin1`.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// `getEtcFileFirstLine`: up to the first newline, trimmed.
fn first_line(path: &Path) -> Vec<u8> {
    let Ok(buffer) = std::fs::read(path) else {
        return Vec::new();
    };
    let line = match buffer.iter().position(|&b| b == b'\n') {
        Some(i) => &buffer[..i],
        None => &buffer[..],
    };
    line.trim_ascii().to_vec()
}

/// `readEtcRedHatRelease`: only the pretty name matters here.
fn read_etc_redhat_release(v: &mut UnixOsVersion, root: &Path) -> bool {
    let line = first_line(&root.join("etc/redhat-release"));
    if line.is_empty() {
        return false;
    }
    v.pretty_name = latin1(&line);
    true
}

/// `readEtcDebianVersion`: no pretty name.
fn read_etc_debian_version(v: &mut UnixOsVersion, root: &Path) -> bool {
    let line = first_line(&root.join("etc/debian_version"));
    if line.is_empty() {
        return false;
    }
    v.product_type = "Debian".to_string();
    v.product_version = latin1(&line);
    true
}

/// `findUnixOsVersion`.
fn find_unix_os_version(root: &Path) -> UnixOsVersion {
    let mut v = UnixOsVersion::default();
    let _ = read_os_release(&mut v, root)
        || read_etc_lsb_release(&mut v, root)
        || (cfg!(target_os = "linux") || cfg!(test))
            && (read_etc_redhat_release(&mut v, root) || read_etc_debian_version(&mut v, root));
    v
}

#[cfg(windows)]
#[allow(unsafe_code)] // RtlGetVersion, RegGetValueW: see docs/unsafe.md
mod windows {
    use super::WindowsVersion;
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    use windows_sys::Win32::System::SystemInformation::{OSVERSIONINFOEXW, OSVERSIONINFOW};

    /// `qWindowsVersionInfo`: `RtlGetVersion`, which no manifest bends.
    pub fn version() -> WindowsVersion {
        let mut info = OSVERSIONINFOEXW {
            dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOEXW>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a writable OSVERSIONINFOEXW whose size field says
        // so; RtlGetVersion fills it and keeps no pointer.
        unsafe { RtlGetVersion((&mut info as *mut OSVERSIONINFOEXW).cast::<OSVERSIONINFOW>()) };
        WindowsVersion {
            major: info.dwMajorVersion,
            minor: info.dwMinorVersion,
            build: info.dwBuildNumber,
            // VER_NT_WORKSTATION.
            workstation: info.wProductType == 1,
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `windowsDisplayVersion`: a string under
    /// HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion, empty when unset.
    pub fn display_version(v: &WindowsVersion) -> String {
        let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let value = wide(super::windows_display_version_value(v));
        let mut buffer = [0u16; 256];
        let mut size = std::mem::size_of_val(&buffer) as u32;
        // SAFETY: both names are NUL-terminated; `buffer` is writable and
        // `size` is its length in bytes, which RegGetValueW does not pass.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return String::new();
        }
        let units = (size as usize / 2).min(buffer.len());
        let text = &buffer[..units];
        let text = text.split(|&u| u == 0).next().unwrap_or(&[]);
        String::from_utf16_lossy(text)
    }
}

#[cfg(target_os = "macos")]
mod mac {
    /// `QOperatingSystemVersion::current()`: NSProcessInfo's
    /// `operatingSystemVersion`.
    pub fn version() -> (i64, i64) {
        let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        (v.majorVersion as i64, v.minorVersion as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(major: u32, minor: u32, build: u32, workstation: bool) -> WindowsVersion {
        WindowsVersion {
            major,
            minor,
            build,
            workstation,
        }
    }

    // difference: ops/keepawake
    #[test]
    fn windows_names_as_qt_does() {
        let shown = |v: WindowsVersion, d: &str| windows_pretty_name(&v, || d.to_string());
        assert_eq!(
            shown(win(10, 0, 22631, true), "23H2"),
            "Windows 11 Version 23H2"
        );
        assert_eq!(
            shown(win(10, 0, 19045, true), "22H2"),
            "Windows 10 Version 22H2"
        );
        assert_eq!(shown(win(10, 0, 17763, true), ""), "Windows 10");
        assert_eq!(
            shown(win(10, 0, 20348, false), "21H2"),
            "Windows Server 2022 Version 21H2"
        );
        assert_eq!(
            shown(win(10, 0, 17763, false), "1809"),
            "Windows Server 2019 Version 1809"
        );
        assert_eq!(
            shown(win(10, 0, 14393, false), "1607"),
            "Windows Server 2016 Version 1607"
        );
        // No name: the number, and the registry is not asked.
        assert_eq!(
            windows_pretty_name(&win(6, 3, 9600, true), || unreachable!()),
            "Windows 6.3"
        );
        assert_eq!(
            windows_display_version_value(&win(10, 0, 19042, true)),
            "DisplayVersion"
        );
        assert_eq!(
            windows_display_version_value(&win(10, 0, 19041, true)),
            "ReleaseId"
        );
    }

    #[test]
    fn macos_names_as_qt_does() {
        assert_eq!(mac_pretty_name(12, 6), "macOS Monterey (12.6)");
        assert_eq!(mac_pretty_name(11, 0), "macOS Big Sur (11.0)");
        // Qt 6.4 names Big Sur only when the version starts 11.0.
        assert_eq!(mac_pretty_name(11, 7), "macOS 11.7");
        assert_eq!(mac_pretty_name(10, 15), "macOS Catalina (10.15)");
        assert_eq!(mac_pretty_name(14, 5), "macOS 14.5");
        assert_eq!(mac_pretty_name(26, 0), "macOS 26.0");
    }

    fn root(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn name(files: &[(&str, &str)]) -> String {
        unix_pretty_name(root(files).path(), "Linux", "6.8.0")
    }

    #[test]
    fn linux_names_as_qt_does() {
        let os = "NAME=\"Ubuntu\"\nID=ubuntu\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nVERSION_ID=\"24.04\"\n";
        assert_eq!(name(&[("etc/os-release", os)]), "Ubuntu 24.04.1 LTS");
        // /usr/lib/os-release only when /etc has none.
        assert_eq!(
            name(&[("usr/lib/os-release", "PRETTY_NAME=Arch\n")]),
            "Arch"
        );
        assert_eq!(
            name(&[
                ("etc/os-release", "PRETTY_NAME=\"Etc\"\n"),
                ("usr/lib/os-release", "PRETTY_NAME=\"Lib\"\n")
            ]),
            "Etc"
        );
        // Qt's quirks: single quotes stay, and a last line without a
        // newline loses its last character.
        assert_eq!(
            name(&[("etc/os-release", "PRETTY_NAME='Fedora 40'\n")]),
            "'Fedora 40'"
        );
        assert_eq!(
            name(&[("etc/os-release", "PRETTY_NAME=\"Debian 12\"")]),
            "Debian 1"
        );
        // An os-release without a pretty name: uname.
        assert_eq!(name(&[("etc/os-release", "ID=x\n")]), "Linux 6.8.0");
        // lsb-release, and /etc/<id>-release when its description is the id.
        assert_eq!(
            name(&[(
                "etc/lsb-release",
                "DISTRIB_ID=Ubuntu\nDISTRIB_RELEASE=14.04\nDISTRIB_DESCRIPTION=\"Ubuntu 14.04.6 LTS\"\n"
            )]),
            "Ubuntu 14.04.6 LTS"
        );
        assert_eq!(
            name(&[
                ("etc/lsb-release", "DISTRIB_ID=Mint\nDISTRIB_RELEASE=17\n"),
                ("etc/mint-release", "  Linux Mint 17 Qiana \n")
            ]),
            "Linux Mint 17 Qiana"
        );
        assert_eq!(
            name(&[(
                "etc/redhat-release",
                "Red Hat Enterprise Linux release 8.9 (Ootpa)\nx\n"
            )]),
            "Red Hat Enterprise Linux release 8.9 (Ootpa)"
        );
        // Debian's file has a version but no pretty name.
        assert_eq!(name(&[("etc/debian_version", "12.5\n")]), "Linux 6.8.0");
        assert_eq!(name(&[]), "Linux 6.8.0");
    }

    #[test]
    fn this_machine_has_a_name() {
        assert!(!pretty_product_name().is_empty());
    }
}
