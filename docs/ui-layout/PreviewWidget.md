# PreviewWidget

Source: `src/Widgets/PreviewWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 396x188

## Layout tree

- `QWidget` **PreviewWidget**: geom 0,0 396x188
  - `QVBoxLayout` **verticalLayout_2**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0
    - `QTabWidget` **tabWidgetPreview**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabPreview**: title "Preview"
        - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`PreviewWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
77: this->verticalLayout->addWidget(this->contentWidget, 1);
78: this->verticalLayout->addWidget(this->transportBar, 0);
79: this->verticalLayout->addWidget(this->templateBar, 0);
132: this->setFixedHeight(Panel::DEFAULT_PREVIEW_HEIGHT);
195: this->transportBar->setFixedHeight(22);
200: this->playPauseButton->setFixedSize(22, 22);
201: this->playPauseButton->setFocusPolicy(Qt::NoFocus);
202: this->playPauseButton->setToolTip("Play / pause");
207: this->stopButton->setFixedSize(22, 22);
208: this->stopButton->setFocusPolicy(Qt::NoFocus);
209: this->stopButton->setToolTip("Stop and rewind");
214: this->seekSlider->setFocusPolicy(Qt::NoFocus);
220: this->timeLabel->setFixedWidth(90);
227: transportLayout->setContentsMargins(2, 0, 2, 0);
228: transportLayout->setSpacing(4);
229: transportLayout->addWidget(this->playPauseButton);
230: transportLayout->addWidget(this->stopButton);
231: transportLayout->addWidget(this->seekSlider, 1);
232: transportLayout->addWidget(this->timeLabel);
238: this->templateBar->setFixedHeight(22);
244: button->setFixedHeight(22);
245: button->setFocusPolicy(Qt::NoFocus);
246: button->setToolTip(tip);
261: templateLayout->setContentsMargins(2, 0, 2, 0);
262: templateLayout->setSpacing(4);
263: templateLayout->addWidget(this->templatePlayButton);
264: templateLayout->addWidget(this->templateNextButton);
265: templateLayout->addWidget(this->templateUpdateButton);
266: templateLayout->addWidget(this->templateStopButton);
267: templateLayout->addStretch(1);
280: this->menuButton->setFixedSize(22, 22);
283: this->tabWidgetPreview->setCornerWidget(this->menuButton);
767: this->verticalLayout->insertWidget(0, this->templateView, 1);
1147: this->setFixedHeight(Panel::COMPACT_PREVIEW_HEIGHT);
```
