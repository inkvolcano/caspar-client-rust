# Tests against a real CasparCG server

`caspar-real-server` is a test-only crate. Its tests play the client's own
engine against **CasparCG Server 2.3 LTS, 2.4.3 and 2.5.0** (one CI job each;
see [Server versions](#server-versions)) and the **media scanner 1.3.4**, and check
what the *server* then does: `INFO`, `MIXER ... OPACITY`, `THUMBNAIL
RETRIEVE`, its OSC reports, and an HTML template that reports back what it
was given. The command text itself is held to the C++ client elsewhere (the
oracles, `caspar-e2e`); these tests are about the server agreeing.

| Test | What runs | What is checked on the server |
|---|---|---|
| `library` | `LibraryManager` + `DeviceManager` + `ThumbnailWorker` on a fresh database | the stored media, templates and thumbnails equal `CLS`, `TLS`, `THUMBNAIL LIST` / `RETRIEVE`; the thumbnails are the scanner's 256x144 PNGs under the right names |
| `rundown` | `fixtures/show.xml` played item by item with `caspar_onair::OnAir` | movie (`ffmpeg`, `AMB`), still (`image`), template (`html`; the template reports `update` with the item's data, then `play`), opacity (`MIXER 1-20 OPACITY` is 0.5), channel route (`route` of channel 1 on channel 2), clear (channel 1 empty, channel 2 untouched); OSC `producer`/`file/name`/`route/channel` |
| `layer_reuse` | the same chain twice in a row; the chain started while the same clip is 3 s into its run on layer 10 | both times the still waits for the new run's own end (3.5-5.5 s): reports from the earlier run of the same file do not cut the new one short |
| `versions` | the client connects; then a file recorder started with the client's own `ADD ... FILE` | the `VERSION` reply is what the database stores for the server; the channel's audio levels and the recorder's `file/path` (equal to the output name, case ignored, as `RundownFileRecorderWidget` needs), `file/fps` above 0 and `file/frame` arrive on the client's OSC filter paths (`Osc::AUDIOCHANNEL_FILTER`, `FILERECORDER_*`) |
| `restart` | `Clip`/`Chain` playing when the server is killed (`kill -9`) and started again from `$CASPAR_WORK` (item 325) | the drop is seen at once; the client is back within 5 s of the server answering; nothing played while it was down, nor the chain's still (its clip's end never came), is on the restarted server; rows played again go to air |
| `osc_timers` | the group "Chain" (movie with AutoPlay, then a still) | the server's own OSC `file/time` reports reach the movie item through the client's OSC listener and its subscriptions; progress runs 0 to 4 s, and the still goes to air as the clip ends (3.5-5.5 s after the key press), with nothing sent after the chain |
| `transforms` | every embedded transform, each on a rundown of one item: 31 settings (none at all, each property alone, some at their edges, and a few together) on a still, a movie, a template, a web page, an image scroller and an audio clip; the volume; entrances of all six properties, alone and with a fill; all 42 entrance curves; all 29 blend modes; a keyer; and Extract Transforms' rows | the server refuses nothing; every `MIXER` query gives the item's value or the default, on a layer left full of odd values; the layers beside it and channel 2 are as they were; **a picture taken off the channel** (`ADD 1 IMAGE`) shows the item where `TransformData::outline` says, in the right colours; the sound is as loud as the volume says (OSC) |
| `transitions` | one item after another on a layer, with channel 1 recorded frame by frame: CUT, MIX, PUSH, SLIDE and WIPE in both directions into a still, a clip, a colour, a web page and Fade to Black; MIX with all 42 curves; hand-overs between items with different embedded transforms, played and loaded first; an AutoPlay chain of two clips; mixer rows before and after an item | every frame shows what the transition should show at that moment; until the new item is there every frame shows the old one with its own transforms, and then the new one with its own; the next item starts clean; a mixer row works on what is on air |

The tests are `#[ignore]`d, so `cargo test --workspace` skips them. They run
in `.github/workflows/real-server.yml` on pull requests and pushes to `main`
that touch the crates they run through (each run installs the server), and
nightly for everything.

## Running them yourself (Ubuntu 24.04)

```sh
export CASPAR_SERVER_VERSION=2.4    # or 2.3, 2.5
sudo tests/real_server/server/install.sh /opt/caspar-scanner "$CASPAR_SERVER_VERSION"
tests/real_server/server/start.sh /tmp/caspar /opt/caspar-scanner/scanner
export CASPAR_WORK=/tmp/caspar
cargo test -p caspar-real-server --no-fail-fast -- --ignored --test-threads=1
tests/real_server/server/stop.sh /tmp/caspar
```

All three versions install side by side (`casparcg`, `casparcg-server-2.4`,
`casparcg-server-2.5`); `start.sh` starts the one `CASPAR_SERVER_VERSION`
names, and the tests read the same variable.

- `install.sh` downloads the server, CEF and scanner from the CasparCG
  projects' GitHub releases, checks their SHA-256 and installs them (with
  `xvfb` and `ffmpeg`).
- `start.sh` makes the media (`media.sh`: `AMB`, a 4 s 720p50 clip with
  sound, `CARD`, a red still, and `CORNERS`, `QUARTERS` and `TALL` for
  `transforms`), copies `casparcg.config` and the `REPORT`
  template, starts Xvfb when there is no `DISPLAY` (the server's mixer needs
  OpenGL; Mesa's software renderer is enough), the scanner and the server,
  and waits until `CLS` lists the clip. Logs are in the work folder.
- `--test-threads=1`: the tests share the one server, the OSC monitor port
  6250 and the template's report port 5299.

The server has two 720p50 channels with no consumers (no window, no sound
card), AMCP on 5250 and the scanner on 8000. It sends OSC to every AMCP
client on 6250, the client's default monitor port, so no OSC setup is needed
on either side - as at a venue.

## Server versions

| Version | Package | HTML | Clips | VERSION says |
|---|---|---|---|---|
| 2.3 LTS | Ubuntu 24.04's `casparcg-server` 2.3.3+dfsg (the 2.3 GitHub releases have no Linux package) | no (built without CEF) | **no**: every clip fails to open | `2.3.2 N/A Dev` |
| 2.4.3 | `casparcg-server-2.4` from the v2.4.3-stable release, CEF 117 | yes | yes | `2.4.3 N/A Stable` |
| 2.5.0 | `casparcg-server-2.5` from the v2.5.0-stable release, CEF 142 | yes | yes | `2.5.0 N/A Stable` |

Ubuntu's 2.3.3 is built against FFmpeg 6 but still sets the decoder option
`refcounted_frames`, which FFmpeg 5 removed (`av_producer.cpp:105`;
Debian's `0002-ffmpeg-5.0` patch misses it), so `PLAY` answers `202` and
the layer then sits on a cut transition at frame 0, `file/time` 0 of 4, for
ever. The tests that need a clip to run (`layer_reuse`, `osc_timers`, the
movie in `rundown`) say so and skip on it (`common::plays_clips`); the
template is skipped where there is no HTML producer (`common::has_html`).
Everything else runs on all three.

Decided (nick, 2026-12-10): this stays. The 2.3 job keeps skipping the clip
and template tests; CI does not build a patched 2.3.3 server from source.

### What the client sees differently

Recorded from the same show on all three (`PLAY 1-10 AMB`, `PLAY 1-30
CARD`, `PLAY 2-10 route://1`, `MIXER 1-20 OPACITY 0.5`), with the AMCP
replies and the OSC paths compared:

| What | 2.3.3 | 2.4.3 | 2.5.0 | The client |
|---|---|---|---|---|
| `CLS`, `TLS`, `THUMBNAIL LIST`/`RETRIEVE`, `CINF` | same | same | same | the scanner answers these, the same 1.3.4 for all |
| `VERSION`, `INFO`, `INFO PATHS`, `MIXER` queries, errors (`400 ERROR`, `404 LOAD FAILED`, `501 FLS FAILED`) | same text | same | same | stored and shown as given |
| OSC `.../foreground/file/name` | `AMB.mp4` | `AMB` | `AMB` | compares without the extension and case (`names_file`, as `RundownMovieWidget`), so both match the item |
| OSC/`INFO` `.../foreground/producer` for a clip played with a cut | `transition` (with `transition/type` `cut`, `frame` 0/0) | `ffmpeg` | `ffmpeg` | not used |
| OSC/`INFO` `.../route/channel` for a route | not sent | `1` | `1` | not used |
| `INFO <channel>` `<format>` | not sent | sent | sent | not used (`INFO` channel list is the same) |
| OSC `/channel/N/mixer/audio/volume` | always | always | only while the channel has (or once had) a consumer | Audio Levels/meters stay empty on a 2.5 channel with no output; at a venue every channel has one |
| `INFO <channel>` `<mixer><audio>` block | sent | sent | not sent | not used |
| File recorder OSC (`output/port/<crc>/file/path` = the output name, `file/fps`, `file/frame` as `h`) | same | same | same | the paths match the client's `FILERECORDER_*` filters and carry what the C++ `RundownFileRecorderWidget` needs; the Rust client does not read recorder OSC yet, so that part is not tested against it |

No reply the client parses changed between the versions, so no client change
was needed. The C++ client reads the same replies with the same rules (the
Rust ones are ports: `names_file`, the `Osc::*_FILTER` constants, the
`VERSION` stored verbatim), so it copes the same way, including the empty
meters on a 2.5 channel without a consumer. It was not run against these
servers here.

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
- Embedded transforms (`transforms`): an item with a rotation or an anchor and
  no fill stood three quarters off the screen, because the server puts the
  anchor point at the fill's position; an entrance's From was never sent; five
  entrance curves and ten blend modes went out under names the server does not
  know. All fixed in both clients (C++ known issues 113 to 117).
- Hand-overs (`transitions`): an item's transforms stayed on the layer for the
  next one and moved the picture on air before the new one was there. Fixed in
  both clients (C++ known issue 118). The settings and the `PLAY` are commands
  of their own, and sent at any moment about one hand-over in fifty shows one
  frame drawn between them. The clients send them right after the server's OSC
  report, which it sends just before it draws the next frame: none in 297
  hand-overs a server (`many_hand_overs_show_no_mixed_frame`). `BEGIN` ...
  `COMMIT` is no help: 2.4 and 2.5.0 drop 5 to 10 % of short batches while
  answering 202 to every command (`common/executor.h`, fixed in 2.5.1).
- What the server does with transitions: a CUT waits for as many frames as it
  is given; 2.4 wipes the other way round from its slide, and 2.5.0 does not
  draw a WIPE (CasparCG/server issue 1847); during a transition both pictures
  are one layer with one set of mixer settings; a web page is empty until the
  browser has loaded it, half a second or so; a Fade to Black with SLIDE or
  WIPE goes black only at its end.
- What the server itself does not do: 2.5.0 weighs blue as green when it
  takes colour out (`shader.cpp` passes the green share twice), so a blue
  picture with Saturation 0 is far lighter on 2.5.0 than on 2.4.3;
  `Soft_Light` draws as Normal (its line in
  `shader.frag` is commented out, 2.4 and 2.5); `MIXER MIPMAP` is gone since
  2.2, so an embedded Fill with Mipmap set from an old file gets one harmless
  `400`; an image scroller is drawn as a row of tiles, so a crop, a
  perspective or (in 2.4) a rotation takes hold of each tile and the picture
  comes apart. `TRANSFORM_PICTURES=<folder>` saves the pictures that failed.
