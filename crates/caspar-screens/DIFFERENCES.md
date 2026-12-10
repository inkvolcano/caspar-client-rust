# caspar-screens: deliberate differences

- **A window that no screen shows comes back** ([`bring_back`]). The C++
  client relies on Qt and the OS. Windows moves windows off an unplugged
  monitor itself, but X11 window managers and macOS after some display
  changes leave them where they were, out of reach. The port moves such a
  window to the middle of the primary screen's work area (its top-left
  corner when the window is larger). <!-- difference: screens/window-no-screen-shows-comes-back -->
- **Wayland has no answer.** Qt's Wayland plugin makes up screen positions;
  winit does not report any, and neither does this crate, so the window
  falls back to the monitor size egui reports and is never moved. <!-- difference: screens/wayland-has-no-answer -->
- **X11 scale factor** follows winit (`WINIT_X11_SCALE_FACTOR`, then
  `Xft.dpi`), not Qt (`QT_SCALE_FACTOR`, `Xft.dpi`, physical DPI). It is
  informational only: positions on X11 are compared in physical pixels. <!-- difference: screens/x11-scale-factor -->
