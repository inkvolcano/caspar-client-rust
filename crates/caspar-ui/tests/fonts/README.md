# Test fonts

Subsets (`pyftsubset`, only the characters of `oracle/bidi_text/cases.txt`)
of fonts with the scripts the bidi test needs, so the test and its Qt oracle
lay out the same glyphs on every machine. Only the tests use them; the client
ships none of them.

| File | Subset of | Licence |
|---|---|---|
| `TestHebrew.ttf` | Noto Sans Hebrew (Debian `fonts-noto-core` 20201225-2) | SIL Open Font License 1.1 |
| `TestArabic.ttf` | Noto Sans Arabic (Debian `fonts-noto-core` 20201225-2) | SIL Open Font License 1.1 |
| `TestColorEmoji.ttf` | Noto Color Emoji 2.047 (`CBDT` bitmaps) | SIL Open Font License 1.1 |

Copyright 2012-2022 Google Inc. and the Noto project authors
(https://github.com/notofonts). The licence text is at
https://openfontlicense.org.
