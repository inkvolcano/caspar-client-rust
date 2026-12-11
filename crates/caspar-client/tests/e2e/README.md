# Operator end-to-end tests

The real client window, `caspar_ui::CasparApp` started the way `main` starts
it (a database with one server, the user's home folder), driven by keys,
mouse and its accessibility tree as an operator at the desk would. Each file
is one workflow:

| File | Workflow |
|---|---|
| `library_drop.rs` | Library to rundown by drag and drop: drop position, the Library's default channel and layer, each row plays its clip |
| `play_keys.rs` | F3 load, F2 play, F1 stop; with "Hotkeys fire on release", the F2 banner, send on release, Esc cancels |
| `inspector_edit.rs` | Label, target, channel, layer, transition duration and Loop edited in the Inspector reach the row and the next play |
| `group_autoplay.rs` | Two images grouped with Ctrl+G, Auto Play ticked, F2 on the group: the second plays when the first one's duration ends |
| `undo_redo.rs` | Delete and an Inspector edit undone with Ctrl+Z and redone with Ctrl+Y in order, the Edit menu's Undo text |
| `save_reopen.rs` | File > Save As through the dialog, Ctrl+S after an edit, Ctrl+N and Ctrl+O: the same rows, which play the same |
| `server_errors.rs` | A server refusing F2/F1 (404, 501, 400): the Server Status failure line names the newest refusal, the row still goes on air, no message box; after a 400 the window still hears the server |

Run them with:

```sh
cargo test -p caspar-client --test e2e
```

They are part of `cargo test --workspace`, so CI runs them on Linux, Windows
and macOS. One window runs at a time (the client keeps its folders under
`HOME`/`USERPROFILE`, which belongs to the process); the set takes about 40
seconds in a debug build.

## How it works

- **The window.** `common::Operator::start` writes a database with one server
  (`main`, two channels) and "Don't show What's New on startup", points
  `HOME` and `USERPROFILE` at a temporary folder, and builds `CasparApp`
  inside an [egui_kittest](https://docs.rs/egui_kittest) harness. Nothing is
  mocked below the window: the client core connects, the Library manager
  lists the media, the on-air engine plays.
- **The server.** `common::FakeServer` answers AMCP on a local port the way
  CasparCG 2.4 does (`VERSION`, `INFO`, `CLS` with the test's clips, `TLS`,
  everything else `202 ... OK`) and keeps every line. `Operator::expect_amcp`
  waits for and compares the exact bytes; the client's own polling
  (`VERSION`, `INFO`, `CLS`, ...) is left out of that comparison.
- **Input.** Keys and mouse are egui events, one per frame, with a short real
  pause between frames so the client's timers and its connection move on.
  Drags move in small steps from the Library text to the drop point. Fields
  that the small default Inspector panel has scrolled out of view are reached
  through AccessKit (focus, SetValue, Click), as a screen reader would.
- **Finding things.** Rundown rows, menus, buttons and Inspector fields by
  their accessible names (`Role::TreeItem` "AMB, movie, main, channel 1,
  layer 10" and so on). The Library's rows are not in the AccessKit tree, so
  they are found by the text the frame painted (`Operator::text_rect`).
- **Pictures.** `common::SoftRenderer` fills egui's triangles on the CPU, so
  a picture needs no GPU, no X server and no Xvfb, and is the same on every
  machine. `Operator::snapshot` crops it to a part of the window that holds
  no clock (the rows themselves, not the space under them) and compares it with `snapshots/<name>.png` (a few channel steps of
  tolerance for float rounding). On a difference it writes the new picture
  and a diff under `target/tmp/e2e-snapshots/`, which CI uploads.

Update the pictures after a change that is meant to change them, and look at
each one before committing it:

```sh
UPDATE_SNAPSHOTS=1 cargo test -p caspar-client --test e2e
```

The harness pins egui's idea of the OS to Linux, so menus and banners show
the same shortcut text on a Mac; `common::ctrl()` is ⌘ there and Ctrl
elsewhere, as Qt's Ctrl is.

## Adding a workflow

Add a file here, `mod` it in `main.rs`, and start with
`Operator::start(vec![Clip::movie(..), Clip::still(..)])` (or `start_with`
and settings). Assert on what reaches the server and on at least one
picture. Prefer what an operator does (keys, mouse, the menu) over AccessKit
actions; use those only where the default layout hides the control.

## What these tests found

- A clip dragged from the Library made a row with no clip in its command,
  so F2 sent `PLAY 1-10 ""`: the window built the row without the
  `RundownItemFactory` port. Fixed in `caspar_ui::rundown_vm::library_row`
  (main fixed it the same way at the same time; the window now also reads
  `UseFreezeOnLoad` at start).
- Clicking a rundown row did not give the tree the keyboard (egui took it
  back the same frame), so Ctrl+G, Delete and the other tree keys did nothing
  after a click. Fixed at the same time by item 154 (#209); a unit test for a
  click on a row was added in `caspar-panel-rundown`.
- A new database has no `DurationUnit` setting, in the C++ client too: rows
  show a duration in frames that plays in milliseconds
  (`docs/known-issues-in-cpp-client.md`, 59).
