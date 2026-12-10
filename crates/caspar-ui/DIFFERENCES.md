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
