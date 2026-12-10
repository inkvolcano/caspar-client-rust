# caspar-sheets: deliberate differences from the original

Port of SheetDataResolver, SheetCacheServer, SheetsProjectRegistry,
TemplateSheetConnection, RelayClient, LiveRunSheet, RunSheet,
SheetsPanelWidget and SheetsActionsDialog, plus `tools/php` (shipped
unchanged in `php/`) - work item 21.

What goes on a wire or on disk is byte-identical to the original, checked
by `oracle/sheets/build.sh <casparcg-client checkout>` against the C++
compiled with Qt 6.4: the cache files, the strain report, `extensions.json`,
the componentData XML, every cache-server reply (status line, headers and
body), the relay manifest and check-in bodies. The ported suites
(test-assign, test-pull, test-github's relay parts, test-server) run against
the real `relay.php` and `mock-github.php` under `php -S` when PHP is
installed, and are skipped when it is not.

## Behaviour

- **Reading JSON** (sheets from Google, the cache, a proxy or a relay,
  strain reports, extensions.json) goes through `caspar_common::qt_json`,
  the port of Qt 6.4's own parser, not serde_json. The random cases
  (item 176, `oracle/sheets/gen_cases.py`) showed serde_json reading sheet
  data differently: it refused raw control characters and lone surrogates
  in strings, refused a document starting with a byte order mark, kept a
  byte order mark at the start of a string (Qt drops it when the string has
  no escapes), and could read a long decimal as the neighbouring double
  (`-932964.0651076521` came back as `...652`). All now as Qt reads them.
  Two of Qt's habits are not copied, and the random cases avoid them:
  - a *key* that starts with a byte order mark loses the mark but is filed
    where the marked text sorts, so Qt's object cannot find its own key
    (the cell reads as empty). The port reads the cell.
  - object keys read without escapes are ordered by code point, with
    escapes by UTF-16, so a key holding U+E000..U+FFFF (U+FFFD, full-width
    forms) and one holding an emoji can come out in either order when Qt
    writes the object back. The port always uses UTF-16 order. Rows are not
    affected: their column order comes from the sheet's own text.
  - a lone surrogate (`"\ud800"`) reads as U+FFFD, as everywhere in the
    port: a Rust string cannot hold one. <!-- difference: sheets/reading-json -->

- **Error texts from the network** read as `QNetworkReply::errorString()`
  words them (`net_error`, checked against Qt 6.4: "Connection refused",
  "Host x not found", "Connection closed", "Operation canceled", "SSL
  handshake failed: ..." with Qt's certificate texts). An HTTP error reads
  "Error transferring <url> - server replied: <reason>" with the reason
  phrase the server sent (`net_error::reply_reason`). Three differences
  remain: the URL of a Sheets API or resolver error has the API key
  redacted, where Qt's text showed the key; the port talks HTTP/1.1, where
  Qt 6's QNetworkAccessManager uses HTTP/2 with servers that offer it
  (Google, GitHub), whose replies carry no reason phrase, so the C++ text
  ended at "server replied: " where the port names the reason; and a TLS
  failure that is not about the certificate gives rustls' reason after
  "SSL handshake failed: Error during SSL handshake:", where Qt gave
  OpenSSL's. <!-- difference: sheets/error-texts-from-network -->
- **Ordering where Qt left it to a hash.** The resolver's per-spreadsheet
  read stamps and external reports were `QHash`es, which Qt iterates in no
  fixed order. Where that order reaches output (the strain report, quota
  usage by key) the port keeps them in sorted maps, so it is always sorted.
  The strain report's JSON keys were sorted by Qt anyway, so no golden file
  depends on this. <!-- difference: sheets/ordering-where-qt-left-hash -->
- **Cache server limits.** The original buffered a request of any announced
  `Content-Length`, waited for it forever, took any number of connections
  and searched the whole buffer again after every read (a large body in
  small pieces took time in the square of its size). The port (item 371)
  drops, without an answer as the original does for a header block over
  64 KB: a request announcing more than 256 MiB; a connection that sends
  nothing for 60 seconds; headers not complete within 30 seconds (a client
  sending a byte now and then); a body slower than 60 seconds plus one
  second per 16 KiB; requests taking more than 1 GiB of memory across all
  connections (buffer capacity counted, and a body is never held twice). It serves at most 512 connections at once, 64 from one address,
  and closes more as they arrive. An answer the client does not take within
  60 seconds is abandoned. A failed accept (out of file handles) waits
  100 ms instead of spinning. The server listens on every network, so this
  is cheap hardening. <!-- difference: sheets/cache-server-limits -->
- **Strain counts are bounded.** Anything on the network can report reads
  of any spreadsheet id (`/strain?tick=1&count=1000`). The original kept
  every id it was ever told about and every read of the last minute. The
  port counts at most 1,024 spreadsheets (ids with no read in the last
  minute go first, then the one read longest ago) and 100,000 reads of one
  spreadsheet per minute. Nothing real comes near either. <!-- difference: sheets/strain-counts-bounded -->
- **Bypass from a web page needs the token, and guesses are throttled.**
  The original let any request from loopback flip `/bypass?on=`, and checked
  the template push token from other addresses with no limit on tries. A
  web page open in this machine's browser reaches the server from loopback
  too (by script, `<img>`, prefetch or a link), so only a request that no page
  started counts as this machine: no `Origin` header, and `Sec-Fetch-Site`
  absent (curl, tools) or `none` (a typed URL or a bookmark). Any other
  request is treated like one from the network. Wrong tokens sent to `/bypass` now count towards the same
  five-tries lockout as `/templates`, so it is no quicker way to guess the
  token. A typed URL, curl or a tool on this machine still needs no token,
  and the lockout never applies to it: a page's wrong guesses from loopback
  lock out pages, not the operator. The right token on `/bypass` clears the
  address's count of wrong ones, as it does on `/templates`.
  See docs/security.md. <!-- difference: sheets/bypass-from-web-page-needs-token -->
- **CORS preflights allow `X-Template-Token`.** Every answer's
  `Access-Control-Allow-Headers` ends `, X-Template-Token`; the original's
  stops at `Origin`, so a browser refused to send the push token from a page
  on another origin and no web page could push templates. Otherwise the
  answers are the original's bytes (`tests/golden_server.rs` compares them
  with that one header put back). <!-- difference: sheets/cors-allows-template-token -->
- **A web page's wrong tokens lock out web pages only.** The push lockout
  counts wrong tokens per address. A page in this machine's browser comes
  from loopback, like the operator's Push tool, so requests a page started
  (`Origin`, or `Sec-Fetch-Site` other than `none`) are counted under
  `<address> (web page)`. A drive-by page can then lock out pages, but not the
  Push tool's `/templates` requests. The original has one count per address,
  but no page could send the token there. <!-- difference: sheets/page-guesses-lock-out-pages-only -->
- **Listening on every network** is dual stack on every platform, as Qt's
  `QHostAddress::Any` is (a plain `::` socket would be IPv6-only on Windows). <!-- difference: sheets/listening-every-network -->
- **The run sheet PDF** is drawn by the port's own small PDF writer
  (`src/pdf.rs`) in the core Helvetica fonts. The HTML the original handed
  to `QTextDocument` is built byte for byte (`run_sheet::html`, tested), and
  the PDF lays out the same table: landscape A4, 12 mm page margins plus the
  2 cm frame margin `QTextDocument::print` adds, page numbers bottom right,
  columns at the original's percentages and widened to their longest word as
  Qt's table layout does. It is not the same bytes as QPdfWriter's output.
  Text outside Windows-1252 (Greek, Cyrillic, CJK) is drawn, as Qt draws
  it, with a system font that has it, embedded as a subset
  (`src/pdf_font.rs`): the first TrueType face found, trying the platform's
  usual CJK fonts first, where Qt asks fontconfig or the platform. Such
  text is not made bold or italic, and a character whose only system font
  has CFF outlines (`.otf`) still prints as `?`. Reference pictures are
  drawn (scaled to 160 x 90, transparency on white). <!-- difference: sheets/run-sheet-pdf -->
- **The live run sheet** knows items by an id the UI gives them (the
  original used the command's address, and forgot it when the command was
  destroyed: call `LiveRunSheet::forget`). The rundowns and loudness
  readings come through the `LiveRundowns` trait instead of walking the
  widget tree. The page (`src/live_run_sheet_page.html`) is the original's,
  unchanged. <!-- difference: sheets/live-run-sheet -->
- **The Sheets panel** draws its table with an egui grid. Column widths
  follow the contents as `resizeColumnToContents` did; the scroll position
  is kept across polls because the grid is not rebuilt (the original kept it
  by skipping unchanged polls, which the model still does: `generation`).
  The colour picker is egui's, not `QColorDialog`; the template field is a
  text field with a pick list beside it rather than an editable combo. <!-- difference: sheets/sheets-panel -->
- **Fetches** run on a tokio runtime handed to `SheetsPanelModel::new` and
  come back on the next frame (`pump`); with no runtime nothing is fetched,
  which the example and the tests use. <!-- difference: sheets/fetches -->

## What it runs on

- `Settings` (`src/settings.rs`) is implemented by `caspar_db::Database`, the
  client's configuration and device list; `MemorySettings` remains for
  tests, the example and a window without a database. <!-- difference: sheets/settings-src-settings-rs-implemented-caspar -->
- `TemplatePacks` (`src/template_packs.rs`) is implemented by
  `InstallerPacks`, over `caspar_ops::template_installer`; the server and
  relay tests run against it. The host name and OS name come from there too. <!-- difference: sheets/templatepacks-src-template-packs-rs-implemented -->
- `complete_base_name` is `qtcompat::file_info::complete_base_name`, which
  takes the platform's separators as `QFileInfo` does (the stand-in took a
  backslash as one everywhere). <!-- difference: sheets/complete-base-name-qtcompat-file-info -->
- The `SheetsHost` trait is implemented by the window
  (`caspar-ui/src/host/sheets.rs`): `CG ADD/UPDATE/STOP` through the device
  manager, channel activity and as-run lines to the Activity and HTTP Log
  panels, the library's template names from the database. <!-- difference: sheets/sheetshost-trait-implemented-window-caspar-ui -->

## Not ported here

- GitHub publishing (`RepoPublisher`, the publish half of test-github) is
  in `caspar-updater` (work item 23). <!-- difference: sheets/github-publishing-repopublisher-publish-half-test -->
