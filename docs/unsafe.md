# Unsafe code

The client is safe Rust except where it has to call something Rust cannot
check: the NDI runtime, the operating system, and Apple's frameworks. This
page lists every place that does, what each relies on, and what tests it.
`tools/unsafe-audit.py` (run in CI) keeps the list and the code in step.

## Rules

- A crate with no unsafe code says `#![forbid(unsafe_code)]` in its root. Every
  crate does, except the twelve below.
- Those twelve say
  `#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]`
  and put `#[allow(unsafe_code)]` on the one module or function that needs it,
  with a pointer here. Unsafe code anywhere else does not build.
- Every `unsafe` block, `unsafe impl` and `unsafe fn` has a `// SAFETY:` comment
  (or a `# Safety` section) that states the invariant it relies on, not just
  the call it makes. Clippy fails the build without one.
- Keep blocks small: one call, or one call and the pointer reads that belong
  to it. Owned handles go into `OwnedHandle` / `OwnedFd` / a CoreFoundation
  wrapper straight away, so every path closes them.
- Before writing unsafe code, look for a safe way: `Default` on windows-sys
  structs instead of `mem::zeroed`, `downcast_into` instead of a pointer cast,
  `File` over a raw fd.
- Each site has a test that exercises the invariant, and Miri runs the ones it
  can (see below).

## Where it is

| Where | What | Invariant | Tested by |
|---|---|---|---|
| `crates/caspar-ndi/src/lib.rs` | allows it in `loader`, `manager`, `receiver` | | |
| `crates/caspar-ndi/src/loader.rs` | loading the NDI runtime, `NDIlib_v5_load`, `NdiApi` table access, `Send`/`Sync` | The library stays loaded while any `NdiApi` lives; the table is never written; required slots are checked non-null when loaded | `fake_runtime.rs` (`a_table_without_a_required_function_is_refused`, every test through `api()`), Miri |
| `crates/caspar-ndi/src/manager.rs` | `initialize`/`destroy`, the discovery finder | One `destroy` per successful `initialize`; the finder stays on its thread and is destroyed once; the source array is read only until the next call on the finder | `fake_runtime.rs` manager tests, Miri |
| `crates/caspar-ndi/src/receiver.rs` | receiver instance, capture/free, audio conversion, `frame_bytes` | Every captured frame is freed exactly once before the next capture; a video frame is read only within `(yres - 1) * stride + min(xres * 4, stride)` bytes, before its free; conversion buffers hold `samples * channels` values | `receiver.rs` unit tests (padded, tight, short-stride frames), `fake_runtime.rs` (the fake panics on a second capture while a frame is held, on a free of a frame not held, on destroying the receiver holding one, and frees the pixels so a late read is a use-after-free), Miri |
| `crates/caspar-log/src/line.rs` | `pthread_self` / `GetCurrentThreadId` | None: no arguments, cannot fail | `thread_ids_are_per_thread_and_stable`, Miri |
| `crates/caspar-log/src/crash.rs` | Windows minidumps and the unhandled-exception filter | The file and exception pointers outlive `MiniDumpWriteDump`; the filter accepts null and returns `EXCEPTION_CONTINUE_SEARCH` | `a_dump_without_an_exception_is_a_minidump`, `the_filter_copes_with_null_and_lets_windows_go_on` (Windows CI) |
| `crates/caspar-log/src/frames.rs` | Stack frames for crash reports: `_Unwind_Backtrace`/`_Unwind_GetIP` and `dladdr` (Unix), `RtlCaptureStackBackTrace`, `GetModuleHandleExW`, `GetModuleFileNameW` (Windows) | The walk's callback only pushes into a `Vec` allocated beforehand (no allocation, no panic, inside the unwinder) and stops at its capacity; `dladdr`'s name is read only when non-null; the Windows buffers are passed with their lengths, and `UNCHANGED_REFCOUNT` leaves no handle to release | `frames_are_in_this_executable`, `block_shape`, `symbols.yml` (all three OSes) |
| `crates/caspar-playout/src/control/shell_command.rs` | `MultiByteToWideChar(CP_ACP)` for Shell Command output (`fromLocal8Bit`); `OpenProcess`/`TerminateProcess`/`CloseHandle` for Stop with Qt's kill code 0xf291; `poll`/`ioctl(FIONREAD)` (Unix) and `PeekNamedPipe` (Windows) on the output pipe | The input pointer and length are the output bytes; the size query passes a null buffer with length 0; the second call's buffer holds the length it is given; the result is truncated to what was written. The process handle is opened by the id of a child we still hold unwaited (so the id cannot be reused), checked non-null, and closed once. The pipe's fd/handle is borrowed from a live `PipeReader` for each call; `poll` gets one `pollfd` with length 1; `FIONREAD` and `PeekNamedPipe` write only through the one out-pointer given, to a local | `windows_output_is_the_ansi_code_page`, `a_stopped_program_reports_killed` (Windows CI); `the_end_reads_what_waits_in_the_pipe`, `a_silent_child_does_not_keep_the_reader`, `tests/shell_process.rs` |
| `crates/caspar-ops/src/keep_awake.rs` | `SetThreadExecutionState` | Flags only, no pointers | `windows_holds_the_request_until_it_is_switched_off` (Windows CI) |
| `crates/caspar-ops/src/sysinfo.rs` | `RtlGetVersion`, `RegGetValueW` for `QSysInfo::prettyProductName` on Windows | `OSVERSIONINFOEXW` sized in its own size field; both registry names NUL-terminated UTF-16; the value buffer is passed with its length in bytes and read only up to what the call wrote | `this_machine_has_a_name` (Windows CI) |
| `crates/caspar-client/src/main.rs` | Shift at start-up: `GetAsyncKeyState` (Windows), `CGEventSourceFlagsState` (macOS); allows it in `app_nap` and `command_line` | A key code or state id by value, no pointers | Windows and macOS CI builds |
| `crates/caspar-client/src/command_line.rs` | `GetConsoleWindow`, `GetStartupInfoW`, `MessageBoxW` for help and version without a console | `STARTUPINFOW` zeroed with `cb` set; both message strings NUL-terminated UTF-16 that outlive the call | Windows CI build |
| `crates/caspar-client/src/app_nap.rs` | `endActivity:` | Only the token `beginActivityWithOptions:reason:` returned, ended once, on drop | `begin_and_end` (macOS CI) |
| `crates/caspar-settings/src/lib.rs` | allows it in `mac` | | |
| `crates/caspar-settings/src/mac.rs` | CFPreferences get/set/list/sync, property-list conversion | Every Copy/Create result is wrapped under the create rule at once (released on every path); a property list is checked to be an array before it is read as one | `every_value_kind_survives_core_foundation`, `native_store_round_trip` (macOS CI) |
| `crates/caspar-updater/src/process_control.rs` | process snapshot, open, wait, terminate | Every handle is an `OwnedHandle` from the moment it is opened; `size` bounds the image-path read | `finds_this_process_by_name_with_its_path`, `unknown_processes_are_neither_running_nor_terminated`, `terminate_ends_a_child` (Windows CI) |
| `crates/caspar-updater/src/platform.rs` | ANSI code page conversion, console check, `ShellExecuteExW` "runas" | Strings passed as `PCWSTR` come from `wide`, which adds the NUL; conversion output is cut to what the second call wrote; the process handle is closed only when there is one | `windows_calls_fill_what_they_say` (Windows CI) |
| `crates/caspar-updater/src/server_download.rs` | `GetDiskFreeSpaceExW` | NUL-terminated path; a u64 to write | `windows_calls_fill_what_they_say` (Windows CI) |
| `crates/caspar-updater/src/bug_report.rs` | `RegGetValueW` for the Windows version | `size` is the buffer's byte size; the read is clamped to the buffer | `windows_product_name_is_read_from_the_registry` (Windows CI) |
| `crates/caspar-ui/src/number_locale.rs` | `GetUserDefaultLocaleName`, `GetLocaleInfoEx(LOCALE_SDECIMAL / LOCALE_STHOUSAND)` (Windows `platform` module) | Each buffer's length in UTF-16 units is the length passed, so the call writes no more; the result is cut to the count it returned; a null locale name is LOCALE_NAME_USER_DEFAULT | `the_region_wins_on_windows_and_macos` (rules), Windows CI build |
| `crates/caspar-ui/src/qt_timing.rs` | `SystemParametersInfoW(SPI_GETMENUSHOWDELAY)`, `GetCaretBlinkTime` (Windows `os` module) | The one DWORD the call writes is a local `u32` passed by pointer for the call; `GetCaretBlinkTime` takes nothing | Windows CI build, `windows-matrix.yml` |
| `crates/caspar-ui/src/native_cursor.rs` (`win`) | `SetWindowSubclass`/`DefSubclassProc`, `SetCursor`, `PostMessageW`, `CreateDIBSection`, `CreateBitmap`, `CreateIconIndirect`, `DeleteObject`, `GetDpiForWindow`, `GetSystemMetricsForDpi`, `GetCursorPos`/`ScreenToClient`/`GetClientRect` | The subclass is installed on eframe's own top-level window from its thread and the procedure lives for the program; the DIB section is exactly w*h*4 bytes and filled once from a buffer of that length; the bitmaps are deleted after `CreateIconIndirect` copied them; cursors are cached and never freed (as Qt keeps them); a panic inside the procedure is caught, never unwound into Windows | `every_png_decodes_at_its_size`, `qt_picks_the_nearest_size_first_on_a_tie`; Windows CI build and clippy |
| `crates/caspar-ui/src/theme/high_contrast.rs` | `SystemParametersInfoW(SPI_GETHIGHCONTRAST, SPI_GETKEYBOARDCUES)`, `GetSysColor` (Windows `os` module) | `HIGHCONTRASTW` with `cbSize` set, passed by pointer for the one call; one `BOOL` for the keyboard cues; `GetSysColor` takes any index by value | Windows CI build, `windows-matrix.yml` |
| `crates/caspar-ui/src/pointer.rs` | `SystemParametersInfoW(SPI_GETWHEELSCROLLLINES)`, `GetDoubleClickTime` (Windows `os` module, item 282) | The wheel call writes one `UINT` to a local; `GetDoubleClickTime` takes nothing | Windows CI build |
| `crates/caspar-ui/src/theme/cleartype.rs` | `SystemParametersInfoW` for the font smoothing type, orientation and contrast (Windows `os` module) | Each action writes one `UINT` through a pointer to a local `u32` for the length of the call | `the_settings_can_be_read` (Windows CI) |
| `crates/caspar-dnd/src/platform.rs` | allows it in the Windows `windows`, Wayland `wayland` and macOS `macos` modules | | |
| `crates/caspar-dnd/src/platform/wayland.rs` | `Backend::from_foreign_display` on winit's `wl_display` and `ObjectId::from_ptr` on winit's `wl_surface` (wayland-backend's system backend) | Both pointers come from the window's raw handles and live as long as the window, which outlives `OsDnd` (its attach contract); the foreign display is never disconnected from this side, and the surface is only named in requests and compared, never destroyed | `tools/wayland/dnd.py` under sway (the linux-desktop job) |
| `crates/caspar-dnd/src/platform/windows.rs` | OLE drag and drop: `RegisterDragDrop`/`RevokeDragDrop`, `DoDragDrop` on its own thread with `AttachThreadInput`, the `IDropTarget`, `IDropSource` and `IDataObject` COM objects, `HGLOBAL` data (`GlobalAlloc`/`GlobalLock`/`GlobalSize`), `CF_HDROP` (`DragQueryFileW`), `RegisterClipboardFormatW`, `ScreenToClient`, `GetAsyncKeyState`, `GetCursorPos`/`WindowFromPoint`/`GetAncestor` (is the window under the pointer ours) | Every `STGMEDIUM` from `GetData` is released once with `ReleaseStgMedium`; an `HGLOBAL` is read only while locked and only `GlobalSize` bytes, and written only within the size allocated; pointers OLE passes in are checked for null before use; each `OleInitialize` on the drag thread is paired with `OleUninitialize` after its COM objects are dropped, and the input attach is undone on every path | `ole_round_trip` tests in the module (Windows CI); against the C++ client by hand, see `crates/caspar-dnd/README.md` |
| `crates/caspar-dnd/src/platform/macos.rs` | Cocoa drag and drop: a run-time subclass of winit's `NSView` class (`ClassBuilder`, `object_setClass`) with the `NSDraggingDestination`/`NSDraggingSource` methods and `mouseDragged:` (calls winit's through `super`), `beginDraggingSessionWithItems:event:source:`, the view pointer from the raw window handle | The subclass adds methods and no instance variables, so the view's layout is winit's; detaching gives the view its class back; everything runs on the main thread (attach and start check `MainThreadMarker`), state is found by the view's address and missing state answers "nothing"; each method has the argument and return types AppKit calls it with, and catches panics before returning to AppKit | `pasteboard_round_trip` in the module, `tests/macos_qt.rs` (real drags both ways against Qt 6.5.3, `macos-dnd.yml`) |
| `crates/caspar-screens/src/platform.rs` | allows it in the Windows `imp` | | |
| `crates/caspar-screens/src/sound.rs` | allows it in the Windows `imp` | | |
| `crates/caspar-screens/src/sound/windows.rs` | `RegGetValueW` (size of the sound scheme's default value), `PlaySoundW(SND_ALIAS \| SND_ASYNC)` (item 428) | Both strings are NUL-terminated UTF-16 buffers alive for the call; the registry call gets a null data pointer and only writes the size into a live `u32`; `SND_ASYNC` copies the alias before returning; no module handle with `SND_ALIAS` | `an_unknown_alias_has_no_sound`, `playing_returns_at_once` (Windows CI) |
| `crates/caspar-screens/src/platform/windows.rs` | `EnumDisplayMonitors`, `GetMonitorInfoW`, `GetDpiForMonitor` | The callback's `data` is `query`'s `Vec`, alive and unborrowed for the whole enumeration; `cbSize` says MONITORINFOEXW so the device name is written; a panic in the callback aborts rather than unwinding into Windows | `monitors_come_back_whole` (Windows CI) |
| `crates/caspar-screens/src/modal.rs` | allows it in the Windows and macOS `imp` | | |
| `crates/caspar-screens/src/modal/windows.rs` | `EnableWindow` while a modal dialog is open | An HWND and a flag by value; a stale HWND only makes the call fail | `native_dialog_window` (X11 half), Windows CI build |
| `crates/caspar-screens/src/modal/macos.rs` | `NSView` from winit's AppKit handle, to set the dialog's window level | Only on the main thread (`MainThreadMarker`), with the handle of a window that is open this pass; the view is borrowed for one call | macOS CI build |
| `crates/caspar-screens/src/platform/windows.rs` | `EnumDisplayMonitors`, `GetMonitorInfoW`, `GetDpiForMonitor`, `GetCursorPos` | `GetCursorPos` writes one `POINT` of ours; the callback's `data` is `query`'s `Vec`, alive and unborrowed for the whole enumeration; `cbSize` says MONITORINFOEXW so the device name is written; a panic in the callback aborts rather than unwinding into Windows | `monitors_come_back_whole` (Windows CI) |
| `crates/caspar-screens/src/platform/windows.rs` | `EnumDisplayMonitors`, `GetMonitorInfoW`, `GetDpiForMonitor`, `GetCursorPos` | `GetCursorPos` writes one `POINT` of ours; the callback's `data` is `query`'s `Vec`, alive and unborrowed for the whole enumeration; `cbSize` says MONITORINFOEXW so the device name is written; a panic in the callback aborts rather than unwinding into Windows | `monitors_come_back_whole` (Windows CI) |
| `crates/caspar-screens/src/modal.rs` | allows it in the Windows and macOS `imp` | | |
| `crates/caspar-screens/src/modal/windows.rs` | `EnableWindow` while a modal dialog is open | An HWND and a flag by value; a stale HWND only makes the call fail | `native_dialog_window` (X11 half), Windows CI build |
| `crates/caspar-screens/src/modal/macos.rs` | `NSView` from winit's AppKit handle, to set the dialog's window level | Only on the main thread (`MainThreadMarker`), with the handle of a window that is open this pass; the view is borrowed for one call | macOS CI build |
| `crates/caspar-perf/src/lib.rs` | allows it in `counting_alloc` | | |
| `crates/caspar-perf/src/counting_alloc.rs` | `GlobalAlloc` for the per-frame allocation gates: forwards to `System`, counting in thread-local cells (installed only by the `perf-gates` binary, never by the client) | Arguments go to `System` unchanged; the cells are const-initialised without destructors, so counting neither allocates nor unwinds | `counts_this_thread_only`, Miri |
| `crates/qtcompat/src/net.rs` | `if_nametoindex` for IPv6 scope ids | A `CString` that outlives the call | `scope_index_numbers_names_and_junk` |

The patched egui crates in `third_party/` (see `third_party/README.md`) keep
upstream's own rules: `egui_glow` is OpenGL calls throughout, and the
ClearType patch adds a few more of the same kind in `third_party/egui_glow/src/lcd.rs`
(shader build, `bindAttribLocation`), each in an `unsafe` block like upstream's.

Test code also has a little: `crates/caspar-ndi/tests/fake_runtime.rs` is a fake
NDI runtime made of `unsafe extern "C"` functions, and
`crates/caspar-gpi/tests/common/mod.rs` (used by the pty oracle and
differential tests) opens a pseudo-terminal with
`openpty`/`termios` and hands the fds to `OwnedFd`/`File` at once.

## Miri

The `miri` job in `.github/workflows/ci.yml` runs, on nightly:

    cargo +nightly miri test -p caspar-ndi --lib --test fake_runtime
    cargo +nightly miri test -p caspar-log --lib line::
    cargo +nightly miri test -p caspar-perf --lib counting_alloc::

That covers all the NDI unsafe code (against the fake runtime, which frees
what it hands out so a read after a free is reported), the thread id and
the perf gates' counting allocator. The
rest calls Windows, macOS or libc functions Miri cannot run; those are
covered by the tests above on the CI runner of their OS.

## Known limits

- `NdiManager::uninitialize` calls `NDIlib_destroy` while receivers may still
  hold the runtime (they keep it loaded through their `Arc<NdiApi>`). The C++
  client does the same; NDI's documentation asks for every instance to be
  destroyed first. Today only dropping the `NdiManager` uninitialises NDI;
  the shell should stop its NDI viewers before that.
- Loading the NDI runtime runs its initialisers. Which file is loaded
  (`loader::library_path`) is the only thing that guards that, as in the
  C++ client.
