# caspar-updater: deliberate differences from the C++ client

Everything that reaches a disk or the network matches the original byte for
byte: the three batch scripts (`updater.cmd`, `restore.cmd`, `restart.cmd`),
the shipped `install-update.cmd`, the release, nightly and checksum parsing,
the server path rules, the bug-report text and file names, and the Git Data
API calls of the repo publisher. `oracle/caspar-updater/build.sh` regenerates
the golden files from the original source. The list below covers what is
different, and why.

- **Server zips are unpacked by the `zip` crate, not `tar.exe`**
  (`server_download::unzip`). The original shells out to Windows' bsdtar.
  The port unpacks in process, which also works where `tar.exe` is missing
  (Windows 10 before 1803). Entries that would land outside the target folder
  (`../`, absolute paths) are refused. bsdtar strips those silently.
- **`%N` inside names is not re-substituted** (as everywhere in the port).
  Release titles, tags and paths are formatted directly, not through chained
  `QString::arg`, so a tag that holds `%1` is shown as written.
- **Release notes are shown as plain text.** The original sets them with
  `QTextBrowser::setMarkdown`. egui has no Markdown view in its core crates.
  The text is unchanged, so headings and lists still read correctly.
- **Network error texts are close to Qt's but not identical.** HTTP errors
  (status 400 and above) use Qt's exact wording ("Error transferring <url> -
  server replied: <reason>"), and a stalled transfer ends as "Operation
  canceled", as in Qt. Transport failures (DNS, TLS, refused connections) come
  from reqwest/rustls and are worded by them.
- **The operating-system line in `about.txt` is approximated.**
  `QSysInfo::prettyProductName()` reads the registry/os-release. The port
  builds the same "Windows 11 Version 23H2"-style line from the registry, and
  `PRETTY_NAME` from `/etc/os-release` on Linux, but rare editions can be
  worded differently.
- **`about.txt` names the UI toolkit version instead of `qVersion()`.** The
  line reads `egui <version>` where the original wrote `Qt <version>`.
- **Exact decimal ties in sizes round away from zero**, as Qt does: 1.25 GB is
  written "1.3 GB". This uses a crate-local `qt::fmt_f`, because
  `qtcompat::fmt_f` still rounds ties to even. Swap it when qtcompat is fixed.
- **Non-ASCII digits in release tags are separators.** Qt's `\d` is
  ASCII-only, and the port's patterns spell out `[0-9]` to match it, so this
  is the same behaviour as the original. It is listed because the Rust
  `regex` default would differ.

## Kept on purpose

- `QFile::copy` semantics: a copy never overwrites an existing file. When the
  staging folder already has the file, the step fails, exactly as before.
- The updater waits for the client to exit by PID and restores the previous
  build when the new one fails to start, in the same steps and the same order.

## Found in the original

- `tools/test-updater.py` rebuilds the scripts from the C++ string literals
  with a pass-by-pass unescape, so a path whose segment begins with `r` or `n`
  after a backslash (`C:\\replaced`) turns into a carriage return or a newline.
  None of the paths it uses begin with those letters, so it never failed. The
  oracle's `updater_scripts.py` unescapes left to right instead.
