# caspar-client: deliberate differences

`src/Shell/Main.cpp`. The command line is checked against the original by
`oracle/command_line/build.sh` (`tests/command_line.rs`); starting and closing
the binary by `tests/startup.rs`.

- **Qt's own options are taken and ignored.** `QApplication` removes
  `-style`, `-stylesheet`, `-platform`, `-platformtheme`, `-reverse`,
  `-session`, `-qwindowtitle` and the rest from `argv` before `parseCommandLine`
  runs, and applies them. The port removes the same arguments by the same
  rules (`command_line::strip_qt_arguments`), so a start script that passes
  them still starts the client, but they change nothing: there is no Qt
  style, platform plugin or stylesheet to change. <!-- difference: client/qt-s-own-options-taken-ignored -->
- **The start-time log line measures from after the startup guard**, as
  `startClock` does, but the "window took" part starts after the database
  and managers, which the port opens with the window (`Services::start`); the
  original opened the database before and the managers after. <!-- difference: client/start-time-log-line-measures-from -->
- **The system's libraries keep other caches in the home folder.** After the
  same show day and quit (`tools/acceptance/home_diff.py`, work item 415) the
  client's own files are the same, but the window draws with OpenGL, so Mesa
  keeps its shader cache in `~/.cache/mesa_shader_cache` (on Windows the
  graphics driver keeps its own elsewhere), where the C++ client draws its
  widgets in software and leaves none. The C++ client's Qt Multimedia uses
  GStreamer, which rewrites `~/.cache/gstreamer-1.0/registry.*.bin` at every
  start; the port plays video with FFmpeg and has no GStreamer. Neither file
  is read by either client. <!-- difference: client/system-libraries-keep-other-caches (no test: written by system libraries; checked by tools/acceptance/run.py) -->

Kept as the original does it (not differences):

- Holding Shift for a safe start does nothing under Wayland. The port
  cannot read the key there, and Qt's `queryKeyboardModifiers` gets the
  compositor's state, which is empty before a window has focus. <!-- difference: client/holding-shift-safe-start-does-nothing -->

- `--help-all` starts the client normally: `parse()` (unlike `process()`)
  does nothing with it and `parseCommandLine` only checks "help". <!-- difference: client/help-all-starts-client-normally-parse -->
- Help, version and a bad command line exit 0; the parse error goes to the
  log (`qCritical`) and the help to standard output, or on Windows, with no
  console, to a message box. <!-- difference: client/help-version-bad-command-line-exit -->
- `--rundown` keeps the path as given: a relative path is opened from the
  working folder and stays relative in Open Recent; a file that is not there
  leaves an empty tab and says nothing. <!-- difference: client/rundown-keeps-path-given-relative-path -->
- There is no single-instance check: a second client starts beside the
  first, sharing the database and the startup markers. On Windows the
  first client's process counts as alive, so its markers say nothing; on
  macOS and Linux process lists are not read (`ServerProcessControl::
  runningNamed` is Windows-only), so a second start reads the first's
  markers as a start that failed (safe start offered) or a session that did
  not close. <!-- difference: client/there-no-single-instance-check-second -->
