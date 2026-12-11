# caspar-db: database compatibility (work item 31)

Can a venue move its database between the C++ client and this port, whatever
version it is at? Yes: every database tested opens, upgrades and reads
identically in both. No deliberate differences were needed.

## How it is checked

`oracle/db/build.sh <casparcg-client checkout>` (full git history needed)
builds `oracle/db/compat_oracle.cpp` against the client's own, unchanged
`DatabaseManager.cpp`, `Core/Models` and `Common/Playout.cpp`, and makes 69
databases:

- **fresh-&lt;v&gt;**: a new database as each past release made it, for every
  `DATABASE_VERSION` the client ever shipped from 208 to 262
  (`oracle/db/releases.txt`: the release's own `Schema.sql`, its
  `AUTO_INCREMENT` stripping and Linux extra row, stamped with its version).
- **upgraded-&lt;v&gt;**, v = 210..261: a 209 database upgraded step by step by
  the client at each version (the same `DatabaseManager` with
  `DATABASE_VERSION` taken from the environment; scripts 208-262 have not been
  edited since they were added, so this is what those clients ran).

Each one then gets data in every table, shaped to the columns it has at that
version: three devices (quotes, umlauts, `;` in a password, a NULL), library
rows of every type pointing at devices and thumbnails, GPI/GPO ports, OSC
outputs, presets, layout presets, recent files, rows in every lookup, ATEM and
TriCaster table, the settings each later change script renames, rewrites or
deletes, set to the value that makes it act, and odd settings (a NULL value,
a name stored twice).

The current C++ client then opens each one: `initialize()`, and every list the
client reads at start. `crates/caspar-db/tests/compat/` keeps the seeds (as
`sqlite3 .dump`), the hashes of what the C++ printed and of the database it
left behind, and the full output for six of them. `tests/compat.rs` restores
each seed (checking it is the same database), does the same with the port and
compares all of it.

## What the oracle found in the C++ client

These are behaviours of the original, which the port reproduces so both
clients agree on disk. Items 1 and 5 are already in
`docs/known-issues-in-cpp-client.md` (3 and 20).

1. **A new database skips change scripts 240-262.** `createDatabase()` runs
   `Schema.sql` (which declares 239) and stamps 262. Against a database that
   was upgraded through 240-262, a new one lacks:
   - script 260's indexes `IX_Configuration_Name`, `IX_Library_DeviceId_Name`
     and `IX_Library_Name` (settings and library lookups do full scans);
   - the rows `MeterPeakHold`, `MeterClipIndicator`, `RelayCheckInHeartbeat`,
     `UpdateSource`, `UpdateToken`, `PreviewShowStills`, `PreviewShowMovies`,
     `ShowLegacyPanels` (the readers fall back to the same defaults);
   - script 259's preview defaults: a new install has `PreviewLegacyMode=false`,
     `PreviewTemplates=true`, `PreviewAudioMeters=true`, the preview 259 turned
     off after it took a venue's client down.
   `tests/compat.rs::a_new_database_skips_change_scripts_240_to_262` pins this
   down exactly.
2. **Releases 243 to 257 could not create a database at all.** Their
   `Schema.sql` had a comment containing `;`
   (`-- Empty means every pack the relay carries; a list means ...`), so the
   split on `;` produced a piece that is only a comment, Qt refuses it ("No
   query") and the client `qFatal`s on first start with no database. Fixed in
   the C++ on 2026-09-10 (1a96642b). Anyone who first installed one of those
   builds has a database from a later or earlier release. The port's
   `no_statement_is_only_a_comment` test keeps it from coming back.
3. **Settings stored twice.** `Configuration.Name` has no unique index, so the
   `INSERT OR IGNORE` in scripts 241-255 never ignores. A database made new by
   a release from 240 to 256 and later upgraded holds a second row for each
   setting the scripts add that its `Schema.sql` already had (up to 23 names,
   such as `AutoSaveMinutes` and `PreviewLegacyMode`). Both rows always hold
   the same value, since `updateConfiguration` updates by name;
   `getConfigurationByName` answers the first, `getAllConfigurations` the last.
   The seeds include such a name and both clients answer alike.
4. **The 2015 release at 208 wrote no `DatabaseVersion` row.** Its database
   reads as version 0 and the upgrade stops at script 208 (`qFatal`).
5. **No database at 208 or older can be upgraded** (scripts 208 and 209 fail
   on SQLite). Every release from 209 on upgrades cleanly to 262.

## Fixing them

Items 1 and 3 would be fixed the same way in both clients by a
`ChangeScript-263.sql` that adds the missing indexes and rows, applies 259's
defaults to databases that never ran it (only where the value is still the
untouched default), and deletes duplicate `Configuration` rows. That changes
what is on disk, so it has to be one script in both clients: added to the C++
client first and copied here, so that a database stamped 263 by either means
the same thing to the other.

## Going back to the C++ client

The C++ `DatabaseManager::upgradeDatabase` only runs scripts while
`version + 1 <= DATABASE_VERSION`, so it leaves a database at or above its own
version untouched and starts on it without a check. A new change script
(`ChangeScript-263` and on) must therefore land in the C++ client first and be
copied here, never the other way round. `oracle/reverse/build.sh` shows the
C++ client reads a database the Rust client wrote as it reads its own.

## Both clients on one database at once (work item 291)

An operator trying this client will often keep the C++ one open, and both use
`~/.CasparCG/Client/Database.s3db`. `oracle/two_clients_db/build.sh` runs
`crates/caspar-db/tests/two_clients/scenario.txt` with two client processes on
one file, for every pair: C++ and C++, C++ and Rust, Rust and C++, Rust and
Rust (`tests/two_clients/<pair>.txt`). The C++ side is the client's own
`DatabaseManager`; `tests/two_clients.rs` replays the scenario in the test and
compares. What they show:

- **Nothing is damaged.** Both clients use SQLite's own locking (rollback
  journal, no WAL, no `PRAGMA`s), and `PRAGMA integrity_check` is `ok` after
  every pair. The way to damage the file is the one SQLite warns of for every
  program: a database on a network share whose locking does not work.
- **Both wait 5 s for the other.** Qt's SQLite driver sets a 5000 ms busy
  timeout (`QSQLITE_BUSY_TIMEOUT`); rusqlite sets the same, and
  `Database::open` sets it explicitly (`BUSY_TIMEOUT`). A write that meets the
  other client's write waits and then lands. Neither client holds a write
  open for long, so in practice they take turns.
- **Each client keeps the settings it read.** Settings are read once and
  cached (`getConfigurationByName`, in both clients), so a setting changed in
  one client is not seen by the other until it restarts; the other's file
  value is there for anything that reads the table directly
  (`getAllConfigurations`, the Settings dialog's Cancel). Each write is by
  name, so the last client to write a setting wins, and nothing else is lost.
  The C++ Settings dialog's Cancel puts back every setting that changed while
  it was open, which includes one the other client changed meanwhile.
- **A write held up for more than 5 s fails.** Both clients log the
  statement (`[C] Failed to execute sql query: ... database is locked`) and
  carry on with the old value. The Rust client also says so on the status bar
  (`Database::take_write_failures`), where the C++ client said nothing.
- **A COMMIT held up for more than 5 s (the other side reading).** The C++
  client ignores the failed COMMIT: its change stays in its cache as if saved,
  and its transaction stays open with SQLite's PENDING lock, so the other
  client can neither write nor read the file (every read fails after 5 s) until
  the C++ client's next write commits both changes. If the C++ client quits
  first, the change is lost without a word. The Rust client rolls the
  transaction back, logs and shows it, and reads its settings again; the other
  client carries on at once (DIFFERENCES.md,
  `db/failed-commit-rolled-back-shown`). Next to a C++ client that hits this,
  a Rust client is locked out like a C++ one would be, and says so.
