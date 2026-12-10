# caspar-rundown-io: deliberate differences from the original

Port of the file handling in `Widgets/Rundown/RundownTreeWidget.cpp`
(`openRundown`, `saveRundown`, `checkForSave`, `writeAutoSaveCopy`,
`openAutoSaveCopy`), `Widgets/Rundown/RundownWidget.cpp` (`autoSave*`,
`pendingAutoSaves`, `clearAutoSaves`, `autoSaveTick`, `checkForSaveBeforeQuit`,
`deleteTabFromPane`'s prompt, `openRundown`'s choice of file) and
`MainWindow::offerAutoSaveRecovery` (work item 49).

Files, folders and names are the original's on every operating system:
recovery copies in `<home>/.CasparCG/Client/AutoSave/<stem>.xml` with the
`<!-- casparcg-client autosave of: ... -->` first line, versions in
`<rundown> versions/`, recent rundowns in the database's `OpenRecent` table.
Either client recovers the other's copies.

## Behaviour

Each of these is a section of `tests/scenario.txt` whose output is pinned in
`tests/golden/differences.txt` and checked to differ from the original's.

- **A save that cannot be written says so.** When the file cannot be created
  or written (folder gone, read-only share, disk full) the original shows
  nothing, and then makes the unwritten path the tab's rundown: the tab is
  renamed after a file that does not exist and Ctrl+S keeps failing silently
  on it. The port shows "Could not save <file>" on the status bar and a
  warning ("<path> could not be written.", the wording of Put Back), and the
  tab keeps the file it had, still marked unsaved. On a full disk the
  original is worse than silent: `QFile` takes a small write in full and
  only fails at `close()`, which is not checked, so the rundown is marked
  saved and an empty file is left where it was (oracle/failure_modes). <!-- difference: rundown-io/save-cannot-written-says-so -->
- **An auto-save on a full disk keeps the last good copy.** For the same
  reason the original's `writeAutoSaveCopy` renames an empty `.part` over
  the last recovery copy when the disk is full. The port checks every
  write, so the old copy stays and the `.part` is removed. <!-- difference: rundown-io/auto-save-full-disk-keeps-last -->
- **Two rundowns of one name each get a recovery copy.** The copy's file name
  comes from the rundown's name alone, so two unsaved rundowns (both
  `Untitled.xml`) or `Show.xml` opened from two folders overwrote each other's
  copy every tick, and only the last one written could be recovered. In
  `autosave::tick` the second gets `<stem> 2.xml`, the third `<stem> 3.xml`.
  The original client recovers these too: it offers every `*.xml` in the
  folder. When a tab's copy moves to another name the old file is removed,
  unless another open tab now owns that name. <!-- difference: rundown-io/two-rundowns-one-name-each-get -->
- **A rundown with a very long name gets a recovery copy.** The copy's
  stem is cut to 200 bytes (`auto_save_stem_for`). The original used the
  whole name, so for a name near the 255-character limit
  `<stem>.xml.part` was too long and no copy was ever written. Names this
  long are rare; shorter ones are unchanged. Checked by
  `caspar-client/tests/windows_paths` (item 132). <!-- difference: rundown-io/rundown-very-long-name-gets-recovery -->
- **A recovery copy that cannot be opened is kept.** After Open the original
  deletes every copy, including one that could not be read or whose XML was
  refused, so the only trace of that work was gone. The port removes the
  copies that are now on screen (and the `.part` files) and keeps the rest;
  they are offered again at the next start, where Delete removes them. <!-- difference: rundown-io/recovery-copy-cannot-opened-kept -->
- **The message for a damaged recovery copy names the copy.** The original
  loads a copy through a scratch file and names that in the message
  ("Damaged.xml.restoring could not be read."). The port loads the bytes
  directly and names the copy ("Damaged.xml"). <!-- difference: rundown-io/message-damaged-recovery-copy-names-copy -->

- **Two clients on one home keep their own recovery copies.** Nothing stops a
  second client (C++ or Rust) from starting, and both use the one AutoSave
  folder. In the original a clean quit (or Delete in the recovery prompt, or
  turning auto-save off) of one client removes every copy, the other's live
  ones too; two rundowns of one name in the two clients overwrite each
  other's copy; and a client started while another runs offers that
  client's live copies as a crash's and removes them after Open. The port
  keeps a `Session` per running client (`src/session.rs`): a hidden
  `.session-<id>.lock` it holds locked and a `.session-<id>.copies` list.
  Copies another running client lists are never offered, removed or
  written over, a copy no running Rust client lists (a C++ client's, or a
  crash's not yet recovered) is never written over, and when a client ends
  without a clean quit its lock goes and its copies are offered at the next
  start; another client's clean quit or auto-save keeps them until Open or
  Delete in that offer deals with them. A copy someone else removed or wrote
  since is no longer counted as this client's.
  The C++ client does not see these files and behaves as it always did, so
  next to a C++ client only the Rust side is protected. Section "two clients
  on one home" of `tests/scenario.txt`, `tests/two_clients.rs` (work item 292). <!-- difference: rundown-io/two-clients-keep-their-copies -->

## Kept, though odd

- A recovered rundown that never had a file is listed as "New Rundown" in the
  recovery prompt (the copy's marker carries that name); "(never saved)" only
  appears for a copy with no marker or an empty one. <!-- difference: rundown-io/recovered-rundown-never-had-file-listed -->
- A recovery copy stays in the folder after its rundown is saved, until the
  client quits cleanly. After a crash it is offered although nothing was lost. <!-- difference: rundown-io/recovery-copy-stays-folder-after-rundown -->
- Yes in the quit prompt for a rundown without a file opens the Save dialog;
  cancelling that dialog still quits as far as `QuitCheck` goes (`next`
  after `Save` carries on). The window does not call `next` then: it stops
  quitting instead (caspar-ui `ui/unsaved-yes-not-saved-stays-open`). <!-- difference: rundown-io/yes-quit-prompt-rundown-without-file -->
- Save removes the file before writing the new one (not atomic). The version
  kept just before is the way back. <!-- difference: rundown-io/save-removes-file-before-writing-new -->
- Opening a file drops every carriage return (Qt's text mode), also lone ones
  inside values; saving writes exactly the serialised bytes. <!-- difference: rundown-io/opening-file-drops-every-carriage-return -->
- Opening a file that cannot be read does nothing and says nothing. <!-- difference: rundown-io/opening-file-cannot-read-does-nothing -->

## Stand-ins to remove at merge

- `src/qt.rs`: `QIODevice::Text` reading, `QFileInfo::absolutePath`,
  `QDir::entryList` with `*.suffix` filters, `QDir::toNativeSeparators`, MD5
  hex and UTF-16 name order. They belong in `qtcompat`. <!-- difference: rundown-io/src-qt-rs-qiodevice-text-reading -->
- `caspar_ops::rundown_versions::keep_version` is used as it is; its
  `versions_kept` takes caspar-ops' own `ConfigStore`, so the setting is read
  here through `Store`. <!-- difference: rundown-io/caspar-ops-rundown-versions-keep-version -->

## Done by the shell

The window runs this crate in `caspar-ui/src/host/rundown_file.rs` (with
`host/workspace_files.rs` for the tabs):

- It shows the dialogs: `FileDialog` (native open/save), `Prompt`
  (Yes/No/Cancel, drawn with `caspar_panel_rundown::unsaved`) and
  `RecoveryOffer` (Open/Delete/Not Now; half a second after the window is
  up, not in a safe start). <!-- difference: rundown-io/showing-dialogs-filedialog-native-open-save -->
- It calls `AutoSaveTimer::apply` at startup and when Settings closes
  (`RundownFiles::apply_settings`), and `autosave::tick` when `due`. <!-- difference: rundown-io/calling-autosavetimer-apply-startup-when-settings -->
- `Tab::paste` for the real rundown is `caspar-rundown-tabs`'
  `src/file_tab.rs` (the rows, the hard out, the first row made current);
  the missing-media sweep after an open and the tab text on
  `active_rundown_changed` are the window's. <!-- difference: rundown-io/tab-paste-real-rundown-caspar-commands -->

## Oracle

`oracle/rundown_io/build.sh <casparcg-client checkout>` cuts the functions
named above out of the original's sources unchanged, compiles them against
Qt 6 (`qt6-base-dev`) with stand-ins for the widgets, dialogs, database and
event bus, runs `tests/scenario.txt` and rewrites `tests/golden/scenario.txt`.
`tests/oracle.rs` runs the same script through this crate (Linux only).
