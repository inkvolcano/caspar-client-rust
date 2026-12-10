# AboutDialog

Source: `src/Widgets/AboutDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 541x278
- Minimum size: 541x278
- Maximum size: 541x278
- Window title: "About"

## Layout tree

- `QDialog` **AboutDialog**: geom 0,0 541x278, min 541x278, max 541x278, windowTitle "About"
  - `QPushButton` **pushButtonOk**: geom 233,245 75x22, focusPolicy NoFocus, text "&OK"
  - `QLabel` **labelLogo**: geom 50,18 128x128, pixmap :/Graphics/Images/CasparCG.png, scaledContents True
  - `QLabel` **labelApplicationVersion**: geom 233,19 261x16
  - `QLabel` **labelQtVersion**: geom 233,39 261x16
  - `QLabel` **labelBuildTime**: geom 233,54 261x16
  - `QLabel` **labelBuildRevision**: geom 233,69 261x16
  - `QLabel` **labelLicense**: geom 233,119 251x121, text "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.0//EN\" \"http://www.w3.org/TR/REC-ht...", textFormat AutoText, alignment AlignLeading|AlignLeft|AlignTop, wordWrap True, openExternalLinks True, textInteractionFlags TextBrowserInteraction
  - `QLabel` **labelDatabaseRevision**: geom 233,84 261x16

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`AboutDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- pushButtonOk.clicked() -> AboutDialog.accept()
