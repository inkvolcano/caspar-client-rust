# InspectorVolumeWidget

Source: `src/Widgets/Inspector/InspectorVolumeWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x151

## Layout tree

- `QWidget` **InspectorVolumeWidget**: geom 0,0 300x151, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r3c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutVolume**: r0c1 span 1x2
      - `QSlider` **sliderVolume**: maximum 200, orientation Horizontal
      - `QSpinBox` **spinBoxVolume**: maximum 200
    - `QLabel` **labelVolume**: r0c0, text "Volume", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDefer**: r3c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed

## Tab order (explicit)

1. `sliderVolume`
2. `spinBoxVolume`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorVolumeWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- sliderVolume.valueChanged(int) -> InspectorVolumeWidget.sliderVolumeChanged(int)
- spinBoxVolume.valueChanged(int) -> InspectorVolumeWidget.spinBoxVolumeChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorVolumeWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorVolumeWidget.tweenChanged(QString)
- checkBoxDefer.stateChanged(int) -> InspectorVolumeWidget.deferChanged(int)
