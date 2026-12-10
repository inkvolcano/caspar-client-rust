# InspectorOutputWidget

Source: `src/Widgets/Inspector/InspectorOutputWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 395x317

## Layout tree

- `QWidget` **InspectorOutputWidget**: geom 0,0 395x317, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelDelayField**: r4c0, text "Delay", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelChannelField**: r2c0, text "Channel", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelVideolayerField**: r3c0, text "Video layer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxVideolayer**: r3c1, policy Expanding/Fixed, enabled False, maximum 99999
    - `QCheckBox` **checkBoxAllowRemoteTriggering**: r7c1, enabled False, text "Allow Remote Triggering"
    - `QLabel` **labelDeviceName**: r0c0, text "Server", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDevice**: r0c1
      - `QComboBox` **comboBoxDevice**: policy Expanding/Fixed
    - `QLabel` **labelDurationField**: r5c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDuration**: r5c1
      - `QSpinBox` **spinBoxDuration**: policy Expanding/Fixed, enabled False, minimum 0, maximum 999999999
      - `QPushButton` **buttonDurationUnit**: max 30x∞, text "ms", focusPolicy NoFocus, flat True
    - `QHBoxLayout` **horizontalLayoutDelay**: r4c1
      - `QSpinBox` **spinBoxDelay**: policy Expanding/Fixed, enabled False, minimum 0, maximum 999999999
      - `QPushButton` **buttonDelayUnit**: max 30x∞, text "ms", focusPolicy NoFocus, flat True
    - `QLineEdit` **lineEditRemoteTriggerId**: r8c1, enabled False
    - `QLabel` **labelTarget**: r1c0, text "Target", alignment AlignRight|AlignTrailing|AlignVCenter
    - `TargetComboBaseWidget` **comboBoxTarget**: r1c1, policy Expanding/Fixed, enabled False, editable True
    - `QSpinBox` **spinBoxChannel**: r2c1, policy Expanding/Fixed, enabled False, minimum 1
    - `QCheckBox` **checkBoxAllowGpi**: r6c1, enabled False, text "Allow GPI"
    - `QLabel` **labelRemoteTriggerIdField**: r8c0, text "⇥", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerBankField**: r9c0, text "Bank", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerBank**: r9c1

## Tab order (explicit)

1. `comboBoxDevice`
2. `comboBoxTarget`
3. `spinBoxChannel`
4. `spinBoxVideolayer`
5. `spinBoxDelay`
6. `spinBoxDuration`
7. `checkBoxAllowGpi`
8. `checkBoxAllowRemoteTriggering`
9. `lineEditRemoteTriggerId`

## Tooltips

| Widget | Tooltip |
|---|---|
| `lineEditRemoteTriggerId` | OSC path: /control/UID/play (send integer 1 to trigger). Commands: play, playnow, stop, load, pause, next, update, invoke, preview, clear |
| `labelRemoteTriggerIdField` | UID |

## Overrides in code (`InspectorOutputWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxChannel.valueChanged(int) -> InspectorOutputWidget.channelChanged(int)
- spinBoxVideolayer.valueChanged(int) -> InspectorOutputWidget.videolayerChanged(int)
- spinBoxDelay.valueChanged(int) -> InspectorOutputWidget.delayChanged(int)
- checkBoxAllowGpi.stateChanged(int) -> InspectorOutputWidget.allowGpiChanged(int)
- comboBoxDevice.currentTextChanged(QString) -> InspectorOutputWidget.deviceNameChanged(QString)
- comboBoxTarget.editTextChanged(QString) -> InspectorOutputWidget.targetChanged(QString)
- checkBoxAllowRemoteTriggering.stateChanged(int) -> InspectorOutputWidget.allowRemoteTriggeringChanged(int)
- lineEditRemoteTriggerId.textEdited(QString) -> InspectorOutputWidget.remoteTriggerIdChanged(QString)
- spinBoxDuration.valueChanged(int) -> InspectorOutputWidget.durationChanged(int)
