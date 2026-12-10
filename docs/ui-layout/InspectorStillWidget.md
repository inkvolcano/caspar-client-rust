# InspectorStillWidget

Source: `src/Widgets/Inspector/InspectorStillWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x208

## Layout tree

- `QWidget` **InspectorStillWidget**: geom 0,0 300x208, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutUseAuto**: r4c1 span 1x2
      - `QCheckBox` **checkBoxUseAuto**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseAuto2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelUseAuto**: r4c0, text "Use auto", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxDirection**: r3c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r5c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTriggerOnNext**: r5c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutAutoPlay**: r6c1 span 1x2
      - `QCheckBox` **checkBoxAutoPlay**: layoutDirection RightToLeft
      - spacer **horizontalSpacerAutoPlay**: hint 40x20, orientation Horizontal
    - `QLabel` **labelAutoPlay**: r6c0, text "Auto play", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTransition**: r0c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDirection**: r3c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransition**: r0c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `comboBoxTransition`
2. `spinBoxTransitionDuration`
3. `comboBoxTween`
4. `comboBoxDirection`
5. `checkBoxUseAuto`
6. `checkBoxTriggerOnNext`
7. `checkBoxAutoPlay`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorStillWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
43: row->setContentsMargins(0, 0, 0, 0);
44: row->addWidget(this->checkBoxAutoLoop);
45: row->addWidget(this->spinBoxAutoLoopDelay, 1);
48: grid->addWidget(labelAutoLoop, newRow, 0);
49: grid->addLayout(row, newRow, 1, 1, 2);
```

## Designer connections

- comboBoxTransition.currentTextChanged(QString) -> InspectorStillWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorStillWidget.directionChanged(QString)
- comboBoxTween.currentTextChanged(QString) -> InspectorStillWidget.tweenChanged(QString)
- checkBoxUseAuto.stateChanged(int) -> InspectorStillWidget.useAutoChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorStillWidget.triggerOnNextChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorStillWidget.transitionDurationChanged(int)
- checkBoxAutoPlay.stateChanged(int) -> InspectorStillWidget.autoPlayChanged(int)
