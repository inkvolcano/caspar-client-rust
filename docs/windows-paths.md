# Windows paths: what each client does

Work item 132. `crates/caspar-client/tests/windows_paths/` runs the client's
file handling in seven kinds of folder and checks the result. The whole suite
runs on every OS in `cargo test`; CI also runs it by name on `windows-latest`,
where the UNC, read-only-attribute, sharing-lock and batch-script cases run
for real.

Run it: `cargo test -p caspar-client --test windows_paths`.

## The folders

| Place | Example | What it catches |
|---|---|---|
| Plain | `%TEMP%\.tmpXXXX\Shows` | the baseline |
| Non-ASCII | `...\Jürgen Müller\日本語 ショー 🎬 Ωμέγα` | user profiles and show names outside the code page; a character outside the BMP |
| Specials | `...\100% Show & Co (Final) [v2] it's ^ok! #1 ~ =;,` | characters `cmd.exe`, PowerShell and `QString::arg` treat specially |
| OneDrive | `...\OneDrive - Contoso Ltd\Documents\Shows` | the folder Known Folder Move redirects Documents to |
| Long | six 53-character folders, more than 300 characters before a file name | `MAX_PATH` (260) |
| UNC | `\\localhost\C$\...` (Qt form `//localhost/C$/...`) | rundowns and profiles on a share |
| Read-only / held open | the read-only attribute, a read-only folder (Unix), a file another program holds open without sharing it | sync clients and virus scanners |

The specials folder also holds `50%D`, so a `%` that survived into the
`for /d %%D` line would show up as a substituted variable. A drive-root
installation (`subst` drive) is run on Windows as well.

Rundown names in those folders are awkward too: `Nachrichten 20 Uhr – Ü 🎬`,
`Show %1 & 'Co' (100%)`, and a 251-character name, the longest a `.xml`
file can have.

## What is checked

For each place, with the profile (home) in that place as well:

- **Rundowns:** Save (the extension added), the recent list, Save As and Open
  starting in the rundown's folder, Open by native path (`C:\...` with
  backslashes, as from the command line or a drop), a version kept on the
  next save.
- **Recovery:** auto-save copies written, offered after a "crash", and
  reopened as the right rundown, with the original file untouched.
- **Database:** the settings database opened and created under that profile,
  and the recent list and a setting holding the path still there after a
  restart.
- **Updater:** the update, put-back and restart scripts carry every path
  intact (checked as cmd.exe will read them). On Windows they are run:
  the build is replaced, the settings database copied beside the backup,
  the previous build put back, and each script starts the right executable.
- **Read-only and held open:** a read-only rundown on Windows, and one another
  program holds open, fail to save with a warning and keep their content; a
  read-only folder on Unix leaves nothing half-written; the next save after
  the other program lets go works.

## Differences from the C++ client

The C++ client (Qt 6) is fine with non-ASCII names, long paths and UNC paths
for rundowns: Qt adds the `\\?\` prefix itself, and so does Rust's standard
library. Where they differ:

| Case | C++ client | Rust client |
|---|---|---|
| Update with the installation, download or profile under a non-ASCII name (`C:\Users\Jürgen\...`) | the scripts are written in UTF-8 (update, put back) or the ANSI code page (restart), but `cmd.exe` reads them in the OEM code page: the installation is not found and the update fails, or the database copy is skipped | a script that holds non-ASCII starts with `chcp 65001` and is UTF-8; ASCII scripts are byte for byte the C++ ones |
| `%` in any of those paths (`100% Show`) | `cmd.exe` expands it as a variable, so the path is wrong | doubled (`%%`) |
| `&`, `^`, `<`, `>`, `|` in the updater's own path | its "run this file again" line runs part of the path as a command | escaped with `^` |
| Any of `& < > ( ) @ ^` in the folder the script is in (`C:\Users\R&D`) | started with `cmd.exe /c "<script>"`, whose quotes cmd takes off again for such a path: no script is found and nothing is updated | started with `/s /c ""<script>""`, which keeps the path's own quotes |
| An installation at a drive root (`D:\`) | robocopy reads `"D:\"` as an escaped quote and the backup and install steps get the wrong arguments | written as `D:\.` |
| `'` in the download's path (`C:\Users\O'Brien`) | the PowerShell unpack command breaks | PowerShell reads both paths from the environment |
| A rundown name near the 255-character limit | its recovery copy (`<name>.xml.part`) is over the limit, so it never gets one | the copy's name is cut to 200 bytes |
| Settings database path over ~240 characters | Qt passes the path to SQLite as it is, which Windows refuses past `MAX_PATH` (not tried against the C++ build) | opened through its `\\?\` form |
| Save fails (read-only, held open, share gone) | says nothing and renames the tab after the unwritten file | warns, keeps the tab's file (already in `caspar-rundown-io/DIFFERENCES.md`) |

## Limits both clients share

- A rundown whose file name is more than 230 characters or so gets no
  versions: the version's name (`<name> yyyy-MM-dd HHmmss.xml`) or its
  folder (`<file> versions`) is over 255. Saving still works.
- `cmd.exe` cannot `rmdir` or `copy` past `MAX_PATH`, so the update scripts
  fail when the installation itself is deeper than about 200 characters
  (robocopy, which does most of the work, has no such limit). The script then
  stops before anything is replaced.
- A read-only rundown in a writable folder on macOS and Linux is replaced on
  save, as `QFile::remove` followed by a write did.
  On Windows `QFile::remove` refuses a read-only file, so the save fails.
  Rust's `std::fs::remove_file` deletes it anyway (Rust 1.86 and later), so
  saves go through `qtcompat::file::remove`, which refuses it as Qt does.
- An update started from a client that was itself started from PowerShell 7
  (`pwsh`) fails: the client hands down pwsh's `PSModulePath`, the script's
  Windows PowerShell 5.1 loads PowerShell 7's `Archive` module, and
  `Expand-Archive` stops with "Cannot find an overload for
  ExtractToDirectory". Nothing is replaced. A client started from Explorer or
  the Start menu is not affected. The tests that run the scripts drop
  `PSModulePath`, since CI's Windows steps run under pwsh.
- OneDrive files that are online-only are downloaded when opened, by Windows;
  neither client has to do anything. A file the sync client holds for a moment
  fails to save with a warning in the Rust client; save again.
