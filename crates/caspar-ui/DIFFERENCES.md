# caspar-ui: deliberate differences

## Theme and fonts (`src/theme.rs`)

- **Gradients in egui widgets are flat.** Curve and Light paint buttons and
  tabs with two-stop `qlineargradient`s. egui's widget visuals take one fill,
  so they use the gradient's middle colour, the pixel Qt paints at the centre
  of the widget (checked to within one level by `tests/theme_oracle.rs`).
  Panels that paint by hand can draw the real gradient with
  `theme::paint_fill`.
- **Unknown `Theme` values are Flat.** The C++ loads no stylesheet for a name
  without a folder and shows Qt's unstyled look; there is no unstyled look
  here, so Flat, the default of a new database, is used.
- **egui's Ctrl +/- zoom is off.** The original has no zoom; the keys belong
  to the shortcut table.
- **The OS light/dark setting does not change the look.** As with the Qt
  stylesheet, the chosen theme decides; egui's theme preference is pinned to
  the theme's own darkness.
- **Text is blended linearly** (`FontColorTransferFunction::Off`) on every
  theme, as Qt's raster engine does. egui's dark-mode default draws Open Sans
  visibly heavier than the original.

## Settings and the running client (`src/services.rs`, `src/settings_host.rs`)

- **Settings is caspar-panel-settings' dialog on the real database.** `DbBackend` is its
  `SettingsBackend` over `caspar_db::Database`; `CoreServices` its `SettingsServices`, real
  for the event bus (status bar, library refresh, auto refresh, OSC output, layout, units, undo
  limit) and Test Connection. Services whose crates have not merged (relay, sheets, template
  push, updater, GPI box, web server, keep-awake) answer from the settings crate's recording
  stand-in until they land.
- **Layout presets are not written from Settings yet.** Their JSON comes with caspar-common
  batch C; the dialog's stand-in rules would put another format into a real database, so
  `DbBackend` refuses those three writes until then (reading works).
- **The window follows the database after OK.** The configuration is reread, the appearance
  reloaded and the layout rebuilt, where the original reloads its style sheet and layout.
- **File and folder pickers are the platform's** (rfd), with the original's titles and Qt
  filters turned into the platform's (`qt_filters`).
