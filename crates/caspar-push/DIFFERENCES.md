# caspar-push: deliberate differences from `src/Push`

Everything on the wire and on disk matches the original, checked by
`tests/golden.rs` against `oracle/push/` (URLs, auth headers, Qt's JSON for
commits and `assignments.json`, `QSettings` INI text, Git blob names, byte
counts, protected files). What differs, and why:

- **Settings left by earlier builds of this port on macOS.** Settings live
  where Qt keeps them on every platform (`caspar-settings`: the
  `com.casparcg.TemplatePush` plist, the registry, or the INI file). Builds of
  this port before that kept an INI file at
  `~/Library/Preferences/CasparCG/TemplatePush.conf` on macOS; the first start
  copies its two keys into the plist, unless the plist already holds them, and
  renames the file to `TemplatePush.conf.imported`. The C++ tool never had this
  file. <!-- difference: push/settings-left-earlier-builds-port-macos -->
- **No `%N` re-substitution in log lines.** The original builds some log lines
  with chained `QString::arg`, so a file named `50%4.html` had `%4` replaced in
  the retry message. The port writes the name as it is (same rule as the
  workspace-wide difference in PORTING.md). <!-- difference: push/no-n-re-substitution-log-lines -->
- **Assignments packs with no templates folder.** With the folder unset, the
  original's `allPacks()` read the explanatory "No templates folder is set..."
  line out of the pack list and offered it as a pack column. The port offers no
  local packs in that case. <!-- difference: push/assignments-packs-no-templates-folder -->
- **`errorString()` wording.** Log lines that quote a transport failure use
  Qt 6.4.2's wording for refused, closed and reset connections, unknown hosts,
  timeouts ("Operation canceled"), HTTP errors, refused certificates, too many
  redirects and insecure redirects, with the status Qt reports beside them
  (`qtcompat::network`, checked against Qt by `oracle/network`). Redirects
  follow Qt's rules (50 at most, never `https` to `http`, headers kept, 307
  and 308 keep the method), and certificates are checked against what the
  system trusts. Only a handshake that fails for a reason other than the
  certificate differs: rustls's text follows "SSL handshake failed: Error
  during SSL handshake: " where Qt has OpenSSL's. <!-- difference: push/errorstring-wording -->
- **Identify answers.** As in the original, every ticked target is asked at
  once and answers are logged as they arrive, so their order can vary. <!-- difference: push/identify-answers -->

Kept on purpose, though odd:

- Retry counts persist on a row: a file that used up its retries is not retried
  again on a second press of Push until Compare runs again (Compare makes fresh rows). <!-- difference: push/retry-counts-persist-row-file-used -->
- A templates root of `/` refuses every pack (`TemplateRoot::packPath` compares
  against `"//"`). <!-- difference: push/templates-root-refuses-every-pack-templateroot -->
- Clear's confirmation says "relay" even when the target is a repository. <!-- difference: push/clear-s-confirmation-says-relay-even -->
- Removal failures quote the relay's `error` field, never GitHub's `message`. <!-- difference: push/removal-failures-quote-relay-s-error -->
- **It ships in the release packages.** The C++ tool's docs say it "sits beside
  the client", but none of the C++ packages carried it: `src/Push` has no
  `install()` rule, so the deb and the dmg left it out, and the Windows zip
  copies `build\Release` while the tool built to `build\Push\Release`. The Rust
  packages put it beside the client in the Windows zip (`CasparCG Template
  Push.exe`), the deb (`/usr/bin/casparcg-template-push`) and the dmg
  (`CasparCG Template Push.app`); see `packaging/push/`. On macOS it is an app
  bundle, where the C++ target (no `MACOSX_BUNDLE`) was a bare executable. Like
  the original it has no icon, no desktop entry and no Start menu shortcut. <!-- difference: push/ships-release-packages -->
