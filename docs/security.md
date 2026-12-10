# Security review of the network-facing services

Work item 142. This covers everything in the Rust client that listens on, or
talks to, the network: the OSC UDP and WebSocket listeners, the sheet cache /
web server (cache, bypass, template push, live run sheet), the relay client,
the repository (RRUP) client, HTTP GET/POST items, Shell Command items, and the
updater, including how far it trusts release tags. It was reviewed against
main at 61a1260 (2026-12-10) and against the C++ client at its main branch.

The rule for the port is "same as the original", so most findings below are
inherited from the C++ client and are kept on purpose. Each says so. Where the
port changed behaviour, the crate's DIFFERENCES.md has the note.

## Summary

| # | Finding | Severity | Same as C++? | Status |
|---|---|---|---|---|
| S1 | Settings > Generate gave every Rust client the same fixed template push token | High | No (Rust-only bug) | **Fixed** in this PR |
| S2 | OSC control/monitor (UDP) and OSC WebSocket listen on every network, no authentication, all three on by default | Medium | Yes | Documented; recommendation R1 |
| S3 | A web page in any browser on the LAN (or on this machine) can drive the OSC WebSocket | Medium | Yes | Documented; recommendation R2 |
| S4 | Sheet cache accepts writes from anyone who can reach it, so on-air sheet data can be replaced | Medium | Yes | Documented; recommendation R3 |
| S12 | DNS rebinding: no `Host` check on the cache server or the OSC WebSocket | Medium | Yes | Documented; recommendation R9 |
| S5 | Bypass could be flipped by a web page (script, `<img>`, link) through loopback, and token guesses through `/bypass` were not throttled | Medium | Yes | **Fixed** in this PR |
| S6 | Updates are trusted on "a release exists in the repository": SHA256SUMS.txt comes from the same release, so it proves integrity, not who published | High (impact) | Yes (same design as the C++ updater) | Documented; recommendations R4-R6 (repository settings, nick's) |
| S7 | A password typed into an HTTP item's URL was written to the log file and the HTTP Log panel | Low | Yes | **Fixed** in this PR |
| S8 | Every token, API key and device password is stored in plain text in `Database.s3db` | Low | Yes | Documented; recommendation R7 |
| S9 | Template push, relay and run sheet tokens can travel over plain HTTP | Low | Yes | Documented |
| S10 | The run sheet token has no lockout, and is compared in non-constant time | Low | Yes | Documented; recommendation R8 |
| S11 | Repository (RRUP) and AMCP connections are plain TCP with no authentication; a hostile server can grow the read buffer without bound | Low | Yes | Documented |
| S13 | Any machine that can reach the sheet cache server or the OSC WebSocket could hold it with slow or many connections, or make it buffer without bound (huge bodies/messages, endless strain ids, many monitor paths, many token-guessing addresses) | Medium | Yes | **Fixed** in item 371: limits in crates/caspar-sheets and caspar-osc DIFFERENCES.md, slow-client tests, fuzz targets `sheet_cache_request`, `osc_listeners`, `osc_websocket_stream` |

Nothing found allows a remote peer to run a program, read files, or write
outside the folders the features are meant to write to, with the default
settings.

## Listening sockets

| Service | Crate | Bind address | Default port | On by default | Authentication |
|---|---|---|---|---|---|
| OSC control (UDP) | caspar-osc `listener::bind_control` | 0.0.0.0 (IPv4 only), as oscpack | 3250 (`OscControlPort`) | Yes (`EnableOscInputControl`) | None |
| OSC monitor (UDP) | caspar-osc `listener::bind_monitor` | 0.0.0.0 (IPv4 only) | 6250 (`OscMonitorPort`) | Yes (`EnableOscInputMonitor`) | None (source IP is only used as the path prefix) |
| OSC WebSocket (TCP) | caspar-osc `websocket::bind_websocket` | every network, dual stack (`QHostAddress::Any`) | 4250 (`OscWebSocketPort`) | Yes (`EnableOscInputWebSocket`) | None; no `Origin` check |
| Sheet cache / web server (TCP, HTTP) | caspar-sheets `cache_server` | `WebServerAddress`; empty (the default) = every network, dual stack. Settings offers "This machine only (127.0.0.1)" | 3000 (`SheetsHostCachePort`) | Only when the cache, template push or the live run sheet is switched on (all off by default) | Per route, below |

All of these match the C++ client (`OscControlListener`, `OscMonitorListener`,
`OscWebSocketListener::listen(QHostAddress::Any)`, `SheetCacheServer`), which
the oracle and method-parity checks already hold the port to. Everything
outside localhost is therefore exposed exactly as before.

What a peer can do through them:

- **OSC control / WebSocket.** Messages are dispatched to subscriptions. The
  `/control/...` rundown addresses act only while a rundown's *Allow Remote
  Triggering* is on, and per-item triggers only for items with *Allow remote
  triggering* and a trigger id. Both are off by default. When they are on,
  anyone who can send a UDP packet or open the WebSocket can play, stop or
  step the rundown. A Shell Command item reached this way still runs only if
  `AllowShellCommands` is on (off by default).
- **OSC monitor.** Feeds timers, progress and meters from what it believes is
  the server. Anyone who can send UDP to the port, with a spoofed source
  address if they like, can make those read wrong. It cannot start playout.
- **Sheet cache server.** Routes and their protection:

  | Route | Who may use it |
  |---|---|
  | `GET ?spreadsheetId&sheetNumber` | Anyone (reads cached rows) |
  | `POST ?spreadsheetId&sheetNumber` | **Anyone** (writes cached rows, S4) |
  | `GET/POST /strain` | Anyone (read counters, report reads) |
  | `GET /bypass` | Anyone (read state and the cache folder path) |
  | `GET /bypass?on=` | This machine without a token, when no web page started the request (no `Origin`; `Sec-Fetch-Site` absent or `none`: a tool, a typed URL, a bookmark). A page's script, `<img>`, prefetch or link, or any other address, needs the template push token (S5). The wrong-token lockout applies only to requests that need the token, so it never stops this machine |
  | `/templates/...` | Only when template push is on, and only with `X-Template-Token`; five wrong tokens block the address for a while. Requests a web page started are counted apart (`<address> (web page)`), so a page's guesses lock out pages, never the Push tool on the same machine |
  | `/runsheet`, `/runsheet.json` | Anyone when `LiveRunSheetToken` is empty, otherwise `?token=` |

  Every answer carries `Access-Control-Allow-Origin: *`, as the original's
  does, so any web page can also read these answers. The preflight also
  allows `X-Template-Token` (the original's does not), so a web page that
  **knows** the token can push templates and flip bypass. That is intended:
  it lets Push run from a browser page. A page without the token gets 401/403
  and, after five tries, a lockout that covers pages only.

  **A web page open in a browser counts as "anyone" for this listener**, the
  operator's own browser included. A form POST with `Content-Type: text/plain`
  needs no CORS preflight, so a page can write cache rows (S4) and report
  strain. Only bypass checks where a request came from (S5).
- **DNS rebinding.** Neither the cache server nor the OSC WebSocket checks the
  `Host` header. A page whose domain is re-pointed to 127.0.0.1 (or the
  client's LAN address) after loading becomes same-origin with the listener.
  It can then read every route above from a script and hold an OSC WebSocket
  open, without any of the browser's cross-site limits. See R9.

Hardening the port added earlier (already in DIFFERENCES.md): oscpack's hang
on a bundle element size of `0xFFFFFFFC`, the 256-byte `OscSender` crash, a
256 MiB cap on announced bodies and a 60 s idle timeout on the cache server.

## Path traversal in served and written files

Checked and found safe:

- **Cache files.** `cache_server::cache_file_path` turns every character
  outside `[A-Za-z0-9._-]` into `_` and always writes
  `<cache dir>/<id>_<sheet>.json`, so `/`, `\` and `:` never reach the path. A
  spreadsheet id of `..` gives the file name `.._1.json`, which stays in the
  folder.
- **Template push.** `caspar_ops::template_installer::install_file` refuses
  empty, `.` and `..` segments, separators in the pack name, absolute paths,
  more than eight levels, Windows device names and names ending in a dot or a
  space, and then checks the cleaned, absolute destination starts with both
  the templates root and the pack folder. `project.js` and `extensions.json`
  at a pack's root are never written. Files are written to a temporary and
  renamed. Tests: `template_installer` unit tests and `golden_server.rs`.
- **Relay client.** Files pulled from a relay or GitHub go through the same
  `install_file`, after their digest is checked against the manifest.
- **Live run sheet.** The page is a fixed, embedded HTML file; rundown text in
  it is escaped (`esc()` in the page, `run_sheet::html_escaped` for the PDF
  and HTML export). No route serves files from disk by path.

Not covered by the checks: a symbolic link that already exists inside the
templates folder is followed when writing. Creating one needs local access,
so this is noted, not changed.

## Tokens, API keys and passwords

| Secret | Setting | Sent to | Over |
|---|---|---|---|
| Template push token | `TemplatePushToken` | Checked by this client's server; sent by the Push tool | Plain HTTP (the server has no TLS) |
| Run sheet token | `LiveRunSheetToken` | In the run sheet link's query string | Plain HTTP |
| Relay token / check-in token | `RelayToken`, `RelayCheckInToken` | The relay (`X-Relay-Token`) or GitHub (`Authorization: Bearer`) | Whatever `RelayUrl` says; HTTPS for GitHub |
| Update token | `UpdateToken` | `api.github.com` (or `RelayGitHubApi`) as `Authorization: Bearer` | HTTPS unless `RelayGitHubApi` is set to `http://` |
| Google Sheets API key | `SheetsApiKey` | Google, as `?key=` | HTTPS |
| Device password | `Device.Password` | Stored only; CasparCG's AMCP has no login | n/a |
| Push tool settings | QSettings `CasparCG/TemplatePush` | The client's push endpoint | Plain HTTP |

All of them are stored as plain text, in `~/.CasparCG/Client/Database.s3db`
(or the Push tool's QSettings store), exactly where the C++ client keeps them
so the two can share one database (S8). On Linux and macOS the file gets the
user's default permissions, which usually means other local accounts can read
it.

What the port does to keep them out of sight:

- Layout presets never carry `RelayToken`, `SheetsApiKey`, `AllowShellCommands`
  and the other machine settings (`caspar_common::layout_preset`, test
  `nothing_outside_the_layout_is_owned`).
- Google errors shown to the operator have the API key removed (caspar-sheets
  DIFFERENCES.md); Qt's own error text showed it.
- HTTP item URLs are logged with the password replaced by `***` (S7, this PR).
- No `log::` call writes a token, key or password (checked by searching every
  log macro in the workspace).
- A new push token comes from the operating system's random source (S1, this
  PR).

### S1: the Generate button's fixed token (fixed)

`CoreServices::new_token` (caspar-ui `settings_host.rs`) still passed through
to the test stand-in `RecordingServices`, which always answers
`1b4e28ba-2fa1-11d2-883f-0016d3cca427`. An operator who pressed **Generate**
in Settings > Templates would have switched template push on with a token that
is the same on every Rust client and is in this public repository. Anyone on
the network could then write HTML and JavaScript into the CasparCG template
folder, which the server runs. It now calls
`caspar_ops::template_installer::new_token()`, a version 4 UUID from the OS
random source, the same form as the C++ client's
`QUuid::createUuid().toString(QUuid::WithoutBraces)`. No release had shipped
with the stand-in.

## TLS

- **HTTP items** (`caspar_web::client`): rustls with the operating system's
  root certificates (`rustls-native-certs`), safe default protocol versions,
  certificate and host name verification always on; there is no setting to
  turn it off. Redirects follow Qt 6's `NoLessSafeRedirectPolicy`: never from
  `https` to `http`, a limited number of hops, and credentials are
  dropped when the redirect is followed.
- **Updater, relay, Sheets** (reqwest 0.13 with rustls): verification on, no
  `danger_accept_invalid_certs` anywhere in the workspace. reqwest strips
  `Authorization` when a redirect goes to another host, so the update and
  relay tokens are not sent on to GitHub's download CDN.
- **No TLS at all**: the cache server, OSC, the OSC WebSocket (`ws://` only),
  AMCP and RRUP, as in the original.

## HTTP GET/POST and Shell Command items

- HTTP items send what the rundown says to whatever URL it holds, as the
  original. Any rundown opened (including from a URL, or pasted) can make
  the client send requests on the local network when its items are played.
- Shell Command items run only when Settings > General > Rundown > *Allow
  Shell Command items to run* (`AllowShellCommands`) is on, which is off by
  default and never carried by layout presets. The command line is split like
  `QProcess::splitCommand` and started directly, with no shell, so a label or
  template field cannot inject a second command. With the setting on, a
  rundown from anywhere can run any program as the operator; the setting is
  the trust boundary, as it was in the C++ client.

## The updater and release tags

How a Rust build decides to install something (caspar-updater
`client_update`):

1. It asks the GitHub releases API of the sources compiled into it
   (`CASPAR_UPDATE_SOURCE`). Release builds compile in one:
   `inkvolcano/casparcg-builds`, the repository the C++ client reads and the
   one `release.yml` publishes to (`KNOWN_SOURCES` is the same, for builds
   made without the variable). A stored `UpdateSource` outside that list is
   ignored.
2. It skips drafts and pre-releases, parses the tag as a version, and offers
   releases that have a package for this platform.
3. It downloads `SHA256SUMS.txt` **from the same release**, then the package,
   and refuses a package whose SHA-256 does not match. It checks the file
   again before installing.

So the updater trusts **anyone who can publish a release in
casparcg-builds**. The checksum catches a broken or truncated download; it
does not prove who built the package, because whoever can upload the package
can upload the checksums beside it. A release is published there by
`release.yml`'s `publish` job, which runs on a pushed `v*` tag in
caspar-client-rust and writes to casparcg-builds with the `RELEASE_TOKEN`
secret. Today (checked 2026-12-10 through the API) caspar-client-rust is
public and has **no rulesets**, so any account with write access can push a
`v*` tag, and the workflow will build and publish it to every venue that
checks for updates. The workflow checks that the tag matches the version in
the source and that its build number is above every build in casparcg-builds
(`packaging/check-build-number.sh`), both of which whoever pushes the tag
controls.

This is the same trust model the C++ updater has with casparcg-builds. PR #101
had widened it by also compiling in caspar-client-rust as an update source, so
a release created there by any means (a tag, the web UI, the API) reached
venues; that source has been removed again, so casparcg-builds is the one
repository to protect, and caspar-client-rust's tags matter only through the
publish job.

## Recommendations

Repository settings are nick's to change; nothing below has been changed.

- **R4. Protect `v*` tags** (Settings > Rules > Rulesets > New tag ruleset):
  target `refs/tags/v*`, enforcement Active, rules *Restrict creations*,
  *Restrict updates*, *Restrict deletions*, and *Block force pushes*; bypass
  list: nick only. Do the same in `inkvolcano/casparcg-builds`, where the
  publish step creates tags of the same name with `RELEASE_TOKEN`; if the
  ruleset blocks that token, add the token's owner to the bypass list.
- **R5. Gate publishing on a person.** Create an environment `release`
  (Settings > Environments) with nick as required reviewer and a deployment
  rule allowing only `v*` tags, and add `environment: release` to the
  `publish` job in `release.yml`. Move `RELEASE_TOKEN` (and the Windows
  signing secrets, when added) into that environment so no other job or
  branch can read them. Also turn on *Immutable releases* (Settings >
  General > Releases) so a published release's assets cannot be swapped
  later.
- **R6. Sign the checksums** (a follow-up work item, needs a DIFFERENCES note
  because the C++ updater does not do it): sign `SHA256SUMS.txt` with a key
  kept outside GitHub (for example minisign, signed on nick's machine or in
  the gated environment), embed the public key in the client, and refuse an
  update whose signature does not verify. Then even a compromised workflow
  or token cannot ship a build. Windows Authenticode and macOS notarisation
  (item 107) help the OS warn, but the updater does not check them. Pinning
  the third-party actions in the release workflows to commit SHAs instead of
  `@v4` closes the remaining supply-chain gap.
- **R1. Offer a listen address for OSC**, like `WebServerAddress` does for
  the web server, and consider defaulting the WebSocket listener to off for
  new databases. Both change behaviour, so they need nick's decision and a
  DIFFERENCES note.
- **R2. Check `Origin` on the OSC WebSocket** with an allowlist setting
  (empty = allow all, as today). Templates in CasparCG's HTML producer that
  use it send an Origin, so a default refusal would break them.
- **R3. Optional write token for the sheet cache.** Templates would have to
  send it, so this needs a template change and is opt-in at best. Until then,
  set *Web server listens on* to "This machine only" when the templates and
  the client are on the same machine.
- **R7. Restrict the database file** to the user (mode 0600 / folder 0700) on
  Linux and macOS when the client creates it. The C++ client reads the file
  either way; this is a small follow-up once nick agrees.
- **R9. A `Host` allow-list** on the cache server and the OSC WebSocket
  (localhost, 127.0.0.1, [::1], this machine's names and addresses, plus a
  setting for names used at the venue) stops DNS rebinding cheaply. It
  changes what the listeners accept, so it needs nick's go-ahead and a
  DIFFERENCES note.
- **R8. Throttle the run sheet token** like the push token, and compare all
  tokens in constant time. Low value on a LAN, cheap to do.

Operator guidance (also worth a line in the manual): keep OSC, WebSocket and
web server ports closed to guest and public networks at the venue firewall;
use generated tokens rather than typed words; leave *Allow Shell Command items
to run* off unless the show needs it.

## Fixed in this PR

| Change | Where | Test |
|---|---|---|
| Random push tokens | caspar-ops `template_installer::new_token`, caspar-ui `settings_host.rs` | `new_tokens_are_random_uuids` |
| Bypass: a request a web page started (`Origin`, or `Sec-Fetch-Site` other than `none`) needs the token; wrong tokens count towards the lockout | caspar-sheets `cache_server::handle`, DIFFERENCES.md | `bypass_from_a_web_page_needs_the_token_and_guesses_are_throttled`, `the_push_lockout_never_stops_this_machine_changing_bypass` |
| CORS preflight allows `X-Template-Token`; a page's wrong tokens lock out pages only, never the Push tool from the same address | caspar-sheets `Response::to_bytes`, `cache_server::lockout_key`, DIFFERENCES.md | `cors_preflight_allows_the_template_token`, `a_web_page_cannot_lock_the_push_tool_out` |
| HTTP item URLs logged without the password | caspar-web `request::without_password`, DIFFERENCES.md | `passwords_are_not_logged`, `http_oracle.rs` |
