# Tests against a real CasparCG server

`caspar-real-server` is a test-only crate. Its tests play the client's own
engine against the official **CasparCG Server 2.4.3** (Ubuntu 24.04 package,
with its CEF for HTML templates) and the **media scanner 1.3.4**, and check
what the *server* then does: `INFO`, `MIXER ... OPACITY`, `THUMBNAIL
RETRIEVE`, its OSC reports, and an HTML template that reports back what it
was given. The command text itself is held to the C++ client elsewhere (the
oracles, `caspar-e2e`); these tests are about the server agreeing.

| Test | What runs | What is checked on the server |
|---|---|---|
| `library` | `LibraryManager` + `DeviceManager` + `ThumbnailWorker` on a fresh database | the stored media, templates and thumbnails equal `CLS`, `TLS`, `THUMBNAIL LIST` / `RETRIEVE`; the thumbnails are the scanner's 256x144 PNGs under the right names |
| `rundown` | `fixtures/show.xml` played item by item with `caspar_onair::OnAir` | movie (`ffmpeg`, `AMB`), still (`image`), template (`html`; the template reports `update` with the item's data, then `play`), opacity (`MIXER 1-20 OPACITY` is 0.5), channel route (`route` of channel 1 on channel 2), clear (channel 1 empty, channel 2 untouched); OSC `producer`/`file/name`/`route/channel` |
| `layer_reuse` | the same chain twice in a row; the chain started while the same clip is 3 s into its run on layer 10 | both times the still waits for the new run's own end (3.5-5.5 s): reports from the earlier run of the same file do not cut the new one short |
| `restart` | `Clip`/`Chain` playing when the server is killed (`kill -9`) and started again from `$CASPAR_WORK` (item 325) | the drop is seen at once; the client is back within 5 s of the server answering; nothing played while it was down, nor the chain's still (its clip's end never came), is on the restarted server; rows played again go to air |
| `osc_timers` | the group "Chain" (movie with AutoPlay, then a still) | the server's own OSC `file/time` reports reach the movie item through the client's OSC listener and its subscriptions; progress runs 0 to 4 s, and the still goes to air as the clip ends (3.5-5.5 s after the key press), with nothing sent after the chain |

The tests are `#[ignore]`d, so `cargo test --workspace` skips them. They run
in `.github/workflows/real-server.yml` on pull requests and pushes to `main`
that touch the crates they run through (each run installs the server), and
nightly for everything.

## Running them yourself (Ubuntu 24.04)

```sh
sudo tests/real_server/server/install.sh /opt/caspar-scanner
tests/real_server/server/start.sh /tmp/caspar /opt/caspar-scanner/scanner
cargo test -p caspar-real-server -- --ignored --test-threads=1
tests/real_server/server/stop.sh /tmp/caspar
```

- `install.sh` downloads the server, CEF and scanner from the CasparCG
  projects' GitHub releases, checks their SHA-256 and installs them (with
  `xvfb` and `ffmpeg`).
- `start.sh` makes the media (`media.sh`: `AMB`, a 4 s 720p50 clip with
  sound, and `CARD`, a red still), copies `casparcg.config` and the `REPORT`
  template, starts Xvfb when there is no `DISPLAY` (the server's mixer needs
  OpenGL; Mesa's software renderer is enough), the scanner and the server,
  and waits until `CLS` lists the clip. Logs are in the work folder.
- `--test-threads=1`: the tests share the one server, the OSC monitor port
  6250 and the template's report port 5299.

The server has two 720p50 channels with no consumers (no window, no sound
card), AMCP on 5250 and the scanner on 8000. It sends OSC to every AMCP
client on 6250, the client's default monitor port, so no OSC setup is needed
on either side - as at a venue.

## What these tests found

- A still only holds an AutoPlay chain when it has a duration; with none it
  is played at once with the group, as in `RundownTreeWidget`. The fixture's
  Chain card has 2000 ms for that reason.
- One early run handed over 1.8 s after the key press instead of about
  4.4 s. It has not come back in any run since, including `layer_reuse`,
  which plays the same file on the same layer back to back; the movie item
  only takes reports carrying its own file name (`MovieOsc::receive`, as
  `RundownMovieWidget::nameSubscriptionReceived`).
- With the default `OscRefreshRate` (200 ms batches) the hand-over from a
  4 s clip comes about 4.4 s after the key press: the movie hands over on
  the report that says nothing is left, not before.
