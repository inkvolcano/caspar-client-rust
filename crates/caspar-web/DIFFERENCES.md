# caspar-web: differences from the original

The original is `src/Web` (HttpRequest, HttpResponseLog) running on Qt 6.5's
`QNetworkAccessManager`. The port sends the same bytes: `tests/url_oracle.rs`
checks the URL and query encoding against Qt on 2,462 cases (and was fuzzed
against it on 150,000 more), and `tests/http_oracle.rs` checks the request
bytes, redirects, decoding and what is logged on 44 scenarios against the
original compiled with Qt.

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
