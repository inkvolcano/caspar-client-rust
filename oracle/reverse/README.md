# Reverse compatibility oracle

A venue that moves to the Rust client must be able to go back to the C++
client, with everything it saved in between. The forward oracles show that
the Rust client reads and writes what the C++ client does; this one starts
from the other end: it takes what the **Rust** client wrote and has the
**C++** client's own code read it.

```
sudo apt install qt6-base-dev qt6-5compat-dev libqt6sql6-sqlite libboost-dev
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client
oracle/reverse/build.sh /tmp/casparcg-client
```

`build.sh` builds small programs from the original's unchanged sources, runs
the Rust side through ignored tests (`cargo test --test reverse ... --ignored`)
to write what the Rust client writes, feeds that to the C++ programs, and
checks the C++ client reads it as it reads its own. Any mismatch prints a diff
and fails the script. The transcripts it keeps are what `tests/reverse.rs` in
each crate holds the Rust client to in ordinary CI, so a Rust change that the
C++ client would read differently fails `cargo test` without Qt installed.

| Part | C++ code that reads | What the Rust client wrote | Check | Transcripts |
|---|---|---|---|---|
| Database | `Core/DatabaseManager.cpp` (`db_reverse.cpp`, built like `oracle/db`) | A session through every write call into every table the client writes: Configuration, Device, Library, Thumbnail, Preset, LayoutPreset, OpenRecent, OscOutput, GpiPort, GpoPort (`crates/caspar-db/tests/reverse.rs`) | The C++ manager replays the same session: the two databases dump the same, row for row and type for type. Then the C++ client starts on the Rust database and reads every list it reads at start, the same as from its own; the Rust client reads the same too. | `crates/caspar-db/tests/reverse/` |
| Rundown XML | `Core/Commands/*` `readProperties` through `RundownTreeBaseWidget::pasteXml` (`rundown_reverse.cpp`, from `oracle/commands`) | File > Save (also rundown versions), Copy (the clipboard and every preset's value) and undo snapshots, for every rundown in `rundown.cases` opened and saved again by the Rust client, and new rows of all 46 item types, alone and in nested groups (`crates/caspar-commands/tests/reverse.rs`) | The C++ client reads each document and writes it back the same way: byte for byte what the Rust client wrote. | `crates/caspar-commands/tests/reverse/` |
| Preset files | `LibraryWidget::importPreset` (`settings_reverse.cpp preset-import`) | Export Preset files (`crates/caspar-panel-library/tests/reverse.rs`) | The C++ import stores the preset the Rust client exported, under the same name. | `crates/caspar-panel-library/tests/reverse/` |
| Push settings | Qt's `QSettings` INI reader and `PushWindow::loadSettings` (`settings_reverse.cpp`) | The Push tool's settings, and a spread of value types, as the Linux client stores them (`crates/caspar-settings/tests/reverse.rs`) | Qt reads every key, typed, as the Rust client meant it; Push shows the same targets. | `crates/caspar-settings/tests/reverse/ini/` |
| Registry, plist | Qt's `QSettings` native format on Windows and macOS | The same settings through `Settings::native` | `.github/workflows/reverse-native.yml` on Windows and macOS runners: Qt reads what the Rust client reads back. | CI artifact `reverse-native-<os>` |
| Layout presets | `Common/LayoutPreset.h` `deserialise` | `layout::capture` + `layout::serialise` for both scopes, with awkward values | The C++ client applies exactly the values the Rust client captured. | `crates/caspar-settings/tests/reverse/layout.*` |
| Rundown versions, as-run logs | `Common/RundownVersions.h`, `Common/AsRunLog.h` (`files_reverse.cpp`) | 13 saves of three rundowns; as-run files over several days (`crates/caspar-ops/tests/reverse.rs`) | The C++ versions dialog lists the Rust versions, newest first, at the right times; the C++ writer dates and expires the Rust day files. | `crates/caspar-ops/tests/reverse/` |

Not covered, because the C++ client never reads them back: the run sheet PDF,
crash dumps and bug report archives. The daily log files are read by the C++
log viewer, but their format is already held to the C++ writer byte for byte
by `oracle/log`.

The C++ programs reuse the forward oracles' sources (`#define main ...` and
`#include`), so a fix to how an oracle drives the original applies to both.
Run the forward oracle for the same area first when its golden files change.
