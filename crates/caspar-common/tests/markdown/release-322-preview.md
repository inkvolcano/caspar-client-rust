## What's new

Since build 321.

### The Rust Client

The client has been rewritten in Rust. It is the same client: the same panels, rundowns, item types, settings and keyboard habits, and it sends servers the same commands, character for character. It reads and writes the same database and rundown files, so a machine can move to the new client and back again without converting anything.

#### What stays the same
- Rundowns, presets and exports saved by either client open in the other
- The database (devices, settings, layouts, library) is used as it is; nothing is converted
- Every AMCP command, OSC message and HTTP request is the same text
- Odd behaviour that a show may depend on is kept, for example a still item never sends AUTO on Load
- Build numbers carry on from the previous client: the first Rust build is build 322, so Check for Updates offers it to a machine on build 321 and can put that build back afterwards
- Check for Updates looks for new builds in both places they are published, so updates keep arriving if releases move; an update source the previous client stored is accepted without a warning

#### Going back
- The previous client opens everything this one saves, and both use the same database without converting it. On Windows, Help > Check for Updates > Put Back Previous Build returns to the build this one replaced; on macOS drag the previous app back into Applications. The steps are in `docs/user/migrating.md`, under *Going back to the C++ client*

#### Known gaps on the day
- Watch folders are not polled yet
- Stored data dropped on the Inspector's template table is not taken yet: double click it in the Library, or drop it on the template row in the rundown
- Install and Put Back are by hand on macOS and Linux
- On a new database, where no duration unit has been chosen yet, a row shows its Duration in frames but plays it in milliseconds (700 shows as 14s at 50 fps and is taken off after 0.7 s), as the previous client does. Choosing the unit once in Settings or the Inspector ends it. Whether to change this is still open (Q12 in `docs/decisions-for-nick.md`)
- Keypad Enter cannot be used as a hotkey, and HTTP items send no cookies and use Basic authentication only
- The list is kept up to date in `docs/user/migrating.md`, under *Known gaps in the first release*. A few choices about how this build behaves are still open; each is listed, with what the build does today, in `docs/decisions-for-nick.md`

#### Runs on macOS and Linux as well
- The client builds and runs on Windows, macOS and Linux from the same code
- The NDI panel and NDI inputs work on macOS and Linux too when the NDI Runtime is installed; the client looks for it in the same places and in `NDI_RUNTIME_DIR_V6`
- **CasparCG Template Push** now comes with every release, beside the client: `CasparCG Template Push.exe` in the Windows zip, `CasparCG Template Push.app` in the macOS disk image and `casparcg-template-push` in the Linux package

#### Windows
- Runs on Windows 10 and Windows 11, and on Windows 11 on ARM (the x64 build runs there under Windows' own emulation)
- HTML template previews use the Microsoft Edge WebView2 Runtime, which Windows 11 and an up-to-date Windows 10 already have. Without it the Preview panel says what to install, and everything else works as normal
#### Works with screen readers
- Narrator, VoiceOver and Orca can read the window: every button, field and list says what it is, including the icon buttons (the ≡ menus, Find previous/next, the lock buttons) and the rundown's rows (label, type, server, channel, layer, on air)
- Settings fields are read out with the label beside them
- **Ctrl+F6** moves the keyboard to the next panel (Ctrl+Shift+F6 to the previous one), bringing its tab to the front. F6 alone stays the Update hotkey
- The rundown is one Tab stop, as it was in the previous client: Tab passes it in one press and the arrow keys move through the items

#### Fixed on the way
These were faults in the previous client that the rewrite found and does not repeat:
- **A server stops answering after an error.** After a `400 ERROR` reply the client never processed another reply from that server until it was restarted. Every reply is now handled
- **Replies after a failed command.** After a one-line failure (such as `404`) the next reply was reported as that failure. Each reply is now reported as itself
- **Reconnecting.** A half-received reply from before a reconnect is no longer glued to the new connection's first reply, and Disconnect now cancels a reconnect that was about to happen
- **Servers that vanish or stop reading.** A server that was switched off or unplugged without closing the connection showed as connected for about fifteen minutes; it is now shown as disconnected within about 20 seconds and reconnected as soon as it is back. A server that stopped reading could leave the client unable to disconnect from it or ever connect again; Disconnect now works at once. A server that cannot be reached is tried again every five seconds instead of waiting up to two minutes per attempt, and a server name the network has stopped resolving no longer freezes the window
- **Unusual server replies.** A malformed line in a server's reply (for example a thumbnail row with no size) is skipped instead of crashing the client
- **Percent signs in names.** A clip, template or file named like `50%2.mov` is sent with its name as typed; it used to be mangled
- **Check Before Going Live.** An item labelled with a percent sign, such as `100% %1`, is now named correctly in the locked-channel warning
- **GPI boxes.** Unplugging a GPI box that had already connected no longer closes the client, and a serial error in the first half second after opening no longer stops the box from connecting until a restart
- **Database.** A GPI port whose action this version does not know is skipped and logged instead of closing the client at startup, and a server address containing a quote no longer empties the Library
- **Layout.** A spanning panel listed in two columns no longer stops the window from opening, and a span running into the main column is laid out as intended
- **Open Recent Rundown.** A rundown whose path contains the word "Clear" is listed again
- **Closing the split view.** After the split was closed from the second pane, the rundown that had been active there kept answering the playout keys together with the one now in front, until the next change of tab. Only the rundown in front answers now
- **Saving to a place that cannot be written.** When a rundown cannot be saved (the folder is gone, the share is read-only, the disk is full) the client now says so and the rundown keeps its file; it used to say nothing and rename the tab after a file that was never written
- **Recovery copies of rundowns with the same name.** Two unsaved rundowns, or two rundowns called the same in different folders, each get a recovery copy; they used to overwrite each other's, so only one came back after a crash
- **Damaged recovery copies.** A recovery copy that cannot be opened is kept and offered again at the next start instead of being deleted with the ones that opened
- **Updating from a folder with an accented or non-Latin name.** Check for Updates could not install a new build when the client, the download or the user profile was in a folder such as `C:\Users\Jürgen`, or in one with `%` or `'` in its name; the update script could not find it. These folders now work
- **Recovery copies of rundowns with very long names.** A rundown whose name was close to the longest a file name can be never got a recovery copy; it does now
- **A full disk during a save.** When the disk filled up during File > Save, the previous client marked the rundown as saved and left an empty or cut-off file in its place. The rundown now stays unsaved and the client says the file could not be written
- **A full disk during an auto-save.** An auto-save that ran out of disk space replaced the last good recovery copy with an empty file, so nothing could be recovered after a crash. The last good copy is now kept until a new one has been written in full
- **A damaged or locked database.** When the database file was damaged, or another program held it, the client closed at startup with only a line in the log. It now opens with its default settings, says "Unable to open database" and why on the status bar, and leaves the file as it was
- **Dropping several Library items above a row.** Items dragged together from the Library and let go on the upper half of a row landed in reverse order. They land in the order they were dragged now
- **Dragging a linked clone.** Moving a linked clone to another place by dragging it quietly unlinked it. It stays linked now
- **An error in one panel closes the client.** A fault in a panel used to close the whole client, stopping autoplay and every timer with it. Now only that panel stops: it shows the error with a Try Again button, the error goes in the client log, and playout, timers and server connections carry on. A fault in one item's timer stops only that item (it plays again when you press it), and the rest of the rundown keeps its timing
- **Sheet Cache Bypass from a web page.** A script on any web page open in the client machine's browser could switch the sheet cache to bypass, and the template push token could be guessed through the bypass address without limit. A web page now needs the token like any other machine, and five wrong tokens lock the address out for a while, as for template push. Typing the bypass address into the browser on the client machine still works without a token
- **AutoPlay late on 59.94 channels.** On a 59.94 or 29.97 channel the client read the server's frame rate as 60000 or 30000 frames a second, so an AutoPlay chain after a clip waited for the clip's very last report instead of going on two frames before its end. The frame rate is now read as the server sends it, 60000/1001
- **Passwords in HTTP item addresses.** An HTTP GET or POST item whose address holds a password (`http://user:password@host/`) showed the password in the HTTP Log panel and the client log. It is now shown as `***`; the request still sends it
- **AutoPlay cutting a clip short.** When a clip was played on a layer where the same clip had just been running, the server's last reports of that earlier run could reach the client after the new PLAY and be taken as the new run's: the chain went on to the next item at once, cutting the clip short. Reports that say the clip has played longer than it has been since its PLAY are now known to be the earlier run's and no longer move the chain

---

## Installing

**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`casparcg-client-<tag>-symbols.zip` (the Windows build's .pdb) and the `-symbols.tar.xz` files (the macOS and Linux builds' debug info) are for reading a crash report from a venue with `cargo xtask symbolicate`. They are not clients and the updater never picks them.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.
