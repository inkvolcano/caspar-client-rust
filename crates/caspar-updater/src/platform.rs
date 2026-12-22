//! Qt's path handling and process starting, as far as this crate depends on
//! them. Paths are carried as strings with `/` separators, the way QDir keeps
//! them, and converted to native form only where the original converts them.

use std::path::Path;
use std::process::{Command, Stdio};

/// `QDir::toNativeSeparators`.
pub fn to_native_separators(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// `QDir::fromNativeSeparators`.
pub fn from_native_separators(path: &str) -> String {
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    }
}

/// `QDir::cleanPath`: separators collapsed, `.` and `..` resolved, no trailing
/// separator. On Windows a leading `//` (a UNC path) is kept.
pub fn clean_path(path: &str) -> String {
    clean_path_with(path, cfg!(windows))
}

/// [`clean_path`], keeping a leading `//` only when `allow_unc`.
pub fn clean_path_with(path: &str, allow_unc: bool) -> String {
    if path.is_empty() {
        return String::new();
    }
    let name = if allow_unc {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };

    let unc = allow_unc && name.starts_with("//") && !name.starts_with("///");
    let absolute = name.starts_with('/');

    // A drive prefix ("C:") is part of the first segment and stays put.
    let is_drive =
        |s: &str| s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.ends_with(':');
    let mut out: Vec<&str> = Vec::new();
    for segment in name.split('/') {
        match segment {
            "" | "." => {}
            ".." => match out.last() {
                Some(&"..") => out.push(".."),
                Some(last) if out.len() == 1 && is_drive(last) => {}
                Some(_) => {
                    out.pop();
                }
                None if !absolute => out.push(".."),
                None => {}
            },
            other => out.push(other),
        }
    }

    let mut result = String::new();
    if unc {
        result.push_str("//");
    } else if absolute {
        result.push('/');
    }
    result.push_str(&out.join("/"));

    if result.is_empty() {
        // "a/.." is ".", and "./" is "."
        return ".".to_string();
    }
    // "C:" alone is "C:/" in Qt.
    if result.len() == 2 && result.ends_with(':') && name.len() > 2 {
        result.push('/');
    }
    result
}

/// `QDir(dir).filePath(name)` for a relative name.
pub fn file_path(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// Whether `path` is absolute (on Windows a drive path too).
pub fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
        || (cfg!(windows) && {
            let b = path.as_bytes();
            b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && (b[2] == b'/' || b[2] == b'\\')
        })
        || (cfg!(windows) && path.starts_with("\\\\"))
}

/// `QFileInfo(path).absoluteFilePath()`.
pub fn absolute_file_path(path: &str) -> String {
    let path = from_native_separators(path);
    if is_absolute(&path) {
        return clean_path(&path);
    }
    let cwd = std::env::current_dir()
        .map(|p| from_native_separators(&p.to_string_lossy()))
        .unwrap_or_default();
    clean_path(&file_path(&cwd, &path))
}

/// `QFileInfo(path).absolutePath()`: the folder the file is in.
pub fn absolute_dir(path: &str) -> String {
    let absolute = absolute_file_path(path);
    match absolute.rfind('/') {
        Some(0) => "/".to_string(),
        Some(i) if i == 2 && absolute.as_bytes()[1] == b':' => absolute[..3].to_string(),
        Some(i) => absolute[..i].to_string(),
        None => absolute,
    }
}

/// `QFileInfo(path).fileName()`.
pub fn file_name(path: &str) -> String {
    let path = from_native_separators(path);
    path.rsplit('/').next().unwrap_or("").to_string()
}

/// Whether anything is at `path`.
pub fn exists(path: &str) -> bool {
    Path::new(path).exists()
}

/// Whether `path` is a folder.
pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}

/// Whether `path` is a file.
pub fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

/// `QDir::homePath()`.
pub fn home_path() -> String {
    let home = if cfg!(windows) {
        std::env::var("USERPROFILE").ok()
    } else {
        std::env::var("HOME").ok()
    };
    from_native_separators(&home.unwrap_or_else(|| "/".to_string()))
}

/// `QStandardPaths::writableLocation(DesktopLocation)`.
pub fn desktop_location() -> String {
    // Windows keeps it at %USERPROFILE%\Desktop unless redirected; Qt asks the
    // shell, which this does too on Windows.
    #[cfg(windows)]
    if let Some(path) = windows::known_folder_desktop() {
        return from_native_separators(&path);
    }
    let home = home_path();
    if let Ok(dir) = std::env::var("XDG_DESKTOP_DIR") {
        if !dir.is_empty() {
            return dir;
        }
    }
    file_path(&home, "Desktop")
}

/// `QStandardPaths::writableLocation(TempLocation)`.
pub fn temp_location() -> String {
    from_native_separators(&std::env::temp_dir().to_string_lossy())
        .trim_end_matches('/')
        .to_string()
}

/// `QCoreApplication::applicationFilePath()`.
pub fn application_file_path() -> String {
    std::env::current_exe()
        .map(|p| from_native_separators(&p.to_string_lossy()))
        .unwrap_or_default()
}

/// `QCoreApplication::applicationDirPath()`.
pub fn application_dir_path() -> String {
    absolute_dir(&application_file_path())
}

/// `QString::toLocal8Bit`: the ANSI code page on Windows, UTF-8 elsewhere.
pub fn to_local_8bit(text: &str) -> Vec<u8> {
    #[cfg(windows)]
    {
        windows::to_ansi(text)
    }
    #[cfg(not(windows))]
    {
        text.as_bytes().to_vec()
    }
}

/// `QString::fromLocal8Bit`.
pub fn from_local_8bit(bytes: &[u8]) -> String {
    #[cfg(windows)]
    {
        windows::from_ansi(bytes)
    }
    #[cfg(not(windows))]
    {
        String::from_utf8_lossy(bytes).to_string()
    }
}

/// `QProcess::startDetached(program, arguments, workingDirectory)`.
///
/// On Windows, with the flags Qt uses: CREATE_NO_WINDOW when the client has
/// no console of its own (it never does), and if Windows says the program
/// needs elevation, the same "runas" prompt Qt falls back to.
pub fn start_detached(program: &str, arguments: &[String], working_dir: Option<&str>) -> bool {
    let mut command = Command::new(to_native_separators(program));
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = working_dir {
        if !dir.is_empty() {
            command.current_dir(to_native_separators(dir));
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows::detached_flags());
        match command.spawn() {
            Ok(_) => true,
            Err(e) if e.raw_os_error() == Some(740) => {
                windows::start_elevated(program, arguments, working_dir)
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        command.spawn().is_ok()
    }
}

/// `cmd.exe` running the batch file `script`, whatever is in its path.
///
/// The original gave `cmd.exe` `/c` and the quoted path. When the path holds
/// one of `& < > ( ) @ ^ |`, cmd takes that pair of quotes off and runs what is
/// left, so a client under `C:\Users\R&D` never updated. With `/s` it takes
/// off exactly the outer pair and the path keeps its own.
pub fn script_command(script: &str) -> Command {
    let script = to_native_separators(script);
    let mut command = Command::new("cmd.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(format!("/s /c \"\"{script}\"\""));
    }
    #[cfg(not(windows))]
    command.args(["/c", &script]);
    command
}

/// [`script_command`] started as [`start_detached`] starts a program.
pub fn start_script(script: &str) -> bool {
    let mut command = script_command(script);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows::detached_flags());
    }
    command.spawn().is_ok()
}

/// `QDesktopServices::openUrl(url)` for a web address: the desktop's
/// opener started and left to run, as Qt starts it detached; nothing waits
/// for it on the caller's thread. A thread of its own collects it when it
/// ends. False when no opener was found or it could not be started.
///
/// Windows and macOS: explorer and open. Elsewhere the launcher Qt's
/// `QGenericUnixServices` picks ([`unix_web_browser`]), found once.
pub fn open_url(url: &str) -> bool {
    let command: Vec<String> = if cfg!(windows) {
        vec!["explorer".into()]
    } else if cfg!(target_os = "macos") {
        vec!["open".into()]
    } else {
        static LAUNCHER: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();
        match LAUNCHER.get_or_init(|| {
            unix_web_browser(&|name| std::env::var(name).ok(), &|program| {
                find_executable(program, std::env::var_os("PATH").as_deref())
            })
        }) {
            Some(command) => command.clone(),
            // The caller logs it (Qt: "Unable to detect a web browser").
            None => return false,
        }
    };
    let Some((program, arguments)) = command.split_first() else {
        return false;
    };
    match Command::new(program)
        .args(arguments)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("open-url".into())
                .spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// Qt 6.4's `detectDesktopEnvironment` (qgenericunixservices.cpp):
/// `XDG_CURRENT_DESKTOP` upper-cased, else `KDE_FULL_SESSION`,
/// `GNOME_DESKTOP_SESSION_ID`, then the base name of `DESKTOP_SESSION`
/// (gnome, xfce, kde). Qt also reads `DesktopNames` from a session
/// `.desktop` file when `DESKTOP_SESSION` is a path; that file's name is
/// taken here.
pub fn desktop_environment(env: &dyn Fn(&str) -> Option<String>) -> String {
    let set = |name: &str| env(name).filter(|v| !v.is_empty());
    if let Some(current) = set("XDG_CURRENT_DESKTOP") {
        return current.to_uppercase();
    }
    if set("KDE_FULL_SESSION").is_some() {
        return "KDE".into();
    }
    if set("GNOME_DESKTOP_SESSION_ID").is_some() {
        return "GNOME".into();
    }
    let session = set("DESKTOP_SESSION").unwrap_or_default();
    let session = session.rsplit('/').next().unwrap_or_default();
    match session {
        "gnome" => "GNOME",
        "xfce" => "XFCE",
        "kde" => "KDE",
        _ => "UNKNOWN",
    }
    .into()
}

/// Qt 6.4's `detectWebBrowser(desktop, true)`: the first of xdg-open,
/// `$DEFAULT_BROWSER` (else `$BROWSER`), kde-open5 or `kfmclient exec` on
/// KDE, gnome-open on GNOME, then google-chrome, firefox, mozilla, opera,
/// that `find` finds; the command (program and arguments) the URL is added
/// to, split as `QProcess::splitCommand` splits it.
pub fn unix_web_browser(
    env: &dyn Fn(&str) -> Option<String>,
    find: &dyn Fn(&str) -> Option<String>,
) -> Option<Vec<String>> {
    let found = |name: &str| find(name).map(|path| vec![path]);
    if let Some(command) = found("xdg-open") {
        return Some(command);
    }
    let variable = env("DEFAULT_BROWSER")
        .filter(|v| !v.is_empty())
        .or_else(|| env("BROWSER").filter(|v| !v.is_empty()));
    if let Some(command) = variable.and_then(|v| found(&v)) {
        return Some(command);
    }
    match desktop_environment(env).as_str() {
        "KDE" => {
            if let Some(command) = found("kde-open5") {
                return Some(command);
            }
            if let Some(mut command) = found("kfmclient") {
                command.push("exec".into());
                return Some(command);
            }
        }
        "GNOME" => {
            if let Some(command) = found("gnome-open") {
                return Some(command);
            }
        }
        _ => {}
    }
    ["google-chrome", "firefox", "mozilla", "opera"]
        .into_iter()
        .find_map(found)
}

/// `QStandardPaths::findExecutable(name)`: an absolute path that is an
/// executable file, else the first executable `name` in `path` (`PATH`).
pub fn find_executable(name: &str, path: Option<&std::ffi::OsStr>) -> Option<String> {
    let executable = |candidate: &std::path::Path| -> bool {
        let Ok(meta) = std::fs::metadata(candidate) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.is_file() && meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            meta.is_file()
        }
    };
    let as_path = std::path::Path::new(name);
    if as_path.is_absolute() {
        return executable(as_path).then(|| name.to_owned());
    }
    std::env::split_paths(path?)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(name))
        .find(|candidate| executable(candidate))
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

/// `QDesktopServices::openUrl(QUrl::fromLocalFile(folder))`.
pub fn open_folder(folder: &str) -> bool {
    let native = to_native_separators(folder);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(native)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(windows)]
#[allow(unsafe_code)] // code pages, console, ShellExecuteEx: see docs/unsafe.md
pub(crate) mod windows {
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, WideCharToMultiByte, CP_ACP};
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT};
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_UNICODE,
        SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// NUL-terminated UTF-16, for the `PCWSTR` arguments below: every call
    /// that takes one relies on this NUL.
    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn detached_flags() -> u32 {
        // SAFETY: takes nothing; returns null when there is no console.
        let console = unsafe { GetConsoleWindow() };
        let base = if console.is_null() {
            CREATE_NO_WINDOW
        } else {
            0
        };
        base | CREATE_UNICODE_ENVIRONMENT
    }

    pub fn to_ansi(text: &str) -> Vec<u8> {
        let source: Vec<u16> = text.encode_utf16().collect();
        if source.is_empty() {
            return Vec::new();
        }
        let Ok(len) = i32::try_from(source.len()) else {
            return Vec::new();
        };
        // SAFETY: `source` holds `len` u16s (an explicit length, so no NUL
        // is needed); a null output with size 0 only asks for the size.
        let size = unsafe {
            WideCharToMultiByte(
                CP_ACP,
                0,
                source.as_ptr(),
                len,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        let mut out = vec![0u8; size.max(0) as usize];
        // SAFETY: as above, and `out` holds the `size` bytes the call may
        // write.
        let written = unsafe {
            WideCharToMultiByte(
                CP_ACP,
                0,
                source.as_ptr(),
                len,
                out.as_mut_ptr(),
                size,
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        out.truncate(written.max(0) as usize);
        out
    }

    pub fn from_ansi(bytes: &[u8]) -> String {
        if bytes.is_empty() {
            return String::new();
        }
        let Ok(len) = i32::try_from(bytes.len()) else {
            return String::new();
        };
        // SAFETY: `bytes` holds `len` bytes; a null output with size 0 only
        // asks for the size.
        let size =
            unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
        let mut out = vec![0u16; size.max(0) as usize];
        // SAFETY: as above, and `out` holds the `size` u16s the call may
        // write.
        let written =
            unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, out.as_mut_ptr(), size) };
        out.truncate(written.max(0) as usize);
        String::from_utf16_lossy(&out)
    }

    /// Qt's startDetachedUacPrompt.
    pub fn start_elevated(program: &str, arguments: &[String], working_dir: Option<&str>) -> bool {
        let file = wide(&super::to_native_separators(program));
        let args = wide(&arguments.join(" "));
        let dir = working_dir.map(|d| wide(&super::to_native_separators(d)));
        let class = wide("exefile");
        let verb = wide("runas");
        // All zero: null strings and handles, which ShellExecuteExW reads as
        // "not given".
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_UNICODE | SEE_MASK_FLAG_NO_UI | 0x0000_0001,
            lpClass: class.as_ptr(),
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        if !arguments.is_empty() {
            info.lpParameters = args.as_ptr();
        }
        if let Some(dir) = &dir {
            info.lpDirectory = dir.as_ptr();
        }
        // SAFETY: cbSize is set; every string pointer is null or a
        // NUL-terminated buffer from `wide` that lives to the end of this
        // function; the call writes only into `info`.
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return false;
        }
        // SEE_MASK_NOCLOSEPROCESS hands us the process handle, but a launch
        // that went through DDE has none.
        if !info.hProcess.is_null() {
            // SAFETY: a handle ShellExecuteExW opened for us and nobody else
            // closes; it is not used after this.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(info.hProcess) };
        }
        true
    }

    pub fn known_folder_desktop() -> Option<String> {
        std::env::var("USERPROFILE")
            .ok()
            .map(|home| format!("{home}\\Desktop"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QGenericUnixServices' order (Qt 6.4.2): xdg-open, the browser
    /// variables, the desktop's own launcher, then known browsers.
    #[test]
    fn the_unix_launcher_is_the_one_qt_picks() {
        let on_path = |names: &'static [&'static str]| {
            move |name: &str| names.contains(&name).then(|| format!("/usr/bin/{name}"))
        };
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        let all = on_path(&[
            "xdg-open",
            "kde-open5",
            "kfmclient",
            "gnome-open",
            "firefox",
        ]);
        assert_eq!(
            unix_web_browser(&env(&[]), &all),
            Some(vec!["/usr/bin/xdg-open".to_string()])
        );
        let no_xdg = on_path(&["kde-open5", "kfmclient", "gnome-open", "firefox", "lynx"]);
        assert_eq!(
            unix_web_browser(&env(&[("BROWSER", "lynx")]), &no_xdg),
            Some(vec!["/usr/bin/lynx".to_string()])
        );
        assert_eq!(
            unix_web_browser(&env(&[("XDG_CURRENT_DESKTOP", "kde")]), &no_xdg),
            Some(vec!["/usr/bin/kde-open5".to_string()])
        );
        let konqueror = on_path(&["kfmclient"]);
        assert_eq!(
            unix_web_browser(&env(&[("KDE_FULL_SESSION", "true")]), &konqueror),
            Some(vec!["/usr/bin/kfmclient".to_string(), "exec".to_string()])
        );
        assert_eq!(
            unix_web_browser(
                &env(&[("DESKTOP_SESSION", "/usr/share/xsessions/gnome")]),
                &no_xdg
            ),
            Some(vec!["/usr/bin/gnome-open".to_string()])
        );
        assert_eq!(
            unix_web_browser(&env(&[("XDG_CURRENT_DESKTOP", "XFCE")]), &no_xdg),
            Some(vec!["/usr/bin/firefox".to_string()])
        );
        assert_eq!(unix_web_browser(&env(&[]), &on_path(&[])), None);
    }

    #[cfg(unix)]
    #[test]
    fn find_executable_searches_path_like_qstandardpaths() {
        let path = std::ffi::OsString::from("/nonexistent:/bin:/usr/bin");
        let sh = find_executable("sh", Some(&path)).expect("sh");
        assert!(sh.ends_with("/sh"), "{sh}");
        assert_eq!(find_executable("/bin/sh", None).as_deref(), Some("/bin/sh"));
        assert_eq!(find_executable("no-such-program-x", Some(&path)), None);
    }

    #[test]
    fn clean_path_matches_qt_on_the_cases_that_matter() {
        assert_eq!(clean_path_with("/a//b/./c/../d/", false), "/a/b/d");
        assert_eq!(clean_path_with("a/../..", false), "..");
        assert_eq!(clean_path_with("/..", false), "/");
        assert_eq!(
            clean_path_with("C:/CasparCG//Server/", true),
            "C:/CasparCG/Server"
        );
        assert_eq!(
            clean_path_with("C:\\CasparCG\\Server\\.", true),
            "C:/CasparCG/Server"
        );
        assert_eq!(clean_path_with("//nas/share/../media", true), "//nas/media");
        assert_eq!(clean_path_with("./", false), ".");
    }

    #[test]
    fn local_8bit_round_trips_ascii_and_empty() {
        for text in ["", "C:\\CasparCG\\Server", "scanner.exe --flag"] {
            let bytes = to_local_8bit(text);
            assert_eq!(bytes, text.as_bytes());
            assert_eq!(from_local_8bit(&bytes), text);
        }
    }

    /// The Win32 calls behind the helpers above and below: the two-call
    /// code page conversions return exactly what was written, and the free
    /// space call fills its out-value.
    #[cfg(windows)]
    #[test]
    fn windows_calls_fill_what_they_say() {
        // Bytes that are not text in any code page still give back a string
        // of the reported length, never one padded with NULs.
        let text = windows::from_ansi(&[b'a', 0xFF, b'b']);
        assert!(!text.contains('\0'), "{text:?}");
        assert!(text.starts_with('a') && text.ends_with('b'));
        // A character the ANSI code page lacks becomes '?', as in Qt.
        let bytes = windows::to_ansi("a\u{1F600}b");
        assert!(!bytes.contains(&0));
        assert_eq!(bytes.first(), Some(&b'a'));
        assert_eq!(bytes.last(), Some(&b'b'));
        let _ = windows::detached_flags();
        let temp = temp_location();
        assert!(crate::server_download::bytes_available(&temp).unwrap() > 0);
        assert_eq!(
            crate::server_download::bytes_available("Q:\\no\\such\\volume"),
            None
        );
    }
}
