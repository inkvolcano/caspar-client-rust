# ServerStatusPanelWidget

Source: `src/Widgets/ServerStatusPanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 200x200
- Minimum size: 200x0

## Layout tree

- `QWidget` **ServerStatusPanelWidget**: geom 0,0 200x200, min 200x0, policy Preferred/Preferred
  - `QVBoxLayout` **verticalLayoutMain**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 4
    - `QTabWidget` **tabWidgetServer**: currentIndex 0
      - `QWidget` **tabServer**: title "Server Status"
        - `QVBoxLayout` **verticalLayoutServer**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **widgetServer**: policy Preferred/Preferred

## Tab order (document order)

1. `tabWidgetServer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`ServerStatusPanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
64: button->setToolTip(QString("A clip on channel %1 is frozen: its time has not moved for three seconds.").arg(where.second));
76: this->tabWidgetServer->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Maximum);
151: this->serverMenuButton->setFixedSize(22, 22);
154: this->tabWidgetServer->setCornerWidget(this->serverMenuButton);
165: serverOuterLayout->setContentsMargins(4, 2, 4, 2);
166: serverOuterLayout->setSpacing(4);
169: this->serverLayout->setSpacing(2);
170: serverOuterLayout->addLayout(this->serverLayout);
175: this->previewModeButton->setFocusPolicy(Qt::NoFocus);
176: this->previewModeButton->setFixedHeight(24);
184: serverOuterLayout->addWidget(this->previewModeButton);
189: this->autostepModeButton->setFocusPolicy(Qt::NoFocus);
190: this->autostepModeButton->setFixedHeight(24);
198: serverOuterLayout->addWidget(this->autostepModeButton);
203: serverOuterLayout->addStretch();
213: rowLayout->setContentsMargins(0, 2, 0, 2);
214: rowLayout->setSpacing(6);
218: this->cacheLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
219: rowLayout->addWidget(this->cacheLabel, 1);
222: this->cacheDot->setFixedSize(12, 12);
223: rowLayout->addWidget(this->cacheDot, 0);
228: this->cacheBypassButton->setFixedHeight(20);
229: this->cacheBypassButton->setFocusPolicy(Qt::NoFocus);
238: rowLayout->addWidget(this->cacheBypassButton, 0);
240: serverOuterLayout->addWidget(this->cacheRow);
282: this->cacheRow->setToolTip(QString(
298: this->cacheRow->setToolTip(QString(
308: this->cacheRow->setToolTip(QString(
329: serverOuterLayout->addWidget(this->labelServerFailure);
333: rowLayout->setContentsMargins(0, 2, 0, 2);
334: rowLayout->setSpacing(6);
338: this->relayLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
339: rowLayout->addWidget(this->relayLabel, 1);
342: this->relayDot->setFixedSize(12, 12);
343: rowLayout->addWidget(this->relayDot, 0);
346: this->relayCheckButton->setFixedHeight(20);
347: this->relayCheckButton->setFocusPolicy(Qt::NoFocus);
355: rowLayout->addWidget(this->relayCheckButton, 0);
357: serverOuterLayout->addWidget(this->relayRow);
395: this->relayRow->setToolTip("Reading the source now.");
409: this->relayRow->setToolTip(QString("Pulling from %1.\nNothing has been checked since this client started.")
423: this->relayRow->setToolTip(QString("Pulling from %1.\nLast check %2: %3.")
435: this->tabWidgetServer->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
439: this->tabWidgetServer->setMinimumHeight(0);
440: this->tabWidgetServer->setMaximumHeight(QWIDGETSIZE_MAX);
482: rowLayout->setContentsMargins(0, 2, 0, 2);
483: rowLayout->setSpacing(6);
489: entry.labelName->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
490: rowLayout->addWidget(entry.labelName, 1);
494: entry.labelConnectionDot->setFixedSize(12, 12);
495: entry.labelConnectionDot->setToolTip("AMCP Connection");
496: rowLayout->addWidget(entry.labelConnectionDot, 0);
500: entry.labelMediaDot->setFixedSize(12, 12);
501: entry.labelMediaDot->setToolTip("Media Data");
502: rowLayout->addWidget(entry.labelMediaDot, 0);
506: entry.buttonConnect->setFixedHeight(20);
511: rowLayout->addWidget(entry.buttonConnect, 0);
548: entry.buttonProcess->setFixedSize(22, 20);
549: entry.buttonProcess->setToolTip("Start, stop or restart this server and its scanner");
557: rowLayout->addWidget(entry.buttonProcess, 0);
577: this->serverLayout->addWidget(entry.row);
621: button->setToolTip(newer.isEmpty()
671: config->setToolTip("Every setting in this server's casparcg.config.");
678: action->setToolTip("Installing a server build is only done on Windows.");
767: button->setToolTip(busy ? what : QString("Start, stop or restart this server and its scanner"));
944: this->serverLayout->removeWidget(it.value().row);
953: this->serverLayout->removeWidget(this->channelLockGrid);
1033: this->serverLayout->removeWidget(this->channelLockGrid);
1046: grid->setContentsMargins(0, 4, 0, 0);
1047: grid->setSpacing(2);
1052: grid->addWidget(cornerLabel, 0, 0);
1059: grid->addWidget(chLabel, 0, ch);
1071: grid->addWidget(nameLabel, row, 0);
1078: cellLayout->setContentsMargins(0, 0, 0, 0);
1079: cellLayout->setSpacing(1);
1084: lockBtn->setFixedSize(28, 20);
1098: timerBtn->setFixedSize(28, 16);
1110: cellLayout->addWidget(lockBtn, 0, Qt::AlignCenter);
1111: cellLayout->addWidget(timerBtn, 0, Qt::AlignCenter);
1113: grid->addWidget(cellWidget, row, ch, Qt::AlignCenter);
1125: grid->addWidget(allLabel, row, 0);
1130: btn->setFixedSize(28, 20);
1140: grid->addWidget(btn, row, ch, Qt::AlignCenter);
1156: this->serverLayout->addWidget(this->channelLockGrid);
1245: button->setToolTip(QString());
1445: this->labelServerFailure->setToolTip(this->standingFailures.tooltip(nameServers));
```
