# InspectorFileRecorderWidget

Source: `src/Widgets/Inspector/InspectorFileRecorderWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x151

## Layout tree

- `QWidget` **InspectorFileRecorderWidget**: geom 0,0 300x151, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**
    - `QLabel` **labelOutput**: r0c0, text "Output", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditOutput**: r0c1
    - `QLabel` **labelCodec**: r1c0, text "Codec", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxCodec**: r1c1, policy Expanding/Fixed, items ["dnxhd", "h264"]
    - `QLabel` **labelPreset**: r2c0, text "Preset", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPreset**: r2c1
    - `QLabel` **labelWithAlpha**: r3c0, text "With alpha", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutWithAlpha**: r3c1
      - `QCheckBox` **checkBoxWithAlpha**: layoutDirection RightToLeft
      - spacer **horizontalSpacerWithAlpha2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `lineEditOutput`
2. `comboBoxCodec`
3. `checkBoxWithAlpha`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorFileRecorderWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelOutput.linkActivated(QString) -> InspectorFileRecorderWidget.resetOutput(QString)
- labelCodec.linkActivated(QString) -> InspectorFileRecorderWidget.resetCodec(QString)
- comboBoxCodec.currentTextChanged(QString) -> InspectorFileRecorderWidget.codecChanged(QString)
- labelPreset.linkActivated(QString) -> InspectorFileRecorderWidget.resetPreset(QString)
- lineEditOutput.textChanged(QString) -> InspectorFileRecorderWidget.outputChanged(QString)
- labelWithAlpha.linkActivated(QString) -> InspectorFileRecorderWidget.resetWithAlpha(QString)
- checkBoxWithAlpha.stateChanged(int) -> InspectorFileRecorderWidget.withAlphaChanged(int)
- lineEditPreset.textChanged(QString) -> InspectorFileRecorderWidget.presetChanged(QString)
