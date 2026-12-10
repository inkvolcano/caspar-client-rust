# InspectorOscOutputWidget

Source: `src/Widgets/Inspector/InspectorOscOutputWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x207
- Window title: "Form"

## Layout tree

- `QWidget` **InspectorOscOutputWidget**: geom 0,0 300x207, windowTitle "Form"
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelOutput**: r0c0, text "Output", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelType**: r3c0, text "Type", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxOutput**: r0c1, policy Expanding/Fixed
    - `QLineEdit` **lineEditMessage**: r2c1
    - `QLabel` **labelPath**: r1c0, text "Path", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelMessage**: r2c0, text "Message", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r4c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPath**: r1c1
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r4c1
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QComboBox` **comboBoxType**: r3c1, policy Expanding/Fixed, items ["Boolean", "Double", "Float", "Integer", "String"]
    - `QLabel` **labelUseBundle**: r5c0, text "Use bundle", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutUseBundle**: r5c1
      - `QCheckBox` **checkBoxUseBundle**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseBundle2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `comboBoxOutput`
2. `lineEditPath`
3. `lineEditMessage`
4. `comboBoxType`
5. `checkBoxTriggerOnNext`
6. `checkBoxUseBundle`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorOscOutputWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
14: this->lineEditPath->setToolTip(getOscFilters());
```

## Designer connections

- lineEditPath.textChanged(QString) -> InspectorOscOutputWidget.pathChanged(QString)
- lineEditMessage.textChanged(QString) -> InspectorOscOutputWidget.messageChanged(QString)
- comboBoxOutput.currentTextChanged(QString) -> InspectorOscOutputWidget.outputChanged(QString)
- comboBoxType.currentTextChanged(QString) -> InspectorOscOutputWidget.typeChanged(QString)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorOscOutputWidget.triggerOnNextChanged(int)
- checkBoxUseBundle.stateChanged(int) -> InspectorOscOutputWidget.useBundleChanged(int)
