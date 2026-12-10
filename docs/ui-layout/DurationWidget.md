# DurationWidget

Source: `src/Widgets/DurationWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 785x189

## Layout tree

- `QWidget` **DurationWidget**: geom 0,0 785x189
  - `QGridLayout` **gridLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - spacer **verticalSpacerTop**: r0c1, hint 20x2, orientation Vertical
    - spacer **horizontalSpacerLeft**: r1c0, hint 20x20, orientation Horizontal
    - `QGridLayout` **gridLayout_2**: r1c1, spacing 0
      - `QFrame` **frameDuration**: r0c0, min 451x120, policy Fixed/Fixed
        - `QLCDNumber` **lcdNumber**: geom 9,10 430x100, min 300x100, policy Fixed/Fixed, digitCount 11, segmentStyle QLCDNumber::Flat, intValue 888888888
        - `QLCDNumber` **lcdNumberShadowMinute**: geom 125,18 84x84, policy Fixed/Fixed, digitCount 2, segmentStyle QLCDNumber::Flat, value 88.0, intValue 88
        - `QLCDNumber` **lcdNumberShadowHour**: geom 11,18 84x84, policy Fixed/Fixed, digitCount 2, segmentStyle QLCDNumber::Flat, value 88.0, intValue 88
        - `QLCDNumber` **lcdNumberShadowSecond**: geom 239,18 84x84, policy Fixed/Fixed, digitCount 2, segmentStyle QLCDNumber::Flat, value 88.0, intValue 88
        - `QLCDNumber` **lcdNumberShadowMillisecond**: geom 353,18 84x84, policy Fixed/Fixed, digitCount 2, segmentStyle QLCDNumber::Flat, value 88.0, intValue 88
      - `QHBoxLayout` **horizontalLayout**: r1c0, spacing 0
        - `QLabel` **labelZero**
        - spacer **horizontalProgressBarSpacerLeft**: hint 20x20, orientation Horizontal, sizeType QSizePolicy::Fixed
        - `QProgressBar` **progressBarDuration**: max ∞x4, policy Expanding/Fixed, value 0, textVisible False, format %p%
        - spacer **horizontalProgressBarSpacerRight**: hint 20x20, orientation Horizontal, sizeType QSizePolicy::Fixed
        - `QLabel` **labelCountdownDuration**
    - spacer **horizontalSpacerRight**: r1c2, hint 20x20, orientation Horizontal
    - spacer **verticalSpacerBottom**: r2c1, hint 20x2, orientation Vertical

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`DurationWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.
