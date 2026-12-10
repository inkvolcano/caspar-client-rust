# caspar-playout: differences from the original

## Deliberate differences

- A channel below 1 is treated like a channel past the end of the device's
  channel list: nothing is scheduled. The original would index before the
  start of the list (`channelFormats[channel - 1]`). <!-- difference: playout/channel-below-1-treated-like-channel -->
- `NdiInputRules::command` and `quoted` are duplicated in
  `media::ndi_input`. The common rules port has them now
  (`caspar_common::ndi_input_rules`); this copy has not switched to it yet.
  Same output (checked against the oracle). <!-- difference: playout/ndiinputrules-command-quoted-duplicated-media-ndi -->

- Route Video Layer, Play after Load: every server is sent
  `PLAY <channel>-<layer>`. The original sends the shadow servers
  `PLAY <layer>-<layer>` (C++ known issue 65, on air: a backup never plays
  the route). Found by the playout-window harness (`playout_window_pvw`;
  `oracle/playout_window/expected.py` lists the shadow lines that differ). <!-- difference: playout/route-videolayer-shadow-play-after-load -->
- A Play after a Load takes what was loaded only on the channel the Load
  went to. After a Load on the preview channel (Shift+F3, the PVW redirect)
  a Play on the item's own channel sends the full `PLAY` with the media; the
  original keeps a bare loaded flag and sends a bare `PLAY` to an empty
  program layer (C++ known issue 67). <!-- difference: playout/play-after-load-on-another-channel-sends-full-play -->

## Original behaviour kept on purpose

Each of these is odd but something may rely on it, so it is kept and tested:

- The HTML item stops the layer for Clear, Clear Video Layer and Clear
  Channel; its own clear methods are unreachable from `executeCommand`. <!-- difference: playout/html-item-stops-layer-clear-clear -->
- The solid colour and fade-to-black items schedule Load like Play (the
  explicit Load branch is unreachable) and play on Next whether or not
  trigger-on-next is set. <!-- difference: playout/solid-colour-fade-black-items-schedule -->
- The still, solid colour and fade-to-black items resume from pause with
  PLAY, the others with RESUME. <!-- difference: playout/still-solid-colour-fade-black-items -->
- The scheduler's frame rate parameter is an `int`, so 29.97 is sent as 29. <!-- difference: playout/scheduler-s-frame-rate-parameter-int -->
- In the template data XML, a key containing `#VALUE` gets the value
  substituted into it (two `QString::replace` calls in a row). <!-- difference: playout/template-data-xml-key-containing-value -->
- The template data JSON has every quote escaped again for AMCP, including
  the ones JSON already escaped (`\"` becomes `\\"`). <!-- difference: playout/template-data-json-has-every-quote -->
- An embedded blend mode index out of range sends no BLEND at all, not
  Normal. <!-- difference: playout/embedded-blend-mode-index-out-range -->
- A primary device that is also marked as a shadow receives every command
  twice. <!-- difference: playout/primary-device-also-marked-shadow-receives -->

## Not in this crate

Only what the items send and which timers they start is ported here. The
timers themselves, the auto-loop countdown and the sending to the item's
server and the shadows are `caspar-onair`. `clearDelayedCommands()` of every
item is in `src/clear_delayed.rs`; the bodies differ per widget and each is
kept as it is. The
widgets' OSC-driven parts (end-of-clip autoplay, time display, frozen
detection) and all drawing stay with the rundown view and core ports.

## control

Mixer and control items (`src/control/`, item 14).

Nothing on the wire differs. Where the original crashes, the port does nothing:

- **Commit, Preview, item's server unknown.** `RundownCommitWidget::executePlayPreview`
  reads the item's server's preview channel through a null `DeviceModel`
  pointer for each shadow. The port sends nothing to the shadows. <!-- difference: playout/commit-preview-item-s-server-unknown -->
- **Grid, Stop/Clear, item's server unknown.** `RundownGridWidget::executeClearVideolayer`
  clears through the item's server's null `CasparDevice` pointer inside the shadow
  loop. The port sends nothing. <!-- difference: playout/grid-stop-clear-item-s-server -->
- **Channel below 1.** The widgets index `channelFormats[channel - 1]`; the
  port schedules nothing. <!-- difference: playout/channel-below-1 -->

Kept on purpose, though odd (each commented where it is implemented):

- Clip and Crop send shadow servers the item's *duration* where the item's own
  server gets the transition duration. <!-- difference: playout/clip-crop-send-shadow-servers-item -->
- Grid's clear goes to the item's own server once more for every connected
  shadow, and never to the shadows. <!-- difference: playout/grid-s-clear-goes-item-s -->
- Commit's preview sends each shadow the item's server's preview channel. <!-- difference: playout/commit-s-preview-sends-each-shadow -->
- GPI, OSC, HTTP, shell and playout-command items schedule with no frame rate,
  so with the `DelayType` setting on frames they fire at once. <!-- difference: playout/gpi-osc-http-shell-playout-command -->
- The scheduler's frame rate is an `int`: 29.97 is used as 29. <!-- difference: playout/scheduler-s-frame-rate-int-29 -->

Left to the caller as UI: the row's activity animation after each action.
