# ActivityPanelWidget

Source: `src/Widgets/ActivityPanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 200x200
- Minimum size: 200x0

## Layout tree

- `QWidget` **ActivityPanelWidget**: geom 0,0 200x200, min 200x0, policy Preferred/Preferred
  - `QVBoxLayout` **verticalLayoutMain**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 4
    - `QTabWidget` **tabWidgetActivity**: currentIndex 0
      - `QWidget` **tabActivity**: title "Activity"
        - `QVBoxLayout` **verticalLayoutActivity**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **widgetActivity**: policy Preferred/Preferred

## Tab order (document order)

1. `tabWidgetActivity`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`ActivityPanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
40: this->tabWidgetActivity->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Maximum);
52: this->widgetActivity->setMinimumHeight(0);
56: this->tabWidgetActivity->setMinimumHeight(actMinH);
160: this->tabWidgetActivity->setMinimumHeight(h);
170: this->activityMenuButton->setFixedSize(22, 22);
173: this->tabWidgetActivity->setCornerWidget(this->activityMenuButton);
181: this->activityOuterLayout->setContentsMargins(4, 2, 4, 2);
182: this->activityOuterLayout->setSpacing(2);
185: this->activityLayout->setSpacing(this->bigBoldMode ? 5 : 2);
186: this->activityOuterLayout->addLayout(this->activityLayout);
187: this->activityOuterLayout->addStretch();  // Push activities to top
200: this->tabWidgetActivity->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
206: this->tabWidgetActivity->setMinimumHeight(qMax(minH, 0));
207: this->tabWidgetActivity->setMaximumHeight(QWIDGETSIZE_MAX);
273: this->activityLayout->removeWidget(entry.row);
298: this->activityOuterLayout->insertWidget(0, this->noActivityLabel);
358: rowLayout->setContentsMargins(0, 2, 0, 2);
359: rowLayout->setSpacing(4);
368: entry.labelTypeBadge->setFixedHeight(sbH);
369: rowLayout->addWidget(entry.labelTypeBadge, 0);
376: entry.labelInfo->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
377: rowLayout->addWidget(entry.labelInfo, 1);
385: entry.labelLayer->setFixedSize(slSz);
386: rowLayout->addWidget(entry.labelLayer, 0);
388: this->activityLayout->addWidget(entry.row);
462: rowLayout->setContentsMargins(0, 2, 0, 2);
463: rowLayout->setSpacing(4);
471: entry.labelTypeBadge->setFixedHeight(sbH);
472: rowLayout->addWidget(entry.labelTypeBadge, 0);
478: entry.labelInfo->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
479: rowLayout->addWidget(entry.labelInfo, 1);
486: entry.progressBar->setFixedWidth(this->bigBoldMode ? 90 : 70);
487: entry.progressBar->setFixedHeight(sbH);
488: rowLayout->addWidget(entry.progressBar, 0);
495: entry.labelLayer->setFixedSize(slSz);
496: rowLayout->addWidget(entry.labelLayer, 0);
498: this->activityLayout->addWidget(entry.row);
558: grid->setContentsMargins(0, 0, 0, 0);
559: grid->setSpacing(0);
575: grid->addWidget(entry.progressBar, 0, 0);
583: overlayLayout->setContentsMargins(6, oM, oM, oM);
584: overlayLayout->setSpacing(4);
593: entry.labelTypeBadge->setFixedHeight(pbH);
594: overlayLayout->addWidget(entry.labelTypeBadge, 0);
601: entry.labelInfo->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
602: overlayLayout->addWidget(entry.labelInfo, 1);
608: overlayLayout->addWidget(entry.labelIcons, 0);
615: overlayLayout->addWidget(entry.labelTime, 0);
623: entry.labelLayer->setFixedSize(plSz);
624: overlayLayout->addWidget(entry.labelLayer, 0);
627: grid->addWidget(overlay, 0, 0);
642: this->activityLayout->addWidget(entry.row);
933: this->activityLayout->addWidget(header);
940: this->activityLayout->addWidget(se.row);
947: this->activityLayout->addWidget(se.row);
982: this->activityLayout->setSpacing(active ? 5 : 2);
```
