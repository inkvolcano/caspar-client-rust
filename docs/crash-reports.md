# Crash reports

How to find where a release build crashed, by function and line, from what a
venue sends: the log, a crash dump, or a whole bug report (Help > Collect a
Bug Report).

```text
cargo xtask symbolicate <log | .dmp | unzipped bug report folder>
```

That is usually all. The log says which release crashed and on which
platform; `symbolicate` fetches that release's symbols with `gh` (once, into
`<temp>/casparcg-symbols/<tag>/<platform>`) and prints each crash with the
client's frames looked up:

```text
[2026-12-10 07:36:11.238] [7f8a211ed8c0] [C] thread 'main' panicked at crates/caspar-ui/src/app.rs:18:5:
  release v2.3.1-322, linux-x86_64, symbols /tmp/casparcg-symbols/v2.3.1-322/linux-x86_64/...
  (looked up with llvm-symbolizer)
  #7   caspar_ui::app::draw_rows
            at crates/caspar-ui/src/app.rs:18
  #8   {closure#0}
            at crates/caspar-ui/src/panel_guard.rs:27
        inlined into caspar_log::crash::catch
            at crates/caspar-log/src/crash.rs:207
  #13  libc.so.6+0x2a1ca
```

Options:

| Option | When |
|---|---|
| `--symbols <path>` | The symbols are not in a release: a dry run's workflow artifact, a local build. A `.debug` file, a `.dSYM`, a folder with the `.exe` and `.pdb`, a folder holding any of these, or the `-symbols` archive itself. |
| `--release v2.3.1-322` | A dump on its own (a dump does not record the build number). With a bug report folder the log beside the dump says it. |
| `--platform windows-x86_64` | A dump from somewhere other than Windows (there are none yet). |
| `--repo owner/name` | The release is somewhere other than `inkvolcano/caspar-client-rust` or `inkvolcano/casparcg-builds`. |

## What the client writes

A release build keeps no line tables of its own, so the backtrace Rust prints
into the log names no file or line (and on Linux, where the packages strip the
symbol table too, no function). Under that backtrace the panic hook writes the
frames as offsets into the module each was in (`caspar_log::frames`), which
survive address-space randomisation:

```text
frames for cargo xtask symbolicate (release v2.3.1-322, linux-x86_64, exe casparcg-client):
  #0 casparcg-client+0x4a1f3c
  #1 libc.so.6+0x29d8f
```

On Windows an unhandled exception (an access violation in the NDI runtime,
say) is logged with the same block, the faulting instruction first, beside the
crash dump the client writes to `%LOCALAPPDATA%\CrashDumps`. Logs from before
build 322 (the C++ client) have no frames block; use the dump.

## What each release keeps

| Platform | Asset | Made by |
|---|---|---|
| Windows | `casparcg-client-<tag>-symbols.zip` (the `.pdb`), with the `.exe` from `-windows.zip` | `packaging/windows/package.ps1` |
| Linux | `casparcg-client-<tag>-linux-x86_64-symbols.tar.xz` (`casparcg-client.debug`) | `packaging/symbols.sh` |
| macOS | `casparcg-client-<tag>-macos-<arch>-symbols.tar.xz` (`casparcg-client.dSYM`) | `packaging/symbols.sh` |

Windows builds with full debug info into the `.pdb`. Linux and macOS build
with `line-tables-only` (functions, files, lines and inlining; no locals,
which nothing reads without a core dump). On Linux `symbols.sh` copies the
DWARF out with `objcopy --only-keep-debug`, removes it from the binary before
it is packaged, and checks the build IDs match; on macOS it takes the `.dSYM`
rustc made with `dsymutil` when it linked (`split-debuginfo = packed`; with
`unpacked` and fat LTO a later `dsymutil` found no line tables) and checks the
UUIDs match. The updater never takes any of them for a client: each has `symbols`
in its name, and the `.tar.xz` ones end in nothing it looks for.

A dry run of the release workflow (docs/releasing.md) publishes nothing, but
its `release-*` artifacts hold the same files: pass the downloaded artifact
with `--symbols`.

## Tools

`symbolicate` uses whichever is installed:

| Symbols | Tools, in order |
|---|---|
| Linux | `llvm-symbolizer`, `llvm-addr2line`, `addr2line` (binutils) |
| macOS | `atos` (on a Mac), `llvm-symbolizer`, `llvm-addr2line` |
| Windows | `llvm-symbolizer` (any OS; it reads `.pdb` files natively), `cdb` (on Windows, from Debugging Tools for Windows) |

So a Linux machine with LLVM can read a report from any platform.

## Crash dumps

A dump is read with `cdb` where it is installed (Windows), as
`tools/read-crash-dump.ps1` and caspar-log's `read-crash-dump` did: `.ecxr`
and `kn 30`, a real stack walk. Elsewhere `symbolicate` reads the dump itself:
the faulting instruction, then the faulting thread's stack scanned for return
addresses into the client. A scan can include an older call that left its
address on the stack, so read it with that in mind. A dump the client wrote
for a panic has no exception in it; the log of that day has the panic with
its frames.

## Checked by

- `.github/workflows/symbols.yml`: on Windows, macOS and Linux, builds
  caspar-log's `crash-report` example as a release is built, keeps its symbols
  apart and strips it as a release does, lets it log a caught panic, and
  checks that `symbolicate` names the function and line.
- Unit tests in `xtask` (the log format, the tools' output, the minidump
  reader, object headers) and `caspar-log` (`frames`).
