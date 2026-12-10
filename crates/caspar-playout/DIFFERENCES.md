# caspar-playout: deliberate differences

## Control items (`src/control/`, item 14)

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
