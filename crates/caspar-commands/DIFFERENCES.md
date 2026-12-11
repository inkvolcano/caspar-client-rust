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
  comment in `pasteXml` says it means to do. <!-- difference: commands/unknown-item-type-skipped -->
- **The registries are not global.** `CloneGroupRegistry` and
  `TriggerBankRegistry` are owned by whoever owns the rows and hold the rows'
  keys rather than pointers. `AbstractCommand::setCloneGroupId` registering
  itself is `CloneGroupRegistry::set_clone_group_id`; a command read from a
  file is registered by `register_items` (the original registers inside
  `readProperties`). `QObject::destroyed` is a call to `unregister`. <!-- difference: commands/registries-not-global -->
- **Group members sync in the order they joined.** The original iterates a
  `QSet`, so the order is its hash order; it only matters when reading a
  member fails, which stops the sync of the members after it in both. <!-- difference: commands/group-members-sync-order-they-joined -->
- **Signals are a queue.** Setters push the signal names a `QSignalSpy` would
  see; the owner takes them with `take_signals()`. `blockSignals` is
  `signals.set_blocked`. A clone of a command starts with no pending signals,
  and signals take no part in equality. Reading a row from a file drains the
  queue, since nothing listens before the row exists. <!-- difference: commands/signals-queue -->
- **The parser reads Unicode scalar values.** Boost reads the file as
  `wchar_t`, which is UTF-32 on Linux and macOS and UTF-16 on Windows. The port
  behaves as Linux: on Windows the original sees a character outside the BMP as
  two surrogates, which only changes how a malformed numeric reference next to
  one reads. <!-- difference: commands/parser-reads-unicode-scalar-values -->
- **XML nested deeper than 256 elements is an error.** RapidXML recurses
  once per level with no limit, so pasting or opening a few hundred kilobytes
  of nested tags overflows the stack and aborts the client mid-show. The port
  stops at `ptree::MAX_DEPTH` (a rundown nests about ten levels) and reports a
  parse error, as for any other malformed XML
  (`deeply_nested_elements_are_an_error_not_a_stack_overflow`). <!-- difference: commands/xml-nesting-limit -->
- **The active animation is driven by the caller's clock.** `ActiveAnimation`
  returns the stylesheet for a time since start instead of running a
  `QPropertyAnimation` that writes into a widget. <!-- difference: commands/active-animation-driven-caller-s-clock -->
- **`KeyValueModel` is local** to this crate (caspar-db has the database
  side's copy of the same 4 fields); they can merge when a crate depends on
  both. <!-- difference: commands/keyvaluemodel-local (no test: where a type lives, no behaviour) -->

- **Reading template data and HTTP rows replaces the rows a command has.**
  `HttpGetCommand`, `HttpPostCommand` and `TemplateCommand` clear their
  key/value rows before reading `<httpdata>` / `<templatedata>`; the original
  appends to them, so every clone-group sync (an edit to a linked clone,
  opening a rundown with linked clones) added another copy of the siblings'
  rows (known issue 29). nick decided to fix both clients (decision Q2a). A
  rundown already saved with duplicate rows keeps them until it is edited.
  Paste Item Properties reads the same way: with data, the target gets the
  source's rows instead of both; No Data keeps a template's and now also an
  HTTP item's own rows (the original kept HTTP rows only because it
  appended). <!-- difference: commands/reading-template-http-rows-replaces-rows-there -->

Kept on purpose, though they look like bugs:

- `TemplateCommand` reads `autoplay` without its setter's signals. <!-- difference: commands/templatecommand-reads-autoplay-without-setter-s -->
- Several commands fall back to the misspelt `transtitionDuration` when
  `transitionDuration` is absent, and some do not (as in the original, per
  command). <!-- difference: commands/several-commands-fall-back-misspelt-transtitionduration -->
- A clone-group sync goes through XML, so floats lose precision past `%g`'s six
  digits exactly as in the original. <!-- difference: commands/clone-group-sync-goes-through-xml -->
- `TemplateCommandTest::xmlRoundtripAllProperties` fails in the original
  (hotkey index 1 with one invoke is refused); the ported test asserts what
  the original does. <!-- difference: commands/templatecommandtest-xmlroundtripallproperties-fails-original-hotkey-index -->
- `-0` and other negative zeros read as `0` (the original's `get<float>`
  never gives a negative zero). <!-- difference: commands/0-other-negative-zeros-read-0 -->
- `<grid>` out of `int` range (or NaN) reads as `INT_MIN`. This matches the
  x86-64 builds of the original. The original casts a float to `int`, which is
  undefined out of range: x86-64 (`cvttss2si`) gives `INT_MIN`, while its
  arm64 builds (macOS Apple Silicon, Windows ARM64) saturate to
  `INT_MAX`/`INT_MIN` by sign and give 0 for NaN. So the original writes
  different files on Intel and Apple Silicon; the port follows x86-64 on every
  platform, where most venues run. The `rundown_diff` oracle golden is
  written only on x86-64 (item 166). <!-- difference: commands/grid-out-int-range-or-nan -->

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). Members with no
Rust counterpart, and why:

- `CloneGroupRegistry::getInstance`, `TriggerBankRegistry::getInstance`: the registries are not
  global (see above); the owner of the rows holds one. For trigger banks that is
  `caspar_rundown::banks::TriggerBanks`, shared by every open rundown. For clone groups it is
  `caspar_rundown::CloneSync`, which the window's `CoreRundownVm` keeps for all its tabs, so
  editing one clone updates its siblings in every tab (`RundownWidgetHelper.h:571`). <!-- difference: commands/clonegroupregistry-getinstance-triggerbankregistry-getinstance-registries-not -->
- `AbstractProperties::*`: a two-method interface (`readProperties`, `writeProperties`). Every
  command type has both as inherent methods and `Command` dispatches them, so no trait is needed. <!-- difference: commands/abstractproperties-two-method-interface-readproperties-writeproperties -->
- `AbstractPlayoutCommand::*`: the interface the rundown *widgets* implement. Its one method,
  `executeCommand(type)`, is `caspar_rundown::Effect::Execute` and each item type's `execute` in
  caspar-playout. <!-- difference: commands/abstractplayoutcommand-interface-rundown-widgets-implement-one -->
- `DeckLinkInputCommand::resetDevice`, `DeckLinkInputCommand::resetFormat`: signals the original
  declares but never emits or connects. <!-- difference: commands/decklinkinputcommand-resetdevice-decklinkinputcommand-resetformat-signals-original -->
