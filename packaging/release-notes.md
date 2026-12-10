**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`casparcg-client-<tag>-symbols.zip` (the Windows build's .pdb) and the `-symbols.tar.xz` files (the macOS and Linux builds' debug info) are for reading a crash report from a venue with `cargo xtask symbolicate`. They are not clients and the updater never picks them.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.

`ffmpeg-<version>-source.tar.xz` is the source of the FFmpeg programs (`ffmpeg`, `ffprobe`) that every package ships for previews and live video. They are GPL and built from this tarball alone; `FFMPEG-NOTICE.txt` in each package says how. Not needed to install anything.
