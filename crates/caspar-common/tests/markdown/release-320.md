## What's new since build 316

### Live Panel Picture And Delay

- **The Live panel shows a picture with a 2.5 server.** The server sent datagrams that split the stream's packets in two, and the Live panel's player never got in step, so it stayed black (upstream #316). The client now asks for whole-packet datagrams. Measured: nothing before, 25 frames a second after.
- **Less delay.** The player's network cache is 300 ms instead of 1000, so the Live picture is about half a second behind the server's output instead of 1.2 s, at the full frame rate. Changed only where the setting was still the old default; Settings > Control > Live Stream > Network cache.
- **VLC stays.** Replacing the Live panel's player with Qt Multimedia (upstream pull request #326) was measured side by side and not taken: it ran 1.4 to 1.7 s behind the server with no way to shorten it in this Qt, and took 7 to 8 seconds to pick up a stream that was already running, against about 1 s.

### Upstream Fixes, Live Stream Format, Exit Crash

- **The Live stream plays everywhere.** The server was sending H.264 in 4:4:4, which many players cannot decode (upstream #333), and its stream headers only once, at the start - a viewer that started late or lost those packets showed nothing (#316). The stream is now plain 4:2:0 with its headers repeated and a key frame every second, so it plays in any decoder and a late start shows a picture within a second. Checked by decoding the stream from a 2.5 server; the CPU cost is unchanged.
- **No crash on exit with OSC Web Socket off.** With "Enable OSC Control through Web Socket" switched off, the client crashed every time it closed (upstream #334).
- **Upstream's fixes since the fork.** The GPI code moved off parts of Boost that newer Boost versions removed, so the client still builds when a build machine moves to Boost 1.90. The build now checks its downloads with SHA-256, builds on Ubuntu 24.04 as well as 22.04, and builds for macOS on a runner that exists.

### Live Panel CPU

- **The Live panel costs the server about half the CPU.** Measured against a 2.5 server on a 1080p25 channel: the cost was the scaler, not the encoder. The stream now uses a cheap scaler and at most 25 frames a second - about 3% of a 12-core machine instead of 6% for the panel. On a 50p channel the frame cap halves the work again.
- **The Live window is lighter too.** It sent the full 1080p picture (about 13% of the machine and 6.5 Mbit/s); it is now 1280 wide with the channel's shape kept (about 8% and 3.6 Mbit/s).
- **The old settings are still there.** Settings > Control > Live Stream > Try: has "Original (up to build 317)" for a server that will not take the new default, and "Lowest server CPU" at 12.5 frames a second. Custom parameters are untouched.
- **Presets that did not deliver are corrected.** "Video only, small packets" is gone: on a 2.5 server that stream never arrived. The mpeg2video preset now says it was hardly cheaper than x264.
- **A fix in the client.** Two of the Live player's start-up options (log level, network caching) were read from memory that had already been freed.

### Watch Folders

- **A group that fills itself from a media folder.** Select a group, and in the Inspector tick Watch Folder: choose the server and a folder inside its media (INCOMING, say), and the channel and layer for new items. Every new clip, still or audio file that appears there becomes an item at the end of the group.
- **Works with any server.** It reads the server's own media list, so a server on another machine works the same as one on this one. Watched servers are asked every 15 seconds (Settings > Rundown > Watch folders check every); a Library refresh counts too.
- **Nothing surprises the operator.** Additions go to the end of the group, never move the selection and are not undo steps. An item you delete is not put back. A file that disappears leaves its item where it is, marked missing. A locked rundown is left alone.
- **Already there.** "Also add the files already there" decides whether the folder's current files are added when the watch starts; off, only files that arrive from then on.

## Installing

Build 320 of the client, 2.3.1.

**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.

`casparcg-client-v2.3.1-320-symbols.zip` is this build's debug symbols, for reading a crash dump (tools\read-crash-dump.ps1). Not needed on a venue machine.