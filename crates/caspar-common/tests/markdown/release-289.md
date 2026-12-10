## What's new since build 288

### Startup Crash Fixed

- **Fixed: the client could close at startup**, right after its window appeared,
  on some machines (Windows reports 0xC0000005 in Qt6Core.dll). Builds 281 to 288
  handed the Inspector undo a panel that was not made yet. Whether that crashed
  depended on what was left in the computer's memory, which is why one machine
  started fine and another never did, with or without its settings.

## Installing

Build 289 of the client, 2.3.1.

**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.

`casparcg-client-v2.3.1-289-symbols.zip` is this build's debug symbols, for reading a crash dump (tools\read-crash-dump.ps1). Not needed on a venue machine.

_Built 2026-11-15 and published later: the network was down when it was built._