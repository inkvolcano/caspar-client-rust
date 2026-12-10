# InspectorImageScrollerWidget

Source: `src/Widgets/Inspector/InspectorImageScrollerWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x145

## Layout tree

- `QWidget` **InspectorImageScrollerWidget**: geom 0,0 300x145, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelSpeed**: r1c0, text "Speed", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutProgressive**: r3c1
      - `QCheckBox` **checkBoxProgressive**: layoutDirection RightToLeft
      - spacer **horizontalSpacerProgressive2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelPremultiply**: r2c0, text "Premultiply", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxSpeed**: r1c1, policy Expanding/Fixed, minimum 1, maximum 100
    - `QLabel` **labelBlur**: r0c0, text "Blur", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxBlur**: r0c1, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutPremultiply**: r2c1
      - `QCheckBox` **checkBoxPremultiply**: layoutDirection RightToLeft
      - spacer **horizontalSpacerPremultiply2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelProgressive**: r3c0, text "Progressive", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `spinBoxBlur`
2. `spinBoxSpeed`
3. `checkBoxPremultiply`
4. `checkBoxProgressive`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorImageScrollerWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelPremultiply.linkActivated(QString) -> InspectorImageScrollerWidget.resetPremultiply(QString)
- labelProgressive.linkActivated(QString) -> InspectorImageScrollerWidget.resetProgressive(QString)
- checkBoxPremultiply.stateChanged(int) -> InspectorImageScrollerWidget.premultiplyChanged(int)
- checkBoxProgressive.stateChanged(int) -> InspectorImageScrollerWidget.progressiveChanged(int)
- labelBlur.linkActivated(QString) -> InspectorImageScrollerWidget.resetBlur(QString)
- spinBoxBlur.valueChanged(int) -> InspectorImageScrollerWidget.blurChanged(int)
- labelSpeed.linkActivated(QString) -> InspectorImageScrollerWidget.resetSpeed(QString)
- spinBoxSpeed.valueChanged(int) -> InspectorImageScrollerWidget.speedChanged(int)
