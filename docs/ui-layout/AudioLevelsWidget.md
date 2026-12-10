# AudioLevelsWidget

Source: `src/Widgets/AudioLevelsWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 312x204

## Layout tree

- `QWidget` **AudioLevelsWidget**: geom 0,0 312x204
  - `QVBoxLayout` **verticalLayout_2**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0
    - `QTabWidget` **tabWidgetAudioLevels**: currentIndex 0
      - `QWidget` **tabAudioLevels**: title "Audio Levels"
        - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QGridLayout` **gridLayout**: spacing 0
            - spacer **horizontalSpacerLeft**: r1c0, hint 10x10, orientation Horizontal
            - `AudioMeterWidget` **widgetAudioMeter1**: r1c1, min 32x100, max 32x100
            - `AudioMeterWidget` **widgetAudioMeter2**: r1c2, min 32x100, max 32x100
            - spacer **verticalSpacerTop1**: r0c1, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom1**: r3c1, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom2**: r3c2, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop2**: r0c2, hint 10x10, orientation Vertical
            - `AudioMeterWidget` **widgetAudioMeter3**: r1c3, min 32x100, max 32x100
            - `AudioMeterWidget` **widgetAudioMeter4**: r1c4, min 32x100, max 32x100
            - `AudioMeterWidget` **widgetAudioMeter5**: r1c5, min 32x100, max 32x100
            - `AudioMeterWidget` **widgetAudioMeter6**: r1c6, min 32x100, max 32x100
            - spacer **horizontalSpacerRight**: r1c9, hint 10x10, orientation Horizontal
            - `AudioMeterWidget` **widgetAudioMeter7**: r1c7, min 32x100, max 32x100
            - `AudioMeterWidget` **widgetAudioMeter8**: r1c8, min 32x100, max 32x100
            - spacer **verticalSpacerBottom3**: r3c3, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom4**: r3c4, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom5**: r3c5, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom6**: r3c6, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom7**: r3c7, hint 10x10, orientation Vertical
            - spacer **verticalSpacerBottom8**: r3c8, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop3**: r0c3, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop4**: r0c4, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop5**: r0c5, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop6**: r0c6, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop7**: r0c7, hint 10x10, orientation Vertical
            - spacer **verticalSpacerTop8**: r0c8, hint 10x10, orientation Vertical

## Tab order (document order)

1. `tabWidgetAudioLevels`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`AudioLevelsWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
46: this->menuButton->setFixedSize(22, 22);
49: this->tabWidgetAudioLevels->setCornerWidget(this->menuButton);
71: layout->setContentsMargins(4, 4, 4, 4);
72: layout->setSpacing(0);
74: layout->addStretch();
78: meter->setFixedSize(32, 100);
80: layout->addWidget(meter);
83: layout->addWidget(new LoudnessReadout(model.getName(), ch, tabPage));
84: layout->addStretch();
89: this->tabWidgetAudioLevels->addTab(tabPage, tabLabel);
97: this->tabWidgetAudioLevels->addTab(emptyTab, "Audio Levels");
119: this->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
```
