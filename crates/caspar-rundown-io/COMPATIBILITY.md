# caspar-rundown-io: files from older C++ builds (work item 293)

Can an operator open the rundowns, exported presets and named layouts that an
older build of the C++ client saved? Yes: every file tested opens in the Rust
client to the same rows, field by field, as in the current C++ client, and
saves to the same bytes. `caspar-db/COMPATIBILITY.md` is the same proof for
databases (releases 208-262).

## How it is checked

`oracle/rundown_history/build.sh <casparcg-client checkout>` (full history):

1. `releases.txt` lists one build per version of the C++ `src/Core/Commands`
   (the code with which every item reads and writes itself): builds 117, 124,
   187, 204, 278, 283, 298, 302, 316, 320 and 321, the last build of each
   version, and the official CasparCG client the fork started from (upstream,
   December 2025). `list-releases.sh` makes the list from the history; a
   build is the commit that set its `DEV_BUILD_ID`.
2. For each, `history_oracle.cpp` is compiled against that commit's own
   `Core/Commands`, unmodified, opens
   `caspar-commands/tests/compat/rundowns/everything.xml` (every item type
   with every property set, nested groups, remote triggering, a hard out) and
   writes it as that build's File > Save and Export Preset did. An item type
   the build did not have is dropped, as it was then.
3. The same program built from the current client opens each old file and
   saves it again: what the C++ client makes of the file today.
4. `tests/compat.rs` opens each old file with the Rust client
   (`caspar_commands::rundown_file`) and compares, row by row and field by
   field, then byte for byte.

Named layouts are rows of the database's `LayoutPreset` table, not files:
`layout_preset.cpp` writes both scopes with the first `LayoutPreset.h` (build
201) and the current one, and the current C++ client's `deserialise` reads
them (`tests/compat/layout-presets.txt`); the Rust client reads them the same.

The files are under `tests/compat/<build>/` (gzip, about 650 KB in all):
`rundown.xml.gz`, `preset.xml.gz` and their `.saved.xml.gz`.

## What it shows

- Six of the twelve builds wrote something the current client writes
  differently: the upstream client (no trigger banks, auto-loop, invoke
  labels and more), 117 and 124 (no auto-loop), 187 to 278 (no "trigger on
  next"). Opening fills the newer fields with their defaults in both clients.
  The other builds changed how items play, not what they write.
- Build 111, the fork's first, cannot be rebuilt from its own commit
  (`GroupCommand.h` uses `Group::DEFAULT_AUTO_STEP` before `Global.h` had
  it), so its files are those of the next build that compiles, 117.
- Item rows are wrapped the way `RundownTreeBaseWidget` writes them today
  (type, device, label, name, the command's own fields, colour): that part
  has not changed since the fork, except the rundown's hard out, which is
  written only by the builds that have it.
- Builds before the fork's first one that carried a build number are the
  upstream client: older upstream releases (2.0, 2.2) were Qt 5 builds and are
  not rebuilt here; `caspar-commands/tests/compat/edited/` holds hand-made
  files in their older forms (the single-`<invoke>` template, the
  `transtitionDuration` spelling).
