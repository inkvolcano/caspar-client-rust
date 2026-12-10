# InspectorCustomCommandWidget

Source: `src/Widgets/Inspector/InspectorCustomCommandWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x403

## Layout tree

- `QWidget` **InspectorCustomCommandWidget**: geom 0,0 300x403, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelInvoke**: r6c0, text "Invoke", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditStop**: r0c1
    - `QLabel` **labelClear**: r8c0, text "Clear", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditNext**: r4c1
    - `QLineEdit` **lineEditPlay**: r1c1
    - `QLineEdit` **lineEditInvoke**: r6c1
    - `QLabel` **labelPlay**: r1c0, text "Play", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLoad**: r2c0, text "Load", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelStop**: r0c0, text "Stop", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUpdate**: r5c0, text "Update", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditUpdate**: r5c1
    - `QLineEdit` **lineEditClear**: r8c1
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r11c1
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLineEdit` **lineEditLoad**: r2c1
    - `QLabel` **labelPause**: r3c0, text "Pause", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelNext**: r4c0, text "Next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPause**: r3c1
    - `QLabel` **labelClearChannel**: r10c0, text "Clear Channel", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditClearChannel**: r10c1
    - `QLabel` **labelPrev**: r7c0, text "Preview", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r11c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditPreview**: r7c1
    - `QLabel` **labelClearVideolayer**: r9c0, text "Clear Video layer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditClearVideolayer**: r9c1

## Tab order (explicit)

1. `lineEditStop`
2. `lineEditPlay`
3. `lineEditLoad`
4. `lineEditPause`
5. `lineEditNext`
6. `lineEditUpdate`
7. `lineEditInvoke`
8. `lineEditPreview`
9. `lineEditClear`
10. `lineEditClearVideolayer`
11. `lineEditClearChannel`
12. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorCustomCommandWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- lineEditStop.textChanged(QString) -> InspectorCustomCommandWidget.stopCommandChanged(QString)
- lineEditPlay.textChanged(QString) -> InspectorCustomCommandWidget.playCommandChanged(QString)
- lineEditLoad.textChanged(QString) -> InspectorCustomCommandWidget.loadCommandChanged(QString)
- lineEditPause.textChanged(QString) -> InspectorCustomCommandWidget.pauseCommandChanged(QString)
- lineEditNext.textChanged(QString) -> InspectorCustomCommandWidget.nextCommandChanged(QString)
- lineEditUpdate.textChanged(QString) -> InspectorCustomCommandWidget.updateCommandChanged(QString)
- lineEditInvoke.textChanged(QString) -> InspectorCustomCommandWidget.invokeCommandChanged(QString)
- lineEditClear.textChanged(QString) -> InspectorCustomCommandWidget.clearCommandChanged(QString)
- lineEditClearVideolayer.textChanged(QString) -> InspectorCustomCommandWidget.clearVideolayerCommandChanged(QString)
- lineEditClearChannel.textChanged(QString) -> InspectorCustomCommandWidget.clearChannelCommandChanged(QString)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorCustomCommandWidget.triggerOnNextChanged(int)
- lineEditPreview.textChanged(QString) -> InspectorCustomCommandWidget.previewCommandChanged(QString)
