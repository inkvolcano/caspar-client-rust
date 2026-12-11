# Differences triage: engine and data crates

Work item 342. Every entry of the differences index
([differences-index.md](differences-index.md)) for caspar-amcp, caspar-common,
qtcompat, caspar-db, caspar-osc, caspar-gpi, caspar-ndi, caspar-web,
caspar-repository, caspar-commands, caspar-rundown, caspar-rundown-io,
caspar-rundown-tabs, caspar-onair, caspar-playout, caspar-core,
caspar-settings, caspar-updater and caspar-push, tagged as one of the kinds
below. caspar-gpi and caspar-ndi have no `DIFFERENCES.md` and no entries.
Item 341 does the same for caspar-ui, the panel crates, caspar-ops,
caspar-preview and caspar-sheets.

Triaged against `main` at 01a91686 (2026-12-10). In these crates a fixable
difference changes what goes on the wire or to disk, so every fix keeps its
oracle golden file matching.

## Fixed in this PR

One commit each; the entry is gone and a test pins the C++ behaviour.

| Entry | What changed | Oracle |
|---|---|---|
| `common/format-length-infinite` | `format_length(inf)` shows `0:00`, as the original's x86-64 release builds do (`qRound64` now converts out-of-range values as `cvttsd2si` does). | The random differential (`caspar-common/tests/differential.rs`) replays those lines instead of setting them aside; golden unchanged. |
| `updater/exact-decimal-ties-sizes-round-away` | Stale: sizes already went through `qtcompat::fmt_f`, which rounds ties away from zero as Qt does. Entry removed, test pins 1.25 GB as "1.3 GB". | `oracle/caspar-updater` goldens unchanged. |
| `settings/qdir-homepath-windows` | The Windows home folder follows `QDir::homePath()`: the profile folder Windows reports first, then `%USERPROFILE%`, `%HOMEDRIVE%%HOMEPATH%`, `%HOME%`, `c:/`, each only when the folder exists. A stale `%USERPROFILE%` no longer moves the data folder away from the C++ client's. | Worked from `qfilesystemengine_win.cpp`; tested with the system calls passed in on every OS, plus the real lookup on Windows CI. |
| `updater/network-error-texts-close-qt-s`, `push/errorstring-wording` (follow-up) | Kept, but narrowed: refused/closed/reset connections, cut-short bodies, non-HTTP answers, refused certificates (self-signed, untrusted, expired, not yet valid, wrong host), more than 50 redirects and `https` to `http` now read as Qt 6.4.2 words them in both crates (`qtcompat::network`); both trust the system store as Qt does (Template Push used webpki's list). Only OpenSSL's own text for a non-certificate handshake failure differs. | `oracle/network` (21 cases, golden in `crates/qtcompat/tests/golden/network.golden`); both crates' tests run the same servers. |
| `rundown-tabs/paste-linked-clones-rewrites-clipboard-copy` (follow-up) | Paste as Linked Clones writes the clipboard back through Boost's `write_xml`, as the original (`ptree::write_xml`, `rundown_xml::relink_clipboard`). | `oracle/ptree_write` against Boost 1.83 on every `ptree.cases` document plus new ones. |
| `db/kept-failing-query-no-placeholders-c` (follow-up) | A library filter query that does not prepare logs the statement the C++ built and "No query Unable to fetch row" / "Parameter count mismatch"; the no-query line lost a stray space. | Qt 6.4.2 QSQLITE, `caspar-db/tests/failing_query_log.rs`. |
| `settings/fallback-files-keys`, `settings/no-lock-file` (follow-up) | Linux `QSettings` reads the organisation and `$XDG_CONFIG_DIRS` fallbacks (`FallbackSettings`), and INI writes take Qt's `QLockFile`. | Checked against Qt 6.4.2 (`caspar-settings/tests/fallbacks.rs` values; lock waits both ways). |
| `db/kept-timecode-clip-without-length-c` (follow-up) | A clip without a length stores a NULL `Library.Timecode`, as the C++ null `QString` does (`LibraryModel::timecode_null`, `with_timecode`). `core/media-row-no-date-stored-null` was stale: the C++ timestamp is never empty, so it is gone. | `caspar-db/tests/differences.rs`, `caspar-core/tests/library_manager.rs`. |
| `web/accept-language-linux` (follow-up) | Accept-Language on Linux comes from Qt 6.4.2's own locale table and lookup rule (`qt_locales.rs`, generated), including `qlocale_unix`'s fallback. | `oracle/locale_names` (550 cases, 0 differences). |

## Fixable, left for the main thread

Each would change wire or disk output, needs an oracle re-run, or collides
with an open PR. Estimates include re-running the oracle.

| Entry | Work | Estimate | Recommendation |
|---|---|---|---|
| `settings/ini-files-windows` | Case-insensitive keys and file order for INI on Windows. Nothing uses an INI file on Windows. | 2 h | Keep. |
| `settings/dates`, `settings/datetime-types-crate-does-not-decode` | Decode plist dates and `@DateTime`/QtGui `@Variant` types instead of keeping bytes. Same bytes for anything Qt wrote. | 3-4 h | Keep. |
| `updater/operating-system-line-about-txt-approximated` | Port `QSysInfo::prettyProductName()` fully (rare Windows editions, macOS names). Bug report text only. | 2 h | Keep. |
| `web/unicode-host-names`, `qtcompat/georgian-capitals-unassigned-code-points-host` | Ship Qt 6.4's Unicode 14 UTS #46 table instead of the `idna` crate's newer one. | 3 h | Fixed: qtcompat rejects what Qt's table rejects (list generated from Qt into `qchar_tables.rs`). |
| `web/http-1-1-over-tls` | Negotiate HTTP/2 by ALPN for `https`, as Qt 6 does. Request content is the same. | 4 h | Keep. |
| `common/config-reader-re-implementation-qxmlstreamreader-not`, `common/server-config-error-wording` | Port Qt's generated LALR XML grammar so every malformed server config gets Qt's message and line (47 of 2,000 random documents differ today). | 1-2 days | Keep: both refuse the same files. |

## Waiting on nick

16 entries are the open questions in [decisions-for-nick.md](decisions-for-nick.md):
Q2a (linked clones duplicate data rows), Q3 (HTTP cookies, Digest, `file:`),
Q4a-d (shadow quirks), Q10 (truncated frame rates), Q11 (59.94 AutoPlay).
Each is fixable in under an hour once answered, except Q3 (a few hours per
feature) and Q4 (also changes the C++ client).

## Every entry

262 entries: 95 deliberate, 75 same as C++, 43 not behaviour, 8 cannot be done reasonably, 16 waiting on nick, 6 handled by an open PR, 19 fixable, over an hour or blocked.

| Tag | Meaning |
|---|---|
| B | deliberate: fixes a C++ bug or hazard |
| K | same as C++ (kept, or fixed to match) |
| N | not behaviour (code shape, method parity, wiring notes) |
| C | cannot be done reasonably (Rust/egui/platform limit) |
| W | waiting on nick (docs/decisions-for-nick.md) |
| P | handled by an open PR |
| F | fixable, over an hour or blocked (see the list above) |

### caspar-amcp

| Entry | Tag | Note |
|---|---|---|
| [`amcp/disconnect-cancels-pending-reconnect`](../crates/caspar-amcp/DIFFERENCES.md#L14) Disconnect cancels a pending reconnect. | B |  |
| [`amcp/each-connection-starts-fresh-line-decoder`](../crates/caspar-amcp/DIFFERENCES.md#L17) Each connection starts with fresh line and decoder state. | B |  |
| [`amcp/write-never-waits-server`](../crates/caspar-amcp/DIFFERENCES.md#L23) A write never waits for the server | B |  |
| [`amcp/disconnect-drops-what-stalled-server-has`](../crates/caspar-amcp/DIFFERENCES.md#L28) Disconnect drops what a stalled server has not taken. | B |  |
| [`amcp/one-attempt-given-up-after-five`](../crates/caspar-amcp/DIFFERENCES.md#L35) One attempt is given up after five seconds | B |  |
| [`amcp/tcp-keepalive`](../crates/caspar-amcp/DIFFERENCES.md#L44) TCP keepalive is on | B |  |
| [`amcp/resolveipaddress-waits-most-250-ms`](../crates/caspar-amcp/DIFFERENCES.md#L49) `resolveIpAddress` waits at most 250 ms | B |  |
| [`amcp/no-amcp-reply-timeout-server-accepts`](../crates/caspar-amcp/DIFFERENCES.md#L54) No AMCP reply timeout: a server that accepts commands and never answers is still connec... | K |  |
| [`amcp/commands-written-while-server-disconnected-dropped`](../crates/caspar-amcp/DIFFERENCES.md#L56) Commands written while a server is disconnected are dropped, not kept for the next conn... | K |  |
| [`amcp/after-drop-next-attempt-five-seconds`](../crates/caspar-amcp/DIFFERENCES.md#L58) After a drop the next attempt is five seconds later; Connect pressed again while retryi... | K |  |
| [`amcp/resolveipaddress-returns-anything-qhostaddress-accepts-written`](../crates/caspar-amcp/DIFFERENCES.md#L64) `resolveIpAddress()` returns anything `QHostAddress` accepts as it was written (`127.1`... | K |  |
| [`amcp/caspardevice-mediainfochanged-declared-original-but-never`](../crates/caspar-amcp/DIFFERENCES.md#L73) `CasparDevice::mediaInfoChanged`: declared in the original but never emitted (no `MINFO... | N |  |

### caspar-common

| Entry | Tag | Note |
|---|---|---|
| [`common/reference-images-encoded-image-crate-not`](../crates/caspar-common/DIFFERENCES.md#L11) Reference images are encoded by the `image` crate, not Qt's codecs | C | needs Qt's image codecs and smooth scaler; pictures read in both |
| [`common/lone-utf-16-surrogate-json-reads`](../crates/caspar-common/DIFFERENCES.md#L16) A lone UTF-16 surrogate in JSON reads as U+FFFD | C | Rust `String` cannot hold a lone UTF-16 surrogate; reads and writes the same text |
| [`common/n-inside-names-not-re-substituted`](../crates/caspar-common/DIFFERENCES.md#L21) `%N` inside names is not re-substituted | B |  |
| [`common/n-inside-fields-not-re-substituted`](../crates/caspar-common/DIFFERENCES.md#L33) `%N` inside fields is not re-substituted | B |  |
| [`common/equal-keys-keep-their-input-order`](../crates/caspar-common/DIFFERENCES.md#L37) Equal keys keep their input order | B |  |
| [`common/half-surrogate-pair-becomes-u-fffd`](../crates/caspar-common/DIFFERENCES.md#L41) Half a surrogate pair becomes U+FFFD | C | Rust `String` cannot hold a lone UTF-16 surrogate; reads and writes the same text |
| [`common/config-reader-re-implementation-qxmlstreamreader-not`](../crates/caspar-common/DIFFERENCES.md#L49) The config reader is a re-implementation of `QXmlStreamReader`, not a port of its gener... | F |  |
| [`common/server-config-whitespace-values-survives-save`](../crates/caspar-common/DIFFERENCES.md#L59) Server config whitespace in values survives a save | B |  |
| [`common/server-config-namespaces-survive-save`](../crates/caspar-common/DIFFERENCES.md#L69) Server config namespaces survive a save | B |  |
| [`common/invalid-qdatetime-none`](../crates/caspar-common/DIFFERENCES.md#L71) An invalid `QDateTime` is `None` | N |  |
| [`common/server-config-error-wording`](../crates/caspar-common/DIFFERENCES.md#L103) Server config error wording | F |  |
| [`common/as-run-line-refused-command-not-compared`](../crates/caspar-common/DIFFERENCES.md#L107) The as-run line after a refused command | N |  |

### qtcompat

| Entry | Tag | Note |
|---|---|---|
| [`qtcompat/double-returns-none-overflow`](../crates/qtcompat/DIFFERENCES.md#L8) `to_double` returns `None` on overflow. | N |  |
| [`qtcompat/qurl-resolved-whole-or-path`](../crates/qtcompat/DIFFERENCES.md#L13) `QUrl::resolved` with a whole "./" or "../" path. | B | Qt bug (reads past the string's end) |
| `qtcompat/georgian-capitals-unassigned-code-points-host` Georgian capitals and unassigned code points in a host name. | F | Fixed (now `qtcompat/host-name-qt-s-unicode-14-rejects`). |
| [`qtcompat/toint-tolonglong-skip-only-ascii-whitespace`](../crates/qtcompat/DIFFERENCES.md#L25) `toInt`/`toLongLong` skip only ASCII whitespace (C `isspace`), and stop at a NUL: "5\0x... | K |  |
| [`qtcompat/qhostaddress-url-s-ipv4-host-reject`](../crates/qtcompat/DIFFERENCES.md#L26) `QHostAddress` and a URL's IPv4 host reject non-ASCII text after an embedded NUL as Qt... | K |  |
| [`qtcompat/ipvfuture-host-qt-cannot-parse-leaves`](../crates/qtcompat/DIFFERENCES.md#L27) An IPvFuture host Qt cannot parse leaves what it parsed so far in `host()`. | K |  |
| [`qtcompat/qurl-fromencoded-reads-bad-utf-8`](../crates/qtcompat/DIFFERENCES.md#L28) `QUrl::fromEncoded` reads bad UTF-8 as `QString::fromUtf8` does (one U+FFFD per byte). | K |  |
| [`qtcompat/qurl-toace-forbids-leading-dot-non`](../crates/qtcompat/DIFFERENCES.md#L31) `QUrl::toAce` forbids a leading dot, and for non-ASCII names only maps, normalises and... | K |  |

### caspar-db

| Entry | Tag | Note |
|---|---|---|
| [`db/long-database-paths-open-windows`](../crates/caspar-db/DIFFERENCES.md#L12) Long database paths open on Windows. | B |  |
| [`db/databasemanager-getinstance-no-global-instance-caspar`](../crates/caspar-db/DIFFERENCES.md#L21) `DatabaseManager::getInstance`: no global instance. `caspar_core::ClientCore` opens the... | N |  |
| [`db/databasemanager-uninitialize-empty-function-original-connection`](../crates/caspar-db/DIFFERENCES.md#L23) `DatabaseManager::uninitialize`: an empty function in the original. The connection clos... | N |  |
| [`db/reopening-recent-rundown-logs-nothing`](../crates/caspar-db/DIFFERENCES.md#L32) Reopening a recent rundown logs nothing. | B |  |
| [`db/fixed-add-device-database-whose-device`](../crates/caspar-db/DIFFERENCES.md#L41) Fixed: Add Device on a database whose Device table is missing said SQLite's "no such ta... | K |  |
| [`db/fixed-thumbnail-whose-insert-failed-linked`](../crates/caspar-db/DIFFERENCES.md#L43) Fixed: a thumbnail whose insert failed was linked to the id of the connection's previou... | K |  |
| [`db/kept-timecode-clip-without-length-c`](../crates/caspar-db/DIFFERENCES.md#L47) Kept: Timecode of a clip without a length. The C++ passes a null `QString` for a clip w... | F |  |
| [`db/kept-failing-query-no-placeholders-c`](../crates/caspar-db/DIFFERENCES.md#L50) Kept: a failing query with no placeholders that the C++ ran through `prepare()` (only t... | F |  |

### caspar-osc

| Entry | Tag | Note |
|---|---|---|
| [`osc/bundle-element-size-0xfffffffc-hung-osc`](../crates/caspar-osc/DIFFERENCES.md#L8) A bundle element size of `0xFFFFFFFC` hung the OSC thread. | B |  |
| [`osc/two-blobs-first-running-past-end`](../crates/caspar-osc/DIFFERENCES.md#L14) Two blobs, the first running past the end, crashed the client. | B |  |
| [`osc/message-too-long-oscsender-s-256`](../crates/caspar-osc/DIFFERENCES.md#L17) A message too long for `OscSender`'s 256 byte buffer ended the client. | B |  |
| [`osc/host-name-did-not-resolve-sent`](../crates/caspar-osc/DIFFERENCES.md#L20) A host name that did not resolve was sent to 0.0.0.0. | B |  |
| [`osc/control-listener-s-400-ms-batch`](../crates/caspar-osc/DIFFERENCES.md#L22) The control listener's 400 ms batch timer is not ported. | K |  |
| [`osc/subscription-handlers-run-snapshot-subscribers`](../crates/caspar-osc/DIFFERENCES.md#L27) Subscription handlers run on a snapshot of the subscribers | B |  |
| [`osc/monitor-batch-interval-0-or-less`](../crates/caspar-osc/DIFFERENCES.md#L30) A monitor batch interval of 0 (or less) is 1 ms. | C | tokio intervals cannot be 0; 1 ms is the nearest |
| [`osc/oscthread-qthread-ran-oscpack-s-socketreceivemultiplexer`](../crates/caspar-osc/DIFFERENCES.md#L44) `OscThread::*`: the QThread that ran oscpack's `SocketReceiveMultiplexer`. Each listene... | N |  |
| [`osc/oscsubscription-notifysubscriber-oscsubscription-subscriptionreceived-registry-called`](../crates/caspar-osc/DIFFERENCES.md#L48) `OscSubscription::notifySubscriber`, `OscSubscription::subscriptionReceived`: the regis... | N |  |

### caspar-web

| Entry | Tag | Note |
|---|---|---|
| [`web/basic-authentication-follows-qt-s-per`](../crates/caspar-web/DIFFERENCES.md#L30) Basic authentication follows Qt's per-connection rules. | K |  |
| [`web/credentials-sent-latin-1`](../crates/caspar-web/DIFFERENCES.md#L33) Credentials are sent as Latin-1 | K |  |
| [`web/redirect-whose-next-hop-fails-keeps`](../crates/caspar-web/DIFFERENCES.md#L37) A redirect whose next hop fails keeps the redirect's status. | K |  |
| [`web/accept-encoding-gzip-deflate`](../crates/caspar-web/DIFFERENCES.md#L65) Accept-Encoding is `gzip, deflate`. | B | what the release builds send |
| [`web/http-1-1-over-tls`](../crates/caspar-web/DIFFERENCES.md#L68) HTTP/1.1 over TLS. | F |  |
| [`web/control-characters-host-header-percent-encoded`](../crates/caspar-web/DIFFERENCES.md#L78) Control characters in the Host header are percent-encoded | B | security (docs/security.md) |
| [`web/password-item-s-url-not-logged`](../crates/caspar-web/DIFFERENCES.md#L84) A password in an item's URL is not logged | B | security (docs/security.md) |
| [`web/cookies`](../crates/caspar-web/DIFFERENCES.md#L92) Cookies. | W | Q3 (keep recommended) |
| [`web/digest-ntlm-negotiate-authentication`](../crates/caspar-web/DIFFERENCES.md#L95) Digest, NTLM and Negotiate authentication. | W | Q3 (keep recommended) |
| [`web/file-data-qrc-urls`](../crates/caspar-web/DIFFERENCES.md#L97) `file:`, `data:` and `qrc:` URLs. | W | Q3 (keep recommended) |
| [`web/unicode-host-names`](../crates/caspar-web/DIFFERENCES.md#L100) Unicode host names | F |  |
| [`web/accept-language-linux`](../crates/caspar-web/DIFFERENCES.md#L104) Accept-Language on Linux | F |  |

### caspar-repository

| Entry | Tag | Note |
|---|---|---|
| [`repository/malformed-add-or-remove-skipped`](../crates/caspar-repository/DIFFERENCES.md#L17) A malformed ADD or REMOVE is skipped. | B |  |
| [`repository/message-cut-off-lost-connection-dropped`](../crates/caspar-repository/DIFFERENCES.md#L22) A message cut off by a lost connection is dropped on reconnect. | B |  |
| [`repository/each-connection-decoded-new-stream`](../crates/caspar-repository/DIFFERENCES.md#L28) Each connection is decoded as a new stream. | B |  |
| [`repository/subscribe-does-not-re-substitute-1`](../crates/caspar-repository/DIFFERENCES.md#L32) `SUBSCRIBE` does not re-substitute `%1`/`%2` inside the rundown name. | B |  |
| [`repository/disconnect-cancels-pending-retry`](../crates/caspar-repository/DIFFERENCES.md#L39) Disconnect cancels a pending retry. | B |  |
| [`repository/disconnectdevice-reports-connection-change-even-when`](../crates/caspar-repository/DIFFERENCES.md#L44) `disconnectDevice()` reports a connection change even when it was not connected, as the... | K |  |

### caspar-commands

| Entry | Tag | Note |
|---|---|---|
| [`commands/unknown-item-type-skipped`](../crates/caspar-commands/DIFFERENCES.md#L14) An unknown item type is skipped. | B |  |
| [`commands/registries-not-global`](../crates/caspar-commands/DIFFERENCES.md#L20) The registries are not global. | N |  |
| [`commands/group-members-sync-order-they-joined`](../crates/caspar-commands/DIFFERENCES.md#L23) Group members sync in the order they joined. | B |  |
| [`commands/signals-queue`](../crates/caspar-commands/DIFFERENCES.md#L28) Signals are a queue. | N |  |
| [`commands/parser-reads-unicode-scalar-values`](../crates/caspar-commands/DIFFERENCES.md#L33) The parser reads Unicode scalar values. | B | the C++ output differs per OS; the port follows Linux/x86-64 |
| [`commands/active-animation-driven-caller-s-clock`](../crates/caspar-commands/DIFFERENCES.md#L36) The active animation is driven by the caller's clock. | N |  |
| [`commands/keyvaluemodel-local`](../crates/caspar-commands/DIFFERENCES.md#L39) `KeyValueModel` is local | N |  |
| [`commands/httpgetcommand-httppostcommand-templatecommand-append-rows-they`](../crates/caspar-commands/DIFFERENCES.md#L44) `HttpGetCommand`, `HttpPostCommand` and `TemplateCommand` append the rows they read to... | W | Q2a (fix both recommended) |
| [`commands/templatecommand-reads-autoplay-without-setter-s`](../crates/caspar-commands/DIFFERENCES.md#L45) `TemplateCommand` reads `autoplay` without its setter's signals. | B |  |
| [`commands/several-commands-fall-back-misspelt-transtitionduration`](../crates/caspar-commands/DIFFERENCES.md#L48) Several commands fall back to the misspelt `transtitionDuration` when `transitionDurati... | B |  |
| [`commands/clone-group-sync-goes-through-xml`](../crates/caspar-commands/DIFFERENCES.md#L50) A clone-group sync goes through XML, so floats lose precision past `%g`'s six digits ex... | B |  |
| [`commands/templatecommandtest-xmlroundtripallproperties-fails-original-hotkey-index`](../crates/caspar-commands/DIFFERENCES.md#L53) `TemplateCommandTest::xmlRoundtripAllProperties` fails in the original (hotkey index 1... | B |  |
| [`commands/0-other-negative-zeros-read-0`](../crates/caspar-commands/DIFFERENCES.md#L55) `-0` and other negative zeros read as `0` (the original's `get<float>` never gives a ne... | B |  |
| [`commands/grid-out-int-range-or-nan`](../crates/caspar-commands/DIFFERENCES.md#L63) `<grid>` out of `int` range (or NaN) reads as `INT_MIN`. This matches the x86-64 builds... | K | matches x86-64 builds |
| [`commands/clonegroupregistry-getinstance-triggerbankregistry-getinstance-registries-not`](../crates/caspar-commands/DIFFERENCES.md#L74) `CloneGroupRegistry::getInstance`, `TriggerBankRegistry::getInstance`: the registries a... | N |  |
| [`commands/abstractproperties-two-method-interface-readproperties-writeproperties`](../crates/caspar-commands/DIFFERENCES.md#L76) `AbstractProperties::*`: a two-method interface (`readProperties`, `writeProperties`).... | N |  |
| [`commands/abstractplayoutcommand-interface-rundown-widgets-implement-one`](../crates/caspar-commands/DIFFERENCES.md#L79) `AbstractPlayoutCommand::*`: the interface the rundown *widgets* implement. Its one met... | N |  |
| [`commands/decklinkinputcommand-resetdevice-decklinkinputcommand-resetformat-signals-original`](../crates/caspar-commands/DIFFERENCES.md#L81) `DeckLinkInputCommand::resetDevice`, `DeckLinkInputCommand::resetFormat`: signals the o... | N |  |

### caspar-rundown

| Entry | Tag | Note |
|---|---|---|
| [`rundown/moving-or-grouping-row-keeps-row`](../crates/caspar-rundown/DIFFERENCES.md#L12) Moving or grouping a row keeps the row. | B |  |
| [`rundown/linked-clone-ctrl-drag-copy-keep`](../crates/caspar-rundown/DIFFERENCES.md#L18) A linked clone and a Ctrl+drag copy keep the whole command | B |  |
| [`rundown/inner-group-moves-up-down-inside`](../crates/caspar-rundown/DIFFERENCES.md#L25) An inner group moves up and down inside its outer group. | B |  |
| [`rundown/after-undo-redo-trigger-banks-registered`](../crates/caspar-rundown/DIFFERENCES.md#L29) After Undo/Redo, trigger banks are registered again at every depth. | B |  |
| [`rundown/pasted-bank-number-settled-every-depth`](../crates/caspar-rundown/DIFFERENCES.md#L34) A pasted bank number is settled on top-level rows and the rows directly in them | B |  |
| [`rundown/removed-moved-rows-forgotten-autoplay-completely`](../crates/caspar-rundown/DIFFERENCES.md#L41) Removed and moved rows are forgotten by autoplay completely. | B |  |
| [`rundown/extract-transforms-keeps-what-cannot-make`](../crates/caspar-rundown/DIFFERENCES.md#L50) Extract Transforms keeps what it cannot make rows of. | B |  |
| [`rundown/extracted-fill-keeps-mipmap`](../crates/caspar-rundown/DIFFERENCES.md#L53) An extracted Fill keeps its mipmap. | B |  |
| [`rundown/absorb-extract-transforms-undo-steps`](../crates/caspar-rundown/DIFFERENCES.md#L56) Absorb and Extract Transforms are undo steps. | B |  |
| [`rundown/stepping-selection-above-or-below-inner`](../crates/caspar-rundown/DIFFERENCES.md#L63) Stepping the selection above or below an inner group uses the group's row number at the... | K |  |
| [`rundown/itemscheduler-truncates-frame-rate-whole-number`](../crates/caspar-rundown/DIFFERENCES.md#L64) `ItemScheduler` truncates the frame rate to a whole number (29.97 is 29). | W | Q10 (keep recommended) |
| [`rundown/template-autoplay-group-played-group-not`](../crates/caspar-rundown/DIFFERENCES.md#L66) A template in an autoplay group is played with the group and not queued, but a queue re... | K |  |
| [`rundown/end-chain-autoplay-tint-removed-while`](../crates/caspar-rundown/DIFFERENCES.md#L68) At the end of a chain the autoplay tint is removed while the "current autoplay item" po... | K |  |
| [`rundown/movie-followed-gateway-not-asked-report`](../crates/caspar-rundown/DIFFERENCES.md#L70) A movie followed by a gateway is not asked to report at its end, whatever follows the g... | K |  |
| [`rundown/play-now-logged-play`](../crates/caspar-rundown/DIFFERENCES.md#L71) Play Now is logged as "Play". | K |  |
| [`rundown/repository-change-whose-items-have-no`](../crates/caspar-rundown/DIFFERENCES.md#L73) A repository change whose items have no story id waits while nothing is selected (both... | K |  |
| [`rundown/osc-triggers-single-rows-trigger-banks`](../crates/caspar-rundown/DIFFERENCES.md#L79) OSC triggers of single rows and trigger banks are rundown methods | K |  |
| [`rundown/extract-transforms-status-line-counts-commit`](../crates/caspar-rundown/DIFFERENCES.md#L81) Extract Transforms' status line counts the Commit row: one opacity reads "Extracted 2 t... | K |  |
| [`rundown/rows-extract-makes-read-volume-saturation`](../crates/caspar-rundown/DIFFERENCES.md#L84) The rows Extract makes read volume, saturation, contrast, brightness, rotation, opacity... | K |  |
| [`rundown/absorb-extract-compare-copy-effective-channel`](../crates/caspar-rundown/DIFFERENCES.md#L86) Absorb and Extract compare and copy the effective channel, so on an item redirected to... | K |  |

### caspar-rundown-io

| Entry | Tag | Note |
|---|---|---|
| [`rundown-io/save-cannot-written-says-so`](../crates/caspar-rundown-io/DIFFERENCES.md#L30) A save that cannot be written says so. | B |  |
| [`rundown-io/auto-save-full-disk-keeps-last`](../crates/caspar-rundown-io/DIFFERENCES.md#L34) An auto-save on a full disk keeps the last good copy. | B |  |
| [`rundown-io/two-rundowns-one-name-each-get`](../crates/caspar-rundown-io/DIFFERENCES.md#L42) Two rundowns of one name each get a recovery copy. | B |  |
| [`rundown-io/rundown-very-long-name-gets-recovery`](../crates/caspar-rundown-io/DIFFERENCES.md#L48) A rundown with a very long name gets a recovery copy. | B |  |
| [`rundown-io/recovery-copy-cannot-opened-kept`](../crates/caspar-rundown-io/DIFFERENCES.md#L53) A recovery copy that cannot be opened is kept. | B |  |
| [`rundown-io/message-damaged-recovery-copy-names-copy`](../crates/caspar-rundown-io/DIFFERENCES.md#L57) The message for a damaged recovery copy names the copy. | B |  |
| [`rundown-io/recovered-rundown-never-had-file-listed`](../crates/caspar-rundown-io/DIFFERENCES.md#L63) A recovered rundown that never had a file is listed as "New Rundown" in the recovery pr... | K |  |
| [`rundown-io/recovery-copy-stays-folder-after-rundown`](../crates/caspar-rundown-io/DIFFERENCES.md#L65) A recovery copy stays in the folder after its rundown is saved, until the client quits... | K |  |
| [`rundown-io/yes-quit-prompt-rundown-without-file`](../crates/caspar-rundown-io/DIFFERENCES.md#L67) Yes in the quit prompt for a rundown without a file opens the Save dialog; cancelling t... | K |  |
| [`rundown-io/save-removes-file-before-writing-new`](../crates/caspar-rundown-io/DIFFERENCES.md#L69) Save removes the file before writing the new one (not atomic). The version kept just be... | K |  |
| [`rundown-io/opening-file-drops-every-carriage-return`](../crates/caspar-rundown-io/DIFFERENCES.md#L71) Opening a file drops every carriage return (Qt's text mode), also lone ones inside valu... | K |  |
| [`rundown-io/opening-file-cannot-read-does-nothing`](../crates/caspar-rundown-io/DIFFERENCES.md#L72) Opening a file that cannot be read does nothing and says nothing. | K |  |
| [`rundown-io/src-qt-rs-qiodevice-text-reading`](../crates/caspar-rundown-io/DIFFERENCES.md#L78) `src/qt.rs`: `QIODevice::Text` reading, `QFileInfo::absolutePath`, `QDir::entryList` wi... | P | PR #293 moves src/qt.rs into qtcompat |
| [`rundown-io/caspar-ops-rundown-versions-keep-version`](../crates/caspar-rundown-io/DIFFERENCES.md#L81) `caspar_ops::rundown_versions::keep_version` is used as it is; its `versions_kept` take... | N |  |
| [`rundown-io/showing-dialogs-filedialog-native-open-save`](../crates/caspar-rundown-io/DIFFERENCES.md#L91) It shows the dialogs: `FileDialog` (native open/save), `Prompt` (Yes/No/Cancel, drawn w... | N |  |
| [`rundown-io/calling-autosavetimer-apply-startup-when-settings`](../crates/caspar-rundown-io/DIFFERENCES.md#L93) It calls `AutoSaveTimer::apply` at startup and when Settings closes (`RundownFiles::app... | N |  |
| [`rundown-io/tab-paste-real-rundown-caspar-commands`](../crates/caspar-rundown-io/DIFFERENCES.md#L97) `Tab::paste` for the real rundown is `caspar-rundown-tabs`' `src/file_tab.rs` (the rows... | N |  |

### caspar-rundown-tabs

| Entry | Tag | Note |
|---|---|---|
| [`rundown-tabs/closing-split-leaves-one-rundown-active`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L27) Closing the split leaves one rundown active. | B |  |
| [`rundown-tabs/cross-tab-gateway-loops-cut`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L31) Cross-tab gateway loops are cut. | B |  |
| [`rundown-tabs/focus-jump-tab-closed-dropped`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L34) A focus jump to a tab that was closed is dropped. | B |  |
| [`rundown-tabs/paste-linked-clones-rewrites-clipboard-copy`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L38) Paste as Linked Clones rewrites the clipboard in the copy format. | F |  |
| [`rundown-tabs/damaged-row-inside-pasted-data`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L43) A damaged row inside pasted data. | B |  |
| [`rundown-tabs/search-matches-whose-row-has-gone`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L46) Search matches whose row has gone. | B |  |
| [`rundown-tabs/tab-drag-log-lines`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L50) Tab drag log lines. | F |  |
| [`rundown-tabs/openrundownfromurlevent-carries-path-opens-nothing-slot`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L56) An `OpenRundownFromUrlEvent` that carries a path opens nothing: the slot only shows the... | K |  |
| [`rundown-tabs/tab-made-new-rundown-has-no`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L58) A tab made by New Rundown has no tooltip; the first tab and the one a split creates hav... | K |  |
| [`rundown-tabs/rundown-downloaded-from-repository-not-pasted`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L61) A rundown downloaded from the repository is not pasted as a repository paste (`pasteXml... | K |  |
| [`rundown-tabs/allowremotetriggeringevent-compact-view-toggle-act-whichever`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L65) `AllowRemoteTriggeringEvent` and the Compact View toggle act on whichever rundown is ac... | K |  |
| [`rundown-tabs/tab-renamed-after-file-before-file`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L68) The tab is renamed after a file before the file has been read (`ActiveRundownChangedEve... | K |  |
| [`rundown-tabs/closing-tab-re-enables-new-open`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L70) Closing a tab re-enables New and Open whenever the count is at or under the maximum (`<... | K |  |
| [`rundown-tabs/split-s-new-rundown-takes-undo`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L72) A split's new rundown takes the undo group's active stack although the focus stays in t... | K |  |
| [`rundown-tabs/activating-deactivating-tab-both-announce-current`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L74) Activating and deactivating a tab both announce its current row (`RundownItemSelectedEv... | K |  |
| [`rundown-tabs/duplicate-leaves-clipboard-text-but-not`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L77) Duplicate leaves the clipboard text as it was but not the window's memory of the last c... | K |  |
| [`rundown-tabs/save-preset-replaces-what-operator-had`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L79) Save as Preset replaces what the operator had on the clipboard. (Adding a preset does n... | K |  |
| [`rundown-tabs/files`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L92) Files | N |  |
| [`rundown-tabs/view`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L97) The view | N |  |
| [`rundown-tabs/shell`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L105) The shell | N |  |
| [`rundown-tabs/gpi`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L107) GPI | N |  |
| [`rundown-tabs/xmlcodec-caspar-commands-command-one-small`](../crates/caspar-rundown-tabs/DIFFERENCES.md#L110) `XmlCodec<caspar_commands::Command>` is `CommandCodec` (`src/command_codec.rs`): `read`... | N |  |

### caspar-onair

| Entry | Tag | Note |
|---|---|---|
| [`onair/auto-loop-ticks-exactly-once-second`](../crates/caspar-onair/DIFFERENCES.md#L15) The Auto-Loop ticks exactly once a second. | B |  |
| [`onair/rundown-plays-own-task-not-window`](../crates/caspar-onair/DIFFERENCES.md#L20) A rundown plays on its own task, not on the window's thread. | B |  |
| [`onair/panic-engine-does-not-stop-rundown`](../crates/caspar-onair/DIFFERENCES.md#L33) A panic in the engine does not stop the rundown. | B |  |
| [`onair/report-earlier-run-does-not-move`](../crates/caspar-onair/DIFFERENCES.md#L45) A report of an earlier run does not move the AutoPlay chain | P | the second copy of this entry (a merge leftover) is removed by PRs #290/#261 |
| [`onair/frozen-clips-follow-item-s-own`](../crates/caspar-onair/DIFFERENCES.md#L51) Frozen clips follow the item's own file. | B |  |
| [`onair/frame-rate-server-s-fraction`](../crates/caspar-onair/DIFFERENCES.md#L58) The frame rate is the server's fraction. | W | Q11 (keep recommended, fix C++) |
| [`onair/autoloop-on-open`](../crates/caspar-onair/DIFFERENCES.md#L66) Opening a rundown does not start Auto-Loop rows. | B |  |
| [`onair/delay-0-not-now`](../crates/caspar-onair/DIFFERENCES.md#L75) A delay of 0 is not "now". | K |  |
| [`onair/timers-due-same-moment-fire-order`](../crates/caspar-onair/DIFFERENCES.md#L78) Timers due at the same moment fire in the order they were started | K |  |
| [`onair/timer-started-another-timer-s-slot`](../crates/caspar-onair/DIFFERENCES.md#L82) A timer started by another timer's slot waits for the next pass of the event loop | K |  |
| [`onair/stop-due-delay-duration-after-item`](../crates/caspar-onair/DIFFERENCES.md#L84) A stop is due Delay + Duration after the item was scheduled | K |  |
| [`onair/scheduler-reads-delaytype-durationunit-when-called`](../crates/caspar-onair/DIFFERENCES.md#L87) The scheduler reads `DelayType` and `DurationUnit` when it is called | K |  |
| [`onair/frames-converted-channel-s-rate-truncated`](../crates/caspar-onair/DIFFERENCES.md#L89) Frames are converted at the channel's rate truncated to a whole number | W | Q10 (keep recommended) |
| [`onair/every-command-offered-every-shadow`](../crates/caspar-onair/DIFFERENCES.md#L92) Every command is offered to every shadow | W | Q4d (keep recommended) |
| [`onair/servers-settings-read-again-every-command`](../crates/caspar-onair/DIFFERENCES.md#L95) Servers and settings are read again for every command and every timer. | K |  |
| [`onair/stop-from-duration-timer-does-not`](../crates/caspar-onair/DIFFERENCES.md#L98) A stop from the Duration timer does not end an Auto-Loop | K |  |
| [`onair/cleardelayedcommands-differs-per-item-type`](../crates/caspar-onair/DIFFERENCES.md#L105) `clearDelayedCommands` differs per item type | K |  |
| [`onair/removed-row-sends-no-loop-ended`](../crates/caspar-onair/DIFFERENCES.md#L109) A removed row sends no "loop ended" event. | K |  |
| [`onair/movie-osc-followed-from-open`](../crates/caspar-onair/DIFFERENCES.md#L116) A movie row follows its OSC from the moment the rundown is open | K |  |
| [`onair/autoplay-flags-written-after-handler`](../crates/caspar-onair/DIFFERENCES.md#L122) An item writes its own autoplay flags after the rundown's handler. | K |  |
| [`onair/slot-runs-to-end-before-next-timer`](../crates/caspar-onair/DIFFERENCES.md#L127) A timer's slot runs to its end before the next timer of the same pass | K |  |
| [`onair/order-other-tab-s-commands`](../crates/caspar-onair/DIFFERENCES.md#L137) Order of the other tab's commands. | B |  |
| [`onair/endless-chains-cut`](../crates/caspar-onair/DIFFERENCES.md#L141) Endless chains are cut. | B |  |
| [`onair/row-flash`](../crates/caspar-onair/DIFFERENCES.md#L144) The row flash. | B |  |
| [`onair/command-type`](../crates/caspar-onair/DIFFERENCES.md#L152) The command type. | N |  |
| [`onair/osc-subscriptions`](../crates/caspar-onair/DIFFERENCES.md#L156) OSC subscriptions. | N |  |
| [`onair/what-control-items-ask-besides-amcp`](../crates/caspar-onair/DIFFERENCES.md#L161) What control items ask for besides AMCP | N |  |
| [`onair/events-panels`](../crates/caspar-onair/DIFFERENCES.md#L164) Events for the panels | N |  |
| [`onair/cross-tab-autoplay-gateways`](../crates/caspar-onair/DIFFERENCES.md#L172) Cross-tab autoplay and gateways | P | the two halves of this entry (a merge leftover) are joined by PRs #290/#261 |
| [`onair/cross-tab-autoplay-gateways`](../crates/caspar-onair/DIFFERENCES.md#L179) is the layer that answers them: one `Playout` per tab of a `caspar_rundown_tabs::Worksp... | P | the two halves of this entry (a merge leftover) are joined by PRs #290/#261 |
| [`onair/report-earlier-run-does-not-move`](../crates/caspar-onair/DIFFERENCES.md#L195) A report of an earlier run does not move the AutoPlay chain | P | the second copy of this entry (a merge leftover) is removed by PRs #290/#261 |

### caspar-playout

| Entry | Tag | Note |
|---|---|---|
| [`playout/channel-below-1-treated-like-channel`](../crates/caspar-playout/DIFFERENCES.md#L7) A channel below 1 is treated like a channel past the end of the device's channel list:... | B |  |
| [`playout/ndiinputrules-command-quoted-duplicated-media-ndi`](../crates/caspar-playout/DIFFERENCES.md#L11) `NdiInputRules::command` and `quoted` are duplicated in `media::ndi_input`. The common... | P | PRs #290/#261 switch to caspar_common::ndi_input_rules |
| [`playout/html-item-stops-layer-clear-clear`](../crates/caspar-playout/DIFFERENCES.md#L18) The HTML item stops the layer for Clear, Clear Video Layer and Clear Channel; its own c... | K |  |
| [`playout/solid-colour-fade-black-items-schedule`](../crates/caspar-playout/DIFFERENCES.md#L21) The solid colour and fade-to-black items schedule Load like Play (the explicit Load bra... | K |  |
| [`playout/still-solid-colour-fade-black-items`](../crates/caspar-playout/DIFFERENCES.md#L23) The still, solid colour and fade-to-black items resume from pause with PLAY, the others... | K |  |
| [`playout/scheduler-s-frame-rate-parameter-int`](../crates/caspar-playout/DIFFERENCES.md#L24) The scheduler's frame rate parameter is an `int`, so 29.97 is sent as 29. | W | Q10 (keep recommended) |
| [`playout/template-data-xml-key-containing-value`](../crates/caspar-playout/DIFFERENCES.md#L26) In the template data XML, a key containing `#VALUE` gets the value substituted into it... | K |  |
| [`playout/template-data-json-has-every-quote`](../crates/caspar-playout/DIFFERENCES.md#L28) The template data JSON has every quote escaped again for AMCP, including the ones JSON... | K |  |
| [`playout/embedded-blend-mode-index-out-range`](../crates/caspar-playout/DIFFERENCES.md#L30) An embedded blend mode index out of range sends no BLEND at all, not Normal. | K |  |
| [`playout/primary-device-also-marked-shadow-receives`](../crates/caspar-playout/DIFFERENCES.md#L32) A primary device that is also marked as a shadow receives every command twice. | W | Q4d (keep recommended) |
| [`playout/commit-preview-item-s-server-unknown`](../crates/caspar-playout/DIFFERENCES.md#L52) Commit, Preview, item's server unknown. | B |  |
| [`playout/grid-stop-clear-item-s-server`](../crates/caspar-playout/DIFFERENCES.md#L55) Grid, Stop/Clear, item's server unknown. | B |  |
| [`playout/channel-below-1`](../crates/caspar-playout/DIFFERENCES.md#L57) Channel below 1. | B |  |
| [`playout/clip-crop-send-shadow-servers-item`](../crates/caspar-playout/DIFFERENCES.md#L62) Clip and Crop send shadow servers the item's *duration* where the item's own server get... | W | Q4a (fix both recommended) |
| [`playout/grid-s-clear-goes-item-s`](../crates/caspar-playout/DIFFERENCES.md#L64) Grid's clear goes to the item's own server once more for every connected shadow, and ne... | W | Q4b (fix both recommended) |
| [`playout/commit-s-preview-sends-each-shadow`](../crates/caspar-playout/DIFFERENCES.md#L65) Commit's preview sends each shadow the item's server's preview channel. | W | Q4c (fix both recommended) |
| [`playout/gpi-osc-http-shell-playout-command`](../crates/caspar-playout/DIFFERENCES.md#L67) GPI, OSC, HTTP, shell and playout-command items schedule with no frame rate, so with th... | W | Q10 (keep recommended) |
| [`playout/scheduler-s-frame-rate-int-29`](../crates/caspar-playout/DIFFERENCES.md#L68) The scheduler's frame rate is an `int`: 29.97 is used as 29. | W | Q10 (keep recommended) |

### caspar-core

| Entry | Tag | Note |
|---|---|---|
| [`core/signals-queued-not-called`](../crates/caspar-core/DIFFERENCES.md#L14) Signals are queued, not called. | N |  |
| [`core/firerundownitemselectedevent-does-not-time-listeners`](../crates/caspar-core/DIFFERENCES.md#L17) `fireRundownItemSelectedEvent` does not time its listeners. | N |  |
| [`core/no-global-instances`](../crates/caspar-core/DIFFERENCES.md#L19) No global instances. | N |  |
| [`core/pointers-events-handles`](../crates/caspar-core/DIFFERENCES.md#L22) Pointers in events are handles. | N |  |
| [`core/one-fire-every-event`](../crates/caspar-core/DIFFERENCES.md#L24) One `fire` for every event. | N |  |
| [`core/librarymanager-driven-not-signalled`](../crates/caspar-core/DIFFERENCES.md#L26) `LibraryManager` is driven, not signalled. | N |  |
| [`core/osc-events-reach-registry-through-one`](../crates/caspar-core/DIFFERENCES.md#L31) OSC events reach the registry through one dispatcher. | N |  |
| [`core/gpimanager-reinitialize-async`](../crates/caspar-core/DIFFERENCES.md#L32) `GpiManager::reinitialize` is async | N |  |
| [`core/amcpdevice-resolve-ip-address-never-blocks`](../crates/caspar-core/DIFFERENCES.md#L42) `AmcpDevice::resolve_ip_address` never blocks for long. | B |  |
| [`core/clientcore-main-cpp-s-start-stop`](../crates/caspar-core/DIFFERENCES.md#L55) `ClientCore` is `Main.cpp`'s start and stop | B |  |
| [`core/test-connection`](../crates/caspar-core/DIFFERENCES.md#L60) Test Connection | B |  |
| [`core/oscdevicemanager-holds-real-sender`](../crates/caspar-core/DIFFERENCES.md#L64) `OscDeviceManager` holds a real sender. | B |  |
| [`core/negative-oscrefreshrate-still-delivers-monitor-events`](../crates/caspar-core/DIFFERENCES.md#L69) A negative `OscRefreshRate` still delivers monitor events. | B |  |
| [`core/starting-osc-listener-already-running-stops`](../crates/caspar-core/DIFFERENCES.md#L71) Starting an OSC listener that is already running stops the first one. | B |  |
| [`core/gpimanager-reinitialize-before-initialize-initializes`](../crates/caspar-core/DIFFERENCES.md#L73) `GpiManager::reinitialize` before `initialize` initializes. | B |  |
| [`core/info-line-one-word-gives-no`](../crates/caspar-core/DIFFERENCES.md#L75) An `INFO` line of one word gives no channel format. | B |  |
| [`core/thumbnail-whose-server-has-settings-but`](../crates/caspar-core/DIFFERENCES.md#L78) A thumbnail whose server has settings but no connection is dropped | B |  |
| [`core/media-row-no-date-stored-null`](../crates/caspar-core/DIFFERENCES.md#L81) A media row with no date is stored with a NULL timestamp. | F |  |
| [`core/removed-server-let-go-hand`](../crates/caspar-core/DIFFERENCES.md#L84) A removed server is let go of by hand. | B |  |
| [`core/thumbnail-answer-arrives-after-two-seconds`](../crates/caspar-core/DIFFERENCES.md#L90) A thumbnail answer that arrives after its two seconds is stored under the name asked fo... | K |  |
| [`core/devicemanager-refresh-decides-which-server-old`](../crates/caspar-core/DIFFERENCES.md#L93) `DeviceManager::refresh` decides which server is old by address alone and which is new... | K |  |
| [`core/rundown-item-type-focusgateway-cannot-added`](../crates/caspar-core/DIFFERENCES.md#L95) A rundown item of type `FOCUSGATEWAY` cannot be added by type: it is not in the origina... | K |  |
| [`core/auto-refresh-interval-0-refreshes-without`](../crates/caspar-core/DIFFERENCES.md#L97) An auto-refresh interval of 0 refreshes without pause, as a 0 ms `QTimer` does. Setting... | K |  |
| [`core/true-only-value-switches-setting-port`](../crates/caspar-core/DIFFERENCES.md#L99) `"true"` is the only value that switches a setting on; a port or rate that is not a num... | K |  |
| [`core/gpi-box-driven-one-worker-task`](../crates/caspar-core/DIFFERENCES.md#L106) The GPI box is driven by one worker task (`gpi_runtime::run_worker`) that takes `GpiCom... | N |  |
| [`core/gpidevice-trigger-gpo-port-never-set`](../crates/caspar-core/DIFFERENCES.md#L108) `GpiDevice::trigger` on a GPO port that was never set up threw `std::runtime_error("GPO... | B |  |
| [`core/gpibindings-port-port-no-gpiport-row`](../crates/caspar-core/DIFFERENCES.md#L110) `gpiBindings[port]` on a port with no GpiPort row inserted a zero `PlayoutType`, which... | K |  |
| [`core/isconnected-read-from-last-connectionstatechanged-ui`](../crates/caspar-core/DIFFERENCES.md#L112) `isConnected()` is read from the last `ConnectionStateChanged` the UI has pumped, at mo... | N |  |
| [`core/gpi-output-item-s-delay-goes`](../crates/caspar-core/DIFFERENCES.md#L115) A GPI Output item's delay goes through `schedulePlayAndStop(delay, 0, ...)` without a f... | W | Q10 (keep recommended) |
| [`core/src-qt-rs-qtkey-qmap-qstring`](../crates/caspar-core/DIFFERENCES.md#L129) Moved: `QtKey` (a `QMap<QString, _>` key ordered by UTF-16 code unit) is `qtcompat::Utf... | N |  |
| [`core/commandref-shared-lockable-caspar-commands-command`](../crates/caspar-core/DIFFERENCES.md#L134) `CommandRef` is a shared, lockable caspar-commands `Command` (the original's `AbstractC... | N |  |
| [`core/devicemanager-getinstance-eventmanager-getinstance-gpimanager-getinstance`](../crates/caspar-core/DIFFERENCES.md#L144) `DeviceManager::getInstance`, `EventManager::getInstance`, `GpiManager::getInstance`, `... | N |  |

### caspar-settings

| Entry | Tag | Note |
|---|---|---|
| [`settings/ini-files-windows`](../crates/caspar-settings/DIFFERENCES.md#L58) INI files on Windows. | F |  |
| [`settings/fallback-files-keys`](../crates/caspar-settings/DIFFERENCES.md#L62) Fallback files and keys. | F |  |
| [`settings/no-lock-file`](../crates/caspar-settings/DIFFERENCES.md#L65) No lock file. | F |  |
| [`settings/null-empty-strings`](../crates/caspar-settings/DIFFERENCES.md#L68) Null and empty strings. | C | one empty value type; both read back empty |
| [`settings/dates`](../crates/caspar-settings/DIFFERENCES.md#L71) Dates. | F |  |
| [`settings/integers-from-cfpreferences`](../crates/caspar-settings/DIFFERENCES.md#L74) Integers from CFPreferences. | K |  |
| [`settings/json-parsing`](../crates/caspar-settings/DIFFERENCES.md#L84) JSON parsing | C | Rust `String` cannot hold a lone UTF-16 surrogate; reads and writes the same text |
| [`settings/one-process-one-file-two-qsettings`](../crates/caspar-settings/DIFFERENCES.md#L91) One process, one file, two `QSettings`. | B |  |
| [`settings/datetime-types-crate-does-not-decode`](../crates/caspar-settings/DIFFERENCES.md#L98) `@DateTime(...)` and types this crate does not decode. | F |  |
| [`settings/null-byte-arrays-inside-variant`](../crates/caspar-settings/DIFFERENCES.md#L101) Null byte arrays inside `@Variant(...)`. | C | one empty value type; both read back empty |

### caspar-updater

| Entry | Tag | Note |
|---|---|---|
| [`updater/server-zips-unpacked-zip-crate-not`](../crates/caspar-updater/DIFFERENCES.md#L15) Server zips are unpacked by the `zip` crate, not `tar.exe` | B |  |
| [`updater/n-inside-names-not-re-substituted`](../crates/caspar-updater/DIFFERENCES.md#L18) `%N` inside names is not re-substituted | B |  |
| [`updater/release-notes-shown-plain-text`](../crates/caspar-updater/DIFFERENCES.md#L21) Release notes are shown as plain text. | C | egui has no Markdown view in its core crates (UI side, item 341 scope) |
| [`updater/network-error-texts-close-qt-s`](../crates/caspar-updater/DIFFERENCES.md#L26) Network error texts are close to Qt's but not identical. | F |  |
| [`updater/operating-system-line-about-txt-approximated`](../crates/caspar-updater/DIFFERENCES.md#L31) The operating-system line in `about.txt` is approximated. | F |  |
| [`updater/about-txt-names-ui-toolkit-version`](../crates/caspar-updater/DIFFERENCES.md#L33) `about.txt` names the UI toolkit version instead of `qVersion()`. | B |  |
| [`updater/non-ascii-digits-release-tags-separators`](../crates/caspar-updater/DIFFERENCES.md#L37) Non-ASCII digits in release tags are separators. | K |  |
| [`updater/paths-mean-something-cmd-exe-escaped`](../crates/caspar-updater/DIFFERENCES.md#L53) Paths that mean something to cmd.exe are escaped, and non-ASCII paths are readable | B |  |
| [`updater/qfile-copy-semantics-copy-never-overwrites`](../crates/caspar-updater/DIFFERENCES.md#L58) `QFile::copy` semantics: a copy never overwrites an existing file. When the staging fol... | K |  |
| [`updater/scripts-wait-by-image-name-restore-on-copy-failure`](../crates/caspar-updater/DIFFERENCES.md#L67) by image name | K |  |
| [`updater/close-cancels-download`](../crates/caspar-updater/DIFFERENCES.md#L70) Close in Check for Updates stops a download in progress and throws away the `.part` fil... | K |  |
| [`updater/tools-test-updater-py-rebuilds-scripts`](../crates/caspar-updater/DIFFERENCES.md#L78) `tools/test-updater.py` rebuilds the scripts from the C++ string literals with a pass-b... | N |  |
| [`updater/update-sources-set-when-client-compiled`](../crates/caspar-updater/DIFFERENCES.md#L84) The update sources are set when the client is compiled | B |  |
| [`updater/every-compiled-source-asked-each-check`](../crates/caspar-updater/DIFFERENCES.md#L89) Every compiled-in source is asked at each check | B |  |
| [`updater/stored-updatesource-not-allowed-cleared`](../crates/caspar-updater/DIFFERENCES.md#L93) A stored `UpdateSource` that is not allowed is cleared | B |  |
| [`updater/rust-build-published-under-c-client`](../crates/caspar-updater/DIFFERENCES.md#L108) A Rust build published under the C++ client's last number (2.3.1 build 321) is "Up to d... | K |  |
| [`updater/installing-over-c-installation-leaves-c`](../crates/caspar-updater/DIFFERENCES.md#L112) Installing over a C++ installation leaves the C++ build's Qt DLLs and `platforms\` besi... | K |  |

### caspar-push

| Entry | Tag | Note |
|---|---|---|
| [`push/settings-left-earlier-builds-port-macos`](../crates/caspar-push/DIFFERENCES.md#L15) Settings left by earlier builds of this port on macOS. | B |  |
| [`push/no-n-re-substitution-log-lines`](../crates/caspar-push/DIFFERENCES.md#L19) No `%N` re-substitution in log lines. | B |  |
| [`push/assignments-packs-no-templates-folder`](../crates/caspar-push/DIFFERENCES.md#L23) Assignments packs with no templates folder. | B |  |
| [`push/errorstring-wording`](../crates/caspar-push/DIFFERENCES.md#L27) `errorString()` wording. | F |  |
| [`push/identify-answers`](../crates/caspar-push/DIFFERENCES.md#L29) Identify answers. | K |  |
| [`push/retry-counts-persist-row-file-used`](../crates/caspar-push/DIFFERENCES.md#L34) Retry counts persist on a row: a file that used up its retries is not retried again on... | B |  |
| [`push/templates-root-refuses-every-pack-templateroot`](../crates/caspar-push/DIFFERENCES.md#L36) A templates root of `/` refuses every pack (`TemplateRoot::packPath` compares against `... | B |  |
| [`push/clear-s-confirmation-says-relay-even`](../crates/caspar-push/DIFFERENCES.md#L37) Clear's confirmation says "relay" even when the target is a repository. | B |  |
| [`push/removal-failures-quote-relay-s-error`](../crates/caspar-push/DIFFERENCES.md#L38) Removal failures quote the relay's `error` field, never GitHub's `message`. | B |  |
| [`push/ships-release-packages`](../crates/caspar-push/DIFFERENCES.md#L47) It ships in the release packages. | B |  |
