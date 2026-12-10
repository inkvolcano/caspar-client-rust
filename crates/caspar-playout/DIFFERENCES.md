# caspar-playout: differences from the original

## Deliberate differences

- A channel below 1 is treated like a channel past the end of the device's
  channel list: nothing is scheduled. The original would index before the
  start of the list (`channelFormats[channel - 1]`).
- `NdiInputRules::command` and `quoted` are duplicated in
  `media::ndi_input` until the common rules port owns them; same output
  (checked against the oracle).

## Original behaviour kept on purpose

Each of these is odd but something may rely on it, so it is kept and tested:

- The HTML item stops the layer for Clear, Clear Video Layer and Clear
  Channel; its own clear methods are unreachable from `executeCommand`.
- The solid colour and fade-to-black items schedule Load like Play (the
  explicit Load branch is unreachable) and play on Next whether or not
  trigger-on-next is set.
- The still, solid colour and fade-to-black items resume from pause with
  PLAY, the others with RESUME.
- The scheduler's frame rate parameter is an `int`, so 29.97 is sent as 29.
- In the template data XML, a key containing `#VALUE` gets the value
  substituted into it (two `QString::replace` calls in a row).
- The template data JSON has every quote escaped again for AMCP, including
  the ones JSON already escaped (`\"` becomes `\\"`).
- An embedded blend mode index out of range sends no BLEND at all, not
  Normal.
- A primary device that is also marked as a shadow receives every command
  twice.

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
  pointer for each shadow. The port sends nothing to the shadows.
- **Grid, Stop/Clear, item's server unknown.** `RundownGridWidget::executeClearVideolayer`
  clears through the item's server's null `CasparDevice` pointer inside the shadow
  loop. The port sends nothing.
- **Channel below 1.** The widgets index `channelFormats[channel - 1]`; the
  port schedules nothing.

Kept on purpose, though odd (each commented where it is implemented):

- Clip and Crop send shadow servers the item's *duration* where the item's own
  server gets the transition duration.
- Grid's clear goes to the item's own server once more for every connected
  shadow, and never to the shadows.
- Commit's preview sends each shadow the item's server's preview channel.
- GPI, OSC, HTTP, shell and playout-command items schedule with no frame rate,
  so with the `DelayType` setting on frames they fire at once.
- The scheduler's frame rate is an `int`: 29.97 is used as 29.

Left to the caller as UI: the row's activity animation after each action.
