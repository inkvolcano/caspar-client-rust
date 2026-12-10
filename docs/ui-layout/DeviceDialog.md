# DeviceDialog

Source: `src/Widgets/DeviceDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 472x370
- Minimum size: 472x370
- Maximum size: 472x370
- Window title: "New CasparCG Server"

## Layout tree

- `QDialog` **DeviceDialog**: geom 0,0 472x370, min 472x370, max 472x370, windowTitle "New CasparCG Server"
  - `QGridLayout` **gridLayout**
    - `QLabel` **labelDeviceIcon**: r0c0 span 2x1, pixmap :/Graphics/Images/ServerBig.png, scaledContents True, alignment AlignCenter
    - `QLabel` **labelDeviceName**: r0c1, text "Name", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditDeviceName**: r0c2 span 1x5
    - `QLabel` **labelAddress**: r1c1, text "Address", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditAddress**: r1c2, placeholderText "IP address / Hostname"
    - `QLabel` **labelPort**: r1c3, text "Port", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPort**: r1c4 span 1x2, policy Maximum/Fixed, focusPolicy ClickFocus, placeholderText "5250"
    - `QToolButton` **toolButtonTestConnection**: r1c6, focusPolicy NoFocus, shortcut "Alt+O"
    - `QLabel` **labelDescription**: r2c1, text "Description", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditDescription**: r2c2 span 1x5, placeholderText "Optional"
    - `QLabel` **labelUsername**: r3c1, text "Username", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditUsername**: r3c2 span 1x5, placeholderText "Optional"
    - `QLabel` **labelPassword**: r4c1, text "Password", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPassword**: r4c2 span 1x5, echoMode QLineEdit::Password, placeholderText "Optional"
    - `QLabel` **labelTemplatePath**: r5c1, text "Template path", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditTemplatePath**: r5c2 span 1x4, placeholderText "Optional - path to template files"
    - `QToolButton` **toolButtonBrowseTemplatePath**: r5c6, focusPolicy NoFocus, text "..."
    - `QLabel` **labelMediaPath**: r6c1, text "Media path", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditMediaPath**: r6c2 span 1x4, placeholderText "Optional - path to media files"
    - `QToolButton` **toolButtonBrowseMediaPath**: r6c6, focusPolicy NoFocus, text "..."
    - `QCheckBox` **checkBoxPreview**: r7c2 span 1x2, text "Preview on channel (requires restart)"
    - `QSpinBox` **spinBoxPreviewChannel**: r7c4 span 1x3, policy Expanding/Fixed, enabled False, minimum 1, value 2
    - `QCheckBox` **checkBoxLocked**: r8c2 span 1x2, text "Locked on channel"
    - `QSpinBox` **spinBoxLockedChannel**: r8c4 span 1x3, policy Expanding/Fixed, enabled False, minimum 1, value 1
    - `QCheckBox` **checkBoxShadow**: r9c2 span 1x2, text "Shadow server"
    - spacer **horizontalSpacer**: r10c2 span 1x3, hint 211x25, orientation Horizontal
    - `QPushButton` **pushButtonOk**: r10c5 span 1x2, focusPolicy NoFocus, text "&OK", shortcut "Alt+O"

## Tab order (explicit)

1. `lineEditDeviceName`
2. `lineEditAddress`
3. `lineEditDescription`
4. `lineEditUsername`
5. `lineEditPassword`
6. `lineEditTemplatePath`
7. `lineEditMediaPath`
8. `checkBoxPreview`
9. `spinBoxPreviewChannel`
10. `checkBoxLocked`
11. `spinBoxLockedChannel`
12. `checkBoxShadow`

## Tooltips

| Widget | Tooltip |
|---|---|
| `toolButtonTestConnection` | Test Connection |
| `toolButtonBrowseTemplatePath` | Browse for template folder |
| `toolButtonBrowseMediaPath` | Browse for media folder |

## Overrides in code (`DeviceDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
45: this->lineEditServerPath->setPlaceholderText("Optional - casparcg.exe, or the folder holding it");
49: browseButton->setFocusPolicy(Qt::NoFocus);
50: browseButton->setToolTip("Browse for server executable");
53: grid->addWidget(label, row, 1);
54: grid->addWidget(this->lineEditServerPath, row, 2, 1, 4);
55: grid->addWidget(browseButton, row, 6);
80: setWindowTitle("Edit CasparCG Server");
175: box.setWindowTitle("Add Device");
180: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
194: box.setWindowTitle("Add Device");
199: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
281: box.setWindowTitle("Test Connection");
285: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
```

## Designer connections

- pushButtonOk.clicked() -> DeviceDialog.accept()
- lineEditAddress.textChanged(QString) -> DeviceDialog.addressChanged(QString)
- lineEditDeviceName.textChanged(QString) -> DeviceDialog.nameChanged(QString)
- toolButtonTestConnection.clicked() -> DeviceDialog.testConnection()
- checkBoxPreview.stateChanged(int) -> DeviceDialog.previewChannelChanged(int)
- checkBoxLocked.stateChanged(int) -> DeviceDialog.lockedChannelChanged(int)
- toolButtonBrowseTemplatePath.clicked() -> DeviceDialog.browseTemplatePath()
- toolButtonBrowseMediaPath.clicked() -> DeviceDialog.browseMediaPath()
