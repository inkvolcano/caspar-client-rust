# Layout probe

Prints what the C++ client's side columns give each panel: position, height,
`sizeHint`, `minimumHeight`, `minimumSizeHint` and `maximumHeight`, read from
the running window by a small library preloaded into it (`probe.cpp`, a
`Q_COREAPP_STARTUP_FUNCTION` that waits for the window and walks the
`QSplitter` columns). The C++ client itself is not changed or rebuilt.

```sh
tools/layout-probe/run.sh ../casparcg-client/build/Shell/casparcg-client
```

Needs Xvfb, openbox, sqlite3 and the Qt 6 development package (the build of
the C++ client in `tools/acceptance/README.md` has them). Give a home as the
second argument to probe another layout: change `LayoutPanel1..4` in its
`Database.s3db` first (all panels in two columns shows every size hint).

`crates/caspar-ui/src/dock.rs` copies the numbers: `qt_hints` (each panel's
hints, Qt 6.4, Fusion, the default 12 px font) and `CPP_RIGHT_COLUMN` (the
default right column at the default 1460x950 window), which its tests compare
the Rust layout with. Measured 2026-12-10 on C++ `073ece65c4`:

```
ClockWidget              267x93  hint 96  min 93  minHint 96  max 93
QTabWidget tabWidgetServer   267x80  hint 80  min 0   minHint 80
QTabWidget tabWidgetActivity 267x237 hint 63  min 0   minHint 63
QTabWidget tabWidgetBanks    267x54  hint 54  min 0   minHint 54
HttpResponsePanelWidget  267x200 hint 219 min 200 minHint 129 max 200
InspectorWidget          267x236 hint 218 min 0   minHint 126
```

The Server Status panel's hint grows once a server is listed (its rows and
lock buttons), so with servers the C++ Inspector sits lower; `qt_hints` holds
the empty-database numbers.
