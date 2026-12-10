# InspectorGroupWidget

Source: `src/Widgets/Inspector/InspectorGroupWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x125

## Layout tree

- `QWidget` **InspectorGroupWidget**: geom 0,0 300x125, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelNotes**: r0c0, text "Notes", alignment AlignRight|AlignTop|AlignTrailing
    - `QPlainTextEdit` **plainTextEditNotes**: r0c1, min 0x40, max ∞x40
    - `QLabel` **labelAutoPlay**: r1c0, text "Auto play", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutAutoPlay**: r1c1
      - `QCheckBox` **checkBoxAutoPlay**: layoutDirection RightToLeft
      - spacer **horizontalSpacerAutoPlay2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelLoop**: r2c0, text "Loop", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutLoop**: r2c1
      - `QCheckBox` **checkBoxLoop**: layoutDirection RightToLeft
      - spacer **horizontalSpacerLoop**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `plainTextEditNotes`
2. `checkBoxAutoPlay`
3. `checkBoxLoop`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorGroupWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
48: row->setContentsMargins(0, 0, 0, 0);
49: row->addWidget(this->checkBoxAutoLoop);
50: row->addWidget(this->spinBoxAutoLoopDelay, 1);
53: grid->addWidget(labelAutoLoop, newRow, 0);
54: grid->addLayout(row, newRow, 1, 1, 2);
67: grid->addWidget(new QLabel(tr("Watch Folder"), this), row, 0);
69: this->checkBoxWatch->setToolTip(tr("New clips, stills and audio files in a folder inside the server's media become items at\n"
72: grid->addWidget(this->checkBoxWatch, row++, 1, 1, 2);
74: grid->addWidget(new QLabel(tr("Server"), this), row, 0);
76: grid->addWidget(this->comboWatchServer, row++, 1, 1, 2);
78: grid->addWidget(new QLabel(tr("Folder"), this), row, 0);
81: this->comboWatchFolder->setToolTip(tr("A folder inside the server's media folder, e.g. INCOMING. Its subfolders count too."));
82: grid->addWidget(this->comboWatchFolder, row++, 1, 1, 2);
84: grid->addWidget(new QLabel(tr("New items on"), this), row, 0);
86: place->setContentsMargins(0, 0, 0, 0);
93: place->addWidget(this->spinWatchChannel, 1);
94: place->addWidget(this->spinWatchLayer, 1);
95: grid->addLayout(place, row++, 1, 1, 2);
98: this->checkBoxWatchExisting->setToolTip(tr("When the watch starts or its folder changes. Off: only files that arrive from now on."));
99: grid->addWidget(this->checkBoxWatchExisting, row++, 1, 1, 2);
104: grid->addWidget(this->labelWatchStatus, row++, 1, 1, 2);
```

## Designer connections

- labelNotes.linkActivated(QString) -> InspectorGroupWidget.resetNotes(QString)
- plainTextEditNotes.textChanged() -> InspectorGroupWidget.notesChanged()
- checkBoxAutoPlay.stateChanged(int) -> InspectorGroupWidget.autoPlayChanged(int)
- checkBoxLoop.stateChanged(int) -> InspectorGroupWidget.loopChanged(int)
