## What's new since build 285

### Edit The Server Config

- **Edit a server's casparcg.config in the client.** A server's Ôëí menu in Server
  Status has **Edit Server Config...**. Every setting the server reads is there,
  with a list to choose from wherever the server only takes certain values: video
  modes, keyers, colour spaces, log levels and so on.
- On the left: the settings pages (General, Folders and logging, Media scanner,
  OSC, HTML templates, FFmpeg, NDI, System audio, Flash), then the AMCP ports, OSC
  clients, the channels with their outputs and producers, custom video modes and
  Flash template hosts. **Add**, **Remove**, **Up** and **Down** work on them.
  Moving a channel renumbers the ones after it.
- Every output type: Screen, DeckLink (keyer, latency, pixel format, colour space,
  subregion, HDR metadata, VANC, ports in sync), NDI, System audio, FFmpeg,
  Art-Net with its fixtures, Bluefish.
- **Settings of server version** chooses which settings are shown: 2.4, 2.5 or
  2.6/master. It starts on the version the server reports. A setting a server
  does not read is shown only when the file already has it, and is marked.
- **Problems** lists what the server would make of the file before you save:
  - what would stop it from starting (an unknown video mode, a producer without
    a layer, two AMCP ports on one number, Art-Net fixtures past DMX channel 512);
  - which outputs it would skip (a second NDI output on one channel, NDI on a
    16-bit channel, an Art-Net output without fixtures);
  - what it would ignore.
- The video mode list holds the 41 modes the server really has. The example in
  the shipped casparcg.config names dci1080p and dci2160p modes that do not
  exist; the editor lists the real 4kDCIp ones and says so when a file uses the
  wrong ones.
- **Nothing it does not know is lost:** unknown elements, comments (including the
  reference block at the end of the shipped config) and newer settings stay
  where they were. **File as it will be saved** shows the exact text.
- **A setting on Default is left out of the file, never written empty.** The
  server reads an empty setting as empty rather than as its default, and for
  some settings that stops it.
- **Every save writes a dated backup** beside the file first
  (`casparcg.config.2026-10-20.bak`; a second one the same day adds the time).
  **Save and Restart Server** saves, then restarts the server and its scanner,
  which read the config only when they start.
- A server folder with no casparcg.config gets a working one to start from: one
  channel on screen, AMCP on 5250.

### Download A CasparCG Server Build

- **Download a CasparCG Server build from the client.** A server's Ôëí menu in
  Server Status has **Download Server Build...**. It lists the stable releases,
  the pre-releases (tick *Show pre-releases*) and the newest five nightly builds
  of every branch (master, v2.5.x, v2.4.x). Choose one to read its release notes.
- **Every build goes into a new folder of its own**, beside the current one:
  `CasparCG Server 2.5.1`, `CasparCG Server master 2026-10-15 fe19ac0`. Nothing
  is replaced, so the running server is untouched and going back is a matter of
  pointing the server at the old folder again.
- **Checked before it is unpacked.** A release is checked against the SHA-256
  GitHub publishes for it. Nightlies have no published checksum, so they are
  checked for their full size and for being a zip. A download that fails a check
  is thrown away.
- **Keep this server's casparcg.config** (ticked when there is one): a dated
  backup, `casparcg.config.2026-10-20.bak`, is written beside the original
  first, then the config is copied into the new folder. The new build's own
  config is kept there as `casparcg.config.shipped`, to look up new options.
- Relative media, template, data and font paths in the carried config are
  pointed at the old folder, where their files are, and the window lists each
  one it changed. Absolute paths and everything else stay exactly as written.
- **Point the server at the new folder** (ticked by default) changes the server
  folder in Settings. If the old server is still running, the client then asks
  whether to stop it and its scanner and start the new ones. Nothing is stopped
  without that answer.
- The download runs while you keep working, and can be stopped by closing the
  window. Windows only.
- A server folder changed in Settings is now followed by the server menu without
  restarting the client.

### What's New In The Update Window

- **The update window says what is new.** Choose a newer build and the text
  under the list starts with **What's new**: every change since the build you are
  running, newest build first, so an operator a few builds behind sees all of it
  before installing.
- It is written when a build is published, from the changelog entries added
  since the previous published build. Builds published before this one have no
  What's new, and show their install notes as before.
- Rolling back to an older build shows that build's notes, not a What's new.
- The notes are shown formatted, with headings and lists, instead of as raw text.

## Installing

Build 288 of the client, 2.3.1.

**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.