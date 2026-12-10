# InspectorChromaWidget

Source: `src/Widgets/Inspector/InspectorChromaWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x154

## Layout tree

- `QWidget` **InspectorChromaWidget**: geom 0,0 300x154, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxSoftness**: r2c2, maximum 100
    - `QSlider` **sliderSpill**: r3c1, maximum 100, orientation Horizontal
    - `QLabel` **labelThreshold**: r1c0, text "Threshold", alignment AlignRight|AlignTrailing|AlignVCenter, buddy sliderThreshold
    - `QSpinBox` **spinBoxThreshold**: r1c2, maximum 100
    - `QLabel` **labelSoftness**: r2c0, text "Softness", alignment AlignRight|AlignTrailing|AlignVCenter, buddy sliderSoftness
    - `QLabel` **labelKey**: r0c0, hint 120x14, text "Key", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxSpill**: r3c2, maximum 100
    - `QSlider` **sliderThreshold**: r1c1, maximum 100, orientation Horizontal
    - `QComboBox` **comboBoxKey**: r0c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelSpill**: r3c0, text "Spill", alignment AlignRight|AlignTrailing|AlignVCenter, buddy sliderSpill
    - `QSlider` **sliderSoftness**: r2c1, maximum 100, orientation Horizontal

## Tab order (explicit)

1. `comboBoxKey`
2. `sliderThreshold`
3. `spinBoxThreshold`
4. `sliderSoftness`
5. `spinBoxSoftness`
6. `sliderSpill`
7. `spinBoxSpill`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorChromaWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxThreshold.valueChanged(int) -> sliderThreshold.setValue(int)
- spinBoxSoftness.valueChanged(int) -> sliderSoftness.setValue(int)
- spinBoxSpill.valueChanged(int) -> sliderSpill.setValue(int)
- sliderThreshold.sliderMoved(int) -> spinBoxThreshold.setValue(int)
- sliderSoftness.sliderMoved(int) -> spinBoxSoftness.setValue(int)
- sliderSpill.sliderMoved(int) -> spinBoxSpill.setValue(int)
- spinBoxThreshold.valueChanged(int) -> InspectorChromaWidget.thresholdChanged(int)
- spinBoxSoftness.valueChanged(int) -> InspectorChromaWidget.softnessChanged(int)
- spinBoxSpill.valueChanged(int) -> InspectorChromaWidget.spillChanged(int)
- comboBoxKey.currentTextChanged(QString) -> InspectorChromaWidget.keyChanged(QString)
