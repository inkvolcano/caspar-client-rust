# OscOutputDialog

Source: `src/Widgets/OscOutputDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 450x147
- Minimum size: 450x147
- Maximum size: 450x147
- Window title: "New OSC Output"

## Layout tree

- `QDialog` **OscOutputDialog**: geom 0,0 450x147, min 450x147, max 450x147, windowTitle "New OSC Output"
  - `QGridLayout` **gridLayout**
    - `QLabel` **labelDeviceIcon**: r0c0 span 2x1, pixmap :/Graphics/Images/ServerBig.png, alignment AlignCenter
    - `QLabel` **labelDeviceName**: r0c1, text "Name", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditDeviceName**: r0c2 span 1x3
    - `QLabel` **labelAddress**: r1c1, text "Address", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditAddress**: r1c2, policy Minimum/Fixed, placeholderText "IP address / Hostname"
    - `QLabel` **labelPort**: r1c3, text "Port", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPort**: r1c4, policy Maximum/Fixed, focusPolicy ClickFocus, placeholderText "7250"
    - `QLabel` **labelDescription**: r2c1, text "Description", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditDescription**: r2c2 span 1x3, placeholderText "Optional"
    - spacer **horizontalSpacer**: r3c2 span 1x2, hint 179x20, orientation Horizontal
    - `QPushButton` **pushButtonOk**: r3c4, focusPolicy NoFocus, text "&OK", shortcut "Alt+O"

## Tab order (explicit)

1. `lineEditDeviceName`
2. `lineEditAddress`
3. `lineEditDescription`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`OscOutputDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
43: setWindowTitle("Edit OSC Output");
85: box.setWindowTitle("Add OSC Output");
90: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
104: box.setWindowTitle("Add OSC Output");
109: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
```

## Designer connections

- pushButtonOk.clicked() -> OscOutputDialog.accept()
- lineEditAddress.textChanged(QString) -> OscOutputDialog.addressChanged(QString)
- lineEditDeviceName.textChanged(QString) -> OscOutputDialog.nameChanged(QString)
