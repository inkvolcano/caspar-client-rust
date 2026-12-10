# Dialog widget geometry, C++ vs Rust

Item 408. Every dialog's widgets measured, not eyeballed: the C++ harnesses
dump each visible `QWidget` with its rect, the Rust harnesses dump each egui
widget of the same dialog window (AccessKit), and
`tools/visual/geometry/dialogs/compare.py` reports every rect off by more than
1 px. How to run it and how matching works: `tools/visual/geometry/dialogs/README.md`.

## What this fixed

| Dialog | Before | After |
|---|---|---|
| Message boxes (information, question, three buttons, warning) | buttons 2-4 px high/narrow, informative text placed by egui spacing | match (three buttons differs only by Linux button icons) |
| Input boxes (As-Run day, Auto-Loop delay, Save layout, Timed lock) | field and buttons a few px off | match |
| Save Preset | | match, picture squeezed like Qt's fixed 98 px dialog (44 high with Curve's 26 px buttons) |
| Key-Value | egui grid, OK 3 px off | match (OK minimumSize 75x23 from the .ui) |
| Help | OK row clipped under the text | match |
| Server / OSC output | egui grid, every row off | match except check box widths (egui box spacing) |
| Check for Updates | 14 px short, combo 420 px | match except Linux button icons |
| Settings | heading label C++ does not have, top buttons off, sections 15 px too tall each | top bar, section list and section spacing match; rows drift where Qt stretches grid rows to fill the page |
| Bug Report | an egui window | a `QMessageBox` (Information, Open Folder, Close) as in C++ |
| Right-aligned button rows (button rows, Log viewer, Find/Replace, Sheets actions) | drawn in reverse order (egui `horizontal` inside a right-to-left layout) | in C++ order |

New shared pieces: `caspar_common::qt_grid` (a `QGridLayout` port: label,
fixed and stretching columns, 6 px spacing, rows of given height),
`caspar_common::dialog::{push_button, trailing, push_button_metrics,
qt_line_height, QT_LAYOUT_SPACING}` (QPushButton size from the theme's style
sheet, right-aligned groups in left-to-right order), and
`caspar_common::geometry_dump`.

## Left

- Lists and trees (Find/Replace, Readiness, Server Download, Import Servers,
  Open from Repository, Log viewer): egui grids instead of Qt item views with
  header sections; the views' rects and rows are not matched yet.
- Settings rows: Qt stretches grid rows when a page is shorter than its view;
  egui does not. Spin boxes are egui `DragValue`s (narrower). Check boxes are
  about 4 px narrower everywhere (egui's box-to-text spacing).
- Bug Report box: the informative label wraps at 211 px where Qt's is 237.
- What's New: a different text renderer (one widget in C++, laid-out blocks in Rust).
- Presenter output is not in the Rust harness; Rundown Versions needs an open
  rundown; About is item 404.
- Button widths that differ only by Qt's standard button icons on Linux are
  not differences on Windows (listed apart in the report).

## Report (Flat, 100 %)

### Dialogs harness

Rects off by more than 1.0 px (x, y, w, h deltas are Rust minus C++). For
labels, check boxes and radio buttons the box is the one the text is drawn in,
dy compares the text's middle, and widths and heights within 2 px count
as equal (Qt and egui measure text that differently, docs/visual/text.md).

| Dialog | C++ size | Rust size | Matched | Off > 1 px | Only C++ | Only Rust |
|---|---|---|---|---|---|---|
| about | 541x278 | 541x278 | 4 | 1 | 4 | 11 |
| box-bug-report | 310x224 | 309x210 | 5 | 3 | 0 | 0 |
| box-information | 405x83 | 405x83 | 3 | 0 | 0 | 0 |
| box-question | 406x83 | 406x83 | 4 | 0 | 0 | 0 |
| box-question-three | 279x83 | 280x83 | 5 | 0 | 0 | 0 |
| box-warning | 247x83 | 247x83 | 3 | 0 | 0 | 0 |
| find-replace | 780x520 | 780x520 | 18 | 17 | 6 | 2 |
| help | 540x460 | 540x460 | 1 | 0 | 1 | 1 |
| import-servers | 680x520 | 680x520 | 1 | 1 | 6 | 8 |
| input-as-run-day | 200x96 | 200x96 | 4 | 0 | 0 | 0 |
| input-auto-loop-delay | 200x96 | 200x96 | 4 | 0 | 0 | 0 |
| input-save-layout | 200x96 | 200x96 | 3 | 0 | 1 | 1 |
| input-timed-lock | 207x96 | 207x96 | 4 | 0 | 0 | 0 |
| key-value | 400x400 | 400x400 | 7 | 0 | 0 | 0 |
| log-viewer | 980x600 | 980x600 | 6 | 3 | 4 | 4 |
| open-from-repository | 679x521 | 679x521 | 1 | 1 | 3 | 0 |
| presenter-output | | | missing on the rust side | | | |
| preset | 290x98 | 290x98 | 4 | 0 | 0 | 0 |
| readiness | 760x420 | 760x420 | 3 | 3 | 5 | 2 |
| server-download | 760x640 | 760x640 | 11 | 10 | 6 | 4 |
| update | 600x159 | 600x159 | 9 | 4 | 2 | 2 |
| whats-new | 700x740 | 700x740 | 2 | 1 | 1 | 30 |

#### about

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | CasparCG Client 2.3.1 | 233,17 141x20 | 233,19 120.2x16 | +0 +0 -20.8 -4 |

Only in C++: label "Based on Qt 6.4.2 (64 bit)" 233,38 141x18; label "Built on 2026-11-18 09:26:20 +" 233,53 197x18; label "From revision 073ece65c4" 233,68 145x18; label "CasparCG Client is distributed" 233,119 251x102

Only in Rust: label "Based on egui (64 bit)" 233,39 120.5x16; label "Built on 2026-12-10 14:13:49 +" 233,54 197x16; label "From revision 684b67498f" 233,69 145.4x16; label "CasparCG Client is distributed" 233,119 227.1x20; button "LICENSE" 297,155 46.2x16; label "for details." 343,155 62.7x16; label "More information is available " 233,186 180.3x20; label "." 309,206 3.3x16; label "NDI® is a registered trademark" 316,243 202.6x20; button "ndi.video" 352,263 43.4x14; label "." 395,263 3x14

#### box-bug-report

Dialog 310x224 in C++, 309x210 in Rust.

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Send that file with a line on what you w | 62,58 237x119 | 62,58 211.1x112 | +0 -3.5 -25.9 -7 |
| button | Open Folder | 104,190 112x23 | 123.2,176 92x23 | +19.2 -14 -20 +0 |
| button | Close | 222,190 77x23 | 221.2,176 77x23 | -0.8 -14 +0 +0 |

#### box-question-three

Dialog 279x83 in C++, 280x83 in Rust.


Wider in C++ by its button icon (Linux, item 362): Save, Discard, Cancel

#### find-replace

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Replace with | 11,41 71x18 | 11,40.5 70.8x16 | +0 -1.5 +0 +0 |
| check | Match case | 11,67 83x18 | 11,63.7 80.8x20 | +0 -2.3 -2.2 +0 |
| check | Whole words | 100,67 93x18 | 95.8,63.7 90.9x20 | -4.2 -2.3 -2.1 +0 |
| radio | This rundown | 541,67 97x18 | 547.4,63.7 94.6x20 | +6.4 -2.3 -2.4 +0 |
| radio | All open rundowns | 644,67 125x18 | 646,63.7 123x20 | +2 -2.3 +0 +0 |
| check | Item labels | 27,107 84x18 | 18,114.7 79.2x20 | -9 +8.7 -4.8 +0 |
| check | Template field values | 271,107 140x18 | 266,114.7 135.7x20 | -5 +8.7 -4.3 +0 |
| check | Operator notes | 515,107 108x18 | 514,114.7 103.6x20 | -1 +8.7 -4.4 +0 |
| check | HTML page addresses | 27,131 145x18 | 18,138.7 140.8x20 | -9 +8.7 -4.2 +0 |
| check | Custom AMCP commands | 271,131 168x18 | 266,138.7 163.2x20 | -5 +8.7 -4.8 +0 |
| check | Shell command lines | 515,131 138x18 | 514,138.7 133.6x20 | -1 +8.7 -4.4 +0 |
| button | Show | 411,486 77x23 | 437,489 77x23 | +26 +3 +0 +0 |
| button | Find All | 494,486 83x23 | 520,489 77x23 | +26 +3 -6 +0 |
| button | Replace All | 583,486 103x23 | 603,489 83x23 | +20 +3 -20 +0 |
| button | Close | 692,486 77x23 | 692,489 77x23 | +0 +3 +0 +0 |
| input | Find | 88,11 681x22 | 85.8,11 683.2x22.3 | -2.2 +0 +2.2 +0.3 |
| input | Leave empty to remove what is found | 88,39 681x22 | 85.8,37.3 683.2x22.3 | -2.2 -1.7 +2.2 +0.3 |

Only in C++: list "" 11,171 758x286; header "Rundown" 12,172 140x23; header "Item" 152,172 180x23; header "Where" 332,172 140x23; header "Text" 472,172 296x23; label "" 11,463 758x17

Only in Rust: label "Look in" 18,94.7 40.5x16; list "fr-list" 12,192.7 756x315.3

#### help


Only in C++: input "Default keys. The playout keys" 11,11 518x409

Only in Rust: input "Default keys. The playout keys" 11,11 518x409

#### import-servers

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| button | OK | 592,486 77x23 | 592,87 77x23 | +0 -399 +0 +0 |

Only in C++: list "" 11,11 658x469; header "" 12,12 25x23; header "Name" 37,12 150x23; header "Description" 187,12 481x23; row "" 12,35 656x18; row "" 12,53 656x18

Only in Rust: label "Name" 55,13 33.6x16; label "Description" 125.7,13 64.1x16; button "Studio B" 55,35 66.7x22; image "" 11,38 16x16; label "Graphics" 125.7,38 49.2x16; button "Studio C" 55,61 66.5x22; image "" 11,64 16x16; label "Playout backup" 125.7,64 85.7x16

#### input-as-run-day


Wider in C++ by its button icon (Linux, item 362): OK, Cancel

#### input-auto-loop-delay


Wider in C++ by its button icon (Linux, item 362): OK, Cancel

#### input-save-layout


Wider in C++ by its button icon (Linux, item 362): OK, Cancel

Only in C++: input "Name this layout:" 11,34 178x22

Only in Rust: input "" 11,34 178x22.3

#### input-timed-lock


Wider in C++ by its button icon (Linux, item 362): OK, Cancel

#### log-viewer

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Show | 125,13 32x18 | 127.6,14 30.3x16 | +2.6 +0 +0 +0 |
| combo | Everything | 163,11 140x22 | 163.9,11 143x22 | +0.9 +0 +3 +0 |
| check | Follow | 912,13 57x18 | 895,12.2 53.8x20 | -17 +0.2 -3.2 +0 |

Only in C++: combo "" 40,11 67x22; input "Search" 321,11 585x22; input "No log files in /tmp/tmp.XvKFk" 11,39 958x521; label "" 11,566 777x23

Only in Rust: combo "Today" 38.5,11 71.1x22; input "" 324.9,11 564.1x22.3; label "15:13:11.453 D Using SQLite da" 11,37.3 664.7x111.7; label "8 matching entries, of 8 in th" 11,567 191.5x16

#### open-from-repository

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| button | OK | 591,487 77x23 | 631.3,498 36.7x22 | +40.3 +11 -40.3 -1 |

Only in C++: list "" 11,11 657x470; header "" 12,12 25x23; header "Name" 37,12 630x23

#### readiness

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| button | Show | 11,386 77x23 | 11,389 77x23 | +0 +3 +0 +0 |
| button | Check Again | 94,386 90x23 | 94,389 91x23 | +0 +3 +1 +0 |
| button | Close | 672,386 77x23 | 672,389 77x23 | +0 +3 +0 +0 |

Only in C++: label "The rundown is gone." 11,11 128x17; list "" 11,34 738x346; header "What" 12,35 45x23; header "Item" 57,35 42x23; header "Why" 99,35 649x23

Only in Rust: label "Ready: nothing found that woul" 11,11 291.5x16; list "ready-list" 12,54 736x354

#### server-download

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| check | Show pre-releases (release candidates an | 11,291 297x18 | 11,55 292.9x20 | +0 -235 -4.1 +0 |
| label | Install into | 11,492 59x17 | 11,101 58.4x16 | +0 -391.5 +0 +0 |
| input | /tmp/tmp.XvKFkVYh4U | 78,489 586x22 | 73.4,99 280x22.3 | -4.6 -390 -306 +0.3 |
| button | Choose... | 672,489 77x23 | 357.4,99.2 71.5x22 | -314.6 -389.8 -5.5 -1 |
| check | Keep this server's casparcg.config (a da | 78,518 436x18 | 11,125.3 432.2x20 | -67 -391.7 -3.8 +0 |
| check | Point 'Studio A' at the new folder when  | 78,542 310x18 | 11,149.3 306x20 | -67 -391.7 -4 +0 |
| button | Refresh List | 11,606 87x23 | 11,209.3 88x23 | +0 -396.7 +1 +0 |
| button | Open Folder | 104,606 92x23 | 105,209.3 92x23 | +1 -396.7 +0 +0 |
| button | Download and Install | 526,606 140x23 | 526,209.3 140x23 | +0 -396.7 +0 +0 |
| button | Close | 672,606 77x23 | 672,209.3 77x23 | +0 -396.7 +0 +0 |

Only in C++: list "" 11,34 738x251; header "Build" 12,35 627x23; header "Published" 639,35 72x23; header "Size" 711,35 37x23; input "" 11,315 738x168; label "GitHub refused to list release" 11,566 444x34

Only in Rust: label "Build" 11,33 28.6x16; label "Published" 55,33 55.2x16; label "Size" 114.2,33 22x16; label "GitHub refused to list release" 11,173.3 443.8x32

#### update

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Nothing has been checked yet. | 11,93 171x18 | 11,85 171.2x34 | +0 +0 +0 +16 |
| button | Check Now | 156,125 106x23 | 217,125 85x23 | +61 +0 -21 +0 |
| button | Download | 268,125 99x23 | 308,125 79x23 | +40 +0 -20 +0 |
| button | Show Download | 373,125 133x23 | 393,125 113x23 | +20 +0 -20 +0 |

Only in C++: label "2.3.1 build 321" 67,11 85x17; combo "" 67,57 522x22

Only in Rust: label "2.3.1 build 322" 67,11.5 81.9x16; combo "Press Check Now to list the pu" 67,57 522x22

#### whats-new

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| button | OK | 612,11 77x23 | 652.3,11 36.7x22 | +40.3 +0 -40.3 -1 |

Only in C++: input "CasparCG Client — What's New A" 11,40 678x689

Only in Rust: label "CasparCG Client — What's New" 11,43 318.9x30; label "All changes since forking the " 11,77 300x16; label "Contents" 11,97 53.6x20; button "The Rust Client" 64,97 84.3x20; button "Nestable Groups" 11,121 93.8x20; button "Visual Overhaul" 11,145 87.5x20; button "AutoPlay System" 11,169 93x20; button "Gateways" 11,193 53.9x20; button "Trigger Banks" 11,217 75.7x20; button "Linked Clones" 11,241 77.6x20; button "Preview Panel — Video Playback" 11,265 239.4x20; button "Preview Mode" 11,289 78.5x20; button "Autostep Mode" 11,313 85.8x20; button "Layout System" 11,337 81.4x20; button "Clock Widget" 11,361 72x20; button "Status Bar" 11,385 57.3x20; button "Status Panel" 11,409 69x20; button "Undo / Redo" 11,433 70.1x20; button "Split View Rundowns" 11,457 115.4x20; button "Configurable Hotkeys" 11,481 119.5x20; button "Settings Options" 11,505 91.9x20; button "Database" 11,529 52.8x20; button "Multi-Row Template Invoke" 11,553 150.8x20; button "Template Data Edit Mode" 11,577 140.9x20; button "Template Newline Behavior" 11,601 152.8x20; button "NDI Panel" 11,625 55.3x20; button "Activity Progress Bars for Sti" 11,649 228.1x20; button "Performance Panel" 11,673 106.9x20; button "Embedded Transforms" 11,697 127.4x20; button "HTTP Response & Playout Log Pa" 11,721 201.2x8

### Settings harness

Rects off by more than 1.0 px (x, y, w, h deltas are Rust minus C++). For
labels, check boxes and radio buttons the box is the one the text is drawn in,
dy compares the text's middle, and widths and heights within 2 px count
as equal (Qt and egui measure text that differently, docs/visual/text.md).

| Dialog | C++ size | Rust size | Matched | Off > 1 px | Only C++ | Only Rust |
|---|---|---|---|---|---|---|
| device-edit | 472x370 | 472x370 | 28 | 3 | 1 | 1 |
| device-new | 472x370 | 472x370 | 28 | 3 | 1 | 1 |
| osc-output-edit | 450x147 | 450x147 | 10 | 1 | 0 | 0 |
| osc-output-new | 450x147 | 450x147 | 10 | 1 | 0 | 0 |
| preset | 290x98 | 290x98 | 4 | 0 | 0 | 0 |
| server-config | 1000x760 | 1000x760 | 39 | 38 | 6 | 7 |
| settings-audio | 1000x740 | 1000x740 | 28 | 13 | 2 | 1 |
| settings-control-gpi | 1000x740 | 1000x740 | 89 | 73 | 2 | 1 |
| settings-control-live-stream | 1000x740 | 1000x740 | 31 | 15 | 6 | 3 |
| settings-control-osc | 1000x740 | 1000x740 | 28 | 12 | 11 | 17 |
| settings-general | 1000x740 | 1000x740 | 31 | 15 | 6 | 4 |
| settings-hotkeys | 1000x740 | 1000x740 | 35 | 20 | 36 | 56 |
| settings-look | 1000x740 | 1000x740 | 48 | 32 | 20 | 4 |
| settings-panels-layout | 1000x740 | 1000x740 | 64 | 49 | 10 | 31 |
| settings-panels-panels | 1000x740 | 1000x740 | 42 | 26 | 4 | 1 |
| settings-preview | 1000x740 | 1000x740 | 25 | 10 | 3 | 1 |
| settings-rundown | 1000x740 | 1000x740 | 43 | 26 | 3 | 2 |
| settings-servers-server-settings | 1000x740 | 1000x740 | 23 | 7 | 4 | 3 |
| settings-servers-servers | 1000x740 | 1000x740 | 21 | 5 | 16 | 33 |
| settings-sharing-live-run-sheet | 1000x740 | 1000x740 | 27 | 11 | 3 | 2 |
| settings-sharing-sheets | 1000x740 | 1000x740 | 35 | 19 | 4 | 9 |
| settings-sharing-templates | 1000x740 | 1000x740 | 35 | 19 | 8 | 13 |
| settings-simple-mode | 1000x740 | 1000x740 | 47 | 33 | 8 | 29 |

#### device-edit

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| check | Preview on channel (requires restart) | 168,223 195x18 | 168,222 223.1x20 | +0 +0 +28.1 +0 |
| check | Locked on channel | 168,251 127x18 | 168,250 122.4x20 | +0 +0 -4.6 +0 |
| check | Shadow server | 168,277 105x18 | 168,277 100.4x20 | +0 +1 -4.6 +0 |

Only in C++: input "Optional" 168,137 293x22

Only in Rust: input "" 168,137 293x22.3

#### device-new

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| check | Preview on channel (requires restart) | 168,223 195x18 | 168,222 223.1x20 | +0 +0 +28.1 +0 |
| check | Locked on channel | 168,251 127x18 | 168,250 122.4x20 | +0 +0 -4.6 +0 |
| check | Shadow server | 168,277 105x18 | 168,277 100.4x20 | +0 +1 -4.6 +0 |

Only in C++: input "Optional" 168,137 293x22

Only in Rust: input "" 168,137 293x22.3

#### osc-output-edit

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| input | 10.0.0.31 | 151,50 108x22 | 152,50 106.5x22.3 | +1 +0 -1.5 +0.3 |

#### osc-output-new

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| input | IP address / Hostname | 151,50 108x22 | 152,50 106.5x22.3 | +1 +0 -1.5 +0.3 |

#### server-config

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Settings of server version | 749,13 141x18 | 744.6,14 140.4x16 | -4.4 +0 +0 +0 |
| combo | 2.4 | 896,11 93x22 | 889,11 100x22 | -7 +0 +7 +0 |
| label | General | 363,48 47x17 | 365,37 62.2x23 | +2 -8 +15.2 +6 |
| label | Lock clear phrase | 363,77 98x17 | 365,64 200x20 | +2 -11.5 +102 +3 |
| label | What a client must send with LOCK n CLEA | 475,94 407x15 | 569,90.3 407.2x15 | +94 -3.7 +0 +0 |
| label | Log level | 363,121 49x17 | 365,109.3 200x20 | +2 -10.2 +151 +3 |
| combo | Default (info) | 475,115 505x22 | 569,109.3 260x22 | +94 -5.7 -245 +0 |
| label | How much the server writes to its log. | 475,138 193x15 | 569,135.3 192.9x15 | +94 -2.7 +0 +0 |
| label | Align log columns | 363,161 99x18 | 365,154.3 200x20 | +2 -5.7 +101 +0 |
| combo | Default (true) | 475,159 505x22 | 569,154.3 260x22 | +94 -4.7 -245 +0 |
| label | Remote debugging | 363,193 106x17 | 365,180.3 200x20 | +2 -11.2 +94 +3 |
| combo | Default (false) | 475,187 505x22 | 569,180.3 260x22 | +94 -6.7 -245 +0 |
| label | Only has an effect in debug builds of th | 475,210 245x15 | 569,206.3 244.5x15 | +94 -3.7 +0 +0 |
| button | Add | 11,541 34x22 | 11,481 42.3x22 | +0 -60 +8.3 +0 |
| button | Remove | 51,541 77x23 | 57.3,481 65.1x22 | +6.3 -60 -11.9 -1 |
| button | Up | 134,541 77x23 | 126.4,481 36.1x22 | -7.6 -60 -40.9 -1 |
| button | Down | 217,541 77x23 | 166.5,481 52.5x22 | -50.5 -60 -24.5 -1 |
| button | Open Other File... | 11,726 121x23 | 11,635 118.2x22 | +0 -91 -2.8 -1 |
| button | Reload | 138,726 77x23 | 133.2,635 58.5x22 | -4.8 -91 -18.5 -1 |
| button | Open Folder | 221,726 92x23 | 195.7,635 89.4x22 | -25.3 -91 -2.6 -1 |
| button | Save | 668,726 77x23 | 732.2,635 46x22 | +64.2 -91 -31 -1 |
| button | Save and Restart Server | 751,726 155x23 | 782.2,635 152.5x22 | +31.2 -91 -2.5 -1 |
| button | Close | 912,726 77x23 | 938.7,635 50.3x22 | +26.7 -91 -26.7 -1 |
| row | General | 12,40 336x17 | 11,37 63.9x22 | -1 -3 -272.1 +5 |
| row | Folders and logging | 12,57 336x17 | 11,59 129.2x22 | -1 +2 -206.8 +5 |
| row | Media scanner | 12,74 336x17 | 11,81 102.2x22 | -1 +7 -233.8 +5 |
| row | OSC | 12,91 336x17 | 11,103 43.5x22 | -1 +12 -292.5 +5 |
| row | HTML templates | 12,108 336x17 | 11,125 111.6x22 | -1 +17 -224.4 +5 |
| row | FFmpeg | 12,125 336x17 | 11,147 64.2x22 | -1 +22 -271.8 +5 |
| row | NDI | 12,142 336x17 | 11,169 41.2x22 | -1 +27 -294.8 +5 |
| row | System audio | 12,159 336x17 | 11,191 95.3x22 | -1 +32 -240.7 +5 |
| row | Flash (Windows) | 12,176 336x17 | 11,213 110.2x22 | -1 +37 -225.8 +5 |
| row | AMCP ports | 12,193 336x17 | 11,235 85.8x22 | -1 +42 -250.2 +5 |
| row | OSC clients | 12,227 336x17 | 11,279 82.5x22 | -1 +52 -253.5 +5 |
| row | Channels | 12,261 336x17 | 11,323 71.8x22 | -1 +62 -264.2 +5 |
| row | Custom video modes | 12,346 336x17 | 11,433 138.2x22 | -1 +87 -197.8 +5 |
| row | Flash template hosts | 12,363 336x17 | 11,455 135.7x22 | -1 +92 -200.3 +5 |
| row | Nothing found that would stop the server | 13,592 974x17 | 29,589 334.1x16 | +16 -3 -639.9 -1 |

Only in C++: list "" 11,39 338x496; input "Default: (none)" 475,71 505x22; tab "Problems" 11,569 74x22; tab "File as it will be saved" 85,569 139x22; list "" 12,591 976x105; label "" 11,703 978x17

Only in Rust: input "What a client must send with L" 569,64 260x22.3; button "AMCP on port 5250" 27,257 128.4x22; button "127.0.0.1:6250" 27,301 101.4x22; button "Channel 1 (1080i5000)" 27,345 147.3x22; button "Screen 1" 43,367 67.8x22; button "System audio" 43,389 95.3x22; button "Channel 2 (1080i5000)" 27,411 147.3x22

#### settings-audio

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Audio | 221,57 35x17 | 221,53 34.8x16 | +0 -4.5 +0 +0 |
| label | Clip light at: | 325,95 66x18 | 325.8,86 65.2x16 | +0 -10 +0 +0 |
| input | -0.1 dBFS | 399,93 188x22 | 399,86 71.8x22 | +0 -7 -116.2 +0 |
| label | Loudness standard: | 281,125 110x18 | 280.8,116 110.2x16 | +0 -10 +0 +0 |
| combo | EBU R128 (-23 LUFS) | 399,123 188x22 | 399,116 188x22 | +0 -7 +0 +0 |
| label | Loudness target: | 297,155 94x18 | 297.8,146 93.2x16 | +0 -10 +0 +0 |
| input | -23.0 LUFS | 399,153 188x22 | 399,146 78.4x22 | +0 -7 -109.6 +0 |
| label | Amber beyond: | 305,185 86x18 | 305.8,176 85.2x16 | +0 -10 +0 +0 |
| input | 2.0 LU | 399,183 188x22 | 399,176 54.9x22 | +0 -7 -133.1 +0 |
| label | Red beyond: | 321,215 70x18 | 321.8,206 69.2x16 | +0 -10 +0 +0 |
| input | 5.0 LU | 399,213 188x22 | 399,206 54.9x22 | +0 -7 -133.1 +0 |
| check | Hold the peak on the audio meters | 399,243 217x18 | 399,236 212.7x20 | +0 -6 -4.3 +0 |
| check | Latch the clip light until clicked | 399,269 192x18 | 399,264 188.2x20 | +0 -4 -3.8 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641

Only in Rust: input "Search settings" 11,40 190x22.3

#### settings-control-gpi

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | GPI Device | 243,73 60x18 | 221,86 62.8x16 | -22 +12 +2.8 +0 |
| input | COM1 | 412,100 131x22 | 285.2,117 320x22.3 | -126.8 +17 +189 +0.3 |
| label | Serial Port: | 332,102 61x18 | 221,119 60.2x16 | -111 +16 +0 +0 |
| combo | 115200 | 412,135 131x22 | 285.2,143.3 100x22 | -126.8 +8.3 -31 +0 |
| label | Baud Rate: | 332,138 61x18 | 221,145.3 60.2x16 | -111 +6.3 +0 +0 |
| label | GPI Input | 250,165 53x18 | 221,181.3 55.9x16 | -29 +15.3 +2.9 +0 |
| combo | Stop | 412,192 131x22 | 290.2,212.3 100x22 | -121.8 +20.3 -31 +0 |
| combo | Rising Edge | 570,192 131x22 | 421.8,212.3 101.6x22 | -148.2 +20.3 -29.4 +0 |
| label | GPI Input 1: | 327,194 66x18 | 221,215.3 65.2x16 | -106 +20.3 +0 +0 |
| combo | Play | 412,222 131x22 | 290.2,238.3 100x22 | -121.8 +16.3 -31 +0 |
| combo | Rising Edge | 570,222 131x22 | 421.8,238.3 101.6x22 | -148.2 +16.3 -29.4 +0 |
| label | GPI Input 2: | 327,224 66x18 | 221,241.3 65.2x16 | -106 +16.3 +0 +0 |
| combo | Play Now | 412,252 131x22 | 290.2,264.3 100x22 | -121.8 +12.3 -31 +0 |
| combo | Rising Edge | 570,252 131x22 | 421.8,264.3 101.6x22 | -148.2 +12.3 -29.4 +0 |
| label | GPI Input 3: | 327,254 66x18 | 221,267.3 65.2x16 | -106 +12.3 +0 +0 |
| combo | Pause / Resume | 412,282 131x22 | 290.2,290.3 127.5x22 | -121.8 +8.3 -3.5 +0 |
| combo | Rising Edge | 570,282 131x22 | 421.8,290.3 101.6x22 | -148.2 +8.3 -29.4 +0 |
| label | GPI Input 4: | 327,284 66x18 | 221,293.3 65.2x16 | -106 +8.3 +0 +0 |
| combo | Load | 412,312 131x22 | 290.2,316.3 100x22 | -121.8 +4.3 -31 +0 |
| combo | Rising Edge | 570,312 131x22 | 421.8,316.3 101.6x22 | -148.2 +4.3 -29.4 +0 |
| label | GPI Input 5: | 327,314 66x18 | 221,319.3 65.2x16 | -106 +4.3 +0 +0 |
| combo | Next | 412,342 131x22 | 290.2,342.3 100x22 | -121.8 +0.3 -31 +0 |
| combo | Rising Edge | 570,342 131x22 | 421.8,342.3 101.6x22 | -148.2 +0.3 -29.4 +0 |
| label | GPI Input 6: | 327,344 66x18 | 221,345.3 65.2x16 | -106 +0.3 +0 +0 |
| combo | Update | 412,372 131x22 | 290.2,368.3 100x22 | -121.8 -3.7 -31 +0 |
| combo | Rising Edge | 570,372 131x22 | 421.8,368.3 101.6x22 | -148.2 -3.7 -29.4 +0 |
| label | GPI Input 7: | 327,374 66x18 | 221,371.3 65.2x16 | -106 -3.7 +0 +0 |
| combo | Invoke | 412,402 131x22 | 290.2,394.3 100x22 | -121.8 -7.7 -31 +0 |
| combo | Rising Edge | 570,402 131x22 | 421.8,394.3 101.6x22 | -148.2 -7.7 -29.4 +0 |
| label | GPI Input 8: | 327,404 66x18 | 221,397.3 65.2x16 | -106 -7.7 +0 +0 |
| label | GPI Output | 240,433 63x18 | 221,432.3 66.7x16 | -19 -1.7 +3.7 +0 |
| combo | Rising Edge | 412,461 131x22 | 300.5,463.3 101.6x22 | -111.5 +2.3 -29.4 +0 |
| input | 100 | 644,461 81x22 | 485,464.3 40.6x22 | -159 +3.3 -40.4 +0 |
| label | GPI Output 1: | 317,463 76x18 | 221,466.3 75.5x16 | -96 +2.3 +0 +0 |
| label | Pulse Length: | 559,463 75x18 | 406.1,466.3 74.9x16 | -152.9 +2.3 +0 +0 |
| label | milliseconds | 734,463 70x18 | 529.6,467.3 69.2x16 | -204.4 +3.3 +0 +0 |
| combo | Rising Edge | 412,491 131x22 | 300.5,489.3 101.6x22 | -111.5 -1.7 -29.4 +0 |
| input | 100 | 644,491 81x22 | 485,490.3 40.6x22 | -159 -0.7 -40.4 +0 |
| label | GPI Output 2: | 317,493 76x18 | 221,492.3 75.5x16 | -96 -1.7 +0 +0 |
| label | Pulse Length: | 559,493 75x18 | 406.1,492.3 74.9x16 | -152.9 -1.7 +0 +0 |
| label | milliseconds | 734,493 70x18 | 529.6,493.3 69.2x16 | -204.4 -0.7 +0 +0 |
| combo | Rising Edge | 412,521 131x22 | 300.5,515.3 101.6x22 | -111.5 -5.7 -29.4 +0 |
| input | 100 | 644,521 81x22 | 485,516.3 40.6x22 | -159 -4.7 -40.4 +0 |
| label | GPI Output 3: | 317,523 76x18 | 221,518.3 75.5x16 | -96 -5.7 +0 +0 |
| label | Pulse Length: | 559,523 75x18 | 406.1,518.3 74.9x16 | -152.9 -5.7 +0 +0 |
| label | milliseconds | 734,523 70x18 | 529.6,519.3 69.2x16 | -204.4 -4.7 +0 +0 |
| combo | Rising Edge | 412,551 131x22 | 300.5,541.3 101.6x22 | -111.5 -9.7 -29.4 +0 |
| input | 100 | 644,551 81x22 | 485,542.3 40.6x22 | -159 -8.7 -40.4 +0 |
| label | GPI Output 4: | 317,553 76x18 | 221,544.3 75.5x16 | -96 -9.7 +0 +0 |
| label | Pulse Length: | 559,553 75x18 | 406.1,544.3 74.9x16 | -152.9 -9.7 +0 +0 |
| label | milliseconds | 734,553 70x18 | 529.6,545.3 69.2x16 | -204.4 -8.7 +0 +0 |
| combo | Rising Edge | 412,581 131x22 | 300.5,567.3 101.6x22 | -111.5 -13.7 -29.4 +0 |
| input | 100 | 644,581 81x22 | 485,568.3 40.6x22 | -159 -12.7 -40.4 +0 |
| label | GPI Output 5: | 317,583 76x18 | 221,570.3 75.5x16 | -96 -13.7 +0 +0 |
| label | Pulse Length: | 559,583 75x18 | 406.1,570.3 74.9x16 | -152.9 -13.7 +0 +0 |
| label | milliseconds | 734,583 70x18 | 529.6,571.3 69.2x16 | -204.4 -12.7 +0 +0 |
| combo | Rising Edge | 412,611 131x22 | 300.5,593.3 101.6x22 | -111.5 -17.7 -29.4 +0 |
| input | 100 | 644,611 81x22 | 485,594.3 40.6x22 | -159 -16.7 -40.4 +0 |
| label | GPI Output 6: | 317,613 76x18 | 221,596.3 75.5x16 | -96 -17.7 +0 +0 |
| label | Pulse Length: | 559,613 75x18 | 406.1,596.3 74.9x16 | -152.9 -17.7 +0 +0 |
| label | milliseconds | 734,613 70x18 | 529.6,597.3 69.2x16 | -204.4 -16.7 +0 +0 |
| combo | Rising Edge | 412,641 131x22 | 300.5,619.3 101.6x22 | -111.5 -21.7 -29.4 +0 |
| input | 100 | 644,641 81x22 | 485,620.3 40.6x22 | -159 -20.7 -40.4 +0 |
| label | GPI Output 7: | 317,643 76x18 | 221,622.3 75.5x16 | -96 -21.7 +0 +0 |
| label | Pulse Length: | 559,643 75x18 | 406.1,622.3 74.9x16 | -152.9 -21.7 +0 +0 |
| label | milliseconds | 734,643 70x18 | 529.6,623.3 69.2x16 | -204.4 -20.7 +0 +0 |
| combo | Rising Edge | 412,671 131x22 | 300.5,645.3 101.6x22 | -111.5 -25.7 -29.4 +0 |
| input | 100 | 644,671 81x22 | 485,646.3 40.6x22 | -159 -24.7 -40.4 +0 |
| label | GPI Output 8: | 317,673 76x18 | 221,648.3 75.5x16 | -96 -25.7 +0 +0 |
| label | Pulse Length: | 559,673 75x18 | 406.1,648.3 74.9x16 | -152.9 -25.7 +0 +0 |
| label | milliseconds | 734,673 70x18 | 529.6,649.3 69.2x16 | -204.4 -24.7 +0 +0 |
| tab | GPI | 255,40 39x22 | 258.5,40 39.3x22 | +3.5 +0 +0.3 +0 |
| tab | Live Stream | 294,40 85x22 | 301.8,40 85.2x22 | +7.8 +0 +0.2 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641

Only in Rust: input "Search settings" 11,40 190x22.3

#### settings-control-live-stream

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Live Stream | 237,73 66x18 | 399,86 65.2x16 | +162 +12 +0 +0 |
| combo | Disable | 726,99 120x22 | 399,110 188x22 | -327 +11 +68 +0 |
| label | Player log level: | 630,101 87x18 | 304.8,110 86.2x16 | -325.2 +8 +0 +0 |
| check | Disable audio in live stream | 322,102 176x17 | 399,230.3 171.8x20 | +77 +129.8 -4.2 +3 |
| input | 75 | 412,139 81x22 | 399,140 40x22 | -13 +1 -41 +0 |
| label | Quality: | 360,142 43x18 | 348.8,140 42.2x16 | -11.2 -3 +0 +0 |
| input | 9250 | 726,174 120x22 | 399,200 320x22.3 | -327 +26 +200 +0.3 |
| label | Network cache: | 316,177 87x18 | 304.8,170 86.2x16 | -11.2 -8 +0 +0 |
| label | Port: | 690,177 27x18 | 364.8,200 26.2x16 | -325.2 +22 +0 +0 |
| label | Parameters: | 292,208 68x18 | 323.8,258.3 67.2x16 | +31.8 +49.3 +0 +0 |
| label | Try: | 292,235 21x18 | 370.8,288.7 20.2x16 | +78.8 +52.7 +0 +0 |
| combo | Default | 412,234 434x22 | 399,288.7 300x22 | -13 +54.7 -134 +0 |
| label | None of these can be verified from here  | 412,262 336x14 | 399,318.7 403.8x16 | -13 +57.7 +67.8 +0 |
| tab | GPI | 255,40 39x22 | 258.5,40 39.3x22 | +3.5 +0 +0.3 +0 |
| tab | Live Stream | 294,40 85x22 | 301.8,40 85.2x22 | +7.8 +0 +0.2 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; label "%" 501,142 10x18; input "300" 412,174 81x22; label "milliseconds" 500,177 70x18; input "empty = the built-in parameter" 412,207 434x22

Only in Rust: input "Search settings" 11,40 190x22.3; input "300 milliseconds" 399,170 112.9x22; input "Everything after the URL in th" 399,258.3 320x22.3

#### settings-control-osc

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | OSC Input | 246,73 57x18 | 399,86 56.3x16 | +153 +12 +0 +0 |
| check | Enable OSC Monitor * | 322,102 145x17 | 399,110 140.2x20 | +77 +9.5 -4.8 +3 |
| input | 6250 | 422,139 113x22 | 399,138 320x22.3 | -23 -1 +207 +0.3 |
| check | Enable OSC Control * | 322,182 141x17 | 399,168.3 136.7x20 | +77 -12.2 -4.3 +3 |
| check | Enable OSC Control through Web Socket * | 570,182 257x17 | 399,226.7 252.4x20 | -171 +46.2 -4.6 +3 |
| input | 3250 | 422,219 113x22 | 399,196.3 320x22.3 | -23 -22.7 +207 +0.3 |
| input | 4250 | 712,219 113x22 | 399,254.7 320x22.3 | -313 +35.7 +207 +0.3 |
| label | OSC Output | 236,271 67x18 | 399,285 66.5x16 | +163 +13 +0 +0 |
| button | Add OSC Output | 322,565 33x22 | 221,381 33x22 | -101 -184 +0 +0 |
| button | Remove OSC Output | 361,565 33x22 | 258,381 33x22 | -103 -184 +0 +0 |
| tab | GPI | 255,40 39x22 | 258.5,40 39.3x22 | +3.5 +0 +0.3 +0 |
| tab | Live Stream | 294,40 85x22 | 301.8,40 85.2x22 | +7.8 +0 +0.2 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; label "UDP Port:" 358,141 55x18; label "UDP Port:" 358,221 55x18; label "Web Socket Port:" 608,221 95x18; list "" 322,302 535x251; header "" 323,303 25x23; header "Name" 348,303 150x23; header "Address" 498,303 150x23; header "Port" 648,303 50x23; header "Description" 698,303 158x23

Only in Rust: input "Search settings" 11,40 190x22.3; label "UDP Port: *" 327,138 64x16; label "UDP Port: *" 327,196.3 64x16; label "Web Socket Port: *" 287,254.7 104x16; label "Name" 265,307 33.6x16; label "Address" 362.7,307 45.2x16; label "Port" 417.4,307 23.6x16; label "Description" 461.4,307 64.1x16; button "Graphics" 265,329 69.2x22; image "" 221,332 16x16; label "10.0.0.31" 362.7,332 50.8x16; label "6251" 417.4,332 27.4x16; button "Lighting desk" 265,355 93.7x22; image "" 221,358 16x16; label "10.0.0.30" 362.7,358 50.8x16; label "6250" 417.4,358 27.4x16; label "Cues to lighting" 461.4,358 86.3x16

#### settings-general

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Startup | 221,57 46x17 | 221,53 45.2x16 | +0 -4.5 +0 +0 |
| check | Start in fullscreen | 399,93 120x18 | 399,86 115.7x20 | +0 -6 -4.3 +0 |
| label | Theme: * | 339,121 52x18 | 339,114 52x16 | +0 -8 +0 +0 |
| combo | Flat | 399,119 188x22 | 399,114 188x22 | +0 -5 +0 +0 |
| label | Font size: | 338,151 53x18 | 338.8,144 52.2x16 | +0 -8 +0 +0 |
| check | Use drop frame notation | 399,179 160x18 | 399,174 155.9x20 | +0 -4 -4.1 +0 |
| check | Refresh library automatically | 399,260 183x18 | 399,258 177.8x20 | +0 -1 -5.2 +0 |
| label | Interval: | 345,288 46x18 | 345.8,286 45.2x16 | +0 -3 +0 +0 |
| check | Show thumbnail tooltip | 399,316 153x18 | 399,316 148.5x20 | +0 +1 -4.5 +0 |
| label | Database | 221,361 57x17 | 221,395 56.5x16 | +0 +33.5 +0 +0 |
| check | Store thumbnails in database | 399,397 186x18 | 399,428 181.9x20 | +0 +32 -4.1 +0 |
| label | Delete thumbnails: | 285,426 106x17 | 285.8,456 105.2x16 | +0 +29.5 +0 +0 |
| button | Delete Now! | 399,423 188x23 | 399,456 87.9x22 | +0 +33 -100.1 -1 |
| label | This Machine | 221,473 79x17 | 221,509 78.8x16 | +0 +35.5 +0 +0 |
| check | Keep this machine awake while the client | 399,509 279x18 | 399,542 275.2x20 | +0 +34 -3.8 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "12" 399,149 188x22; label "pixels" 595,151 32x18; input "60" 399,286 188x22; label "seconds" 595,288 46x18

Only in Rust: input "Search settings" 11,40 190x22.3; input "12 pixels" 399,144 68.8x22; input "60 seconds" 399,286 82.7x22; check "Rescan after refreshing the li" 399,344 207.7x20

#### settings-hotkeys

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Action | 229,58 39x17 | 221,52 35.2x16 | -8 -6.5 -3.8 +0 |
| label | Primary Hotkey | 360,58 94x17 | 357.8,52 86x16 | -2.2 -6.5 -8 +0 |
| label | Alternative Hotkey | 661,58 114x17 | 509.8,52 102.6x16 | -151.2 -6.5 -11.4 +0 |
| label | Stop | 229,83 26x18 | 221,77 25.4x16 | -8 -7 +0 +0 |
| label | Play | 229,111 24x18 | 221,103 23x16 | -8 -9 +0 +0 |
| label | Play Now | 229,139 53x18 | 221,129 51.5x16 | -8 -11 +0 +0 |
| label | Load | 229,167 28x18 | 221,155 27.5x16 | -8 -13 +0 +0 |
| label | Pause / Resume | 229,195 90x18 | 221,181 89.5x16 | -8 -15 +0 +0 |
| label | Next | 229,223 27x18 | 221,207 26.1x16 | -8 -17 +0 +0 |
| label | Update | 229,251 42x18 | 221,233 41.1x16 | -8 -19 +0 +0 |
| label | Invoke | 229,279 37x18 | 221,259 36.8x16 | -8 -21 +0 +0 |
| label | Preview | 229,307 45x18 | 221,285 43.2x16 | -8 -23 +0 +0 |
| label | Clear | 229,335 29x18 | 221,311 28.9x16 | -8 -25 +0 +0 |
| label | Clear Video Layer | 229,363 98x18 | 221,337 97.2x16 | -8 -27 +0 +0 |
| label | Clear Channel | 229,391 79x18 | 221,363 78.1x16 | -8 -29 +0 +0 |
| label | Trigger Bank 1 | 229,419 80x18 | 221,389 80x16 | -8 -31 +0 +0 |
| label | Trigger Bank 2 | 229,447 80x18 | 221,415 80x16 | -8 -33 +0 +0 |
| button | Restore Defaults | 220,476 760x23 | 221,672 112.4x22 | +1 +196 -647.6 -1 |
| label | Preview Modifier Key (hold): | 220,507 167x18 | 221,708 155x1.4 | +1 +192.7 -12 -16.6 |
| combo | Shift | 393,505 55x22 | 380,706 100x3.4 | -13 +201 +45 -18.6 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "F1" 360,81 295x22; input "Press shortcut" 661,81 294x22; input "F2" 360,109 295x22; input "Press shortcut" 661,109 294x22; input "Press shortcut" 360,137 295x22; input "Press shortcut" 661,137 294x22; input "F3" 360,165 295x22; input "Press shortcut" 661,165 294x22; input "F4" 360,193 295x22; input "Press shortcut" 661,193 294x22; input "F5" 360,221 295x22; input "Press shortcut" 661,221 294x22; input "F6" 360,249 295x22; input "Press shortcut" 661,249 294x22; input "F7" 360,277 295x22; input "Press shortcut" 661,277 294x22; input "F8" 360,305 295x22; input "Press shortcut" 661,305 294x22; input "F10" 360,333 295x22; input "Press shortcut" 661,333 294x22; input "F11" 360,361 295x22; input "Press shortcut" 661,361 294x22; input "F12" 360,389 295x22; input "Press shortcut" 661,389 294x22; input "Ctrl+1" 360,417 295x22; input "Press shortcut" 661,417 294x22; input "Ctrl+2" 360,445 295x22; input "Press shortcut" 661,445 294x22; check "Fire playout hotkeys when the " 220,533 277x18; label "While the key is held, press E" 220,557 743x51; check "Esc twice clears every output " 220,614 240x18; label "Second Esc within:" 220,640 103x18; input "500 ms" 329,638 71x22; label "Pressing Esc twice within the " 220,666 743x34

Only in Rust: input "Search settings" 11,40 190x22.3; button "Stop Primary Hotkey: F1" 357.8,74 140x22; button "Stop Alternative Hotkey: none" 509.8,74 140x22; button "Play Primary Hotkey: F2" 357.8,100 140x22; button "Play Alternative Hotkey: none" 509.8,100 140x22; button "Play Now Primary Hotkey: none" 357.8,126 140x22; button "Play Now Alternative Hotkey: n" 509.8,126 140x22; button "Load Primary Hotkey: F3" 357.8,152 140x22; button "Load Alternative Hotkey: none" 509.8,152 140x22; button "Pause / Resume Primary Hotkey:" 357.8,178 140x22; button "Pause / Resume Alternative Hot" 509.8,178 140x22; button "Next Primary Hotkey: F5" 357.8,204 140x22; button "Next Alternative Hotkey: none" 509.8,204 140x22; button "Update Primary Hotkey: F6" 357.8,230 140x22; button "Update Alternative Hotkey: non" 509.8,230 140x22; button "Invoke Primary Hotkey: F7" 357.8,256 140x22; button "Invoke Alternative Hotkey: non" 509.8,256 140x22; button "Preview Primary Hotkey: F8" 357.8,282 140x22; button "Preview Alternative Hotkey: no" 509.8,282 140x22; button "Clear Primary Hotkey: F10" 357.8,308 140x22; button "Clear Alternative Hotkey: none" 509.8,308 140x22; button "Clear Video Layer Primary Hotk" 357.8,334 140x22; button "Clear Video Layer Alternative " 509.8,334 140x22; button "Clear Channel Primary Hotkey: " 357.8,360 140x22; button "Clear Channel Alternative Hotk" 509.8,360 140x22; button "Trigger Bank 1 Primary Hotkey:" 357.8,386 140x22; button "Trigger Bank 1 Alternative Hot" 509.8,386 140x22; button "Trigger Bank 2 Primary Hotkey:" 357.8,412 140x22; button "Trigger Bank 2 Alternative Hot" 509.8,412 140x22; button "Trigger Bank 3 Primary Hotkey:" 357.8,438 140x22; button "Trigger Bank 3 Alternative Hot" 509.8,438 140x22; label "Trigger Bank 3" 221,441 80x16; button "Trigger Bank 4 Primary Hotkey:" 357.8,464 140x22; button "Trigger Bank 4 Alternative Hot" 509.8,464 140x22; label "Trigger Bank 4" 221,467 80x16; button "Trigger Bank 5 Primary Hotkey:" 357.8,490 140x22; button "Trigger Bank 5 Alternative Hot" 509.8,490 140x22; label "Trigger Bank 5" 221,493 80x16; button "Trigger Bank 6 Primary Hotkey:" 357.8,516 140x22; button "Trigger Bank 6 Alternative Hot" 509.8,516 140x22

#### settings-look

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Channel Colors | 221,57 90x17 | 221,53 90x16 | +0 -4.5 +0 +0 |
| label | Color spacing: | 312,93 79x17 | 312.8,86 78.2x16 | +0 -7.5 +0 +0 |
| label | 137.5 | 651,93 31x17 | 583,88 30.6x16 | -68 -5.5 +0 +0 |
| label | Color offset: | 322,118 69x17 | 322.8,114 68.2x16 | +0 -4.5 +0 +0 |
| label | 120 | 651,118 21x17 | 583,116 20.6x16 | -68 -2.5 +0 +0 |
| label | Saturation: | 329,143 62x17 | 329.8,142 61.2x16 | +0 -1.5 +0 +0 |
| label | 0.7 | 651,143 17x17 | 583,144 16.9x16 | -68 +0.5 +0 +0 |
| label | Lightness: | 334,168 57x17 | 334.8,170 56.2x16 | +0 +1.5 +0 +0 |
| label | 0.3 | 651,168 17x17 | 583,172 16.9x16 | -68 +3.5 +0 +0 |
| label | 1 | 408,198 6x14 | 399,200 13.1x16 | -9 +3 +7.1 +0 |
| label | 2 | 436,198 6x14 | 416.1,200 13.1x16 | -19.9 +3 +7.1 +0 |
| label | 3 | 464,198 6x14 | 433.2,200 13.1x16 | -30.8 +3 +7.1 +0 |
| label | 4 | 492,198 6x14 | 450.3,200 13.1x16 | -41.7 +3 +7.1 +0 |
| label | 5 | 520,198 6x14 | 467.4,200 13.1x16 | -52.6 +3 +7.1 +0 |
| label | Interface Colors | 221,244 96x17 | 221,249 95.5x16 | +0 +4.5 +0 +0 |
| label | PVW button: | 321,283 70x17 | 321.8,282 69.2x16 | +0 -1.5 +0 +0 |
| label | STEP button: | 319,314 72x17 | 319.8,310 71.2x16 | +0 -4.5 +0 +0 |
| label | Preview border: | 303,345 88x17 | 303.8,338 87.2x16 | +0 -7.5 +0 +0 |
| label | Autostep highlight: | 285,376 106x17 | 285.8,366 105.2x16 | +0 -10.5 +0 +0 |
| label | Active indicator: | 301,407 90x17 | 301.8,394 89.2x16 | +0 -13.5 +0 +0 |
| label | Library section line: | 282,438 109x17 | 282.8,422 108.2x16 | +0 -16.5 +0 +0 |
| label | Header Colors | 221,485 85x17 | 221,473 84.3x16 | +0 -12.5 +0 +0 |
| label | Line | 510,521 22x15 | 399,508 23.4x16 | -111 -12.5 +0 +0 |
| label | Block | 675,521 29x15 | 470.4,508 30.1x16 | -204.6 -12.5 +0 +0 |
| label | Text | 847,521 21x15 | 548.4,508 22.8x16 | -298.6 -12.5 +0 +0 |
| label | Master: | 348,546 43x18 | 348.8,506 42.2x16 | +0 -41 +0 +0 |
| label | Active Rundown: | 298,576 93x18 | 298.8,534 92.2x16 | +0 -43 +0 +0 |
| check | Customize individually | 399,604 149x18 | 399,562 143.2x20 | +0 -41 -5.8 +0 |
| slider | Color spacing: | 399,94 244x15 | 399,86 180x20 | +0 -8 -64 +5 |
| slider | Color offset: | 399,119 244x15 | 399,114 180x20 | +0 -5 -64 +5 |
| slider | Saturation: | 399,144 244x15 | 399,142 180x20 | +0 -2 -64 +5 |
| slider | Lightness: | 399,169 244x15 | 399,170 180x20 | +0 +1 -64 +5 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; label "" 399,280 60x22; button "..." 651,280 77x23; label "" 399,311 60x22; button "..." 651,311 77x23; label "" 399,342 60x22; button "..." 651,342 77x23; label "" 399,373 60x22; button "..." 651,373 77x23; label "" 399,404 60x22; button "..." 651,404 77x23; label "" 399,435 60x22; button "..." 651,435 77x23; label "" 501,544 40x22; label "" 669,544 40x22; label "" 837,544 40x22; label "" 501,574 40x22; label "" 669,574 40x22; label "" 837,574 40x22

Only in Rust: input "Search settings" 11,40 190x22.3; label "Line" 399,536 23.4x16; label "Block" 470.4,536 30.1x16; label "Text" 548.4,536 22.8x16

#### settings-panels-layout

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| combo | (none saved yet) | 238,96 367x22 | 228,133 220x22 | -10 +37 -147 +0 |
| button | Apply | 613,96 77x23 | 452,133 51.4x22 | -161 +37 -25.6 -1 |
| button | Save As... | 698,96 77x23 | 507.4,133 72x22 | -190.6 +37 -5 -1 |
| button | Rename... | 783,96 78x23 | 583.4,133 75.7x22 | -199.6 +37 -2.3 -1 |
| button | Delete | 869,96 77x23 | 663.1,133 56.2x22 | -205.9 +37 -20.8 -1 |
| row | Preview | 12,120 188x17 | 784,273 43.2x16 | +772 +153 -144.8 -1 |
| label | Column Order (drag to reorder): | 221,142 179x17 | 221,176 178.5x16 | +0 +33.5 +0 +0 |
| row | Panel 1 | 222,170 47x30 | 221,216 61x22 | -1 +46 +14 -8 |
| row | Main Window | 277,170 84x30 | 286,216 96.2x22 | +9 +46 +12.2 -8 |
| row | Panel 2 | 369,170 47x30 | 386.2,216 61x22 | +17.2 +46 +14 -8 |
| row | Panel 3 | 424,170 47x30 | 451.2,216 61x22 | +27.2 +46 +14 -8 |
| row | Panel 4 | 479,170 47x30 | 516.2,216 61x22 | +37.2 +46 +14 -8 |
| row | Audio Levels | 238,228 110x17 | 232,273 69.9x16 | -6 +45 -40.1 -1 |
| row | Clock | 388,228 93x17 | 370,273 29.9x16 | -18 +45 -63.1 -1 |
| row | Library | 238,245 110x17 | 232,293 38.9x16 | -6 +48 -71.1 -1 |
| row | Server Status | 388,245 93x17 | 370,293 73.8x16 | -18 +48 -19.2 -1 |
| row | Live | 836,245 100x17 | 784,293 22x16 | -52 +48 -78 -1 |
| row | Status Bar | 238,262 110x17 | 232,313 57.3x16 | -6 +51 -52.7 -1 |
| row | Activity | 388,262 93x17 | 370,313 39.9x16 | -18 +51 -53.1 -1 |
| row | NDI | 836,262 100x17 | 784,313 21.2x16 | -52 +51 -78.8 -1 |
| row | Trigger Banks | 388,279 93x17 | 370,333 75.7x16 | -18 +54 -17.3 -1 |
| row | Performance | 836,279 100x17 | 784,333 72.7x16 | -52 +54 -27.3 -1 |
| row | Http Log | 388,296 93x17 | 370,353 47.8x16 | -18 +57 -45.2 -1 |
| row | Google Sheets | 836,296 100x17 | 784,353 80.1x16 | -52 +57 -19.9 -1 |
| row | Inspector | 388,313 93x17 | 370,373 52.6x16 | -18 +60 -40.4 -1 |
| label | Drag widgets between panels. Changes app | 221,354 314x17 | 221,426 313.5x16 | +0 +71.5 +0 +0 |
| button | Reset Default | 866,351 97x23 | 538.5,424 94.8x22 | -327.5 +73 -2.2 -1 |
| label | Panel | 238,405 31x17 | 221,502 31x16 | -17 +96.5 +0 +0 |
| label | Size Mode | 596,405 58x17 | 318.6,502 57.2x16 | -277.4 +96.5 +0 +0 |
| label | Audio Levels | 238,432 70x18 | 232,273 69.9x16 | -6 -160 +0 +0 |
| combo | Fixed | 596,430 350x22 | 318.6,524 100x22 | -277.4 +94 -250 +0 |
| label | Preview | 238,462 45x18 | 784,273 43.2x16 | +546 -190 +0 +0 |
| combo | Resizable | 596,460 350x22 | 318.6,550 100x22 | -277.4 +90 -250 +0 |
| label | Library | 238,492 40x18 | 232,293 38.9x16 | -6 -200 +0 +0 |
| combo | Expanding | 596,490 350x22 | 318.6,576 100x22 | -277.4 +86 -250 +0 |
| label | Status Bar | 238,522 58x18 | 232,313 57.3x16 | -6 -210 +0 +0 |
| combo | Fixed | 596,520 350x22 | 318.6,602 100x22 | -277.4 +82 -250 +0 |
| label | Clock | 238,552 31x18 | 370,273 29.9x16 | +132 -280 +0 +0 |
| combo | Fixed | 596,550 350x22 | 318.6,628 100x22 | -277.4 +78 -250 +0 |
| label | Server Status | 238,582 74x18 | 370,293 73.8x16 | +132 -290 +0 +0 |
| combo | Fixed | 596,580 350x22 | 318.6,654 100x22 | -277.4 +74 -250 +0 |
| label | Activity | 238,612 41x18 | 370,313 39.9x16 | +132 -300 +0 +0 |
| combo | Expanding | 596,610 350x22 | 318.6,680 100x22 | -277.4 +70 -250 +0 |
| label | Trigger Banks | 238,642 76x18 | 370,333 75.7x16 | +132 -310 +0 +0 |
| combo | Fixed | 596,640 350x22 | 318.6,706 100x3.4 | -277.4 +66 -250 -18.6 |
| label | Live | 238,672 22x18 | 784,293 22x16 | +546 -380 +0 +0 |
| label | NDI | 238,702 22x18 | 784,313 21.2x16 | +546 -390 +0 +0 |
| tab | Layout | 268,40 57x22 | 271.8,40 57.8x22 | +3.8 +0 +0.8 +0 |
| row | Preview | 836,228 100x17 | 12,120 188x17 | -824 -108 +88 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; list "" 221,165 742x40; list "" 237,227 112x102; list "" 387,227 111x102; list "" 536,227 112x102; list "" 686,227 111x102; list "" 835,227 112x102; combo "Resizable" 596,670 350x22; combo "Resizable" 596,700 350x22

Only in Rust: input "Search settings" 11,40 190x22.3; label "Saved Layouts" 221,86 80x16; label "Saved Layouts" 228,113 80x16; label "Column Order (drag to reorder)" 221,196 178.5x16; button "Panel 1" 221,216 61x22; button "Main Window" 286,216 96.2x22; button "Panel 2" 386.2,216 61x22; button "Panel 3" 451.2,216 61x22; button "Panel 4" 516.2,216 61x22; label "Panel 1" 228,249 41x16; label "Panel 2" 366,249 41x16; label "Panel 3" 504,249 41x16; label "Panel 4" 642,249 41x16; label "Hidden" 780,249 40.7x16; label "Performance" 784,333 72.7x16; label "Http Log" 370,353 47.8x16; label "Google Sheets" 784,353 80.1x16; label "Inspector" 370,373 52.6x16; label "Shotbox" 784,373 46.1x16; row "Shotbox" 784,373 46.1x16; label "Simple Inspector" 784,393 93.6x16; row "Simple Inspector" 784,393 93.6x16; label "Drag widgets between panels. C" 221,450 313.5x16; label "Panel Sizing" 221,480 66.3x16; label "Audio Levels" 221,527 69.9x16; label "Preview" 221,553 43.2x16; label "Library" 221,579 38.9x16; label "Status Bar" 221,605 57.3x16; label "Clock" 221,631 29.9x16; label "Server Status" 221,657 73.8x16; label "Activity" 221,683 39.9x16

#### settings-panels-panels

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Panels | 222,79 40x17 | 221,89 39.4x16 | +0 +9.5 +0 +0 |
| check | Show STEP button in Server Status * | 400,115 224x18 | 399,122 219.6x20 | -1 +8 -4.4 +0 |
| check | Show PVW button in Server Status * | 400,141 222x18 | 399,150 218x20 | -1 +10 -4 +0 |
| check | Show Servers in Server Status * | 400,167 197x18 | 399,178 193.2x20 | -1 +12 -3.8 +0 |
| check | Show Channel Locks in Server Status * | 400,193 236x18 | 399,206 232x20 | -1 +14 -4 +0 |
| check | Show Channel Headers in Activity | 400,219 209x18 | 399,234 204.2x20 | -1 +16 -4.8 +0 |
| check | Show Bank Icons in Trigger Banks | 400,245 209x18 | 399,262 204.4x20 | -1 +18 -4.6 +0 |
| check | Show only last response in Http Log | 400,271 221x18 | 399,290 217x20 | -1 +20 -4 +0 |
| check | Show last action in statusbar | 400,297 182x18 | 399,318 178x20 | -1 +22 -4 +0 |
| check | Mark the last item fired on each channel | 400,323 247x18 | 399,346 242.9x20 | -1 +24 -4.1 +0 |
| label | Server connect button: | 264,351 128x18 | 263.8,374 127.2x16 | +0 +22 +0 +0 |
| combo | Ask before disconnecting | 400,349 211x22 | 399,374 188x22 | -1 +25 -23 +0 |
| check | Activity panel grows to fill available s | 400,379 251x18 | 399,404 247.2x20 | -1 +26 -3.8 +0 |
| label | NDI | 222,424 23x17 | 221,455 22.6x16 | +0 +30.5 +0 +0 |
| label | NDI Outputs: | 318,462 74x18 | 317.8,488 73.2x16 | +0 +25 +0 +0 |
| input | 1 | 400,460 211x22 | 399,488 40x22 | -1 +28 -171 +0 |
| check | Reconnect NDI sources on startup | 400,490 213x18 | 399,518 208.4x20 | -1 +29 -4.6 +0 |
| label | NDI Bandwidth: | 304,518 88x18 | 303.8,546 87.2x16 | +0 +27 +0 +0 |
| combo | High (Full Quality) | 400,516 211x22 | 399,546 188x22 | -1 +30 -23 +0 |
| label | NDI Frame Rate Limit: | 270,548 122x18 | 269.8,576 121.2x16 | +0 +27 +0 +0 |
| combo | Off (Source Rate) | 400,546 211x22 | 399,576 188x22 | -1 +30 -23 +0 |
| label | NDI Scaling: | 325,578 67x18 | 324.8,606 66.2x16 | +0 +27 +0 +0 |
| combo | Smooth (High Quality) | 400,576 211x22 | 399,606 188x22 | -1 +30 -23 +0 |
| label | Clock | 222,625 34x17 | 221,659 32.3x16 | +0 +33.5 +0 +0 |
| check | Show second clock | 400,661 128x18 | 399,692 122.7x17.4 | -1 +30.7 -5.3 +0 |
| tab | Layout | 268,40 57x22 | 271.8,40 57.8x22 | +3.8 +0 +0.8 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; label "Clock Timezone 1:" 291,689 101x18; combo "Local" 400,687 296x22

Only in Rust: input "Search settings" 11,40 190x22.3

#### settings-preview

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Preview | 221,57 49x17 | 221,53 47.2x16 | +0 -4.5 +0 +0 |
| check | Show preview mode border | 399,93 176x18 | 399,86 171.8x20 | +0 -6 -4.2 +0 |
| check | Previewing a template loads it without p | 399,119 289x18 | 399,114 284.4x20 | +0 -4 -4.6 +0 |
| check | Legacy preview: server thumbnails only,  | 399,145 336x18 | 399,142 331.7x20 | +0 -2 -4.3 +0 |
| check | Stills: the real image from the media fo | 399,196 260x18 | 399,194 256x20 | +0 -1 -4 +0 |
| check | Movies: the clip itself, with transport  | 399,222 272x18 | 399,222 268.1x20 | +0 +1 -3.9 +0 |
| check | Start playing a video as soon as it is s | 399,248 269x18 | 399,250 264.5x20 | +0 +3 -4.5 +0 |
| check | Audio meters over the picture (decodes t | 399,274 332x18 | 399,278 328.1x20 | +0 +5 -3.9 +0 |
| check | Render templates in the Preview panel (n | 399,300 365x18 | 399,306 359.8x20 | +0 +7 -5.2 +0 |
| check | Enable OGraf graphics support (rendering | 399,326 379x18 | 399,334 374.4x20 | +0 +9 -4.6 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; label "When legacy is off, show in th" 399,171 221x17

Only in Rust: input "Search settings" 11,40 190x22.3

#### settings-rundown

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Playback | 221,57 55x17 | 221,53 53.7x16 | +0 -4.5 +0 +0 |
| check | Count video progress down | 405,93 176x18 | 403.2,86 171.2x20 | -1.8 -6 -4.8 +0 |
| check | Disable in and out points in video progr | 405,119 260x18 | 403.2,114 256.2x20 | -1.8 -4 -3.8 +0 |
| check | Mark used items (Windows and Linux only) | 405,145 261x18 | 403.2,142 256.9x20 | -1.8 -2 -4.1 +0 |
| check | Use freeze on load for video items | 405,171 213x18 | 403.2,170 208.7x20 | -1.8 +0 -4.3 +0 |
| label | Duration format: | 303,199 94x18 | 302,198 93.2x16 | +0 -2 +0 +0 |
| combo | Human Readable | 405,197 181x22 | 403.2,198 188x22 | -1.8 +1 +7 +0 |
| label | Delay in: | 349,229 48x18 | 348,228 47.2x16 | +0 -2 +0 +0 |
| combo | Milliseconds | 405,227 181x22 | 403.2,228 188x22 | -1.8 +1 +7 +0 |
| label | Duration in: | 331,259 66x18 | 330,258 65.2x16 | +0 -2 +0 +0 |
| combo | Milliseconds | 405,257 181x22 | 403.2,258 188x22 | -1.8 +1 +7 +0 |
| label | OSC update rate: | 302,289 95x18 | 301,288 94.2x16 | +0 -2 +0 +0 |
| input | 200 ms | 405,287 181x22 | 403.2,288 60.6x22 | -1.8 +1 -120.4 +0 |
| label | Undo history limit: | 293,319 104x18 | 292,318 103.2x16 | +0 -2 +0 +0 |
| input | 50 | 405,317 181x22 | 403.2,318 40x22 | -1.8 +1 -141 +0 |
| label | Repository | 221,366 65x17 | 221,371 64.6x16 | +0 +4.5 +0 +0 |
| input | 8250 | 405,432 181x22 | 403.2,434.3 320x22.3 | -1.8 +2.3 +139 +0.3 |
| label | Rundown | 221,481 57x17 | 221,487.7 56.6x16 | +0 +6.2 +0 +0 |
| check | Keep a recovery copy of unsaved rundowns | 405,517 265x18 | 403.2,520.7 260.4x20 | -1.8 +4.7 -4.6 +0 |
| label | Recovery copy every: | 280,545 117x18 | 279,548.7 116.2x16 | +0 +2.7 +0 +0 |
| input | 3 min | 405,543 181x22 | 403.2,548.7 51.6x22 | -1.8 +5.7 -129.4 +0 |
| check | Mark items whose media is missing when a | 405,573 355x18 | 403.2,578.7 351x20 | -1.8 +6.7 -4 +0 |
| label | Reference picture from preview | 221,601 176x18 | 221,606.7 174.2x16 | +0 +4.7 +0 +0 |
| combo | Automatic: NDI if the channel has an out | 405,599 558x22 | 403.2,606.7 381.1x22 | -1.8 +7.7 -176.9 +0 |
| label | Shell Commands | 221,648 100x17 | 221,659.7 99.4x16 | +0 +11.2 +0 +0 |
| check | Allow Shell Command items to run | 405,684 215x18 | 403.2,692.7 210.9x16.7 | -1.8 +8.1 -4.1 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "URL" 405,402 558x22

Only in Rust: input "Search settings" 11,40 190x22.3; input "http://<host>:<port>/urllist/<" 403.2,404 320x22.3

#### settings-servers-server-settings

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Servers | 222,79 45x17 | 221,89 44.5x16 | +0 +9.5 +0 +0 |
| label | Scanner port: | 316,117 76x18 | 315.8,122 75.2x16 | +0 +4 +0 +0 |
| input | 8000 | 400,115 187x22 | 399,122 47.4x22 | -1 +7 -139.6 +0 |
| label | Server releases from: | 273,147 119x18 | 272.8,152 118.2x16 | +0 +4 +0 +0 |
| label | Nightly builds from: | 282,177 110x18 | 281.8,182.3 109.2x16 | +0 +4.3 +0 +0 |
| check | Tell me about new stable server releases | 400,205 248x18 | 399,212.7 244x20 | -1 +8.7 -4 +0 |
| tab | Server Settings | 273,40 103x22 | 276.6,40 103.5x22 | +3.6 +0 +0.5 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "https://api.github.com/repos/C" 400,145 578x22; input "https://casparcg.com/builds/Ca" 400,175 578x22

Only in Rust: input "Search settings" 11,40 190x22.3; input "Where Download Server Build an" 399,152 320x22.3; input "Where Download Server Build li" 399,182.3 320x22.3

#### settings-servers-servers

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | CasparCG | 248,73 55x18 | 221,86 55x16 | -27 +12 +0 +0 |
| button | Add CasparCG Server | 322,678 33x22 | 221,182 33x22 | -101 -496 +0 +0 |
| button | Remove CasparCG Server | 361,678 33x22 | 258,182 33x22 | -103 -496 +0 +0 |
| button | Import CasparCG Servers | 824,678 33x22 | 946,182 33x22 | +122 -496 +0 +0 |
| tab | Server Settings | 273,40 103x22 | 276.6,40 103.5x22 | +3.6 +0 +0.5 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; list "" 322,104 535x561; header "" 323,105 25x23; header "Name" 348,105 150x23; header "Address" 498,105 150x23; header "Port" 648,105 50x23; header "Description" 698,105 150x23; header "Username" 848,105 150x23; header "Password" 998,105 150x23; header "Version" 1148,105 150x23; header "Shadow" 1298,105 150x23; header "Channels" 1448,105 150x23; header "Channel Formats" 1598,105 150x23; header "Preview Channel" 1748,105 150x23; header "Locked Channel" 1898,105 150x23

Only in Rust: input "Search settings" 11,40 190x22.3; label "Name" 265,108 33.6x16; label "Address" 335.7,108 45.2x16; label "Port" 390.5,108 23.6x16; label "Description" 434.5,108 64.1x16; label "Username" 511.5,108 58x16; label "Password" 573.5,108 53.9x16; label "Version" 631.4,108 41.9x16; label "Shadow" 677.3,108 44.3x16; label "Channels" 725.7,108 51.8x16; label "Channel Formats" 781.5,108 95.4x16; label "Preview Channel" 904.3,108 74.7x16; button "Studio A" 265,130 66.5x22; image "" 221,133 16x16; label "127.0.0.1" 335.7,133 50.8x16; label "5250" 390.5,133 27.4x16; label "Main playout" 434.5,133 73x16; label "2.4.3" 631.4,133 27x16; label "No" 677.3,133 16.3x16; label "2" 725.7,133 6.9x16; label "1080i5000,1080i5000" 781.5,133 118.8x16; label "2" 904.3,133 6.9x16; button "Studio B" 265,156 66.7x22; image "" 221,159 16x16; label "127.0.0.2" 335.7,159 50.8x16; label "5251" 390.5,159 27.4x16; label "Backup" 434.5,159 41.2x16; label "operator" 511.5,159 49.1x16; label "******" 573.5,159 39.7x16; label "2.4.3" 631.4,159 27x16; label "Yes" 677.3,159 18.6x16; label "1" 725.7,159 6.9x16; label "1080p5000" 781.5,159 62.2x16

#### settings-sharing-live-run-sheet

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Live Run Sheet | 222,79 89x17 | 221,89 88.2x16 | +0 +9.5 +0 +0 |
| check | Serve a live run sheet on the network | 400,115 231x18 | 399,122 225.8x20 | -1 +8 -5.2 +0 |
| label | Countdown amber at: | 270,143 122x18 | 269.8,150 121.2x16 | +0 +6 +0 +0 |
| input | 30 s left | 400,141 187x22 | 399,150 63.8x22 | -1 +9 -123.2 +0 |
| label | Countdown red at: | 288,173 104x18 | 287.8,180 103.2x16 | +0 +6 +0 +0 |
| input | 10 s left | 400,171 187x22 | 399,180 63.8x22 | -1 +9 -123.2 +0 |
| label | Run sheet token: | 298,203 94x18 | 297.8,210 93.2x16 | +0 +6 +0 +0 |
| label | Web server listens on: | 269,233 123x18 | 268.8,240.3 122.2x16 | +0 +6.3 +0 +0 |
| combo | Every network | 400,231 383x22 | 399,240.3 188x22 | -1 +9.3 -195 +0 |
| tab | Templates | 313,40 77x22 | 317,40 77.4x22 | +4 +0 +0.4 +0 |
| tab | Sheets | 390,40 57x22 | 398.5,40 57.4x22 | +8.5 +0 +0.4 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "empty = anyone on the network " 400,201 578x22

Only in Rust: input "Search settings" 11,40 190x22.3; input "When set, the run sheet opens " 399,210 320x22.3

#### settings-sharing-sheets

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Service URL: | 238,98 69x18 | 228,122.2 68.4x16 | -10 +23.2 +0 +0 |
| label | Reads per minute: | 238,128 103x18 | 228,148.3 102.2x16 | -10 +19.3 +0 +0 |
| input | 60 | 349,126 68x22 | 334.2,145.3 40x22 | -14.8 +19.3 -28 +0 |
| check | Serve the sheet cache from this client | 238,196 231x18 | 228,211.3 226.6x20 | -10 +16.3 -4.4 +0 |
| label | Port: | 238,224 27x18 | 228,238.3 26.8x16 | -10 +13.3 +0 +0 |
| input | 3000 | 477,222 68x22 | 305.7,235.3 47.4x22 | -171.3 +13.3 -20.6 +0 |
| label | Cache folder: | 238,254 74x18 | 228,264.5 73.7x16 | -10 +9.5 +0 +0 |
| check | Bypass — answer nothing, keep writing | 238,282 241x18 | 228,287.7 237.1x20 | -10 +6.7 -3.9 +0 |
| button | Clear cache (empty) | 238,308 135x23 | 228,311.7 133.1x22 | -10 +3.7 -1.9 -1 |
| label | Ticked, a project's templates read the c | 238,379 434x51 | 228,377.7 434.3x48 | -10 -2.8 +0 -3 |
| label | No project.js found under any device's t | 247,447 299x17 | 228,429.7 298.5x16 | -19 -17.8 +0 +0 |
| button | Rescan | 238,481 77x23 | 228,449.7 59.6x22 | -10 -31.3 -17.4 -1 |
| label | Treat a tab as stale after: | 238,554 138x18 | 228,518.7 137.5x16 | -10 -36.3 +0 +0 |
| input | 30 s | 596,552 68x22 | 369.5,515.7 42.6x22 | -226.5 -36.3 -25.4 +0 |
| label | Space refreshes by: | 238,584 108x18 | 228,544.7 108x16 | -10 -40.3 +0 +0 |
| input | 1500 ms | 596,582 77x22 | 369.5,541.7 67.4x22 | -226.5 -40.3 -9.6 +0 |
| label | Refreshes read through the keyless proxy | 238,612 460x51 | 228,567.7 458.7x48 | -10 -45.8 +0 -3 |
| tab | Templates | 313,40 77x22 | 317,40 77.4x22 | +4 +0 +0.4 +0 |
| tab | Sheets | 390,40 57x22 | 398.5,40 57.4x22 | +8.5 +0 +0.4 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "http://localhost:3000/local_se" 349,96 597x22; input "/home/claude/inkvolcano/caspar" 477,252 469x22

Only in Rust: input "Search settings" 11,40 190x22.3; label "Cache Service" 221,92 76.9x16; input "The cache the client reads bef" 334.2,119 340x22.3; label "Host The Cache In This Client" 221,184.3 161.9x16; input "File names match the PHP servi" 305.7,261.3 340x22.3; label "Template Projects" 221,350.7 99.4x16; label "Warming" 221,488.7 50.6x16; label "Strain Reporting" 221,632.7 90.5x16; label "This client can only count its" 228,659.7 466.2x49.7

#### settings-sharing-templates

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Getting templates here is the first two  | 221,71 741x90 | 221,86 745.1x112 | +0 +26 +4.1 +22 |
| check | Let a dev machine install template packs | 238,192 322x18 | 228,235 318x20 | -10 +44 -4 +0 |
| label | Token: | 238,221 37x17 | 228,262.2 36.4x16 | -10 +40.7 +0 +0 |
| button | Generate | 869,218 77x23 | 637.6,260.4 71.9x22 | -231.4 +42.4 -5.1 -1 |
| label | Install into: | 238,251 62x18 | 228,288.5 61.6x16 | -10 +36.5 +0 +0 |
| label | Needs the dev machine to be able to reac | 238,279 465x85 | 228,311.7 465x80 | -10 +30.2 +0 -5 |
| check | Check for new template packs | 238,412 190x18 | 228,435.7 185.5x20 | -10 +24.7 -4.5 +0 |
| label | Source: | 238,440 42x18 | 228,462.9 41.5x16 | -10 +21.9 +0 +0 |
| label | Token: | 238,470 37x18 | 228,489.2 36.4x16 | -10 +18.2 +0 +0 |
| label | GitHub: avatar → Settings → Developer se | 393,498 553x68 | 302.2,512.4 663.7x48 | -90.8 +4.4 +110.7 -20 |
| label | Check every: | 238,576 71x18 | 228,567.6 70.2x16 | -10 -9.4 +0 +0 |
| input | 15 min | 393,574 179x22 | 302.2,565.6 58.4x22 | -90.8 -8.4 -120.6 +0 |
| label | Files per check: | 580,576 85x18 | 364.6,568.6 85x16 | -215.4 -8.4 +0 +0 |
| input | 500 | 673,574 68x22 | 453.6,565.6 40.6x22 | -219.4 -8.4 -27.4 +0 |
| label | GitHub API: | 761,576 64x18 | 498.2,568.6 64.1x16 | -262.8 -8.4 +0 +0 |
| label | Packs: | 238,604 35x17 | 228,593.7 34.8x16 | -10 -10.8 +0 +0 |
| button | Get packs | 767,604 179x23 | 306.2,590.7 74.6x22 | -460.8 -13.3 -104.4 -1 |
| tab | Templates | 313,40 77x22 | 317,40 77.4x22 | +4 +0 +0.4 +0 |
| tab | Sheets | 390,40 57x22 | 398.5,40 57.4x22 | +8.5 +0 +0.4 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; input "press Generate" 308,218 553x22; input "Install into:" 308,249 638x22; input "https://example.com/relay/rela" 393,438 553x22; input "read-only token for whichever " 393,468 553x22; input "https://api.github.com" 833,574 113x22; list "" 393,604 366x120

Only in Rust: input "Search settings" 11,40 190x22.3; label "Accept Template Pushes" 221,208 135.4x16; input "The pusher has to send this. A" 293.6,260.2 340x22.3; input "Left empty, packs go to the te" 293.6,285.3 340x22.3; label "Pull Packs From A Relay Or Git" 221,408.7 191.6x16; input "A relay: the full address of i" 302.2,459.7 340x22.3; input "For a relay: its DOWNLOAD_TOKE" 302.2,486 340x22.3; input "Empty for github.com. A GitHub" 566.2,565.6 340x22.3; label "Nothing ticked: this client fo" 302.2,618.7 477.1x16; check "Ignore what this machine is as" 228,640.7 348.4x20; button "Test" 228,664.7 42.5x22; button "Check now" 274.5,664.7 80.5x22; label "Use a PRIVATE repository. Anyo" 228,690.7 313.1x16

#### settings-simple-mode

| Kind | Text | C++ | Rust | dx dy dw dh |
|---|---|---|---|---|
| label | Panel layout used while Simple Mode is a | 220,49 386x17 | 221,50 383.8x16 | +1 +0.5 -2.2 +0 |
| combo | (none saved yet) | 237,97 385x22 | 228,97 220x22 | -9 +0 -165 +0 |
| button | Apply | 630,97 77x23 | 452,97 51.4x22 | -178 +0 -25.6 -1 |
| button | Save As... | 715,97 77x23 | 507.4,97 72x22 | -207.6 +0 -5 -1 |
| button | Rename... | 800,97 78x23 | 583.4,97 75.7x22 | -216.6 +0 -2.3 -1 |
| button | Delete | 886,97 77x23 | 663.1,97 56.2x22 | -222.9 +0 -20.8 -1 |
| row | Preview | 12,120 188x17 | 784,227 43.2x16 | +772 +107 -144.8 -1 |
| label | Column Order (drag to reorder): | 220,143 179x17 | 221,130 178.5x16 | +0 -13.5 +0 +0 |
| row | Main Window | 221,171 84x30 | 221,150 96.2x22 | +0 -21 +12.2 -8 |
| row | Panel 1 | 313,171 47x30 | 321.2,150 61x22 | +8.2 -21 +14 -8 |
| row | Panel 2 | 368,171 47x30 | 386.2,150 61x22 | +18.2 -21 +14 -8 |
| row | Panel 3 | 423,171 47x30 | 451.2,150 61x22 | +28.2 -21 +14 -8 |
| row | Panel 4 | 478,171 47x30 | 516.2,150 61x22 | +38.2 -21 +14 -8 |
| row | Audio Levels | 850,229 113x17 | 784,207 69.9x16 | -66 -22 -43.1 -1 |
| row | Library | 850,263 113x17 | 784,247 38.9x16 | -66 -16 -74.1 -1 |
| row | Status Bar | 850,280 113x17 | 784,267 57.3x16 | -66 -13 -55.7 -1 |
| row | Clock | 850,297 113x17 | 784,287 29.9x16 | -66 -10 -83.1 -1 |
| row | Server Status | 850,314 113x17 | 784,307 73.8x16 | -66 -7 -39.2 -1 |
| row | Activity | 850,331 113x17 | 784,327 39.9x16 | -66 -4 -73.1 -1 |
| row | Trigger Banks | 850,348 113x17 | 784,347 75.7x16 | -66 -1 -37.3 -1 |
| row | Live | 850,365 113x17 | 784,367 22x16 | -66 +2 -91 -1 |
| row | NDI | 850,382 113x17 | 784,387 21.2x16 | -66 +5 -91.8 -1 |
| row | Performance | 850,399 113x17 | 784,407 72.7x16 | -66 +8 -40.3 -1 |
| row | Http Log | 850,416 113x17 | 784,427 47.8x16 | -66 +11 -65.2 -1 |
| row | Google Sheets | 850,433 113x17 | 784,447 80.1x16 | -66 +14 -32.9 -1 |
| row | Shotbox | 850,450 113x17 | 784,467 46.1x16 | -66 +17 -66.9 -1 |
| row | Inspector | 850,467 113x17 | 784,487 52.6x16 | -66 +20 -60.4 -1 |
| row | Simple Inspector | 850,484 113x17 | 784,507 93.6x16 | -66 +23 -19.4 -1 |
| label | Drag widgets between panels. Changes app | 220,614 314x17 | 221,540 313.5x16 | +0 -74.5 +0 +0 |
| button | Reset Default | 883,611 97x23 | 538.5,538 94.8x22 | -344.5 -73 -2.2 -1 |
| check | Show play/stop controls on buttons | 237,665 218x18 | 221,594 216.2x20 | -16 -70 +0 +0 |
| check | Show preview (PVW) control on buttons | 463,665 240x18 | 441.2,594 237.5x20 | -21.8 -70 -2.5 +0 |
| row | Preview | 850,246 113x17 | 12,120 188x17 | -838 -126 +75 +0 |

Only in C++: input "Search settings" 11,40 190x22; list "" 11,68 190x641; list "" 220,166 760x40; list "" 236,228 115x361; list "" 389,228 115x361; list "" 542,228 116x361; list "" 696,228 115x361; list "" 849,228 115x361

Only in Rust: input "Search settings" 11,40 190x22.3; label "Saved Layouts" 228,77 80x16; button "Main Window" 221,150 96.2x22; button "Panel 1" 321.2,150 61x22; button "Panel 2" 386.2,150 61x22; button "Panel 3" 451.2,150 61x22; button "Panel 4" 516.2,150 61x22; label "Panel 1" 228,183 41x16; label "Panel 2" 366,183 41x16; label "Panel 3" 504,183 41x16; label "Panel 4" 642,183 41x16; label "Hidden" 780,183 40.7x16; label "Audio Levels" 784,207 69.9x16; label "Preview" 784,227 43.2x16; label "Library" 784,247 38.9x16; label "Status Bar" 784,267 57.3x16; label "Clock" 784,287 29.9x16; label "Server Status" 784,307 73.8x16; label "Activity" 784,327 39.9x16; label "Trigger Banks" 784,347 75.7x16; label "Live" 784,367 22x16; label "NDI" 784,387 21.2x16; label "Performance" 784,407 72.7x16; label "Http Log" 784,427 47.8x16; label "Google Sheets" 784,447 80.1x16; label "Shotbox" 784,467 46.1x16; label "Inspector" 784,487 52.6x16; label "Simple Inspector" 784,507 93.6x16; label "Button Grid" 221,574 65.4x16

## Curve summary

| Dialog | C++ size | Rust size | Matched | Off > 1 px | Only C++ | Only Rust |
|---|---|---|---|---|---|---|
| about | 541x278 | 541x278 | 4 | 2 | 4 | 11 |
| box-bug-report | 310x227 | 309x213 | 5 | 3 | 0 | 0 |
| box-information | 405x86 | 405x86 | 3 | 0 | 0 | 0 |
| box-question | 406x86 | 406x86 | 4 | 0 | 0 | 0 |
| box-question-three | 279x86 | 280x86 | 5 | 0 | 0 | 0 |
| box-warning | 247x86 | 247x86 | 3 | 0 | 0 | 0 |
| find-replace | 780x520 | 780x520 | 18 | 17 | 6 | 2 |
| help | 540x460 | 540x460 | 1 | 0 | 1 | 1 |
| import-servers | 680x520 | 680x520 | 1 | 1 | 6 | 8 |
| input-as-run-day | 200x99 | 200x99 | 4 | 0 | 0 | 0 |
| input-auto-loop-delay | 200x99 | 200x99 | 4 | 0 | 0 | 0 |
| input-save-layout | 200x99 | 200x99 | 3 | 0 | 1 | 1 |
| input-timed-lock | 207x99 | 207x99 | 4 | 0 | 0 | 0 |
| key-value | 400x400 | 400x400 | 7 | 0 | 0 | 0 |
| log-viewer | 980x600 | 980x600 | 6 | 5 | 4 | 4 |
| open-from-repository | 679x521 | 679x521 | 1 | 1 | 3 | 0 |
| presenter-output | | | missing on the rust side | | | |
| preset | 290x98 | 290x98 | 4 | 0 | 0 | 0 |
| readiness | 760x420 | 760x420 | 3 | 3 | 5 | 2 |
| server-download | 760x640 | 760x640 | 11 | 10 | 6 | 4 |
| update | 600x162 | 600x162 | 9 | 4 | 2 | 2 |
| whats-new | 700x740 | 700x740 | 2 | 2 | 1 | 30 |

