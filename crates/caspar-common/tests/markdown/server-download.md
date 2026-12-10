# CasparCG Server 2.4.3

Checked against the SHA-256 GitHub publishes for it.

Installs into a new folder, **CasparCG Server 2.4.3**.

---

## Fixes

* Fix ffmpeg producer seeking past the end of a file ([#1612](https://github.com/CasparCG/server/pull/1612))
* `PLAY` with `SEEK` and `LENGTH` now loops correctly
* html: Update CEF to 131

## Notes

The Windows build needs the *Visual C++ 2022* runtime. See the
[wiki](https://github.com/CasparCG/help/wiki) for installation.
