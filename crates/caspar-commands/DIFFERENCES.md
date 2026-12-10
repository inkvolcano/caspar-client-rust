# caspar-commands: deliberate differences from the C++ client

Checked by `oracle/commands/build.sh`, which compiles the original's
`Core/Commands`, `CloneGroupRegistry` and `KeyValueModel` with Boost 1.83 and
Qt 6.4 and records what they do in `tests/golden/`; `tests/golden.rs` replays
every case and the output matches byte for byte (XML read and typed reads,
XML write, rundowns opened and saved again, template data, premultiplied
colours).

- **An unknown item type is skipped.** The original's paste looks the type up
  in `RundownItemFactory`, gets a null widget for a type it does not know and
  dereferences it, so a rundown with one (say from a newer client) crashes the
  client. The port leaves the row out and reads the rest, which is what the
  comment in `pasteXml` says it means to do.
- **The registries are not global.** `CloneGroupRegistry` and
  `TriggerBankRegistry` are owned by whoever owns the rows and hold the rows'
  keys rather than pointers. `AbstractCommand::setCloneGroupId` registering
  itself is `CloneGroupRegistry::set_clone_group_id`; a command read from a
  file is registered by `register_items` (the original registers inside
  `readProperties`). `QObject::destroyed` is a call to `unregister`.
- **Group members sync in the order they joined.** The original iterates a
  `QSet`, so the order is its hash order; it only matters when reading a
  member fails, which stops the sync of the members after it in both.
- **Signals are a queue.** Setters push the signal names a `QSignalSpy` would
  see; the owner takes them with `take_signals()`. `blockSignals` is
  `signals.set_blocked`. A clone of a command starts with no pending signals,
  and signals take no part in equality. Reading a row from a file drains the
  queue, since nothing listens before the row exists.
- **The parser reads Unicode scalar values.** Boost reads the file as
  `wchar_t`, which is UTF-32 on Linux and macOS and UTF-16 on Windows. The port
  behaves as Linux: on Windows the original sees a character outside the BMP as
  two surrogates, which only changes how a malformed numeric reference next to
  one reads.
- **The active animation is driven by the caller's clock.** `ActiveAnimation`
  returns the stylesheet for a time since start instead of running a
  `QPropertyAnimation` that writes into a widget.
- **`KeyValueModel` is local** to this crate (caspar-db has the database
  side's copy of the same 4 fields); they can merge when a crate depends on
  both.

Kept on purpose, though they look like bugs:

- `HttpGetCommand`, `HttpPostCommand` and `TemplateCommand` append the rows they
  read to the rows they have, so a clone-group sync duplicates them.
- `TemplateCommand` reads `autoplay` without its setter's signals.
- Several commands fall back to the misspelt `transtitionDuration` when
  `transitionDuration` is absent, and some do not (as in the original, per
  command).
- A clone-group sync goes through XML, so floats lose precision past `%g`'s six
  digits exactly as in the original.
- `TemplateCommandTest::xmlRoundtripAllProperties` fails in the original
  (hotkey index 1 with one invoke is refused); the ported test asserts what
  the original does.
- `-0` and other negative zeros read as `0` (the original's `get<float>`
  never gives a negative zero).
- `<grid>` out of `int` range (or NaN) reads as `INT_MIN`. This matches the
  x86-64 builds of the original. The original casts a float to `int`, which is
  undefined out of range: x86-64 (`cvttss2si`) gives `INT_MIN`, while its
  arm64 builds (macOS Apple Silicon, Windows ARM64) saturate to
  `INT_MAX`/`INT_MIN` by sign and give 0 for NaN. So the original writes
  different files on Intel and Apple Silicon; the port follows x86-64 on every
  platform, where most venues run. The `rundown_diff` oracle golden is
  written only on x86-64 (item 166).

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). Members with no
Rust counterpart, and why:

- `CloneGroupRegistry::getInstance`, `TriggerBankRegistry::getInstance`: the registries are not
  global (see above); the owner of the rows holds one. For trigger banks that is
  `caspar_rundown::banks::TriggerBanks`, shared by every open rundown. Nothing in the shell
  holds a `CloneGroupRegistry` yet, so editing one clone does not update its siblings in the
  running client (`RundownWidgetHelper.h:571`); see `docs/method-parity.md`, *Follow-ups*.
- `AbstractProperties::*`: a two-method interface (`readProperties`, `writeProperties`). Every
  command type has both as inherent methods and `Command` dispatches them, so no trait is needed.
- `AbstractPlayoutCommand::*`: the interface the rundown *widgets* implement. Its one method,
  `executeCommand(type)`, is `caspar_rundown::Effect::Execute` and each item type's `execute` in
  caspar-playout.
- `DeckLinkInputCommand::resetDevice`, `DeckLinkInputCommand::resetFormat`: signals the original
  declares but never emits or connects.
