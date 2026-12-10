# MainWindow

Source: `src/Widgets/MainWindow.ui`

## Window

- Root class: `QMainWindow`
- Default size (Designer geometry): 1460x950
- Window title: "CasparCG Client"

## Layout tree

- `QMainWindow` **MainWindow**: geom 0,0 1460x950, windowTitle "CasparCG Client"
  - `QWidget` **centralWidget**
    - `QVBoxLayout` **verticalLayout**: leftMargin 4, topMargin 4, rightMargin 4, bottomMargin 4
      - `QSplitter` **splitterVertical**: policy Expanding/Preferred stretch 1/0, orientation Horizontal
        - `QWidget` **layoutWidget1**
          - `QVBoxLayout` **verticalLayoutLeft**: spacing 4
            - `AudioLevelsWidget` **widgetAudioLevels**: min 200x130, policy Preferred/Fixed
            - `PreviewWidget` **widgetPreview**: min 200x186, policy Preferred/Fixed
            - `LibraryWidget` **widgetLibrary**: min 200x0
        - `QWidget` **layoutWidget2**
          - `QVBoxLayout` **verticalLayoutMiddle**: spacing 4
            - `DurationWidget` **widgetDuration**: min 200x190, policy Preferred/Fixed
            - `QSplitter` **splitterHorizontal**: min 0x177, policy Preferred/MinimumExpanding stretch 1/0, orientation Vertical
              - `RundownWidget` **widgetRundown**: min 200x0, policy Preferred/Preferred stretch 0/1
              - `ActionWidget` **widgetAction**: min 200x200, policy Preferred/MinimumExpanding
        - `QWidget` **layoutWidget3**
          - `QVBoxLayout` **verticalLayoutRight**: spacing 4
            - `ServerStatusPanelWidget` **widgetServerStatus**: min 200x0, policy Preferred/Preferred
            - `ActivityPanelWidget` **widgetActivity**: min 200x0, policy Preferred/Preferred
            - `TriggerBanksPanelWidget` **widgetTriggerBanks**: min 200x0, policy Preferred/Preferred
            - `LiveWidget` **widgetLive**: min 200x186, policy Preferred/Fixed
            - `InspectorWidget` **widgetInspector**: min 200x0, policy Preferred/MinimumExpanding stretch 0/1
  - `QStatusBar` **statusbar**: min 0x0, sizeGripEnabled True
  - `QAction` **actionExit**: text "Exit"
  - `QAction` **actionSettings**: text "Settings"

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`MainWindow.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
141: this->setWindowTitle(this->applicationTitle);
296: box.setWindowTitle("Recover Rundowns");
317: button->setFocusPolicy(Qt::NoFocus);
461: armTimeTriggers->setToolTip("Items with a Fire at time (Inspector) play when it comes, every day. Off at every start.");
521: this->sheetCacheBypassAction->setToolTip(
552: bugReportNote->setToolTip("The report reads the Windows event log and crash folders and zips with PowerShell.");
555: collectAction->setToolTip("Not available on this system yet: it needs Windows.");
567: w->setFixedHeight(0);
568: w->setMaximumHeight(0);
661: this->setWindowTitle(QString("%1").arg(this->applicationTitle));
663: this->setWindowTitle(QString("%1 - %2").arg(this->applicationTitle).arg(event.getPath()));
1305: this->previewBorderOverlay->setGeometry(Ui::MainWindow::centralWidget->rect());
1358: this->lockBorderOverlay->setGeometry(Ui::MainWindow::centralWidget->rect());
1366: this->lockBorderLabel->setGeometry((borderW - labelW) / 2, 3, labelW, labelH);
1379: this->previewBorderOverlay->setGeometry(Ui::MainWindow::centralWidget->rect());
1382: this->lockBorderOverlay->setGeometry(Ui::MainWindow::centralWidget->rect());
1387: this->lockBorderLabel->setGeometry((borderW - labelW) / 2, 3, labelW, labelH);
1607: outline->setGeometry(row->rect());
1753: w->parentWidget()->layout()->removeWidget(w);
1760: splitterHorizontal->parentWidget()->layout()->removeWidget(splitterHorizontal);
1767: widgetSimpleMode->parentWidget()->layout()->removeWidget(widgetSimpleMode);
1841: layout->addStretch();
1851: w->setFixedHeight(compactH);
1852: layout->addWidget(w, 0);
1860: w->setMinimumHeight(0);
1861: w->setMaximumHeight(QWIDGETSIZE_MAX);
1864: w->setSizePolicy(sp);
1865: layout->addWidget(w, 1);
1876: w->setFixedHeight(fitPanelHeight(hStr.toInt(), columnScale));
1878: layout->addWidget(w, 0);
1881: layout->addWidget(handle);
1889: w->setFixedHeight(fitPanelHeight(h, columnScale));
1890: layout->addWidget(w, 0);
1895: w->setMinimumHeight(minH);
1910: layout->setContentsMargins(0, 0, 0, 0);
1912: layout->setSpacing(5);
1914: layout->setSpacing(4);
1918: layout->addStretch();
2076: layout->setContentsMargins(0, 0, 0, 0);
2077: layout->setSpacing(4);
2080: layout->addWidget(widgetSimpleMode);
2086: layout->addWidget(splitterHorizontal);
2090: splitterVertical->addWidget(container);
2127: cellLayout->setContentsMargins(0, 0, 0, 0);
2128: cellLayout->setSpacing(0);
2137: cellLayout->addWidget(w, 0);
2142: w->setMinimumHeight(0);
2143: w->setMaximumHeight(QWIDGETSIZE_MAX);
2146: w->setSizePolicy(sp);
2147: cellLayout->addWidget(w, 1);
2150: cellLayout->addWidget(handle);
2158: cell->setFixedHeight(fitPanelHeight(
2168: w->setMinimumHeight(0);
2169: w->setMaximumHeight(QWIDGETSIZE_MAX);
2172: w->setSizePolicy(sp);
2173: cellLayout->addWidget(w, 1);
2181: w->setFixedHeight(fitPanelHeight(
2184: cellLayout->addWidget(w, 0);
2187: cellLayout->addWidget(handle);
2195: w->setFixedHeight(h);
2196: cellLayout->addWidget(w, 0);
2202: w->setMinimumHeight(minH);
2214: gridLayout->setContentsMargins(0, 0, 0, 0);
2252: gridLayout->addWidget(cell, gridRow, startCol, 1, colSpan);
2309: segSplitter->addWidget(seg);
2315: segSplitter->addWidget(new QWidget());
2319: segSplitter->addWidget(new QWidget());
2323: gridLayout->addWidget(segSplitter, gridRow, 0, 1, numCols);
2351: splitterVertical->addWidget(compound);
2371: emptyLayout->setContentsMargins(0, 0, 0, 0);
2372: emptyLayout->addStretch();
2373: splitterVertical->addWidget(container);
2383: splitterVertical->addWidget(container);
2398: splitterVertical->setStretchFactor(splitterIdx,
2430: this->setMaximumSize(available.size());
2435: this->resize(qMin(this->width(), available.width()),
```
