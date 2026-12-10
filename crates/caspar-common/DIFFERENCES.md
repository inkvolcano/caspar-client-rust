# caspar-common: deliberate differences from the C++ client

## Batch B (media, audio and templates)

- **Reference images are encoded by the `image` crate, not Qt's codecs**
  (`reference_image`). A picture this client stores has the same size, the same
  format (JPEG quality 85, or PNG when it has an alpha channel) and the same
  data-URI shape as one the C++ client stores, but the JPEG/PNG bytes come from
  a different encoder and the downscale uses a triangle filter rather than Qt's
  smooth transformation. Pictures written by either client read in both, and
  the hover HTML around them is byte-identical (checked by the oracle).
- **A lone UTF-16 surrogate in JSON reads as U+FFFD** (`qt_json`). Qt keeps
  `"\ud800"` as that code unit; a Rust `String` cannot hold one. Everything else
  about Qt's JSON reader and compact writer (lenient escapes, sorted keys, last
  duplicate wins, integer/double split, number formatting, error wording) is
  ported and checked against Qt 6.4.2.
- **`fmt_f` / `fmt_g` round exact ties away from zero here**, as Qt does
  (`QString::number(-70.25, 'f', 1)` is `-70.3`). This is a fix relative to
  `qtcompat::fmt_f`/`fmt_g`, which use Rust's round-half-to-even; the crate-local
  versions in `qt_extra.rs` are meant to replace those in `qtcompat`.
- **`%N` inside names is not re-substituted** (as everywhere in the port): NDI
  source names, presenter URLs and template data are formatted directly rather
  than through chained `QString::arg`.
