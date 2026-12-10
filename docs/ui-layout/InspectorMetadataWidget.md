# InspectorMetadataWidget

Source: `src/Widgets/Inspector/InspectorMetadataWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x55

## Layout tree

- `QWidget` **InspectorMetadataWidget**: geom 0,0 300x55, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelItemLabel**: r0c0, text "Label", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditLabel**: r0c1, enabled False, readOnly True

## Tab order (explicit)

1. `lineEditLabel`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorMetadataWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
38: this->labelMedia->setToolTip("What the server's media scanner found for this file.");
39: this->gridLayout->addWidget(this->labelMediaTitle, 1, 0);
40: this->gridLayout->addWidget(this->labelMedia, 1, 1);
45: this->labelReferenceTitle->setToolTip("A picture of what this item puts on air, shown when you hover its row in the rundown.");
48: referenceLayout->setContentsMargins(0, 0, 0, 0);
49: referenceLayout->setSpacing(6);
51: this->referencePreview->setFixedSize(128, 72);
55: referenceLayout->addWidget(this->referencePreview);
57: choose->setToolTip("Pick a picture file. You can also drop a picture file onto the row in the rundown.");
60: this->buttonReferenceCapture->setToolTip("Take the picture from the server's preview channel - by NDI, or a still the server writes "
62: referenceLayout->addWidget(choose, 0, Qt::AlignTop);
63: referenceLayout->addWidget(this->buttonReferenceCapture, 0, Qt::AlignTop);
64: referenceLayout->addWidget(this->buttonReferenceClear, 0, Qt::AlignTop);
65: referenceLayout->addStretch();
66: this->gridLayout->addWidget(this->labelReferenceTitle, 2, 0);
67: this->gridLayout->addWidget(this->referenceRow, 2, 1);
72: this->labelNoteTitle->setToolTip("A note for whoever runs this rundown, shown when you hover the row.");
74: this->textNote->setPlaceholderText("A note for the operator, e.g. wait for the applause");
75: this->textNote->setFixedHeight(56);
77: this->gridLayout->addWidget(this->labelNoteTitle, 3, 0, Qt::AlignTop);
78: this->gridLayout->addWidget(this->textNote, 3, 1);
87: this->labelFireAtTitle->setToolTip("A time of day this item plays at, every day - only while Rundown > Arm Time Triggers is on.");
89: this->editFireAt->setPlaceholderText("hh:mm:ss - plays at that time while time triggers are armed");
90: this->editFireAt->setToolTip(this->labelFireAtTitle->toolTip());
91: this->gridLayout->addWidget(this->labelFireAtTitle, 4, 0);
92: this->gridLayout->addWidget(this->editFireAt, 4, 1);
161: this->editFireAt->setToolTip("Not a time of day - write it as hh:mm:ss or hh:mm, e.g. 19:59:50.");
166: this->editFireAt->setToolTip(this->labelFireAtTitle->toolTip());
211: this->referencePreview->setToolTip("Choose a picture, or drop a picture file onto the row in the rundown.");
219: this->referencePreview->setToolTip(ReferenceImage::tooltipHtml(picture));
```

## Designer connections

- lineEditLabel.textChanged(QString) -> InspectorMetadataWidget.labelChanged(QString)
