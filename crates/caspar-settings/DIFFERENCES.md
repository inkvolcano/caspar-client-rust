# caspar-settings: differences from Qt and the original

Item 32 asked for the client's QSettings, layout state and panel placement as
stored in the registry (Windows) and plists (macOS). Reading the original
shows the client keeps none of that there: every client setting, the layout
rows and the named layout presets are in `~/.CasparCG/Client/Database.s3db`
on every platform, and only the Push tool uses `QSettings`. So a venue keeps
its layout by keeping that folder (read by `caspar-db`), and this crate
covers the Push tool's QSettings in all three native formats, the data
folder's location, and the layout preset JSON.

## Checked against Qt (byte for byte, `oracle/settings/`)

INI reading and writing, `variantToString`/`stringToVariant`, `@Variant`
`QDataStream` payloads for lists and maps, `QVariant(double).toString()`,
`QJsonDocument` compact output, `LayoutPreset::keysFor/serialise/deserialise/
sanitiseName/sameName`, and `PushWindow::loadSettings`' reading of saved
targets.

## Random differential test (`tests/differential_formats.rs`)

Random settings trees (nested groups, string lists, variant lists and maps,
byte arrays, unicode keys, every number type) and random hand-edited INI
files go through this crate and through Qt 6.4's own `QSettings`
(`oracle/settings/differential/`). INI files written by either, or by both
taking turns, must be byte for byte the same, and both must read back the
same keys, values, groups and status. The `Settings differential` workflow
runs it on Linux (INI) and against the registry (Windows) and preferences
(macOS); 40 cases per kind are saved as golden files for runs without Qt.

It found, and this crate now matches Qt in: `QRect`/`QSize`/`QPoint` and
`float` inside a `@Variant` (they were streamed as text and as `double`);
UTF-8 in values and keys, decoded as Qt 6's stateful decoder decodes it (a
byte order mark is dropped only at the start of a value); what Qt
makes of a damaged `@Variant` payload (zeros, empty strings and emptied
containers rather than keeping the bytes); a format error inside a section
counting only once Qt parses that section; removing a group leaving keys of
a nested `[a/b]` section Qt had not parsed yet; the key `"/"` reading the
entry stored under the empty key; two keys that write to the same line
(`=x` and `\=x`) giving one line; and `@Rect(1 2)x)` style arguments.

## Worked from Qt's source, not run against it

The Linux oracle cannot run Qt's registry or CFPreferences backends (the
differential workflow does, on Windows and macOS runners). The registry
encoding (`qsettings_win.cpp`) and plist mapping (`qsettings_mac.cpp`)
are ported line by line and tested against expectations worked from that
source (`tests/native_formats.rs`). The Windows and macOS backends compile in
CI-less cross checks (`cargo check --target x86_64-pc-windows-msvc` and
`x86_64-apple-darwin`) but have not been run on those systems yet.

## Differences

- **INI files on Windows.** Qt on Windows matches INI keys case-insensitively
  and keeps the file's original key order. This crate behaves as Qt does on
  macOS and Linux (case-sensitive, sorted) everywhere, with `\r\n` line ends on
  Windows. Nothing in the client uses an INI file on Windows; the Push tool
  uses the registry there. <!-- difference: settings/ini-files-windows -->
- **Fallback files and keys.** Qt also reads `~/.config/CasparCG.conf` and
  `/etc/xdg/...` (Linux) for a key the application file lacks. This crate reads
  only the application file on Linux. The registry and macOS backends do search
  the organisation fallbacks as Qt does. <!-- difference: settings/fallback-files-keys -->
- **No lock file.** Qt takes `<file>.lock` while writing an INI file. This
  crate rereads the file and merges its changes before writing, then replaces
  it atomically, but does not take the lock. <!-- difference: settings/no-lock-file -->
- **Null and empty strings.** Inside a `@Variant(...)` payload an empty string
  is streamed as a null `QString`, which is what `QString()` gives; Qt would
  stream `QString("")` with length 0. Both read back as an empty string. <!-- difference: settings/null-empty-strings -->
- **Dates.** A plist `<date>` is read as its ISO 8601 text; Qt gives a
  `QDateTime`. `@DateTime(...)` INI values are kept as opaque bytes and written
  back unchanged. <!-- difference: settings/dates -->
- **Integers from CFPreferences.** A number that fits a C `int` is read as one,
  others as 64-bit. Qt reads `int` only when CFNumber reports `kCFNumberIntType`.
  `toInt()`/`toString()` give the same either way. <!-- difference: settings/integers-from-cfpreferences -->
- **JSON parsing** is Qt's own parser (`caspar_common::qt_json`), and the
  oracle replays saved targets with odd numbers, escapes, a BOM and invalid
  documents. One corner differs: a lone surrogate escape (`"\ud83c"`) reads
  as U+FFFD, where Qt keeps the lone UTF-16 code unit in its `QString`.
  Not matched because a Rust `String` cannot hold a lone surrogate, and
  carrying UTF-16 units instead would change `caspar_common::qt_json`'s
  value type for every crate that uses it. What anyone sees is the same:
  Qt draws the lone unit as a replacement glyph, and when the Push tool saves
  again Qt's UTF-8 conversion writes it as `?` where the port writes U+FFFD.
  Only a hand-edited settings file can contain one. <!-- difference: settings/json-parsing -->
- **One process, one file, two `QSettings`.** Inside one process Qt shares
  a cache per file: a second `QSettings` on a file the first one wrote sees
  the values with the types they were set with (an `int` stays an `int`)
  and the keys as they were spelled, until the file changes on disk. This
  crate reads the file again, so it sees what the file says (the `int` is
  the string `"42"`), which is what any other process, Qt's included, sees.
  `toInt()`/`toString()` give the same either way. <!-- difference: settings/one-process-one-file-two-qsettings -->
- **`@DateTime(...)` and types this crate does not decode.** A `@Variant`
  holding a `QDateTime`, `QUrl`, `QColor` or another type Qt streams but this
  crate does not model is kept byte for byte, so it is written back
  unchanged. Qt decodes and re-encodes it, which gives the same bytes for
  anything Qt wrote, but can change a hand-made payload. A QtCore-only Qt
  reads QtGui types (`QColor`...) and user types as invalid; the client links
  QtGui, so they are kept. <!-- difference: settings/datetime-types-crate-does-not-decode -->
- **Null byte arrays inside `@Variant(...)`.** Qt streams a null
  `QByteArray()` as length `0xffffffff` and an empty one as 0. This crate has
  one empty byte array and streams it as 0. Both read back as empty. <!-- difference: settings/null-byte-arrays-inside-variant -->
- **`QDir::homePath()` on Windows** comes from `%USERPROFILE%` (then
  `%HOMEDRIVE%%HOMEPATH%`, `%HOME%`) rather than asking the system for the
  profile directory as Qt does first; they agree unless the variable was
  changed. <!-- difference: settings/qdir-homepath-windows -->
