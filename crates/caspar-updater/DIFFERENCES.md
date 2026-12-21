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
  (`../`, absolute paths) are refused. bsdtar strips those silently. <!-- difference: updater/server-zips-unpacked-zip-crate-not -->
- **`%N` inside names is not re-substituted** (as everywhere in the port).
  Release titles, tags and paths are formatted directly, not through chained
  `QString::arg`, so a tag that holds `%1` is shown as written. <!-- difference: updater/n-inside-names-not-re-substituted -->
- **Network error texts are Qt's, except OpenSSL's own words.** HTTP errors
  (status 400 and above) use Qt's exact wording ("Error transferring <url> -
  server replied: <reason>"), a stalled transfer ends as "Operation canceled",
  and refused, closed and reset connections, bodies cut short, refused
  certificates ("SSL handshake failed: The certificate has expired"), too many
  redirects (more than 50) and an `https` to `http` redirect read as Qt 6.4.2
  words them (`qtcompat::network`, checked against Qt by `oracle/network`).
  Certificates are checked against what the system trusts, as Qt does. A
  handshake that fails for a reason other than the certificate reads "SSL
  handshake failed: Error during SSL handshake: " followed by rustls's text
  where Qt has OpenSSL's ("error:0A00010B:SSL routines::wrong version
  number"). A redirect to another host drops the `Authorization` header
  (reqwest's rule; Qt sends the GitHub token on to the download host). <!-- difference: updater/network-error-texts-close-qt-s -->
- **Through an HTTP proxy, the `CONNECT` head is reqwest's.** For an
  `https` URL behind a proxy, Qt's `QHttpSocketEngine` writes
  `CONNECT api.github.com:443 HTTP/1.1`, `Proxy-Connection: keep-alive`,
  `Host: api.github.com` and the request's `User-Agent`; reqwest (through
  hyper-util) writes the same request line and only `Host:
  api.github.com:443`. Seen by `oracle/wire` (the update check a minute
  after start). reqwest's tunnel cannot be given Qt's head: matching it
  needs the update check on an HTTP client of the port's own
  (docs/parity/wire-traffic.md). The sockets themselves are QNAM's
  (`http::qnam_sockets`: Nagle on, keepalive at the system's two hours). <!-- difference: updater/connect-head-through-proxy-reqwest (no test: recorded by oracle/wire against the C++ client, which runs in the oracle nightly) -->
- **The operating-system line in `about.txt` is approximated.**
  `QSysInfo::prettyProductName()` reads the registry/os-release. The port
  builds the same "Windows 11 Version 23H2"-style line from the registry, and
  `PRETTY_NAME` from `/etc/os-release` on Linux, but rare editions can be
  worded differently. <!-- difference: updater/operating-system-line-about-txt-approximated -->
- **`about.txt` names the UI toolkit version instead of `qVersion()`.** The
  line reads `egui <version>` where the original wrote `Qt <version>`. <!-- difference: updater/about-txt-names-ui-toolkit-version -->
- **Non-ASCII digits in release tags are separators.** Qt's `\d` is
  ASCII-only, and the port's patterns spell out `[0-9]` to match it, so this
  is the same behaviour as the original. It is listed because the Rust
  `regex` default would differ. <!-- difference: updater/non-ascii-digits-release-tags-separators -->

- **Paths that mean something to cmd.exe are escaped, and non-ASCII paths
  are readable** (`scripts::to_cmd_file`, `quoted`, `echoed`). `cmd.exe`
  reads a batch file in the console's OEM code page, but the original wrote
  the update and put-back scripts as UTF-8 and the restart script in the ANSI
  code page, so an installation, download or profile under a non-ASCII name
  (`C:\Users\Jürgen`) was not found. A script holding non-ASCII now starts
  `chcp 65001 >nul` on its second line and is UTF-8. `%` in a path is doubled,
  `& | < > ^` in the "run this file again" line are escaped with `^`, and when
  the download's path holds `'` PowerShell reads it from `%ZIP%`/`%WORK%` via
  `$env:` instead of a `'...'` literal. An installation at a drive root
  (`D:\`) is written `D:\.`, so robocopy doesn't read `"D:\"` as an escaped
  quote. `cmd.exe` is started with `/s /c ""<script>""`: with the original's
  `/c "<script>"` it drops the quotes of a path holding any of `& < > ( ) @ ^ |`
  and finds no script. Scripts for ordinary (ASCII, no `%`
  or `'`) paths are still byte for byte the original's, which
  `tests/golden/*.cmd` checks. Run for real on Windows by
  `caspar-client/tests/windows_paths` (item 132, `docs/windows-paths.md`). <!-- difference: updater/paths-mean-something-cmd-exe-escaped -->

## Kept on purpose

- `QFile::copy` semantics: a copy never overwrites an existing file. When the
  staging folder already has the file, the step fails, exactly as before. <!-- difference: updater/qfile-copy-semantics-copy-never-overwrites -->
- The update and put-back scripts wait for the client to be gone **by image
  name** (`tasklist /fi "IMAGENAME eq casparcg-client.exe"`, polled once a
  second for up to a minute), not by process id, so any other running
  `casparcg-client.exe` holds them too. Only the restart script waits by PID.
  The previous build is put back automatically **only when the copy into the
  installation fails** (robocopy exit code 8 or more). Nothing checks that the
  new build starts: if it copies but will not run, Put Back Previous Build
  (`restore.cmd`) is the way back. The C++ updater does exactly this, step for
  step. <!-- difference: updater/scripts-wait-by-image-name-restore-on-copy-failure -->
- Close in Check for Updates stops a download in progress and throws away the
  `.part` file, nothing recorded, as closing the original's dialog destroys
  its `QNetworkAccessManager` and aborts the reply. <!-- difference: updater/close-cancels-download -->
- Downloads use the system HTTP proxy like the original's
  `QNetworkAccessManager` (`http::qt_system_proxy`), read by
  `qtcompat::proxy`. A SOCKS proxy is not used for update checks or downloads
  (the original would use one); they go direct instead. <!-- difference: updater/socks-proxy-not-used (no test: needs a SOCKS server on the build machine) -->
  its `QNetworkAccessManager` and aborts the reply. The cancel is raced
  against the request and each chunk, so a stalled server does not hold it.
  Each download writes its own part file, `<package>.<pid>-<n>.part` (the
  original's is `<package>.part`), so a canceled job still cleaning up never
  removes the next download's file. Opening the window still removes every
  `*.part`, as the original does. <!-- difference: updater/close-cancels-download -->

## Found in the original

- `tools/test-updater.py` rebuilds the scripts from the C++ string literals
  with a pass-by-pass unescape, so a path whose segment begins with `r` or `n`
  after a backslash (`C:\\replaced`) turns into a carriage return or a newline.
  None of the paths it uses begin with those letters, so it never failed. The
  oracle's `updater_scripts.py` unescapes left to right instead. <!-- difference: updater/tools-test-updater-py-rebuilds-scripts -->
- **The update sources are set when the client is compiled**
  (`CASPAR_UPDATE_SOURCE`, comma-separated, the first is preferred). The
  original has `inkvolcano/casparcg-builds` written into
  `ClientRelease::allowedSources()`. Unset, and in release builds, the port
  has the same one repository, where both clients' releases are published.
  It is still never a setting. <!-- difference: updater/update-sources-set-when-client-compiled -->
- **Every compiled-in source is asked at each check**, the stored
  `UpdateSource` (when allowed) first, and their releases are merged: a tag
  published in two places is offered once, from the preferred source. A source
  that fails or has published nothing is only reported when no other has a
  build. The original asks its one source. <!-- difference: updater/every-compiled-source-asked-each-check -->
- **A stored `UpdateSource` that is not allowed is cleared**, said once, rather
  than warned about at every opening (the original ignores it and says so each
  time). The C++ client's own repository is never treated as off the list,
  whatever the build was compiled with, and is left in place for a rollback. <!-- difference: updater/stored-updatesource-not-allowed-cleared -->

## End to end

`tests/end_to_end.rs` (no test harness) runs Check for Updates, Download, the
SHA256 check, Install and Restart and Put Back Previous Build against a GitHub
releases API on a real socket (`tests/common/release_server.rs`: the rules of
tools/mock-github.php, plus the release routes and the redirect to a CDN that
refuses a forwarded token). On Windows it updates a C++ client installation,
while it is open, to a Rust build and puts the C++ build back; the
release-windows workflow runs it against the package it has just built
(`CASPAR_E2E_PACKAGE`, `CASPAR_E2E_VERSION`). Found on the way:

- A Rust build published under the C++ client's last number (2.3.1 build 321)
  is "Up to date" to a venue on that build and is never offered. The first Rust
  release for C++ venues needs a higher `DEV_BUILD_ID`. <!-- difference: updater/rust-build-published-under-c-client -->
- Installing over a C++ installation leaves the C++ build's Qt DLLs and
  `platforms\` beside the Rust exe (the script adds and overwrites, it never
  deletes, as in the original). The Rust client does not load them, and Put
  Back needs nothing from them. <!-- difference: updater/installing-over-c-installation-leaves-c -->
