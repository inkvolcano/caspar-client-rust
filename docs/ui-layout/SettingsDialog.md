# SettingsDialog

Source: `src/Widgets/SettingsDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 700x740
- Minimum size: 500x400
- Maximum size: ∞x∞
- Window title: "Settings"

## Layout tree

- `QDialog` **SettingsDialog**: geom 0,0 700x740, min 500x400, windowTitle "Settings"
  - `QTabWidget` **tabWidgetSettings**: geom 11,11 678x681, focusPolicy NoFocus, currentIndex 0
    - `QWidget` **tabGeneral**: title "General"
    - `QWidget` **tabLiveStream**: title "Live Stream"
      - `Line` **lineLiveStream**: geom 100,20 555x1, orientation Horizontal
      - `QSpinBox` **spinBoxQuality**: geom 200,77 81x22, minimum 0, maximum 100, singleStep 1, value 75
      - `QComboBox` **comboBoxLogLevel**: geom 514,37 120x20, policy Expanding/Fixed
      - `QLabel` **labelNetworkCache**: geom 80,114 111x20, text "Network cache:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelPercent**: geom 289,81 31x16, text "%"
      - `QLabel` **labelQuality**: geom 80,79 111x20, text "Quality:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelLiveStream**: geom 10,12 81x16, text "Live Stream", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelLogLevel**: geom 364,38 141x20, text "Player log level:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelStreamPort**: geom 454,114 51x20, text "Port:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QCheckBox` **checkBoxDisableAudioInStream**: geom 110,40 211x17, focusPolicy NoFocus, text "Disable audio in live stream"
      - `QLineEdit` **lineEditStreamPort**: geom 514,112 120x20, focusPolicy ClickFocus, placeholderText "9250"
      - `QSpinBox` **spinBoxNetworkCache**: geom 200,112 81x22, minimum 0, maximum 9999, singleStep 100, value 200
      - `QLabel` **labelMilliseconds**: geom 288,116 81x16, text "milliseconds"
    - `QWidget` **tabDevices**: title "Servers"
      - `QTreeWidget` **treeWidgetDevice**: geom 110,42 535x561, rootIsDecorated False, uniformRowHeights True, headerDefaultSectionSize 150, headerShowSortIndicator False, columns ["Id", "Icon", "Name", "Address", "Port", "Description", "Username", "Password", "Version", "Shadow", "Channels", "Channel Formats", "Preview Channel", "Locked Channel"]
      - `QToolButton` **toolButtonRemoveDevice**: geom 149,616 33x22, min 33x22, font {"weight": "75", "bold": "true"}
      - `QToolButton` **toolButtonAddDevice**: geom 110,616 33x22, min 33x22, font {"weight": "75", "bold": "true"}
      - `Line` **lineCasparCG**: geom 100,20 555x1, orientation Horizontal
      - `QLabel` **labelCasparCG**: geom 10,12 81x16, text "CasparCG", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QToolButton` **toolButtonImportDevice**: geom 612,616 33x22, min 33x22, font {"weight": "75", "bold": "true"}
    - `QWidget` **tabGpi**: title "GPI"
      - `QLabel` **labelGpiInput**: geom 10,104 81x16, text "GPI Input", alignment AlignRight|AlignTrailing|AlignVCenter
      - `Line` **lineGpiInput**: geom 100,112 555x1, orientation Horizontal
      - `QLabel` **labelGpiInput1**: geom 100,131 81x20, text "GPI Input 1:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput2**: geom 100,161 81x20, text "GPI Input 2:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput3**: geom 100,191 81x20, text "GPI Input 3:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput4**: geom 100,221 81x20, text "GPI Input 4:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput5**: geom 100,251 81x20, text "GPI Input 5:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput6**: geom 100,281 81x20, text "GPI Input 6:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput7**: geom 100,311 81x20, text "GPI Input 7:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiInput8**: geom 100,341 81x20, text "GPI Input 8:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QComboBox` **comboBoxAction1**: geom 200,130 131x20, policy Expanding/Fixed, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction2**: geom 200,160 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction3**: geom 200,190 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction4**: geom 200,220 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction5**: geom 200,250 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction6**: geom 200,280 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction7**: geom 200,310 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `QComboBox` **comboBoxAction8**: geom 200,340 131x20, policy Expanding/Fixed, currentIndex 0, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel"]
      - `Line` **lineGpiOutput**: geom 100,380 555x1, orientation Horizontal
      - `QLabel` **labelGpiOutput**: geom 10,372 81x16, text "GPI Output", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QComboBox` **comboBoxGpiVoltageChange1**: geom 358,130 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange2**: geom 358,160 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange3**: geom 358,190 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange4**: geom 358,220 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange5**: geom 358,250 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange6**: geom 358,280 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange7**: geom 358,310 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpiVoltageChange8**: geom 358,340 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QLabel` **labelGpiOutput1**: geom 100,400 81x20, text "GPI Output 1:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput2**: geom 100,430 81x20, text "GPI Output 2:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput3**: geom 100,460 81x20, text "GPI Output 3:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput4**: geom 100,490 81x20, text "GPI Output 4:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput5**: geom 100,520 81x20, text "GPI Output 5:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput6**: geom 100,550 81x20, text "GPI Output 6:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput7**: geom 100,580 81x20, text "GPI Output 7:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiOutput8**: geom 100,610 81x20, text "GPI Output 8:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QComboBox` **comboBoxGpoVoltageChange3**: geom 200,459 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange8**: geom 200,609 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange2**: geom 200,429 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange1**: geom 200,399 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange6**: geom 200,549 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange7**: geom 200,579 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange5**: geom 200,519 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QComboBox` **comboBoxGpoVoltageChange4**: geom 200,489 131x20, policy Expanding/Fixed, items ["Rising Edge", "Falling Edge"]
      - `QLabel` **labelGpiDevice**: geom 10,12 81x16, text "GPI Device", alignment AlignRight|AlignTrailing|AlignVCenter
      - `Line` **lineGpiDevice**: geom 100,20 555x1, orientation Horizontal
      - `QLabel` **labelMilliseconds1**: geom 522,402 81x16, text "milliseconds"
      - `QLabel` **labelPulseLength1**: geom 341,400 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QSpinBox` **spinBoxPulseLength1**: geom 432,399 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelMilliseconds2**: geom 522,432 81x16, text "milliseconds"
      - `QLabel` **labelPulseLength2**: geom 341,430 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QSpinBox` **spinBoxPulseLength2**: geom 432,429 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelPulseLength3**: geom 341,460 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QSpinBox` **spinBoxPulseLength3**: geom 432,459 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelMilliseconds3**: geom 522,462 81x16, text "milliseconds"
      - `QLabel` **labelPulseLength4**: geom 341,490 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QSpinBox` **spinBoxPulseLength4**: geom 432,489 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelMilliseconds4**: geom 522,492 81x16, text "milliseconds"
      - `QSpinBox` **spinBoxPulseLength5**: geom 432,519 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelPulseLength5**: geom 341,550 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelMilliseconds5**: geom 522,522 81x16, text "milliseconds"
      - `QLabel` **labelMilliseconds6**: geom 522,552 81x16, text "milliseconds"
      - `QSpinBox` **spinBoxPulseLength6**: geom 432,549 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelPulseLength6**: geom 341,580 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QSpinBox` **spinBoxPulseLength7**: geom 432,579 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelPulseLength7**: geom 341,520 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelMilliseconds7**: geom 522,582 81x16, text "milliseconds"
      - `QSpinBox` **spinBoxPulseLength8**: geom 432,609 81x22, minimum 1, maximum 10000, value 50
      - `QLabel` **labelMilliseconds8**: geom 522,612 81x16, text "milliseconds"
      - `QLabel` **labelPulseLength8**: geom 341,610 81x20, text "Pulse Length:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiSerialPort**: geom 100,39 81x20, text "Serial Port:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelGpiBaudRate**: geom 100,75 81x20, text "Baud Rate:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QComboBox` **comboBoxGpiBaudRate**: geom 200,73 131x20, policy Expanding/Fixed, items ["9600", "115200"]
      - `QLineEdit` **lineEditSerialPort**: geom 200,38 131x20, focusPolicy ClickFocus, text "COM1"
    - `QWidget` **tabOsc**: title "OSC"
      - `QLineEdit` **lineEditOscInputMonitorPort**: geom 210,77 113x20, focusPolicy ClickFocus, placeholderText "3250"
      - `Line` **lineOscInput**: geom 100,20 555x1, orientation Horizontal
      - `QLabel` **labelOscInput**: geom 10,12 81x16, text "OSC Input", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelOscInputMonitorPort**: geom 110,78 91x20, text "UDP Port:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `Line` **lineOscOutput**: geom 100,220 555x1, orientation Horizontal
      - `QLabel` **labelOscOutput**: geom 10,210 81x16, text "OSC Output", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QTreeWidget` **treeWidgetOscOutput**: geom 110,240 535x251, rootIsDecorated False, uniformRowHeights True, headerDefaultSectionSize 150, headerShowSortIndicator False, columns ["Id", "Icon", "Name", "Address", "Port", "Description"]
      - `QToolButton` **toolButtonAddOscOutput**: geom 110,503 33x22, min 33x22, font {"weight": "75", "bold": "true"}
      - `QToolButton` **toolButtonRemoveOscOutput**: geom 149,503 33x22, min 33x22, font {"weight": "75", "bold": "true"}
      - `QCheckBox` **checkBoxEnableOscInputControl**: geom 110,120 201x17, focusPolicy NoFocus, text "Enable OSC Control"
      - `QLineEdit` **lineEditOscInputControlPort**: geom 210,157 113x20, focusPolicy ClickFocus, placeholderText "6250"
      - `QLabel` **labelOscInputControlPort**: geom 60,158 141x20, text "UDP Port:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QCheckBox` **checkBoxEnableOscInputMonitor**: geom 110,40 210x17, focusPolicy NoFocus, text "Enable OSC Monitor"
      - `QLabel` **labelOscInputWebSocketPort**: geom 350,158 141x20, text "Web Socket Port:", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QCheckBox` **checkBoxEnableOscInputWebSocket**: geom 358,120 291x17, focusPolicy NoFocus, text "Enable OSC Control through Web Socket"
      - `QLineEdit` **lineEditOscInputWebSocketPort**: geom 500,157 113x20, focusPolicy ClickFocus, placeholderText "4250"
  - `QPushButton` **pushButtonOk**: geom 614,706 75x22, focusPolicy NoFocus, text "&OK"
  - `QLabel` **labelSettingsInformation**: geom 10,695 591x16, text "* It is recommended you restart CasparCG Client for the changes to take effect"

## Tab order (explicit)

1. `lineEditSerialPort`
2. `comboBoxGpiBaudRate`
3. `comboBoxAction1`
4. `comboBoxGpiVoltageChange1`
5. `comboBoxAction2`
6. `comboBoxGpiVoltageChange2`
7. `comboBoxAction3`
8. `comboBoxGpiVoltageChange3`
9. `comboBoxAction4`
10. `comboBoxGpiVoltageChange4`
11. `comboBoxAction5`
12. `comboBoxGpiVoltageChange5`
13. `comboBoxAction6`
14. `comboBoxGpiVoltageChange6`
15. `comboBoxAction7`
16. `comboBoxGpiVoltageChange7`
17. `comboBoxAction8`
18. `comboBoxGpiVoltageChange8`
19. `comboBoxGpoVoltageChange1`
20. `spinBoxPulseLength1`
21. `comboBoxGpoVoltageChange2`
22. `spinBoxPulseLength2`
23. `comboBoxGpoVoltageChange3`
24. `spinBoxPulseLength3`
25. `comboBoxGpoVoltageChange4`
26. `spinBoxPulseLength4`
27. `comboBoxGpoVoltageChange5`
28. `spinBoxPulseLength5`
29. `comboBoxGpoVoltageChange6`
30. `spinBoxPulseLength6`
31. `comboBoxGpoVoltageChange7`
32. `spinBoxPulseLength7`
33. `comboBoxGpoVoltageChange8`
34. `spinBoxPulseLength8`
35. `toolButtonAddDevice`
36. `toolButtonRemoveDevice`

## Tooltips

| Widget | Tooltip |
|---|---|
| `toolButtonRemoveDevice` | Remove CasparCG Server |
| `toolButtonAddDevice` | Add CasparCG Server |
| `toolButtonImportDevice` | Import CasparCG Servers |
| `toolButtonAddOscOutput` | Add OSC Output |
| `toolButtonRemoveOscOutput` | Remove OSC Output |

## Overrides in code (`SettingsDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
104: outer->setContentsMargins(0, 0, 0, 0);
109: outer->addWidget(scroll);
119: grid->setContentsMargins(10, 18, 10, 10);
126: row->setContentsMargins(10, 18, 10, 10);
127: row->setSpacing(8);
132: box->setContentsMargins(10, 18, 10, 10);
133: box->setSpacing(8);
163: this->setMinimumSize(500, 400);
164: this->setMaximumSize(16777215, 16777215);
168: mainLayout->setContentsMargins(11, 11, 11, 11);
169: mainLayout->setSpacing(6);
176: this->buttonResetSection->setFocusPolicy(Qt::NoFocus);
177: this->buttonResetSection->setToolTip("Puts the settings in the section on screen back to how a new installation has them.");
179: topBar->addWidget(this->buttonResetSection);
180: topBar->addStretch();
182: this->buttonCancel->setFocusPolicy(Qt::NoFocus);
184: topBar->addWidget(this->buttonCancel);
186: topBar->addWidget(this->pushButtonOk);
187: mainLayout->addLayout(topBar);
221: container->setMinimumSize(maxRight, maxBottom + 10);
227: tabLayout->setContentsMargins(0, 0, 0, 0);
228: tabLayout->addWidget(scrollArea);
233: mainLayout->addWidget(this->tabWidgetSettings, 1);
237: mainLayout->addWidget(this->labelSettingsInformation);
301: this->lineEditStreamPort->setPlaceholderText(QString("%1").arg(Stream::DEFAULT_PORT));
317: parametersLabel->setGeometry(80, 145, 111, 20);
320: this->lineEditStreamParameters->setGeometry(200, 145, 434, 20);
321: this->lineEditStreamParameters->setFocusPolicy(Qt::ClickFocus);
324: this->lineEditStreamParameters->setPlaceholderText("empty = the built-in parameters");
325: this->lineEditStreamParameters->setToolTip(
332: presetLabel->setGeometry(80, 172, 111, 20);
335: this->comboBoxStreamPreset->setGeometry(200, 172, 434, 22);
355: presetHelp->setGeometry(200, 198, 434, 18);
363: this->lineEditOscInputMonitorPort->setPlaceholderText(QString("%1").arg(Osc::DEFAULT_MONITOR_PORT));
368: this->lineEditOscInputControlPort->setPlaceholderText(QString("%1").arg(Osc::DEFAULT_CONTROL_PORT));
373: this->lineEditOscInputWebSocketPort->setPlaceholderText(QString("%1").arg(Osc::DEFAULT_WEBSOCKET_PORT));
387: tabLayoutVBox->addWidget(this->layoutPresetBar);
390: tabLayoutVBox->addWidget(this->layoutEditor);
403: psGrid->addWidget(new QLabel("Panel", panelSizingGroup), 0, 0);
404: psGrid->addWidget(new QLabel("Size Mode", panelSizingGroup), 0, 1);
427: psGrid->addWidget(new QLabel(p.displayName, panelSizingGroup), psRow, 0);
446: psGrid->addWidget(combo, psRow, 1);
452: tabLayoutVBox->addWidget(panelSizingGroup);
459: tabLayoutVBox->addWidget(this->checkBoxShowEmptyPanels);
465: this->checkBoxShowLegacyPanels->setToolTip(
471: tabLayoutVBox->addWidget(this->checkBoxShowLegacyPanels);
509: this->tabWidgetSettings->addTab(layoutScroll, "Layout");
516: smVBox->addWidget(new QLabel("Panel layout used while Simple Mode is active (View \xe2\x86\x92 Simple Mode):", smContent));
518: smVBox->addWidget(this->simpleLayoutPresetBar);
521: smVBox->addWidget(this->simpleLayoutEditor, 1);
530: smOptionsRow->addWidget(this->checkBoxSimplePlayStop);
534: this->checkBoxSimplePreview->setToolTip(
538: smOptionsRow->addWidget(this->checkBoxSimplePreview);
540: smOptionsRow->addStretch();
541: smVBox->addWidget(smButtonsGroup);
549: this->tabWidgetSettings->addTab(tabSimpleMode, "Simple Mode");
561: sheetsGrid->addWidget(new QLabel("Service URL:", sheetsCacheGroup), 0, 0);
563: this->lineEditSheetsCacheUrl->setPlaceholderText("http://localhost:3000/local_server.php");
564: this->lineEditSheetsCacheUrl->setToolTip(
569: sheetsGrid->addWidget(this->lineEditSheetsCacheUrl, 0, 1);
571: sheetsGrid->addWidget(new QLabel("Reads per minute:", sheetsCacheGroup), 1, 0);
574: this->spinBoxSheetsQuota->setToolTip(
578: sheetsGrid->addWidget(this->spinBoxSheetsQuota, 1, 1, Qt::AlignLeft);
580: sheetsVBox->addWidget(sheetsCacheGroup);
590: this->checkBoxHostSheetCache->setToolTip(
595: hostGrid->addWidget(this->checkBoxHostSheetCache, 0, 0, 1, 3);
597: hostGrid->addWidget(new QLabel("Port:", sheetsHostGroup), 1, 0);
602: hostGrid->addWidget(this->spinBoxSheetCachePort, 1, 1, Qt::AlignLeft);
604: hostGrid->addWidget(new QLabel("Cache folder:", sheetsHostGroup), 2, 0);
606: this->lineEditSheetCacheDir->setPlaceholderText(QCoreApplication::applicationDirPath() + "/sheets_data");
607: this->lineEditSheetCacheDir->setToolTip(
614: hostGrid->addWidget(this->lineEditSheetCacheDir, 2, 1, 1, 2);
617: this->checkBoxSheetCacheBypass->setToolTip(
623: hostGrid->addWidget(this->checkBoxSheetCacheBypass, 3, 0, 1, 3);
628: this->buttonClearSheetCache->setFixedHeight(22);
629: this->buttonClearSheetCache->setFocusPolicy(Qt::NoFocus);
630: this->buttonClearSheetCache->setToolTip(
643: confirm.setWindowTitle("Clear Sheet Cache");
667: hostGrid->addWidget(this->buttonClearSheetCache, 4, 0, 1, 3, Qt::AlignLeft);
672: sheetsVBox->addWidget(sheetsHostGroup);
684: projectsVBox->addWidget(new QLabel(
692: projectsVBox->addWidget(this->sheetProjectsBox);
695: rescanProjects->setFixedHeight(20);
696: rescanProjects->setFocusPolicy(Qt::NoFocus);
701: projectsVBox->addWidget(rescanProjects, 0, Qt::AlignLeft);
703: sheetsVBox->addWidget(sheetsProjectsGroup);
711: warmGrid->addWidget(new QLabel("Treat a tab as stale after:", sheetsWarmGroup), 0, 0);
715: this->spinBoxWarmStale->setToolTip(
719: warmGrid->addWidget(this->spinBoxWarmStale, 0, 1, Qt::AlignLeft);
721: warmGrid->addWidget(new QLabel("Space refreshes by:", sheetsWarmGroup), 1, 0);
726: this->spinBoxWarmSpacing->setToolTip(
730: warmGrid->addWidget(this->spinBoxWarmSpacing, 1, 1, Qt::AlignLeft);
732: warmGrid->addWidget(new QLabel(
737: sheetsVBox->addWidget(sheetsWarmGroup);
743: strainVBox->addWidget(new QLabel(
750: strainRow->addWidget(new QLabel("Report to URL:", sheetsStrainGroup));
752: this->lineEditSheetsStrainUrl->setPlaceholderText("leave empty to publish nothing");
753: this->lineEditSheetsStrainUrl->setToolTip(
758: strainRow->addWidget(this->lineEditSheetsStrainUrl, 1);
759: strainVBox->addLayout(strainRow);
761: sheetsVBox->addWidget(sheetsStrainGroup);
762: sheetsVBox->addStretch();
764: this->tabWidgetSettings->addTab(tabSheets, "Sheets");
794: templatesVBox->addWidget(templatesIntro);
801: this->checkBoxTemplatePush->setToolTip(
806: pushGrid->addWidget(this->checkBoxTemplatePush, 0, 0, 1, 3);
808: pushGrid->addWidget(new QLabel("Token:", pushGroup), 1, 0);
810: this->lineEditTemplatePushToken->setPlaceholderText("press Generate");
811: this->lineEditTemplatePushToken->setToolTip(
814: pushGrid->addWidget(this->lineEditTemplatePushToken, 1, 1);
817: generateToken->setFixedHeight(22);
818: generateToken->setFocusPolicy(Qt::NoFocus);
823: pushGrid->addWidget(generateToken, 1, 2);
825: pushGrid->addWidget(new QLabel("Install into:", pushGroup), 2, 0);
828: this->lineEditTemplatePushPath->setPlaceholderText(TemplateInstaller::templatesRoot());
829: this->lineEditTemplatePushPath->setToolTip(
832: pushGrid->addWidget(this->lineEditTemplatePushPath, 2, 1, 1, 2);
834: pushGrid->addWidget(new QLabel(
840: templatesVBox->addWidget(pushGroup);
850: this->checkBoxRelayEnabled->setToolTip(
855: relayGrid->addWidget(this->checkBoxRelayEnabled, 0, 0, 1, 4);
857: relayGrid->addWidget(new QLabel("Source:", relayGroup), 1, 0);
859: this->lineEditRelayUrl->setPlaceholderText("https://example.com/relay/relay.php   or   github:owner/repo");
860: this->lineEditRelayUrl->setToolTip(
866: relayGrid->addWidget(this->lineEditRelayUrl, 1, 1, 1, 3);
868: relayGrid->addWidget(new QLabel("Token:", relayGroup), 2, 0);
870: this->lineEditRelayToken->setPlaceholderText("read-only token for whichever source is above");
871: this->lineEditRelayToken->setToolTip(
876: relayGrid->addWidget(this->lineEditRelayToken, 2, 1, 1, 3);
888: relayGrid->addWidget(tokenHelp, 3, 1, 1, 3);
890: relayGrid->addWidget(new QLabel("Check every:", relayGroup), 4, 0);
895: relayGrid->addWidget(this->spinBoxRelayPoll, 4, 1);
899: relayExtra->addWidget(new QLabel("Files per check:", relayGroup));
903: this->spinBoxRelayFilesPerPoll->setToolTip("At most this many files are fetched per check; the rest follow on the next.");
904: relayExtra->addWidget(this->spinBoxRelayFilesPerPoll);
906: relayExtra->addWidget(new QLabel("GitHub API:", relayGroup));
908: this->lineEditRelayGitHubApi->setPlaceholderText("https://api.github.com");
909: this->lineEditRelayGitHubApi->setToolTip("Empty for github.com. A GitHub Enterprise Server: https://<host>/api/v3.\n"
911: relayExtra->addWidget(this->lineEditRelayGitHubApi, 1);
912: relayGrid->addLayout(relayExtra, 4, 2, 1, 2);
917: relayGrid->addWidget(new QLabel("Packs:", relayGroup), 5, 0, Qt::AlignTop);
920: this->listRelayPacks->setMaximumHeight(120);
921: this->listRelayPacks->setToolTip(
924: relayGrid->addWidget(this->listRelayPacks, 5, 1, 1, 2);
927: relayGetPacks->setFixedHeight(22);
928: relayGetPacks->setFocusPolicy(Qt::NoFocus);
929: relayGetPacks->setToolTip("Ask the source which packs it has. Installs nothing.");
930: relayGrid->addWidget(relayGetPacks, 5, 3, Qt::AlignTop);
935: relayGrid->addWidget(this->labelRelayPacks, 6, 1, 1, 3);
954: this->checkBoxRelayPacksLocal->setToolTip(
959: relayGrid->addWidget(this->checkBoxRelayPacksLocal, 7, 1, 1, 3);
965: relayGrid->addWidget(this->labelRelayStatus, 11, 0, 1, 4);
968: relayTest->setFixedHeight(22);
969: relayTest->setFocusPolicy(Qt::NoFocus);
970: relayTest->setToolTip("Reach the source and say what it is. Writes nothing.");
971: relayGrid->addWidget(relayTest, 8, 2);
974: relayCheck->setFixedHeight(22);
975: relayCheck->setFocusPolicy(Qt::NoFocus);
976: relayCheck->setToolTip("Check now and install anything that differs.");
977: relayGrid->addWidget(relayCheck, 8, 3);
979: relayGrid->addWidget(new QLabel(
986: relayGrid->addWidget(new QLabel(
1066: templatesVBox->addWidget(relayGroup);
1077: this->checkBoxRelayMaster->setToolTip(
1082: masterGrid->addWidget(this->checkBoxRelayMaster, 0, 0, 1, 4);
1084: masterGrid->addWidget(new QLabel("Write token:", masterGroup), 1, 0);
1086: this->lineEditRelayPushToken->setPlaceholderText("a second GitHub token with Contents: read and write - not the pull token");
1087: this->lineEditRelayPushToken->setToolTip(
1090: masterGrid->addWidget(this->lineEditRelayPushToken, 1, 1, 1, 3);
1100: masterGrid->addWidget(masterHelp, 2, 1, 1, 3);
1103: relayPush->setFixedHeight(22);
1104: relayPush->setFocusPolicy(Qt::NoFocus);
1105: relayPush->setToolTip("Read the repository, show what differs, ask for a commit message, then send.");
1106: masterGrid->addWidget(relayPush, 3, 3);
1110: masterGrid->addWidget(this->labelRelayPush, 4, 0, 1, 4);
1181: templatesVBox->addWidget(masterGroup);
1192: checkInGrid->addWidget(new QLabel("Report to:", checkInGroup), 0, 0);
1194: this->lineEditRelayCheckInUrl->setPlaceholderText(
1196: this->lineEditRelayCheckInUrl->setToolTip(
1204: checkInGrid->addWidget(this->lineEditRelayCheckInUrl, 0, 1, 1, 3);
1206: checkInGrid->addWidget(new QLabel("Download token:", checkInGroup), 1, 0);
1208: this->lineEditRelayCheckInToken->setPlaceholderText(
1210: this->lineEditRelayCheckInToken->setToolTip(
1218: checkInGrid->addWidget(this->lineEditRelayCheckInToken, 1, 1, 1, 3);
1220: checkInGrid->addWidget(new QLabel("Report at least every:", checkInGroup), 2, 0);
1226: this->spinBoxRelayHeartbeat->setToolTip(
1233: checkInGrid->addWidget(this->spinBoxRelayHeartbeat, 2, 1);
1236: checkInTest->setFixedHeight(22);
1237: checkInTest->setFocusPolicy(Qt::NoFocus);
1238: checkInTest->setToolTip(
1241: checkInGrid->addWidget(checkInTest, 2, 3);
1243: checkInGrid->addWidget(new QLabel(
1251: checkInGrid->addWidget(this->labelCheckInStatus, 4, 0, 1, 4);
1279: templatesVBox->addWidget(checkInGroup);
1291: updateGrid->setContentsMargins(12, 8, 12, 8);
1296: updateGrid->addWidget(new QLabel("Update source:", updateGroup), 0, 0);
1302: this->comboUpdateSource->setToolTip(
1309: updateGrid->addWidget(this->comboUpdateSource, 0, 1, 1, 2);
1311: updateGrid->addWidget(new QLabel("Update token:", updateGroup), 1, 0);
1313: this->lineEditUpdateToken->setPlaceholderText("only needed if that repository is private");
1314: this->lineEditUpdateToken->setToolTip(
1318: updateGrid->addWidget(this->lineEditUpdateToken, 1, 1, 1, 2);
1320: updateGrid->addWidget(new QLabel(
1327: updateCheck->setFixedHeight(22);
1328: updateCheck->setFocusPolicy(Qt::NoFocus);
1329: updateCheck->setToolTip("The same as Help -> Check for Updates.");
1334: updateGrid->addWidget(updateCheck, 2, 2);
1336: templatesVBox->addWidget(updateGroup);
1338: templatesVBox->addStretch();
1340: this->tabWidgetSettings->addTab(tabTemplates, "Templates");
1524: inner->addTab(p.widget, p.title);
1527: this->sectionStack->addWidget(page);
1539: this->sectionStack->addWidget(it.value());
1545: this->settingsSearch->setPlaceholderText("Search settings");
1546: this->settingsSearch->setClearButtonEnabled(true);
1551: this->navStack->addWidget(this->sectionList);
1552: this->navStack->addWidget(this->searchResults);
1555: left->setFixedWidth(190);
1557: leftLayout->setContentsMargins(0, 0, 0, 0);
1558: leftLayout->setSpacing(6);
1559: leftLayout->addWidget(this->settingsSearch);
1560: leftLayout->addWidget(this->navStack, 1);
1564: bodyLayout->setContentsMargins(0, 0, 0, 0);
1565: bodyLayout->setSpacing(10);
1566: bodyLayout->addWidget(left);
1567: bodyLayout->addWidget(this->sectionStack, 1);
1574: main->insertWidget(at >= 0 ? at : 1, body, 1);
1575: main->removeWidget(this->tabWidgetSettings);
1655: this->labelSettingsInformation->setMinimumHeight(0);
1656: this->labelSettingsInformation->setMaximumHeight(16777215);
1663: resize(qMax(width(), 1000), qMax(height(), 740));
1735: widget->setToolTip(widget->toolTip() + (widget->toolTip().isEmpty() ? "" : "\n") +
1799: tag.widget->setToolTip(changed ? (tip.isEmpty() ? note : tip + "\n" + note) : tip);
1976: item->setToolTip(line);
2077: page.grid->setContentsMargins(10, 10, 10, 10);
2132: grid->addWidget(label, row, 0, 1, 4);
2135: line->setFixedHeight(1);
2137: grid->addWidget(line, row, 0, 1, 4);
2145: grid->addWidget(label, row, 0);
2153: swatch->setFixedSize(60, 22);
2155: grid->addWidget(swatch, row, 1);
2157: btn->setFixedSize(30, 22);
2158: btn->setFocusPolicy(Qt::NoFocus);
2159: grid->addWidget(btn, row, 2);
2170: addLabel(text)->setToolTip(tip);
2178: box->setToolTip(tip);
2179: box->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2180: grid->addWidget(box, row, 1);
2194: addLabel(text)->setToolTip(tip);
2204: box->setToolTip(tip);
2205: box->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2206: grid->addWidget(box, row, 1);
2219: addLabel(text)->setToolTip(tip);
2221: edit->setPlaceholderText(placeholder);
2222: edit->setToolTip(tip);
2223: grid->addWidget(edit, row, 1, 1, 3);
2240: this->checkBoxFullscreen->setFocusPolicy(Qt::NoFocus);
2241: grid->addWidget(this->checkBoxFullscreen, row, 1, 1, 3);
2247: this->comboBoxTheme->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2248: grid->addWidget(this->comboBoxTheme, row, 1);
2254: grid->addWidget(this->spinBoxFontSize, row, 1);
2255: grid->addWidget(new QLabel("pixels"), row, 2);
2259: this->checkBoxUseDropFrameNotation->setFocusPolicy(Qt::NoFocus);
2260: grid->addWidget(this->checkBoxUseDropFrameNotation, row, 1, 1, 3);
2266: this->checkBoxAutoRefresh->setFocusPolicy(Qt::NoFocus);
2267: grid->addWidget(this->checkBoxAutoRefresh, row, 1, 1, 3);
2272: grid->addWidget(this->labelInterval, row, 0);
2276: grid->addWidget(this->spinBoxRefreshInterval, row, 1);
2278: grid->addWidget(this->labelSeconds, row, 2);
2282: this->checkBoxShowThumbnailTooltip->setFocusPolicy(Qt::NoFocus);
2283: grid->addWidget(this->checkBoxShowThumbnailTooltip, row, 1, 1, 3);
2289: this->checkBoxReverseOscTime->setFocusPolicy(Qt::NoFocus);
2290: grid->addWidget(this->checkBoxReverseOscTime, row, 1, 1, 3);
2294: this->checkBoxDisableInAndOutPoints->setFocusPolicy(Qt::NoFocus);
2295: grid->addWidget(this->checkBoxDisableInAndOutPoints, row, 1, 1, 3);
2299: this->checkBoxMarkUsedItems->setFocusPolicy(Qt::NoFocus);
2300: grid->addWidget(this->checkBoxMarkUsedItems, row, 1, 1, 3);
2304: this->checkBoxUseFreezeOnLoad->setFocusPolicy(Qt::NoFocus);
2305: grid->addWidget(this->checkBoxUseFreezeOnLoad, row, 1, 1, 3);
2312: this->comboBoxDurationFormat->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2313: grid->addWidget(this->comboBoxDurationFormat, row, 1);
2327: combo->setToolTip("The unit delays and durations are typed and shown in. The Inspector's fr/ms button switches it too.");
2328: combo->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2329: grid->addWidget(combo, row, 1);
2347: this->spinBoxOscRefreshRate->setToolTip("How often OSC readings from the servers are passed on: the audio meters, clip progress and countdowns.\n"
2350: grid->addWidget(this->spinBoxOscRefreshRate, row, 1);
2359: grid->addWidget(this->spinBoxUndoHistoryLimit, row, 1);
2366: this->lineEditRundownRepository->setFocusPolicy(Qt::ClickFocus);
2367: this->lineEditRundownRepository->setPlaceholderText("URL");
2368: this->lineEditRundownRepository->setToolTip("http://<host>:<port>/urllist/<profile>");
2369: grid->addWidget(this->lineEditRundownRepository, row, 1, 1, 3);
2374: this->lineEditRepositoryPort->setFocusPolicy(Qt::ClickFocus);
2375: this->lineEditRepositoryPort->setPlaceholderText("8250");
2376: grid->addWidget(this->lineEditRepositoryPort, row, 1);
2382: this->checkBoxStoreThumbnailsInDatabase->setFocusPolicy(Qt::NoFocus);
2383: grid->addWidget(this->checkBoxStoreThumbnailsInDatabase, row, 1, 1, 3);
2388: this->pushButtonDeleteThumbnails->setFocusPolicy(Qt::NoFocus);
2389: grid->addWidget(this->pushButtonDeleteThumbnails, row, 1);
2395: this->checkBoxAutoSaveEnabled->setFocusPolicy(Qt::NoFocus);
2396: this->checkBoxAutoSaveEnabled->setToolTip("Writes a copy of any rundown with unsaved changes, and offers it back "
2399: grid->addWidget(this->checkBoxAutoSaveEnabled, row, 1, 1, 3);
2404: grid->addWidget(this->labelAutoSaveMinutes, row, 0);
2410: grid->addWidget(this->spinBoxAutoSaveMinutes, row, 1);
2414: this->checkBoxWarnMissingMedia->setFocusPolicy(Qt::NoFocus);
2415: this->checkBoxWarnMissingMedia->setToolTip("Checks each item against the server's library and the configured media "
2418: grid->addWidget(this->checkBoxWarnMissingMedia, row, 1, 1, 3);
2423: labelReferenceSource->setToolTip("The Inspector's From Preview button takes an item's reference picture from the server's preview channel.");
2424: grid->addWidget(labelReferenceSource, row, 0);
2429: this->comboReferenceSource->setToolTip("Automatic uses the channel's NDI output when the server's casparcg.config declares one, "
2439: grid->addWidget(this->comboReferenceSource, row, 1, 1, 3);
2445: this->checkBoxKeepAwake->setFocusPolicy(Qt::NoFocus);
2447: this->checkBoxKeepAwake->setToolTip("Windows does not sleep, start the screen saver or switch the display off while the client runs.\n"
2450: grid->addWidget(this->checkBoxKeepAwake, row, 1, 1, 3);
2456: this->checkBoxLiveRunSheet->setFocusPolicy(Qt::NoFocus);
2465: this->checkBoxLiveRunSheet->setToolTip(QString("Every open rundown, with what is on air and countdowns to the end of each "
2477: grid->addWidget(this->checkBoxLiveRunSheet, row, 1, 1, 3);
2482: this->checkBoxAllowShellCommands->setFocusPolicy(Qt::NoFocus);
2483: this->checkBoxAllowShellCommands->setToolTip("Shell Command items run a program on this machine.\n"
2485: grid->addWidget(this->checkBoxAllowShellCommands, row, 1, 1, 3);
2512: listen->setToolTip("The client's web server: the live run sheet, the sheet cache templates read, and template pushes.\n"
2515: grid->addWidget(listen, row, 1, 1, 2);
2557: loudnessPreset->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
2558: grid->addWidget(loudnessPreset, row, 1);
2598: releaseNotice->setFocusPolicy(Qt::NoFocus);
2600: releaseNotice->setToolTip("Once a day the server menu in Server Status is marked when a newer stable CasparCG Server\n"
2603: grid->addWidget(releaseNotice, row, 1, 1, 3);
2610: this->checkBoxShowPreviewBorder->setFocusPolicy(Qt::NoFocus);
2611: grid->addWidget(this->checkBoxShowPreviewBorder, row, 1, 1, 3);
2615: this->previewFreezeTemplateCheck->setFocusPolicy(Qt::NoFocus);
2616: grid->addWidget(this->previewFreezeTemplateCheck, row, 1, 1, 3);
2620: this->checkBoxPreviewLegacyMode->setFocusPolicy(Qt::NoFocus);
2621: this->checkBoxPreviewLegacyMode->setToolTip(
2625: grid->addWidget(this->checkBoxPreviewLegacyMode, row, 1, 1, 3);
2630: grid->addWidget(previewPartsLabel, row, 1, 1, 3);
2634: this->checkBoxPreviewShowStills->setFocusPolicy(Qt::NoFocus);
2635: this->checkBoxPreviewShowStills->setToolTip("The full picture rather than the server's small thumbnail. Needs the\n"
2637: grid->addWidget(this->checkBoxPreviewShowStills, row, 1, 1, 3);
2641: this->checkBoxPreviewShowMovies->setFocusPolicy(Qt::NoFocus);
2642: this->checkBoxPreviewShowMovies->setToolTip("Opens the clip in a player on selection. Needs the server's Media path.");
2643: grid->addWidget(this->checkBoxPreviewShowMovies, row, 1, 1, 3);
2647: this->checkBoxPreviewAutoPlayVideo->setFocusPolicy(Qt::NoFocus);
2648: this->checkBoxPreviewAutoPlayVideo->setToolTip("Off by default: selecting an item during a show should not start "
2650: grid->addWidget(this->checkBoxPreviewAutoPlayVideo, row, 1, 1, 3);
2654: this->checkBoxPreviewAudioMeters->setFocusPolicy(Qt::NoFocus);
2655: this->checkBoxPreviewAudioMeters->setToolTip("Levels are read from the file itself, so they follow scrubbing and "
2657: grid->addWidget(this->checkBoxPreviewAudioMeters, row, 1, 1, 3);
2661: this->checkBoxPreviewTemplates->setFocusPolicy(Qt::NoFocus);
2662: this->checkBoxPreviewTemplates->setToolTip("Every selected template is loaded into a web view. It is the part that\n"
2664: grid->addWidget(this->checkBoxPreviewTemplates, row, 1, 1, 3);
2668: this->checkBoxOgrafEnabled->setFocusPolicy(Qt::NoFocus);
2669: this->checkBoxOgrafEnabled->setToolTip(
2676: grid->addWidget(this->checkBoxOgrafEnabled, row, 1, 1, 3);
2684: this->checkBoxMeterPeakHold->setFocusPolicy(Qt::NoFocus);
2685: this->checkBoxMeterPeakHold->setToolTip(
2689: grid->addWidget(this->checkBoxMeterPeakHold, row, 1, 1, 3);
2693: this->checkBoxMeterClipIndicator->setFocusPolicy(Qt::NoFocus);
2694: this->checkBoxMeterClipIndicator->setToolTip(
2698: grid->addWidget(this->checkBoxMeterClipIndicator, row, 1, 1, 3);
2704: this->checkBoxShowSTEPButton->setFocusPolicy(Qt::NoFocus);
2705: grid->addWidget(this->checkBoxShowSTEPButton, row, 1, 1, 3);
2709: this->checkBoxShowPVWButton->setFocusPolicy(Qt::NoFocus);
2710: grid->addWidget(this->checkBoxShowPVWButton, row, 1, 1, 3);
2714: this->checkBoxShowServers->setFocusPolicy(Qt::NoFocus);
2715: grid->addWidget(this->checkBoxShowServers, row, 1, 1, 3);
2719: this->checkBoxShowChannelLocks->setFocusPolicy(Qt::NoFocus);
2720: grid->addWidget(this->checkBoxShowChannelLocks, row, 1, 1, 3);
2724: this->checkBoxShowChannelHeaders->setFocusPolicy(Qt::NoFocus);
2725: grid->addWidget(this->checkBoxShowChannelHeaders, row, 1, 1, 3);
2729: this->checkBoxShowBankIcons->setFocusPolicy(Qt::NoFocus);
2730: grid->addWidget(this->checkBoxShowBankIcons, row, 1, 1, 3);
2734: this->checkBoxHttpLogLastOnly->setFocusPolicy(Qt::NoFocus);
2735: grid->addWidget(this->checkBoxHttpLogLastOnly, row, 1, 1, 3);
2739: this->checkBoxShowLastAction->setFocusPolicy(Qt::NoFocus);
2740: grid->addWidget(this->checkBoxShowLastAction, row, 1, 1, 3);
2744: this->checkBoxActiveIndicatorPerChannel->setFocusPolicy(Qt::NoFocus);
2745: this->checkBoxActiveIndicatorPerChannel->setToolTip("On: every channel keeps its own active marker, on the item last fired there.\n"
2747: grid->addWidget(this->checkBoxActiveIndicatorPerChannel, row, 1, 1, 3);
2755: this->comboBoxDisconnectMode->setToolTip("The connect/disconnect button beside each server in Server Status:\n"
2757: grid->addWidget(this->comboBoxDisconnectMode, row, 1);
2761: this->checkBoxActivityGrow->setFocusPolicy(Qt::NoFocus);
2762: grid->addWidget(this->checkBoxActivityGrow, row, 1, 1, 3);
2770: this->spinBoxNdiOutputs->setToolTip("Number of NDI viewer outputs in the NDI panel (1-9)");
2771: grid->addWidget(this->spinBoxNdiOutputs, row, 1);
2775: this->checkBoxNdiRestoreOutputs->setFocusPolicy(Qt::NoFocus);
2776: this->checkBoxNdiRestoreOutputs->setToolTip(
2779: grid->addWidget(this->checkBoxNdiRestoreOutputs, row, 1, 1, 3);
2786: this->comboBoxNdiBandwidth->setToolTip("Low bandwidth reduces resolution and CPU usage significantly");
2787: grid->addWidget(this->comboBoxNdiBandwidth, row, 1);
2797: this->comboBoxNdiFpsLimit->setToolTip("Limit received frame rate to reduce CPU usage");
2798: grid->addWidget(this->comboBoxNdiFpsLimit, row, 1);
2805: this->comboBoxNdiScaling->setToolTip("Fast scaling uses less CPU but lower visual quality");
2806: grid->addWidget(this->comboBoxNdiScaling, row, 1);
2812: this->checkBoxDualClock->setFocusPolicy(Qt::NoFocus);
2813: grid->addWidget(this->checkBoxDualClock, row, 1, 1, 3);
2818: grid->addWidget(this->comboBoxTimezone1, row, 1, 1, 2);
2823: grid->addWidget(this->comboBoxTimezone2, row, 1, 1, 2);
2828: grid->addWidget(this->checkBoxClockShowLabels, row, 1);
2833: grid->addWidget(this->checkBoxClockStacked, row, 1);
2848: slider->setFocusPolicy(Qt::NoFocus);
2849: grid->addWidget(slider, row, 1);
2852: grid->addWidget(valLabel, row, 2);
2872: previewLayout->setContentsMargins(0, 0, 0, 0);
2873: previewLayout->setSpacing(4);
2877: this->channelPreview[i]->setFixedSize(24, 24);
2880: previewLayout->addWidget(this->channelPreview[i]);
2882: previewLayout->addStretch();
2883: grid->addWidget(previewContainer, row, 1, 1, 3);
2906: grid->addWidget(makeColHeader("Line"), row, 1);
2907: grid->addWidget(makeColHeader("Block"), row, 2);
2908: grid->addWidget(makeColHeader("Text"), row, 3);
2914: swatch->setFixedSize(40, 22);
2923: grid->addWidget(makeSwatch(s1), row, 1, Qt::AlignHCenter);
2924: grid->addWidget(makeSwatch(s2), row, 2, Qt::AlignHCenter);
2925: grid->addWidget(makeSwatch(s3), row, 3, Qt::AlignHCenter);
2933: this->checkBoxCustomizeHeaders->setFocusPolicy(Qt::NoFocus);
2934: grid->addWidget(this->checkBoxCustomizeHeaders, row, 1, 1, 3);
3003: this->lineEditRepositoryPort->setPlaceholderText(QString("%1").arg(Repository::DEFAULT_PORT));
3100: this->checkBoxOgrafEnabled->setToolTip(
3151: this->checkBoxPreviewTemplates->setToolTip("This client was built without Qt WebEngine, so it cannot render "
3492: this->treeWidgetDevice->setColumnHidden(0, true);
3493: this->treeWidgetDevice->setColumnWidth(1, 25);
3494: this->treeWidgetDevice->setColumnWidth(4, 50);
3584: this->treeWidgetOscOutput->setColumnHidden(0, true);
3585: this->treeWidgetOscOutput->setColumnWidth(1, 25);
3586: this->treeWidgetOscOutput->setColumnWidth(4, 50);
4198: box.setWindowTitle("Database");
4202: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
4247: this->tabWidgetSettings->addTab(tabHotkeys, "Hotkeys");
4263: grid->addWidget(headerAction, 0, 0);
4264: grid->addWidget(headerPrimary, 0, 1);
4265: grid->addWidget(headerAlt, 0, 2);
4302: grid->addWidget(label, row, 0);
4307: grid->addWidget(primaryEdit, row, 1);
4315: grid->addWidget(altEdit, row, 2);
4325: mainLayout->addWidget(scrollArea);
4329: mainLayout->addWidget(restoreButton);
4347: modifierLayout->addWidget(modifierLabel);
4348: modifierLayout->addWidget(this->previewModifierCombo);
4349: modifierLayout->addStretch();
4350: mainLayout->addLayout(modifierLayout);
4362: mainLayout->addWidget(this->hotkeyOnReleaseCheck);
4369: mainLayout->addWidget(releaseHelp);
4381: mainLayout->addWidget(this->panicDoubleEscCheck);
4384: windowRow->addWidget(new QLabel("Second Esc within:"));
4391: panicWindow->setToolTip("How quickly the second Esc must follow the first (build 314).");
4395: windowRow->addWidget(panicWindow);
4396: windowRow->addStretch(1);
4397: mainLayout->addLayout(windowRow);
4405: mainLayout->addWidget(panicHelp);
4607: layout->addWidget(none);
4618: rowLayout->setContentsMargins(0, 0, 0, 0);
4619: rowLayout->setSpacing(6);
4622: nameLabel->setMinimumWidth(90);
4623: nameLabel->setToolTip(project.folder);
4624: rowLayout->addWidget(nameLabel, 0);
4629: keyEdit->setPlaceholderText("Google API key");
4630: keyEdit->setToolTip(QString(
4633: rowLayout->addWidget(keyEdit, 1);
4654: checkBox->setToolTip(found
4662: checkBox->setToolTip(QString("local = %1").arg(checked ? "true" : "false"));
4673: rowLayout->addWidget(checkBox, 0);
4674: layout->addWidget(row);
```

## Designer connections

- pushButtonOk.clicked() -> SettingsDialog.accept()
- spinBoxPulseLength4.editingFinished() -> SettingsDialog.gpo4Changed()
- comboBoxGpiVoltageChange3.currentIndexChanged(int) -> SettingsDialog.gpi3Changed()
- comboBoxGpiVoltageChange1.currentIndexChanged(int) -> SettingsDialog.gpi1Changed()
- treeWidgetDevice.itemDoubleClicked(QTreeWidgetItem*,int) -> SettingsDialog.deviceItemDoubleClicked(QTreeWidgetItem*,int)
- comboBoxAction5.currentIndexChanged(int) -> SettingsDialog.gpi5Changed()
- comboBoxLogLevel.currentIndexChanged(int) -> SettingsDialog.logLevelChanged(int)
- comboBoxGpiVoltageChange8.currentIndexChanged(int) -> SettingsDialog.gpi8Changed()
- comboBoxAction8.currentIndexChanged(int) -> SettingsDialog.gpi8Changed()
- comboBoxGpiVoltageChange7.currentIndexChanged(int) -> SettingsDialog.gpi7Changed()
- toolButtonImportDevice.clicked() -> SettingsDialog.showImportDeviceDialog()
- comboBoxGpoVoltageChange1.currentIndexChanged(int) -> SettingsDialog.gpo1Changed()
- comboBoxGpoVoltageChange8.currentIndexChanged(int) -> SettingsDialog.gpo8Changed()
- checkBoxDisableAudioInStream.stateChanged(int) -> SettingsDialog.disableAudioInStreamChanged(int)
- comboBoxGpiVoltageChange2.currentIndexChanged(int) -> SettingsDialog.gpi2Changed()
- comboBoxGpoVoltageChange4.currentIndexChanged(int) -> SettingsDialog.gpo4Changed()
- lineEditOscInputMonitorPort.editingFinished() -> SettingsDialog.oscMonitorPortChanged()
- comboBoxAction2.currentIndexChanged(int) -> SettingsDialog.gpi2Changed()
- lineEditOscInputControlPort.editingFinished() -> SettingsDialog.oscControlPortChanged()
- comboBoxGpoVoltageChange5.currentIndexChanged(int) -> SettingsDialog.gpo5Changed()
- lineEditStreamPort.editingFinished() -> SettingsDialog.streamPortChanged()
- checkBoxEnableOscInputControl.stateChanged(int) -> SettingsDialog.enableOscInputControlChanged(int)
- comboBoxAction4.currentIndexChanged(int) -> SettingsDialog.gpi4Changed()
- lineEditSerialPort.editingFinished() -> SettingsDialog.serialPortChanged()
- spinBoxNetworkCache.valueChanged(int) -> SettingsDialog.networkCacheChanged(int)
- comboBoxGpiVoltageChange6.currentIndexChanged(int) -> SettingsDialog.gpi6Changed()
- comboBoxGpiVoltageChange5.currentIndexChanged(int) -> SettingsDialog.gpi5Changed()
- toolButtonRemoveOscOutput.clicked() -> SettingsDialog.removeOscOutput()
- spinBoxPulseLength5.editingFinished() -> SettingsDialog.gpo5Changed()
- comboBoxGpoVoltageChange3.currentIndexChanged(int) -> SettingsDialog.gpo3Changed()
- comboBoxGpiVoltageChange4.currentIndexChanged(int) -> SettingsDialog.gpi4Changed()
- spinBoxQuality.valueChanged(int) -> SettingsDialog.streamQualityChanged(int)
- spinBoxPulseLength2.editingFinished() -> SettingsDialog.gpo2Changed()
- toolButtonAddDevice.clicked() -> SettingsDialog.showAddDeviceDialog()
- comboBoxGpiBaudRate.currentTextChanged(QString) -> SettingsDialog.baudRateChanged(QString)
- comboBoxAction1.currentIndexChanged(int) -> SettingsDialog.gpi1Changed()
- comboBoxGpoVoltageChange6.currentIndexChanged(int) -> SettingsDialog.gpo6Changed()
- spinBoxPulseLength1.editingFinished() -> SettingsDialog.gpo1Changed()
- treeWidgetOscOutput.itemDoubleClicked(QTreeWidgetItem*,int) -> SettingsDialog.oscOutputItemDoubleClicked(QTreeWidgetItem*,int)
- comboBoxGpoVoltageChange2.currentIndexChanged(int) -> SettingsDialog.gpo2Changed()
- spinBoxPulseLength6.editingFinished() -> SettingsDialog.gpo6Changed()
- comboBoxAction6.currentIndexChanged(int) -> SettingsDialog.gpi6Changed()
- spinBoxPulseLength3.editingFinished() -> SettingsDialog.gpo3Changed()
- toolButtonAddOscOutput.clicked() -> SettingsDialog.showAddOscOutputDialog()
- toolButtonRemoveDevice.clicked() -> SettingsDialog.removeDevice()
- comboBoxAction7.currentIndexChanged(int) -> SettingsDialog.gpi7Changed()
- comboBoxAction3.currentIndexChanged(int) -> SettingsDialog.gpi3Changed()
- comboBoxGpoVoltageChange7.currentIndexChanged(int) -> SettingsDialog.gpo7Changed()
- spinBoxPulseLength8.editingFinished() -> SettingsDialog.gpo8Changed()
- checkBoxEnableOscInputMonitor.stateChanged(int) -> SettingsDialog.enableOscInputMonitorChanged(int)
- spinBoxPulseLength7.editingFinished() -> SettingsDialog.gpo7Changed()
- checkBoxEnableOscInputWebSocket.stateChanged(int) -> SettingsDialog.enableOscInputWebSocketChanged(int)
- lineEditOscInputWebSocketPort.editingFinished() -> SettingsDialog.oscWebSocketPortChanged()
