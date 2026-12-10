# Mutation testing: support crates (items 363-365)

How mutation testing works here, how to run it and how the weekly job judges
survivors is in [mutants.md](mutants.md). This page is the first pass over the
support crates: the Qt helpers (`qtcompat`, `caspar-common`), the network and
update code (`caspar-web`, `caspar-repository`, `caspar-updater`) and the
template tools (`caspar-settings`, `caspar-push`, `caspar-sheets`).

They are listed in `tools/mutants/crates-support.txt`, so the weekly job
mutates their changed code. The survivors left on purpose are in
`tools/mutants/known-survivors-support.txt`, each under the reason it cannot
change behaviour (or why no test can reach it). Settings added to
`.cargo/mutants.toml` for these crates are at the end of that file.

## Scope

Small crates were run whole. For the large ones the run kept to the files
the items named as priorities:

| Crate | Files mutated |
| --- | --- |
| qtcompat | `lib.rs` (number formatting), `string.rs`, `utf8.rs`, `percent.rs`, `url/recode.rs`, `url/query.rs`, `url/idna.rs` |
| caspar-common | `client_release.rs`, `server_releases.rs` (update version rules), `qt_json.rs`, `xml_stream.rs` |
| caspar-web | every file |
| caspar-repository | every file |
| caspar-updater | `client_update.rs`, `server_download.rs`, `release_watcher.rs`, `http.rs`, `process_control.rs`, `repo_publisher.rs` |
| caspar-settings | every file but `registry.rs` (Windows only) |
| caspar-push | every file but the egui drawing (`main.rs`, `window.rs`, excluded in `mutants.toml`) |
| caspar-sheets | `relay.rs`, `resolver.rs`, `qjson.rs` (since merged into `caspar_common::qt_json`), `project.rs`, `rows.rs`, `connection.rs`, `settings.rs` |

## Scores (10 December 2026)

Viable = built and tested. Survivors before = missed on the first run; after =
missed once the new tests were in. Timeouts count as caught.

| Crate (scope above) | Viable | Survivors before | After |
| --- | ---: | ---: | ---: |
| qtcompat | 353 | 12 | 11 |
| caspar-common, release rules | 282 | 34 | 7 |
| caspar-common, Qt JSON and XML | 453 | 40 | 7 |
| caspar-web | 388 | 131 | 20 |
| caspar-repository | 49 | 5 | 0 |
| caspar-updater | 462 | 133 | 79 |
| caspar-settings | 766 | 157 | 27 |
| caspar-push | 229 | 42 | 8 |
| caspar-sheets | 795 | 204 | 10 |

Every survivor left is in `known-survivors-support.txt`. Most are equivalent
mutants (`<` against `<=` where the two values cannot be equal, `|` against
`^` on bits that do not overlap, a guard that an earlier check already
implies). The others:

- code for Windows or macOS only, which the Linux job compiles out or never
  takes (`caspar-settings` paths, `caspar-web` system locale, and 79 of the
  updater's: the process table, free disk space and the elevated start,
  where the Linux build has stubs; `stop_then_start` itself is tested with
  pretend processes);
- `caspar-web`'s 120 s idle-connection expiry (a test would wait two minutes)
  and https to https redirects (no TLS test server);
- four `caspar-web` authentication branches kept as Qt has them, which no
  sequence checked against Qt reaches (see the list for why);
- `caspar-sheets`' poll interval (a test would wait 15 minutes) and the
  pause between two read-ahead warms.

## What the tests found

Real differences from the C++ client, fixed:

- **caspar-settings**: `QVariant` conversions. `toBool` and `toInt` of a
  double round first (`0.4` is false, `1e10` becomes 1410065408 as Qt's
  conversion wraps), and `toStringList` of anything but a string is empty.
- **caspar-sheets**, then **caspar-common** `qt_json`: `QJsonValue(double)`
  holds a whole number up to 2^53 as an integer (`4.25e10` is written
  `42500000000`) and anything larger as a double in Qt's shortest form
  (`1e+16`). The sheets writer had the first half and not the second; the
  shared writer it was merged into had the second and not the first. Both
  now match `json_numbers.golden`.
- **caspar-common** (`xml_stream.rs`, the server config reader): a stray
  colon in a name (`<a:/>`, `<x:y:z/>`, `<a p:/>`, `</p:>`), `<!DOCTYPE`
  not followed by a blank, and text running into the end of the input are now
  read as `QXmlStreamReader` reads them; a name part must be an XML name
  (`<a×:b/>` is "Invalid XML name."), and a bad entity or reference name
  gets Qt's "Expected '#' or '[a-zA-Z]', but got ..." wording.

## Oracle cases added

Every expectation in the new tests is what the original (Qt 6.4) does:

- `caspar-web`: a second random run heavy on credentials and Basic
  authentication (`tests/data/differential-auth`, 800 scenarios), and 49
  hand-written credential-cache sequences (`tests/data/differential-auth-cases`,
  `oracle/web/auth_cases.py`) against a route that only lets one password in
  (`AUTH <realm> <base64>` in both test servers); `QLocale::name()` for
  Accept-Language (`tests/data/locale_golden.txt`).
- `caspar-settings`: INI files written and read by `QSettings`
  (`tests/golden/mutants/*.ini`), and `QVariant` conversions
  (`variant_conversions.txt`, `oracle/settings/variant_oracle.cpp`).
- `caspar-common`: more release-file, asset, label and download-record cases
  in the batch C golden; Qt JSON nesting limit, end-of-input errors and
  indented output (`oracle/common_mutants/probe.cpp`); 84 XML edge cases
  (`tests/golden/xml_edge`, `oracle/common_mutants/xml_edge_*`).
- `caspar-sheets`: JSON number formatting (`tests/golden/json_numbers.golden`,
  `oracle/sheets/json_numbers_oracle.cpp`).

New tests without an oracle check behaviour the port documents, against a
scripted local server: the relay client's status, retries, refusals and timer
(`caspar-sheets/tests/relay_client.rs`), connection reuse and the retry of a
dropped kept connection (`caspar-web` `client::pool_tests`), the updater's
buttons, progress and install scripts (`caspar-updater/tests/*_mutants.rs`),
Server Download's progress, short, refused and stopped downloads, Keep config
and Point as ticked, the running-build marker and local publish times
(`caspar-updater/tests/server_download*.rs`), the relay poll's file counts,
retries, deferrals, skipped tree entries, check-in body and Test Connection
lines (`caspar-sheets/tests/relay_fetch.rs`), the sheet resolver's cache,
sheet and outage reads, read-ahead warming and strain report
(`caspar-sheets/tests/resolver_network.rs`, `resolver::mutants_tests`),
Template Push replies (`caspar-push/tests/assignments_replies.rs`).

## Running these crates

```sh
cargo mutants -p caspar-web -j 4 --timeout 60
cargo mutants -p caspar-common -f qt_json.rs -f xml_stream.rs
python3 tools/mutants/check-missed.py mutants.out
```

`caspar-web` takes about 40 minutes on 4 cores; its differential test runs
2,300 requests per mutant. To re-test only the survivors of an earlier run,
pass each name as `--re '^<name, regex-escaped>$'` (the names must still
match line for line).

cargo-mutants 27.1 does not apply `exclude_re` to struct field deletions
("delete field x from struct Y expression in f"), so Windows-only ones of
those are listed by name in `known-survivors-support.txt` instead.
