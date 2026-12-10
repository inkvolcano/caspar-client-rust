# KeyValueDialog

Source: `src/Widgets/Inspector/KeyValueDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 400x400

## Layout tree

- `QDialog` **KeyValueDialog**: geom 0,0 400x400
  - `QGridLayout` **gridLayout**
    - `QTextEdit` **textEditValue**: r1c1 span 1x2, tabChangesFocus True
    - `QLabel` **labelMode**: r2c0, text "Mode", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxMode**: r2c1 span 1x2
    - `QLabel` **labelCycleValues**: r3c0, text "Values", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditCycleValues**: r3c1 span 1x2, placeholderText "option1|option2|option3"
    - spacer **horizontalSpacer**: r4c1, hint 40x20, orientation Horizontal
    - `QLabel` **labelValue**: r1c0, text "Value", alignment AlignRight|AlignTop|AlignTrailing
    - `QLineEdit` **lineEditKey**: r0c1 span 1x2
    - `QPushButton` **pushButtonOK**: r4c2, min 75x23, text "&OK", shortcut "Alt+O"
    - `QLabel` **labelKey**: r0c0, text "Key", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `lineEditKey`
2. `textEditValue`
3. `comboBoxMode`
4. `lineEditCycleValues`
5. `pushButtonOK`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`KeyValueDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
106: this->setWindowTitle(title);
```

## Designer connections

- pushButtonOK.clicked() -> KeyValueDialog.accept()
