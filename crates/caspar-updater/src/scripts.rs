//! The Windows scripts that outlive the client: the updater, the restore and
//! the restart. Ported from `UpdateDialog::writeUpdaterScript`,
//! `UpdateDialog::writeRestoreScript` and `ClientRestart::restart`.
//!
//! Byte for byte: `tests/golden/*.cmd` are reconstructed from the original's
//! source by `oracle/updater_scripts.py` (the reconstruction
//! tools/test-updater.py uses) and these must equal them. The shipped
//! standalone updater, tools/install-update.cmd, is carried as it is.

/// What the scripts are written with. Every path is already in native form
/// (`QDir::toNativeSeparators`), as the original passes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptPaths {
    /// The installation: the folder the client's executable is in.
    pub install_dir: String,
    /// The verified package.
    pub zip: String,
    /// The updates folder, inside the installation.
    pub folder: String,
    /// The client's executable.
    pub exe: String,
    /// Where the script itself is written.
    pub script_path: String,
    /// `UpdateDialog::runningVersionText()`.
    pub running_version: String,
    /// The settings database.
    pub database_file: String,
}

/// `UpdateDialog::writeUpdaterScript`'s text.
pub fn updater_script(p: &ScriptPaths) -> String {
    let mut text = String::new();
    text += "@echo off\r\n";
    text += "setlocal\r\n";
    text += "title CasparCG Client update\r\n";
    text += "echo Updating the CasparCG Client.\r\n";
    text += "echo.\r\n";
    text += "\r\n";
    text += &format!(
        "set \"INSTALL={}\"\r\n",
        quoted(&folder_arg(&p.install_dir))
    );
    text += &format!("set \"ZIP={}\"\r\n", quoted(&p.zip));
    text += &format!("set \"WORK={}\\staged\"\r\n", quoted(&p.folder));
    text += &format!("set \"BACKUP={}\\previous\"\r\n", quoted(&p.folder));
    text += "\r\n";

    // 1. Wait for the client to actually be gone.
    push_wait_loop(&mut text, &p.script_path);

    // 2. Unpack with Expand-Archive, which every Windows 10 and later has.
    text += "echo Unpacking...\r\n";
    text += "if exist \"%WORK%\" rmdir /s /q \"%WORK%\"\r\n";
    if p.zip.contains('\'') || p.folder.contains('\'') {
        // A path with an apostrophe would end PowerShell's '...' early
        // (C:\Users\O'Brien): PowerShell reads both from the environment
        // instead, where nothing in them means anything.
        text += "powershell -NoProfile -ExecutionPolicy Bypass -Command \"Expand-Archive -LiteralPath $env:ZIP -DestinationPath $env:WORK -Force\"\r\n";
    } else {
        text += "powershell -NoProfile -ExecutionPolicy Bypass -Command \"Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%WORK%' -Force\"\r\n";
    }
    text += "if errorlevel 1 goto :unpackfailed\r\n";
    text += "\r\n";

    // 3. The package holds one folder named for the build: copy what is in it.
    text += "set \"SOURCE=%WORK%\"\r\n";
    text += "for /d %%D in (\"%WORK%\\*\") do set \"SOURCE=%%~fD\"\r\n";
    text += "if not exist \"%SOURCE%\\casparcg-client.exe\" goto :noexe\r\n";
    text += "\r\n";

    // 4. Keep what is there, excluding the updates folder inside it.
    text += "echo Backing up the current build...\r\n";
    text += "if exist \"%BACKUP%\" rmdir /s /q \"%BACKUP%\"\r\n";
    text += &format!(
        "robocopy \"%INSTALL%\" \"%BACKUP%\" /E /XD \"{}\" /NFL /NDL /NP /NJH /NJS /R:1 /W:1 >nul\r\n",
        quoted(&p.folder)
    );
    text += "if errorlevel 8 goto :backupfailed\r\n";
    text += &format!(
        "(echo {})>\"%BACKUP%\\update-backup-of.txt\"\r\n",
        p.running_version
    );
    text += &format!(
        "if exist \"{0}\" copy /y \"{0}\" \"%BACKUP%\\Database-at-update.s3db\" >nul\r\n",
        quoted(&p.database_file)
    );
    text += "\r\n";

    text += "echo Installing...\r\n";
    text += "robocopy \"%SOURCE%\" \"%INSTALL%\" /E /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul\r\n";
    text += "if errorlevel 8 goto :copyfailed\r\n";
    text += "\r\n";

    text += "echo Done. Starting the new build.\r\n";
    text += &format!("start \"\" \"{}\"\r\n", quoted(&p.exe));
    text += "exit /b 0\r\n";
    text += "\r\n";

    text += ":unpackfailed\r\n";
    text += "echo Could not unpack the download. Nothing has been changed.\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text += "\r\n";
    text += ":noexe\r\n";
    text += "echo The package does not contain casparcg-client.exe. Nothing has been changed.\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text += "\r\n";
    text += ":backupfailed\r\n";
    text += "echo Could not back up the current build, so nothing was replaced.\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text += "\r\n";
    text += ":copyfailed\r\n";
    text += "echo The copy failed. Putting the previous build back...\r\n";
    text += "robocopy \"%BACKUP%\" \"%INSTALL%\" /E /XF update-backup-of.txt Database-at-update.s3db /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul\r\n";
    text += "if errorlevel 8 (\r\n";
    text += "  echo The restore ALSO failed. The previous build is in:\r\n";
    text += "  echo   %BACKUP%\r\n";
    text += ") else (\r\n";
    text += "  echo The previous build is back. Nothing has changed.\r\n";
    text += ")\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text
}

/// The wait for casparcg-client.exe to be gone, the same in both scripts.
fn push_wait_loop(text: &mut String, script_path: &str) {
    *text += "echo Waiting for the client to close...\r\n";
    *text += "set /a TRIES=0\r\n";
    *text += ":waitloop\r\n";
    *text += "set /a TRIES+=1\r\n";
    *text += "if %TRIES% GTR 60 goto :stillrunning\r\n";
    *text += "tasklist /fi \"IMAGENAME eq casparcg-client.exe\" 2>nul | find /i \"casparcg-client.exe\" >nul\r\n";
    *text += "if errorlevel 1 goto :closed\r\n";
    *text += "ping -n 2 127.0.0.1 >nul\r\n";
    *text += "goto :waitloop\r\n";
    *text += "\r\n";
    *text += ":stillrunning\r\n";
    *text += "echo The client is still running after a minute. Nothing has been changed.\r\n";
    *text += "echo Close it and run this file again:\r\n";
    *text += &format!("echo   {}\r\n", echoed(script_path));
    *text += "pause\r\n";
    *text += "exit /b 1\r\n";
    *text += "\r\n";
    *text += ":closed\r\n";
}

/// `UpdateDialog::writeRestoreScript`'s text. Uses `install_dir`, `folder`,
/// `exe`, `script_path` and `running_version`.
pub fn restore_script(p: &ScriptPaths) -> String {
    let mut text = String::new();
    text += "@echo off\r\n";
    text += "setlocal\r\n";
    text += "title CasparCG Client - put back the previous build\r\n";
    text += "echo Putting back the previous CasparCG Client build.\r\n";
    text += "echo.\r\n";
    text += "\r\n";
    text += &format!(
        "set \"INSTALL={}\"\r\n",
        quoted(&folder_arg(&p.install_dir))
    );
    text += &format!("set \"BACKUP={}\\previous\"\r\n", quoted(&p.folder));
    text += &format!("set \"SWAP={}\\replaced\"\r\n", quoted(&p.folder));
    text += "\r\n";

    push_wait_loop(&mut text, &p.script_path);
    text += "if not exist \"%BACKUP%\\casparcg-client.exe\" goto :nobackup\r\n";
    text += "\r\n";

    // 1. Keep the build being replaced, named, so the two trade places.
    text += "echo Keeping the build being replaced...\r\n";
    text += "if exist \"%SWAP%\" rmdir /s /q \"%SWAP%\"\r\n";
    text += &format!(
        "robocopy \"%INSTALL%\" \"%SWAP%\" /E /XD \"{}\" /NFL /NDL /NP /NJH /NJS /R:1 /W:1 >nul\r\n",
        quoted(&p.folder)
    );
    text += "if errorlevel 8 goto :keepfailed\r\n";
    text += &format!(
        "(echo {})>\"%SWAP%\\update-backup-of.txt\"\r\n",
        p.running_version
    );
    text += "\r\n";

    // 2. Put the kept build back.
    text += "echo Putting the previous build back...\r\n";
    text += "robocopy \"%BACKUP%\" \"%INSTALL%\" /E /XF update-backup-of.txt Database-at-update.s3db /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul\r\n";
    text += "if errorlevel 8 goto :copyfailed\r\n";
    text += "\r\n";

    // 3. Trade places.
    text += "rmdir /s /q \"%BACKUP%\"\r\n";
    text += "move \"%SWAP%\" \"%BACKUP%\" >nul\r\n";
    text += "if errorlevel 1 echo The replaced build could not be renamed and is in %SWAP%.\r\n";
    text += "\r\n";

    text += "echo Done. Starting the previous build.\r\n";
    text += &format!("start \"\" \"{}\"\r\n", quoted(&p.exe));
    text += "exit /b 0\r\n";
    text += "\r\n";

    text += ":nobackup\r\n";
    text += "echo There is no previous build kept in %BACKUP%. Nothing has been changed.\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text += "\r\n";
    text += ":keepfailed\r\n";
    text += "echo Could not keep a copy of the build being replaced, so nothing was changed.\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text += "\r\n";
    text += ":copyfailed\r\n";
    text += "echo The copy failed. Putting the build that was running back...\r\n";
    text += "robocopy \"%SWAP%\" \"%INSTALL%\" /E /XF update-backup-of.txt /NFL /NDL /NP /NJH /NJS /R:3 /W:2 >nul\r\n";
    text += "if errorlevel 8 (\r\n";
    text += "  echo That ALSO failed. The build that was running is in:\r\n";
    text += "  echo   %SWAP%\r\n";
    text += ") else (\r\n";
    text += "  echo The build that was running is back. Nothing has changed.\r\n";
    text += ")\r\n";
    text += "pause\r\n";
    text += "exit /b 1\r\n";
    text
}

/// `ClientRestart::restart`'s script: wait for this process, by its id, for
/// up to a minute, then start the client from where it ran.
pub fn restart_script(exe: &str, pid: u32) -> String {
    let mut text = String::new();
    text += "@echo off\r\n";
    text += "set /a TRIES=0\r\n";
    text += ":wait\r\n";
    text += "set /a TRIES+=1\r\n";
    text += "if %TRIES% GTR 60 exit /b 1\r\n";
    text += &format!("tasklist /fi \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul\r\n");
    text += "if errorlevel 1 goto :start\r\n";
    text += "ping -n 2 127.0.0.1 >nul\r\n";
    text += "goto :wait\r\n";
    text += ":start\r\n";
    text += &format!("start \"\" \"{}\"\r\n", quoted(exe));
    text
}

/// A path inside double quotes in a batch file. Only `%` means anything
/// there (`%1`, `%PATH%`): doubled, cmd.exe reads it back as one. A path
/// without `%` is unchanged, so ordinary paths give the C++ client's bytes.
fn quoted(path: &str) -> String {
    path.replace('%', "%%")
}

/// A folder that robocopy gets as `"%INSTALL%"`. An installation at a drive
/// root is `D:\`, and robocopy's argument parsing reads the `\"` that makes
/// as an escaped quote, which swallows the next argument (the original has
/// the same fault). `D:\.` is the same folder without the trailing
/// backslash; every other path is unchanged.
fn folder_arg(path: &str) -> String {
    if path.ends_with('\\') {
        format!("{path}.")
    } else {
        path.to_string()
    }
}

/// A path after `echo`, outside quotes: `&`, `|`, `<`, `>` and `^` would
/// end the line or redirect it (`C:\Shows & Co` ran `Co\...` as a
/// command), so each is escaped with `^`, and `%` is doubled.
fn echoed(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            '&' | '|' | '<' | '>' | '^' => {
                out.push('^');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out
}

/// The bytes a script is written with. cmd.exe reads a batch file in the
/// console's OEM code page (437, 850, ...), which neither the C++ client's
/// UTF-8 (`toUtf8`, the updater and restore) nor its ANSI (`toLocal8Bit`,
/// the restart) is: an installation under `C:\Users\Jürgen` was not found.
/// An all-ASCII script, which is every ordinary path, is written unchanged.
/// Otherwise the script switches the console to UTF-8 (`chcp 65001`) on its
/// second line, before any path, and is written as UTF-8; cmd.exe decodes
/// each line as it reaches it, so everything after that line is read right.
pub fn to_cmd_file(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let at = text.find("\r\n").map_or(0, |end| end + 2);
    let mut out = String::with_capacity(text.len() + 17);
    out.push_str(&text[..at]);
    out.push_str("chcp 65001 >nul\r\n");
    out.push_str(&text[at..]);
    out.into_bytes()
}

/// tools/install-update.cmd, the standalone updater published with every
/// release for clients older than build 210. Carried unchanged.
pub const INSTALL_UPDATE_CMD: &[u8] = include_bytes!("../assets/install-update.cmd");
