# qtcompat: differences from Qt

`tests/differential.rs` compares qtcompat with Qt 6.4.2 on random inputs (work item 170); the
cases it lets through are listed in its `known_difference` function, with these reasons.

- **`to_double` returns `None` on overflow.** `QString::toDouble("1e400", &ok)` sets `ok` false
  and returns infinity. `to_double` gives `None` (Qt's `ok`); `to_double_or_zero` gives the
  value Qt returns, infinity included, for code that calls `toDouble()` without `ok`. <!-- difference: qtcompat/double-returns-none-overflow -->
- **`QUrl::resolved` with a whole "./" or "../" path.** Qt's `removeDotsFromPath` skips the
  prefix and then copies one more character, the string's NUL terminator, so
  `QUrl("a:b").resolved(QUrl("./"))` is "a:%00" (and invalid when the base has an
  authority but no host). The port stops at the end and gives "a:". Only a base with no '/'
  in its path and no host reaches this, which an HTTP redirect never has. <!-- difference: qtcompat/qurl-resolved-whole-or-path -->

- **Georgian capitals and unassigned code points in a host name.** Qt 6.4 maps host names with
  its own UTS #46 table, from Unicode 14, which disallows U+10A0..U+10CD and every code point
  Unicode 14 had not assigned; the idna crate's newer table maps the Georgian capitals to the
  small letters and lets unassigned code points through. `QUrl("http://\u{10b9}.de/")` is
  invalid in Qt and valid here. <!-- difference: qtcompat/georgian-capitals-unassigned-code-points-host -->
- **`palette(role)` in a style-sheet colour is invalid.** `color::from_style_sheet` has no
  widget palette to read the role from, so `palette(highlight)` gives `None`; Qt gives that
  role's colour. The client's style sheets and colour settings never use it. <!-- difference: qtcompat/style-sheet-palette-role-invalid -->

Found and fixed by the differential test (each now matches Qt):

- `toInt`/`toLongLong` skip only ASCII whitespace (C `isspace`), and stop at a NUL: "5\0x" is 5.
  `toDouble` skips Unicode whitespace and reads U+2212 MINUS SIGN as '-', but rejects a signed
  "nan", and an out-of-range value is not ok. <!-- difference: qtcompat/toint-tolonglong-skip-only-ascii-whitespace -->
- `QHostAddress` and a URL's IPv4 host reject non-ASCII text after an embedded NUL as Qt does. <!-- difference: qtcompat/qhostaddress-url-s-ipv4-host-reject -->
- An IPvFuture host Qt cannot parse leaves what it parsed so far in `host()`. <!-- difference: qtcompat/ipvfuture-host-qt-cannot-parse-leaves -->
- `QUrl::fromEncoded` reads bad UTF-8 as `QString::fromUtf8` does (one U+FFFD per byte). <!-- difference: qtcompat/qurl-fromencoded-reads-bad-utf-8 -->
- `QUrl::toAce` forbids a leading dot, and for non-ASCII names only maps, normalises and
  punycode-encodes: it does not reject joiners, a leading combining mark or an `xn--` label
  that does not decode. <!-- difference: qtcompat/qurl-toace-forbids-leading-dot-non -->

## Text field engines (`line_control`, item 396)

- **An undo or redo never leaves the cursor or the selection past the text.**
  `QWidgetLineControl` records a separator's cursor after
  `Command(Insert, m_cursor++, ..)` has already moved it, so redoing a paste
  that followed another can end one character past the end, and Qt's next
  insert there pads the string. The port clamps the cursor to the text and
  drops a selection outside it after every undo and redo. <!-- difference: qtcompat/line-control-redo-cursor-clamped -->
