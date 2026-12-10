# caspar-web: differences from the original

The original is `src/Web` (HttpRequest, HttpResponseLog) running on Qt 6.5's
`QNetworkAccessManager`. The port sends the same bytes: `tests/url_oracle.rs`
checks the URL and query encoding against Qt on 2,462 cases (and was fuzzed
against it on 150,000 more), and `tests/http_oracle.rs` checks the request
bytes, redirects, decoding and what is logged on 44 scenarios against the
original compiled with Qt. `tests/differential.rs` (item 178) replays 1,500
random requests (`oracle/web/web_http_random.py`: host spellings, IDNA and
IPv6 hosts, credentials in the URL, odd paths and queries, chunked,
close-delimited, compressed and empty bodies, redirects of every kind, Basic
authentication) against what Qt did, three runs of it; 16,000 more from
other seeds were checked once.

## Found by the differential check, and fixed

- **Basic authentication follows Qt's per-connection rules.** Qt keeps an
  authenticator per channel of a connection (six per scheme, host and port).
  Once a channel has seen a Basic challenge it sends the current credentials
  on every later request, including requests whose URL has none, and a URL
  with credentials replaces them for all channels. A 401 to a request that
  already sent credentials ends the reply and forgets them on that channel.
  Accepted credentials go into a cache keyed by origin, user name and realm,
  which a later challenge on a URL without credentials draws on. The port
  had a simpler cache (send what a server accepted before); `client.rs` now
  ports `QHttpNetworkConnectionPrivate::handleAuthenticateChallenge`,
  `createAuthorization`, `copyCredentials`, `QHttpProtocolHandler::sendRequest`
  and `QNetworkAccessAuthenticationManager` for Basic. A connection unused
  for 120 s is dropped with what its channels learnt, as
  `QNetworkAccessCache` does. <!-- difference: web/basic-authentication-follows-qt-s-per -->
- **Credentials are sent as Latin-1**, as `QAuthenticator` does
  (`toLatin1`, so a character outside Latin-1 becomes `?`). The port sent
  UTF-8. <!-- difference: web/credentials-sent-latin-1 -->
- **A redirect whose next hop fails keeps the redirect's status.** Qt does
  not clear `HttpStatusCodeAttribute`, so the log shows e.g. 303 with an
  empty body when the Location names a host that does not resolve. The port
  logged 0. <!-- difference: web/redirect-whose-next-hop-fails-keeps -->

## Raw deflate in small chunks

Qt falls back from zlib to raw deflate only within the piece of body that
failed the zlib header check (`QDecompressHelper::readZLib`). When a server
sends a raw deflate body (`Content-Encoding: deflate` without the zlib
header) chunked, with a first chunk of one byte, that piece is the second
chunk: the fallback starts in the middle of the stream and fails, and Qt
passes the rest of the body through undecoded, so the log shows compressed
bytes. The port decodes the whole body. `tests/differential.rs` checks the
port's decoded body for those scenarios instead.

## Qt's timing

Under load Qt now and then takes a fresh channel for a redirected request
(one that has not seen the Basic challenge, so it goes without credentials),
or sends a request a second time when the server closes the connection
right after a response. Which happens depends on thread timing, not on the
request; the port always reuses the idle connection and sends once.
`oracle/web/build.sh` runs Qt three times and the test accepts any answer
Qt gave (`variants.txt.gz`).

## Deliberate

- **Accept-Encoding is `gzip, deflate`.** That is what the Windows and macOS
  release builds send (official Qt binaries have zlib but not brotli or
  zstd). A Linux build against a distribution Qt also offers `zstd, br`. The
  oracle normalises that header so its golden file stays comparable. <!-- difference: web/accept-encoding-gzip-deflate -->
- **HTTP/1.1 over TLS.** Qt 6 negotiates HTTP/2 by ALPN for `https`; the port
  always speaks HTTP/1.1. The request is the same; only its framing inside
  TLS differs. Plain `http` is unaffected. <!-- difference: web/http-1-1-over-tls -->

- **Control characters in the Host header are percent-encoded**
  (`http::host_header`). `QUrl::host()` fully decodes an IPv6 zone id, so
  `http://[::1%25lo%0D%0AX:%201]/` has a line break in its host. Qt 6.4 copies
  that into the header but never sends it, because connecting with such a
  scope id fails ("Protocol type not supported", checked against Qt 6.4.2).
  The port encodes those characters, so the request can never carry an extra
  header whatever the connection layer does. A real interface name has no
  control characters, so nothing that works in Qt changes. Found by the `qurl`
  fuzz target. <!-- difference: web/control-characters-host-header-percent-encoded -->
- **A password in an item's URL is not logged** (`request::without_password`).
  The original wrote `http://user:secret@host/` as typed to the debug log and
  the HTTP Log panel. The port shows `http://user:***@host/` in both; the
  request still sends the credentials. `tests/http_oracle.rs` applies the
  same masking to the original's logged URL and compares everything else
  byte for byte. See docs/security.md. <!-- difference: web/password-item-s-url-not-logged -->
- **System proxy: environment, registry and scutil settings only.** Qt's
  system proxy (on by default) comes from libproxy on Linux distro builds,
  WinHTTP on Windows and CFNetwork on macOS, which can also run a WPAD or PAC
  script. The port (`qtcompat::proxy`) reads the same settings those use
  without a script (`http_proxy`/`https_proxy`/`ftp_proxy`/`no_proxy` on
  Linux, pinned by 85 oracle cases; Internet Settings on Windows, with Qt's
  server-list order and `<local>` interface subnets; `scutil --proxy` on
  macOS, root dictionary only, re-read at most every 5 s) and goes direct
  when only a script is configured. HTTP proxies use absolute-form GETs and
  CONNECT for https, as Qt does; SOCKS5 proxies are supported. See
  docs/network-environment.md. <!-- difference: web/system-proxy-without-pac (no test: needs a WPAD/PAC host) -->
- **A proxy's user name and password go with the first request.** Qt keeps
  the credentials of the proxy setting (`http://user:pw@proxy:3128`) and
  answers the proxy's 407 with them, in whatever scheme the proxy asks
  (Basic, Digest, NTLM). The port sends them as Basic
  `Proxy-Authorization` on the first request and on `CONNECT`, without
  waiting for a 407; a proxy that accepts only Digest or NTLM is not
  supported, as for servers (`web/digest-ntlm-negotiate-authentication`).
  SOCKS 5 logs in with them as Qt does (only the password method offered).
  Tests: `tests/proxy.rs`, caspar-updater `tests/proxy_login.rs`. <!-- difference: web/proxy-credentials-sent-first -->
- **The transfer timeout restarts on any bytes read**
  (`Client::execute_raw`). Qt's `setTransferTimeout` timer restarts when the
  response head is complete and on each body chunk; the port restarts it on
  every read that brings bytes, head included. Only a server that trickles
  its head slower than the timeout behaves differently (the port keeps
  waiting). The media scanner requests are the only user. <!-- difference: web/transfer-timeout-restarts-any-bytes -->

## Not ported (yet)

Things `QNetworkAccessManager` would do that no rundown HTTP item is known to
rely on. Each is a contained addition if one turns out to matter.

- **Cookies.** Qt keeps an in-memory cookie jar per item and sends cookies
  back on later requests from the same item. <!-- difference: web/cookies -->
- **Digest, NTLM and Negotiate authentication.** Basic authentication from
  credentials in the URL works, including Qt's reuse of accepted credentials
  for later requests to the same host and port. <!-- difference: web/digest-ntlm-negotiate-authentication -->
- **`file:`, `data:` and `qrc:` URLs.** Qt reads these too; the port logs
  them like any unsupported scheme (status 0, empty body). <!-- difference: web/file-data-qrc-urls -->
- **Unicode host names** use the `idna` crate's UTS #46 tables rather than
  Qt's own; both implement the same standard. ASCII host names, IPv4 (with
  Qt's inet_aton forms) and IPv6 follow Qt's code exactly. <!-- difference: web/unicode-host-names -->
- **Accept-Language on Linux** reproduces Qt's reading of `LANGUAGE`,
  `LC_ALL`, `LC_MESSAGES` and `LANG` with a table of likely territories for
  common languages; a language outside the table is treated as "C"
  (`en,*`). Windows and macOS take the locale from the OS as Qt does. <!-- difference: web/accept-language-linux -->
