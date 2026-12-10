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

## Worked from Qt's source, not run against it

The Linux oracle cannot run Qt's registry or CFPreferences backends. The
registry encoding (`qsettings_win.cpp`) and plist mapping (`qsettings_mac.cpp`)
are ported line by line and tested against expectations worked from that
source (`tests/native_formats.rs`). The Windows and macOS backends compile in
CI-less cross checks (`cargo check --target x86_64-pc-windows-msvc` and
`x86_64-apple-darwin`) but have not been run on those systems yet.

## Differences

- **INI files on Windows.** Qt on Windows matches INI keys case-insensitively
  and keeps the file's original key order. This crate behaves as Qt does on
  macOS and Linux (case-sensitive, sorted) everywhere, with `\r\n` line ends on
  Windows. Nothing in the client uses an INI file on Windows; the Push tool
  uses the registry there.
- **Fallback files and keys.** Qt also reads `~/.config/CasparCG.conf` and
  `/etc/xdg/...` (Linux) for a key the application file lacks. This crate reads
  only the application file on Linux. The registry and macOS backends do search
  the organisation fallbacks as Qt does.
- **No lock file.** Qt takes `<file>.lock` while writing an INI file. This
  crate rereads the file and merges its changes before writing, then replaces
  it atomically, but does not take the lock.
- **Null and empty strings.** Inside a `@Variant(...)` payload an empty string
  is streamed as a null `QString`, which is what `QString()` gives; Qt would
  stream `QString("")` with length 0. Both read back as an empty string.
- **Dates.** A plist `<date>` is read as its ISO 8601 text; Qt gives a
  `QDateTime`. `@DateTime(...)` INI values are kept as opaque bytes and written
  back unchanged.
- **Integers from CFPreferences.** A number that fits a C `int` is read as one,
  others as 64-bit. Qt reads `int` only when CFNumber reports `kCFNumberIntType`.
  `toInt()`/`toString()` give the same either way.
- **JSON parsing** is Qt's own parser (`caspar_common::qt_json`), and the
  oracle replays saved targets with odd numbers, escapes, a BOM and invalid
  documents. One corner differs: a lone surrogate escape (`"\ud83c"`) reads
  as U+FFFD, where Qt keeps the lone UTF-16 code unit in its `QString`.
  Not matched because a Rust `String` cannot hold a lone surrogate, and
  carrying UTF-16 units instead would change `caspar_common::qt_json`'s
  value type for every crate that uses it. What anyone sees is the same:
  Qt draws the lone unit as a replacement glyph, and when the Push tool saves
  again Qt's UTF-8 conversion writes it as `?` where the port writes U+FFFD.
  Only a hand-edited settings file can contain one.
- **Lossy UTF-8.** Invalid UTF-8 in an INI value becomes U+FFFD per invalid
  sequence (`String::from_utf8_lossy`); Qt's decoder substitutes per byte in
  some truncated sequences.
- **`QDir::homePath()` on Windows** comes from `%USERPROFILE%` (then
  `%HOMEDRIVE%%HOMEPATH%`, `%HOME%`) rather than asking the system for the
  profile directory as Qt does first; they agree unless the variable was
  changed.
