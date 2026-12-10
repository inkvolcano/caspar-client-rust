# Differences triage: UI, panel, ops, preview and sheets crates (item 341)

Every entry of `crates/{caspar-ui,caspar-panel-*,caspar-ops,caspar-preview,caspar-sheets}/DIFFERENCES.md`,
as on main at 01a91686 plus this branch, tagged:

- **deliberate**: nick decided it, the C++ has a bug there, the port is wired differently with the same result, or it is a test hook;
- **egui limit**: the toolkit (egui, egui_dock, winit, wry, rfd) cannot do what Qt did, or only with a widget of our own;
- **fixable**: can be made to match the C++; the estimate is for one thread, with its test;
- **open PR**: an open PR already removes or rewrites the entry (merge it, nothing else to do);
- **other item**: wave 25 items 337-340 own it (left alone here).

Totals: 168 deliberate, 34 egui limit, 14 open PR, 9 fixable, 7 other item (232 entries).

## Fixed in this PR (entry removed, test added or kept)

- `panel-settings/templates-intro-shown-without-bold-markup`: the Templates intro draws its `<b>` runs in the bold face (`bold_runs`, test `the_intro_keeps_its_bold_runs`).
- `ui/simple-mode-s-invoke-override-dropped`: the override was already applied; the entry was stale. New window test `a_simple_mode_invoke_button_plays_its_own_function` checks `CG INVOKE` carries the button's function once.
- `ui/item-osc-triggers-execute-through-rundown`: stale (the on-air engine plays every Execute; "Play (OSC)" is the C++'s own log line).
- `ops/channel-badge-colours`: stale (badges read the configured channel colours; `channel_colours_follow_the_golden_angle` checks it).
- `ops/i-o-error-texts`: installer write errors now read as `QSaveFile`/`qt_error_string` word them ("Filename refers to a directory", "Existing file X is not writable", no " (os error N)"), checked with a Qt 6.4 `QSaveFile` run as a user; test `io_errors_read_as_qt_words_them`.

## Fixable, left for the main thread

| Entry | Estimate and what to do |
| --- | --- |
| `ops/keepawake` | pretty_product_name (as-run header) is an approximation on Windows and macOS: port QSysInfo::prettyProductName's registry and SystemVersion.plist reads, about 1.5 h; KeepAwake itself matches |
| `panel-action/up-down-move-tile-row-above` | port QListView::moveCursor's rectangle hit test for uneven tiles; about 1 h, low value (the C++ never shows the panel) |
| `panel-rundown/playing-clip-s-time-display` | PR #261 merges the duplicate; left: before a clip plays the row shows no start time where the C++ shows the Library timecode, about 1 h (after PR #302, which changes the same display) |
| `panel-rundown/tab-close-buttons` | draw the × inside the tab at its right edge, as QTabBar does; about 1 h |
| `sheets/error-texts-from-network` | use caspar-web's Qt QNetworkReply error strings instead of reqwest's (the key stays redacted); about 3 h |
| `sheets/run-sheet-pdf` | own PDF writer, deliberate; left: text outside Windows-1252 (CJK) prints as ? because no font is embedded, about 4 h to embed a subset font |
| `ui/standard-key-bindings-qt-s-generic` | Windows' and macOS' Qt standard keys (Alt+Backspace undo, Alt+Shift+Backspace redo; macOS Cmd/Option word moves) from Qt's per-platform key-binding table, checked by the shortcuts oracle on the Windows and macOS CI runners; about 2 h |
| `ui/stored-data-drop-template-row-one-undo` | the undo step is deliberate; the tail (a new target does not refresh the row's duration and thumbnail from the Library, as the row widgets do) is fixable, about 1.5 h |
| `ui/holding-shift-asks-safe-start-windows` | read Shift without a window: XQueryKeymap on X11 and NSEvent.modifierFlags on macOS (Wayland stays a limit, as caspar-client says); about 2 h |

The egui limits with a way out are listed under each crate below (editable combo box, QColorDialog port, QTextBrowser layout).

## ops

| Entry | Tag | Why |
| --- | --- | --- |
| `ops/template-installer-backslashes` | deliberate | C++ bug fixed (4 of its own test-install checks fail on Linux) |
| `ops/template-installer-listings` | deliberate | sorted where the C++ used filesystem order (differs per OS) |
| `ops/time-trigger-badges-watch-folder-gone` | deliberate | keys by row id instead of widget pointer; same result |
| `ops/simple-mode-icon-picker` | open PR | PR #261 merges the duplicate and wires the icon dialog |
| `ops/simple-mode-draws-one-grid` | deliberate | C++ painting fault not copied |
| `ops/keepawake` | fixable | pretty_product_name (as-run header) is an approximation on Windows and macOS: port QSysInfo::prettyProductName's registry and SystemVersion.plist reads, about 1.5 h; KeepAwake itself matches |
| `ops/missingmedia-sheets-off-shell-readiness-check` | open PR | PR #261 hosts Sheets for the readiness check |
| `ops/src-rules-qt-rs-mostly-re` | open PR | PR #293 moves the last helpers to qtcompat |
| `ops/run-writer-home-uses-std-env` | open PR | PR #261 switches to caspar_settings::paths::home_path |
| `ops/media-info-client-fetch-blocking-std` | open PR | PR #289 (fetch through caspar-web) |
| `ops/items-fired-simple-mode-shotbox-time` | deliberate | how the port is wired; same result |
| `ops/run-writer-hears-every-command-through` | deliberate | how the port is wired; same result |
| `ops/mediainfoclient-forget-runs-every-refreshlibraryevent-bus` | deliberate | how the port is wired; same result |
| `ops/watch-folders-not-polled-yet-they` | other item | item 338 (PR #261 also rewrites it) |
| `ops/fire-time-inside-repeated-autumn-hour` | deliberate | glibc's mktime answer not copied; open question Q5 in docs/decisions-for-nick.md |
| `ops/kept-original-does-time-inside-skipped` | deliberate | Qt behaviour kept on purpose |
| `ops/shotbox-s-stored-document-wrote-items` | deliberate | C++ writer bugs fixed (unreadable XML, Qt 6.4 cleanPath) |
| `ops/template-installer-clean-path-turned-into` | deliberate | C++ writer bugs fixed (unreadable XML, Qt 6.4 cleanPath) |
| `ops/readiness-n-names` | deliberate | project-wide rule: no %N re-substitution |
| `ops/cut-surrogate-pairs` | egui limit | a Rust string cannot hold a lone surrogate (language limit, not egui) |
| `ops/unlit-b1-b9-labels-grey-grey` | deliberate | WCAG AA contrast (item 121) |

## panel-action

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-action/actionlist-handle-addactionitemevent-adds-tile-original` | deliberate | the C++ has no handler; nothing posts the event, so no change |
| `panel-action/labels-measured-egui-s-fonts-layout` | egui limit | egui's text measuring differs from Qt's by a pixel at most |
| `panel-action/up-down-move-tile-row-above` | fixable | port QListView::moveCursor's rectangle hit test for uneven tiles; about 1 h, low value (the C++ never shows the panel) |
| `panel-action/vertical-scroll-bar-egui-s-wrap` | egui limit | egui's scroll bar; wrap points keep Qt's bar width free |

## panel-inspector

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-inspector/out-range-channel-lookups-guarded` | deliberate | C++ bug fixed (crash, dead section, dead code, stale notes after the rundown empties, two editors at once) |
| `panel-inspector/devicechanged-no-longer-leaves-signals-blocked` | deliberate | C++ bug fixed (crash, dead section, dead code, stale notes after the rundown empties, two editors at once) |
| `panel-inspector/dead-reset-slots-not-ported` | deliberate | C++ bug fixed (crash, dead section, dead code, stale notes after the rundown empties, two editors at once) |
| `panel-inspector/template-s-expected-result-box` | deliberate | project-wide rule: no %N re-substitution (nick decided) |
| `panel-inspector/undo-finds-field-probes-not-event` | egui limit | egui has no event filter; inputs report through probes |
| `panel-inspector/rundown-keeps-undo-capture-not-watcher` | deliberate | how the port is wired; same result |
| `panel-inspector/properties-read-name` | deliberate | how the port is wired; same result |
| `panel-inspector/keypad-enter-does-not-accept-key` | egui limit | egui reports one Enter key |
| `panel-inspector/named-colours-subset-qt-s` | open PR | fixed by PR #293 (qtcompat's QColor parser) |
| `panel-inspector/invoke-function-column-text-box-dropdown` | egui limit | egui has no editable combo box; fixable once caspar_common's Qt-style combo (PR #272) gets an editable mode, about 2 h |
| `panel-inspector/simple-inspector-values-edited-inline-value` | deliberate | C++ bug fixed (crash, dead section, dead code, stale notes after the rundown empties, two editors at once) |
| `panel-inspector/template-table-does-not-reorder-drag` | deliberate | same as the C++ (recorded so nobody 'fixes' it) |
| `panel-inspector/server-lists-come-from-host` | deliberate | how the port is wired; same result |
| `panel-inspector/metadata-notes-hide-when-nothing-selected` | deliberate | C++ bug fixed (crash, dead section, dead code, stale notes after the rundown empties, two editors at once) |
| `panel-inspector/panel-s-move-size-anchor-menu` | egui limit | egui_dock owns panel heights (rewritten by PR #269) |
| `panel-inspector/hidden-flash-layer-row-template-section` | deliberate | same as the C++ (recorded so nobody 'fixes' it) |
| `panel-inspector/solidcolor-fadetoblack-never-load-use-auto` | deliberate | Qt behaviour kept on purpose |
| `panel-inspector/pasted-http-or-template-row-not` | deliberate | Qt behaviour kept on purpose |
| `panel-inspector/resolution-0-writes-inf-into-width` | deliberate | Qt behaviour kept on purpose |
| `panel-inspector/new-invoke-row-not-written-item` | deliberate | Qt behaviour kept on purpose |
| `panel-inspector/simple-inspector-appends-new-key-end` | deliberate | Qt behaviour kept on purpose |
| `panel-inspector/template-section-s-import-fields-reports` | deliberate | Qt behaviour kept on purpose |

## panel-library

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-library/drag-payloads-keep-n-names` | deliberate | project-wide rule: no %N re-substitution |
| `panel-library/sort-control-shown` | deliberate | C++ bug fixed (sort box never shown, crashes, unreadable Light rows) |
| `panel-library/malformed-drag-payload-refused` | deliberate | C++ bug fixed (sort box never shown, crashes, unreadable Light rows) |
| `panel-library/device-filter-name-device-manager-no` | deliberate | C++ bug fixed (sort box never shown, crashes, unreadable Light rows) |
| `panel-library/preset-drag-nothing-selected-does-nothing` | deliberate | C++ bug fixed (sort box never shown, crashes, unreadable Light rows) |
| `panel-library/filter-applies-enter-only-clearing-box` | deliberate | Qt behaviour kept on purpose |
| `panel-library/when-any-server-removed-device-filter` | deliberate | Qt behaviour kept on purpose |
| `panel-library/click-tools-category-selects-inspector-empty` | deliberate | Qt behaviour kept on purpose |
| `panel-library/panel-move-actions-panelhelper-addmoveactions-not` | open PR | removed by PR #269 (move entries now in every panel menu) |
| `panel-library/ograf-walk-s-rules-caspar-common` | deliberate | same rules, shared code; the original PNG icons |
| `panel-library/one-header-window` | egui limit | egui_dock tab replaces the panel's own header |
| `panel-library/light-s-tools-category-rows` | deliberate | C++ bug fixed (sort box never shown, crashes, unreadable Light rows) |
| `panel-library/icons` | deliberate | same rules, shared code; the original PNG icons |
| `panel-library/fixed-sizes-grow-font-size-setting` | deliberate | large fonts (item 121) |

## panel-ndi

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-ndi/frames-flight-while-tile-resized` | egui limit | egui draws frames as textures; only frames during a resize differ |
| `panel-ndi/layout-entries-menu` | open PR | removed by PR #269 |
| `panel-ndi/heights` | egui limit | egui_dock owns heights |
| `panel-ndi/notice-markup` | deliberate | same text and link; egui labels instead of a rich-text QLabel |

## panel-rundown

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-rundown/item-icons-glyphs` | other item | item 339 (original PNG icons) |
| `panel-rundown/fonts` | deliberate | bundled fonts; duplicate entry merged by PR #261 |
| `panel-rundown/playing-clip-s-time-display` | fixable | PR #261 merges the duplicate; left: before a clip plays the row shows no start time where the C++ shows the Library timecode, about 1 h (after PR #302, which changes the same display) |
| `panel-rundown/reference-image-hover` | egui limit | egui tooltips cannot render the C++ HTML; picture and note shown instead |
| `panel-rundown/channel-colours-colorize-menu-row-sizes` | deliberate | fuller missing-media tooltip from the shared rules |
| `panel-rundown/stand-ins` | open PR | rewritten by PR #293 |
| `panel-rundown/go-top-bottom-buttons` | egui limit | egui's scroll area has no room for widgets in its bar |
| `panel-rundown/tab-close-buttons` | fixable | draw the × inside the tab at its right edge, as QTabBar does; about 1 h |
| `panel-rundown/tabs-dragged-dropped-not-slid` | other item | item 339 (the ⚡ remote-triggering mark); the drop-instead-of-slide part is fixable, about 3 h |
| `panel-rundown/selection-alternating-row-colours-2` | open PR | stale duplicate; removed by PR #261 |
| `panel-rundown/selection-alternating-row-colours` | deliberate | theme rules from the ported style sheets; docs/visual/rundown.md lists what is accepted |
| `panel-rundown/original-s-markers-simplemodemarker-referenceimagemarker-missingmediascanner` | deliberate | egui immediate mode: marks and bars drawn from data, same result |
| `panel-rundown/timing-bar-recomputes-every-frame-drawn` | deliberate | egui immediate mode: marks and bars drawn from data, same result |
| `panel-rundown/gateway-exit-buttons-drawn-from-row` | deliberate | egui immediate mode: marks and bars drawn from data, same result |
| `panel-rundown/preview-channel-badge-goes-back-soon` | deliberate | C++ bug fixed (badge stuck on deselected rows; menu entries enabled with nothing selected) |
| `panel-rundown/library-drags-reach-rundown` | deliberate | egui immediate mode: marks and bars drawn from data, same result |
| `panel-rundown/stored-data-dropped-template-row` | deliberate | drop feedback the C++ lacked |
| `panel-rundown/row-icon` | other item | item 339 (original PNG icons) |
| `panel-rundown/dialog-egui-modal` | egui limit | egui modal sized like the .ui file; hidden columns not drawn |
| `panel-rundown/page-up-down-move-20-rows` | other item | item 340 (Page Up/Down by visible height) |
| `panel-rundown/kept-though-odd-listing-s-last` | deliberate | Qt behaviour kept on purpose |
| `panel-rundown/tree-one-tab-stop-rows-not` | deliberate | accessibility and large fonts (items 120, 121) |
| `panel-rundown/row-text-follows-theme-contrast` | deliberate | accessibility and large fonts (items 120, 121) |
| `panel-rundown/hard-out-field-s-none-hint` | deliberate | accessibility and large fonts (items 120, 121) |
| `panel-rundown/colorize-item-save-preset-remove-follow` | deliberate | C++ bug fixed (badge stuck on deselected rows; menu entries enabled with nothing selected) |

## panel-settings

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-settings/rescan-after-library-refresh-row` | deliberate | new option, off by default (item 214) |
| `panel-settings/name-fields-filter-however-text-arrives` | deliberate | C++ bug fixed (pasted names broke the stored lists) |
| `panel-settings/dialogs-egui-modals-windows` | egui limit | egui modals, not nested event loops |
| `panel-settings/layout-editor-keyboard-moves` | deliberate | keyboard moves added (item 218); saved data the same |
| `panel-settings/settings-rows-data` | deliberate | how the port is wired; same texts, defaults and results |
| `panel-settings/hotkeys-captured-button` | egui limit | no QKeySequenceEdit in egui; button capture writes the same text |
| `panel-settings/keypad-enter-cannot-captured` | egui limit | egui has one Enter key |
| `panel-settings/osc-input-ports-stream-port-repository` | egui limit | egui's lost_focus covers Enter and leaving the field, as editingFinished does; only the focus staying in the field after Enter differs |
| `panel-settings/first-ok-fresh-database-rebuilds-layout` | deliberate | how the port is wired; same texts, defaults and results |
| `panel-settings/hotkeys-stored-caspar-ui-s-shortcut` | deliberate | how the port is wired; same texts, defaults and results |
| `panel-settings/saved-layouts-written-layoutpreset-s-json` | deliberate | how the port is wired; same texts, defaults and results |
| `panel-settings/changing-simple-mode-layout-key-ok` | deliberate | how the port is wired; same texts, defaults and results |
| `panel-settings/about-says-based-egui-where-original` | deliberate | About names egui; NDI trademark line the NDI SDK licence asks for |
| `panel-settings/about-adds-line-under-casparcg-com` | deliberate | About names egui; NDI trademark line the NDI SDK licence asks for |
| `panel-settings/what-s-new-renders-release-notes` | egui limit | no QTextBrowser; full HTML layout would be a new widget (about 1 day) |
| `panel-settings/colour-pickers-egui-s-not-qcolordialog` | egui limit | egui's colour picker; a QColorDialog port is about 4 h |
| `panel-settings/importing-servers-keeps-boost-property-tree` | deliberate | Qt behaviour kept on purpose |
| `panel-settings/sheetswarmspacingms-set-0-reads-back-1500` | deliberate | Qt behaviour kept on purpose |

## panel-status

| Entry | Tag | Why |
| --- | --- | --- |
| `panel-status/duration-countdown-without-drop-frame-notation` | deliberate | C++ bug fixed (countdown showed :00) |
| `panel-status/http-log-lines-keep-n-from` | deliberate | project-wide rule: no %N re-substitution |
| `panel-status/performance-figures-every-system` | deliberate | figures on every OS where the C++ showed N/A |
| `panel-status/unknown-stored-time-zones` | deliberate | an invalid stored zone shows UTC instead of Qt's invalid zone |
| `panel-status/symbols-drawn-not-typed` | other item | item 339 (icons.rs vs the C++ PNGs) |
| `panel-status/status-bar-messages-read-rich-text` | egui limit | block tags and HTML colours would need QTextDocument layout; no message the client sends has them |
| `panel-status/reference-picture-hover` | egui limit | egui tooltip shows the decoded picture instead of Qt's tooltip HTML |
| `panel-status/process-menu-actions` | egui limit | egui modal; texts word for word |
| `panel-status/no-stand-ins-left` | deliberate | a note that no stand-ins are left; no behaviour |

## preview

| Entry | Tag | Why |
| --- | --- | --- |
| `preview/ffmpeg-child-process` | deliberate | FFmpeg in place of libVLC/Qt Multimedia (decided with nick; README) |
| `preview/networkcache` | deliberate | FFmpeg in place of libVLC/Qt Multimedia (decided with nick; README) |
| `preview/loglevel` | deliberate | FFmpeg in place of libVLC/Qt Multimedia (decided with nick; README) |
| `preview/stream-port-already-use-says-so` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/mute-survives-reconnect` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/server-names-comma-or-colon-work` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/clips-decoded-most-960-pixels-wide` | deliberate | decode width cap for CPU; same picture on screen |
| `preview/sound-needs-audio-out-feature` | deliberate | FFmpeg in place of libVLC/Qt Multimedia (decided with nick; README) |
| `preview/web-view-system-s-wry-not` | deliberate | system web view (wry) in place of Qt WebEngine |
| `preview/scroll-bars-hidden-style-sheet` | egui limit | wry has no ShowScrollBars setting; a style sheet hides them |
| `preview/selection-opened-when-panel-next-drawn` | deliberate | egui immediate mode; same result |
| `preview/media-names-or-matched-literally` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/transport-menu-glyphs-painted` | other item | item 339 (icons drawn where the C++ shows PNGs) |
| `preview/osc-message-fewer-channels-than-meter` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/following-meter-no-command-does-not` | deliberate | C++ bug fixed (silent black panel, audible Mute, comma names, wildcard names, crashes) |
| `preview/meters-loudness-polled-not-timer-driven` | deliberate | egui immediate mode; same result |
| `preview/n-server-name-or-transition-word` | deliberate | project-wide rule: no %N re-substitution |
| `preview/fixed-caspar-common-when-added-meterballistics` | deliberate | note of fixes, no difference left |
| `preview/frozenoutputs-frozen-channels-sorted` | deliberate | fixed order where Qt's QHash order is arbitrary |
| `preview/reference-images-png-files-written-image` | deliberate | same pixels and mark; another PNG encoder |
| `preview/ndiviewerwidget-ndipanelwidget-not-crate` | deliberate | note of fixes, no difference left |

## sheets

| Entry | Tag | Why |
| --- | --- | --- |
| `sheets/reading-json` | deliberate | Qt JSON parser port; two Qt habits that lose data not copied |
| `sheets/error-texts-from-network` | fixable | use caspar-web's Qt QNetworkReply error strings instead of reqwest's (the key stays redacted); about 3 h |
| `sheets/ordering-where-qt-left-hash` | deliberate | fixed order where Qt's QHash order is arbitrary |
| `sheets/cache-server-limits` | deliberate | security hardening (docs/security.md) |
| `sheets/bypass-from-web-page-needs-token` | deliberate | security hardening (docs/security.md) |
| `sheets/cors-allows-template-token` | deliberate | security hardening (docs/security.md) |
| `sheets/page-guesses-lock-out-pages-only` | deliberate | security hardening (docs/security.md) |
| `sheets/listening-every-network` | deliberate | same as Qt (dual stack) |
| `sheets/run-sheet-pdf` | fixable | own PDF writer, deliberate; left: text outside Windows-1252 (CJK) prints as ? because no font is embedded, about 4 h to embed a subset font |
| `sheets/live-run-sheet` | deliberate | how the port is wired; same page and data |
| `sheets/sheets-panel` | egui limit | egui grid; egui colour picker; no editable combo |
| `sheets/fetches` | deliberate | how the port is wired; same page and data |
| `sheets/settings-src-settings-rs-implemented-caspar` | deliberate | how the port is wired; same page and data |
| `sheets/templatepacks-src-template-packs-rs-implemented` | deliberate | how the port is wired; same page and data |
| `sheets/complete-base-name-qtcompat-file-info` | deliberate | same as Qt (dual stack) |
| `sheets/src-qjson-rs-crate-s-qt` | open PR | PR #293 joins the writer with caspar_common::qt_json |
| `sheets/sheetshost-trait-implemented-window-caspar-ui` | deliberate | how the port is wired; same page and data |
| `sheets/github-publishing-repopublisher-publish-half-test` | deliberate | how the port is wired; same page and data |

## ui

| Entry | Tag | Why |
| --- | --- | --- |
| `ui/gradients-egui-widgets-flat` | egui limit | egui widget visuals take one fill; hand-painted panels draw the real gradient |
| `ui/unknown-theme-values-flat` | deliberate | port's design: one look per theme, no egui zoom, no OS dark mode, Qt-like text blending, bundled symbol fonts |
| `ui/egui-s-ctrl-zoom-off` | deliberate | port's design: one look per theme, no egui zoom, no OS dark mode, Qt-like text blending, bundled symbol fonts |
| `ui/os-light-dark-setting-does-not` | deliberate | port's design: one look per theme, no egui zoom, no OS dark mode, Qt-like text blending, bundled symbol fonts |
| `ui/text-blended-linearly` | deliberate | port's design: one look per theme, no egui zoom, no OS dark mode, Qt-like text blending, bundled symbol fonts |
| `ui/windows-high-contrast-followed` | deliberate | accessibility added (item 120); the C++ followed nothing |
| `ui/links-read-every-theme` | deliberate | C++ shortcoming fixed (readability, WCAG AA; item 121) |
| `ui/dock-tab-bar-grows-font-size` | deliberate | C++ shortcoming fixed (readability, WCAG AA; item 121) |
| `ui/no-keypad-flag-one-enter` | egui limit | egui reports no keypad flag and one Enter |
| `ui/ctrl-k-u-never-edit` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/text-fields-treated-one-line-fields` | egui limit | egui does not say which kind of text field has focus |
| `ui/standard-key-bindings-qt-s-generic` | fixable | Windows' and macOS' Qt standard keys (Alt+Backspace undo, Alt+Shift+Backspace redo; macOS Cmd/Option word moves) from Qt's per-platform key-binding table, checked by the shortcuts oracle on the Windows and macOS CI runners; about 2 h |
| `ui/key-bound-twice-two-hotkeys-or` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/panic-double-esc-esc-does-nothing` | deliberate | Qt behaviour kept; open question Q1 in docs/decisions-for-nick.md |
| `ui/split-view-holding-left-or-right` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/stored-data-drop-template-row-one-undo` | fixable | the undo step is deliberate; the tail (a new target does not refresh the row's duration and thumbnail from the Library, as the row widgets do) is fixable, about 1.5 h |
| `ui/rundown-s-own-playout-keys-reference` | open PR | stale; removed or rewritten by PR #261 |
| `ui/hosted-rundown-runs-caspar-rundown-basiccommand` | open PR | stale; removed or rewritten by PR #261 |
| `ui/inspector-edits-what-basiccommand-carries-2` | open PR | stale; removed or rewritten by PR #261 |
| `ui/inspector-edits-what-basiccommand-carries` | deliberate | only the examples (no database) differ; the client does what the C++ does |
| `ui/stored-data-from-library-one-undo-step` | deliberate | undo for a change the C++ could not undo |
| `ui/inspector-network-answers` | deliberate | how the port is wired; same result for the operator |
| `ui/symbols-emoji-come-from-bundled-fonts` | deliberate | port's design: one look per theme, no egui zoom, no OS dark mode, Qt-like text blending, bundled symbol fonts |
| `ui/server-status-s-process-control-sheet` | deliberate | only the examples (no database) differ; the client does what the C++ does |
| `ui/settings-caspar-panel-settings-dialog-real` | deliberate | how the port is wired; same result for the operator |
| `ui/sheets-web-server-live-run-sheet` | deliberate | how the port is wired; same result for the operator |
| `ui/live-run-sheet-reads-copy-open` | deliberate | how the port is wired; same result for the operator |
| `ui/window-follows-database-after-ok` | deliberate | how the port is wired; same result for the operator |
| `ui/file-folder-pickers-platform-s` | deliberate | platform file dialogs (rfd), Qt filters mapped |
| `ui/rundown-not-rundown-data-says-so` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/rundown-lock-rundown-shows-focused-rundown` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/refresh-library-mark-go-top-bottom` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/edit-undo-redo-rundown-copy-paste` | deliberate | how the port is wired; same result for the operator |
| `ui/no-nativeevent-resize-zone` | egui limit | winit does its own hit testing; no WM_NCHITTEST hook in eframe |
| `ui/no-panelresizehandle` | egui limit | egui_dock splitters replace the handle |
| `ui/no-wheelguard` | deliberate | how the port is wired; same result for the operator |
| `ui/settings-start-fullscreen` | deliberate | how the port is wired; same result for the operator |
| `ui/light-open-menu-title-darker-blue` | deliberate | C++ shortcoming fixed (readability, WCAG AA; item 121) |
| `ui/light-menus-wide-enough-shortcuts` | deliberate | C++ shortcoming fixed (readability, WCAG AA; item 121) |
| `ui/panel-listed-two-layout-columns` | deliberate | how the port is wired; same result for the operator |
| `ui/holding-shift-asks-safe-start-windows` | fixable | read Shift without a window: XQueryKeymap on X11 and NSEvent.modifierFlags on macOS (Wayland stays a limit, as caspar-client says); about 2 h |
| `ui/safe-start-question-platform-s-message` | egui limit | native box via rfd; button names depend on the OS box |
| `ui/another-running-client-recognised-windows-only` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/one-subscription-per-address-not-per` | deliberate | how the port is wired; same result for the operator |
| `ui/help-windows-not-modal` | egui limit | an egui frame cannot run a nested event loop (modal exec) |
| `ui/what-s-new-reads-change-list` | deliberate | how the port is wired; same result for the operator |
| `ui/bug-report-s-about-txt-reads` | deliberate | the toolkit line names egui; the rest reads the same facts |
| `ui/server-start-stop-offered-only-real` | deliberate | only the examples (no database) differ; the client does what the C++ does |
| `ui/rescan-after-library-refresh-option` | deliberate | new option, off by default (item 214) |
| `ui/several-library-rows-dropped-upper-half` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/linked-clone-moved-dragging-stays-linked` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/drop-rows-takes-from-same-rundown` | deliberate | how the port is wired; same result for the operator |
| `ui/prompts-do-not-block` | egui limit | an egui frame cannot run a nested event loop (modal exec) |
| `ui/close-box-during-quit-prompts` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/auto-save-recovery-offer-need-database` | deliberate | only the examples (no database) differ; the client does what the C++ does |
| `ui/save-preset-also-follows-rundown-front` | deliberate | how the port is wired; same result for the operator |
| `ui/sheet-cache-bypass-greyed-from-setting` | deliberate | how the port is wired; same result for the operator |
| `ui/export-run-log-boxes-egui-windows` | egui limit | an egui frame cannot run a nested event loop (modal exec) |
| `ui/cache-row-s-port-configured-one` | deliberate | how the port is wired; same result for the operator |
| `ui/window-constrained-again-when-changes-screen` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/window-stranded-unplugged-monitor-comes-back` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/wayland` | egui limit | Wayland does not tell clients where screens are |
| `ui/panel-heights-fitted-work-area-window` | deliberate | how the port is wired; same result for the operator |
| `ui/item-timers-run-window-s-thread` | deliberate | how the port is wired; same result for the operator |
| `ui/shell-command-item-set-wait-blocks` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/http-item-s-reply-logged-url` | deliberate | Qt behaviour kept on purpose (oracle-checked) |
| `ui/shotbox-copy-keeps-row` | deliberate | how the port is wired; same result for the operator |
| `ui/one-player-per-rundown-tab` | deliberate | how the port is wired; same result for the operator |
| `ui/gateway-into-another-tab-after-call` | deliberate | how the port is wired; same result for the operator |
| `ui/linked-clones-synced-next-frame` | deliberate | how the port is wired; same result for the operator |
| `ui/item-120` | deliberate | accessibility added (item 120); the C++ followed nothing |
| `ui/preview-s-decoders-programs-they-killed` | deliberate | C++ bug fixed (stale check, null tab, silent failure, reversed order, lost clone link, one-screen cap, stranded window, second close box, orphaned decoders) |
| `ui/gpi-box-closes-when-worker-s` | deliberate | how the port is wired; same result for the operator |
| `ui/time-took-logged` | deliberate | test hooks, inert unless their variable is set |
| `ui/caspar-smoke-quit-file-closes-window` | deliberate | test hooks, inert unless their variable is set |
| `ui/caspar-perf-first-frame-file` | deliberate | test hooks, inert unless their variable is set |
