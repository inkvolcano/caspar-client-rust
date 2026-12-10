# InspectorMovieWidget

Source: `src/Widgets/Inspector/InspectorMovieWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x330

## Layout tree

- `QWidget` **InspectorMovieWidget**: geom 0,0 300x330, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r9c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTransition**: r0c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTransition**: r0c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelFrm2**: r4c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm3**: r6c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutLoop**: r7c1 span 1x2
      - `QCheckBox` **checkBoxLoop**: layoutDirection RightToLeft
      - spacer **horizontalSpacerLoop2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelSeek**: r4c0, text "Seek", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelTriggerOnNext**: r9c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxSeek**: r4c1, policy Expanding/Fixed, maximum 999999999
    - `QSpinBox` **spinBoxLength**: r6c1, policy Expanding/Fixed, maximum 999999999
    - `QLabel` **labelPauseOnLoad**: r8c0, text "Freeze on load", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDirection**: r3c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLength**: r6c0, text "Length", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutFreezeOnLoad**: r8c1 span 1x2
      - `QCheckBox` **checkBoxFreezeOnLoad**: layoutDirection RightToLeft
      - spacer **horizontalSpacerFreezeOnLoad2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLoop**: r7c0, text "Loop", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxDirection**: r3c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelAutoPlay**: r10c0, text "Auto play", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutAutoPlay**: r10c1 span 1x2
      - `QCheckBox` **checkBoxAutoPlay**: layoutDirection RightToLeft
      - spacer **horizontalSpacerAutoPlay2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `comboBoxTransition`
2. `spinBoxTransitionDuration`
3. `comboBoxTween`
4. `comboBoxDirection`
5. `spinBoxSeek`
6. `spinBoxLength`
7. `checkBoxLoop`
8. `checkBoxFreezeOnLoad`
9. `checkBoxTriggerOnNext`
10. `checkBoxAutoPlay`

## Tooltips

| Widget | Tooltip |
|---|---|
| `labelSeek` | Start playback at this frame |
| `labelLength` | Stop playback at this frame relative to the seek frame |

## Overrides in code (`InspectorMovieWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
47: row->setContentsMargins(0, 0, 0, 0);
48: row->addWidget(this->checkBoxAutoLoop);
49: row->addWidget(this->spinBoxAutoLoopDelay, 1);
52: grid->addWidget(labelAutoLoop, newRow, 0);
53: grid->addLayout(row, newRow, 1, 1, 2);
```

## Designer connections

- checkBoxLoop.stateChanged(int) -> InspectorMovieWidget.loopChanged(int)
- comboBoxTransition.currentTextChanged(QString) -> InspectorMovieWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorMovieWidget.directionChanged(QString)
- spinBoxSeek.valueChanged(int) -> InspectorMovieWidget.seekChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorMovieWidget.tweenChanged(QString)
- checkBoxFreezeOnLoad.stateChanged(int) -> InspectorMovieWidget.freezeOnLoadChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorMovieWidget.triggerOnNextChanged(int)
- spinBoxLength.valueChanged(int) -> InspectorMovieWidget.lengthChanged(int)
- checkBoxAutoPlay.stateChanged(int) -> InspectorMovieWidget.autoPlayChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorMovieWidget.transitionDurationChanged(int)
