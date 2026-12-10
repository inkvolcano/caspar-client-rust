# Failure modes (work item 144)

What the client logs, shows and does when something it depends on is broken,
held to what the original C++ client does. Run with
`cargo test -p caspar-e2e --test failure_modes` (about 10 s: two cases wait out
SQLite's 5 s busy timeout, as both clients do).

The original's side is `golden/original.txt`, written by
`oracle/failure_modes/build.sh <casparcg-client>`, which compiles the original's
`DatabaseManager`, `parseRundownXml`, `ServerConfigXml` and the `QFile` calls
of the rundown save paths, and runs them on the files in `fixtures/`
(`db-truncated.s3db` is a new database made by the original, cut after two
pages). The other cases quote the original's texts from its source.

| Case | Original | Port | Test |
|---|---|---|---|
| Database not a database, truncated, or locked by another program | `tables()` answers none, the schema is created in it, the first `CREATE TABLE` fails: `[F] Failed to execute sql query: ..., Error: <SQLite's message> Unable to execute statement`, the client closes | Same statement, same message, returned by `open_database` and logged; the window opens on default settings and shows "Unable to open database: <message>". **Differs on purpose**: no exit | `database.rs` |
| Database locked while running (a settings write) | `[C] Failed to execute sql query: UPDATE ..., Error: database is locked Unable to fetch row`, the value is dropped | Same (fixed here: the port also tried an insert after the failed update) | `database.rs` |
| Rundown truncated, not XML, not a rundown, empty | `[W] Could not read rundown <path>: <Boost's reason>`, status "Could not read <file>", box "Could not open rundown" | Same, word for word | `rundown.rs` |
| Rundown with item types this build does not know | Skipped without a word, the rest opens | Same | `rundown.rs` |
| Media missing | A warning mark per row ("\"NAME\" was not found. ..."), and "N of M items point at media that was not found - hover a warning mark to see why" on the status bar | Same texts (`markers::scan`, `ScanResult::status_text`). The shell does not run the sweep on open yet: that belongs with the rundown tab wiring | `media.rs` |
| Server config cut short, not XML, empty or unreadable | "The file is not readable XML (<Qt's error>, line N), so it cannot be edited here. ..." in red | Same | `server_config.rs` |
| Disk full on File > Save | `QFile` takes the write and fails at `close()`, unchecked: marked saved, empty file left | Says "Could not save <file>" and "<path> could not be written.", stays unsaved. **Differs on purpose** (caspar-rundown-io DIFFERENCES.md) | `disk_full.rs` |
| Disk full on auto-save | Renames the empty `.part` over the last good recovery copy | Keeps the last good copy, removes the `.part`. **Differs on purpose** | `disk_full.rs` |
| No NDI runtime | `NDI: <why>` warning, panel shows "NDI Runtime not installed" and the download link | Same label word for word, `NDI: Failed to load <library> (...)` (the original only tries on Windows) | `ndi.rs` |
| No ffmpeg | Qt Multimedia without a backend: Qt 6.4 closes the client as the Preview panel is made (`qFatal` "QtMultimedia is not currently supported on this platform or compiler.") | The clip fails to open: "This clip could not be opened for preview." and "ffprobe could not be started (<path>): ...". **Differs on purpose**: no exit | `ffmpeg.rs` |

The full disk is made with a file size limit (`RLIMIT_FSIZE`) in a child
process, so those two run on Unix only. The NDI case also runs in a child, with
`NDI_RUNTIME_DIR_V6` pointing at an empty folder.

The C++ bugs found here are #33 and #34 in `docs/known-issues-in-cpp-client.md`.
