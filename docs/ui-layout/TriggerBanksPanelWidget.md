# TriggerBanksPanelWidget

Source: `src/Widgets/TriggerBanksPanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 200x200
- Minimum size: 200x0

## Layout tree

- `QWidget` **TriggerBanksPanelWidget**: geom 0,0 200x200, min 200x0, policy Preferred/Preferred
  - `QVBoxLayout` **verticalLayoutMain**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 4
    - `QTabWidget` **tabWidgetBanks**: currentIndex 0
      - `QWidget` **tabBanks**: title "Trigger Banks"
        - `QVBoxLayout` **verticalLayoutBanks**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **widgetBanks**: policy Preferred/Preferred

## Tab order (document order)

1. `tabWidgetBanks`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`TriggerBanksPanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
38: this->tabWidgetBanks->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Maximum);
49: this->tabWidgetBanks->setMinimumHeight(banksMinH);
117: this->tabWidgetBanks->setMinimumHeight(h);
127: this->banksMenuButton->setFixedSize(22, 22);
130: this->tabWidgetBanks->setCornerWidget(this->banksMenuButton);
138: banksOuterLayout->setContentsMargins(4, 2, 4, 2);
139: banksOuterLayout->setSpacing(4);
144: iconsLayout->setContentsMargins(0, 4, 0, 0);
145: iconsLayout->setSpacing(4);
152: this->bankIcons[i]->setFixedHeight(20);
159: iconsLayout->addWidget(this->bankIcons[i], 1);
162: banksOuterLayout->addWidget(this->bankIconsContainer);
166: this->banksEntriesLayout->setSpacing(2);
167: banksOuterLayout->addLayout(this->banksEntriesLayout);
168: banksOuterLayout->addStretch();  // Push entries to top
179: this->tabWidgetBanks->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
185: this->tabWidgetBanks->setMinimumHeight(qMax(minH, 0));
186: this->tabWidgetBanks->setMaximumHeight(QWIDGETSIZE_MAX);
280: rowLayout->setContentsMargins(0, 1, 0, 1);
281: rowLayout->setSpacing(4);
292: entry.labelBank->setFixedWidth(bbW);
293: entry.labelBank->setFixedHeight(bbH);
295: rowLayout->addWidget(entry.labelBank, 0);
299: entry.labelItem->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
300: rowLayout->addWidget(entry.labelItem, 1);
304: entry.labelChannel->setFixedSize(bcSz);
305: rowLayout->addWidget(entry.labelChannel, 0);
322: this->banksEntriesLayout->insertWidget(insertIndex, entry.row);
338: this->banksEntriesLayout->removeWidget(entry.row);
```
