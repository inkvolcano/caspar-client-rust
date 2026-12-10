#!/usr/bin/env python3
"""Cases for the LCD oracle: "width height digits scale text".

The panels' own LCDs first (the clock card's digits and shadows, the
Duration counter and its four shadows), at every scale the sweep uses, then
seeded random sizes, digit counts and texts (every character QLCDNumber
draws, plus ones it leaves blank), down to 10 px segments.
"""
import random

SCALES = ["1", "1.25", "1.5", "2", "2.5"]
cases = []
for scale in SCALES:
    # ClockWidget::createClockCard: digits 40x44, shadows 40x36.
    cases.append(f"40 44 2 {scale} 12")
    cases.append(f"40 44 2 {scale} 07")
    cases.append(f"40 36 2 {scale} 88")
    # DurationWidget.ui: lcdNumber 430x100, 11 digits; shadows 84x84.
    cases.append(f"430 100 11 {scale} 00:01:23.40")
    cases.append(f"430 100 11 {scale} 00:00:59:24")
    cases.append(f"84 84 2 {scale} 88")

rng = random.Random(429)
alphabet = "0123456789-.:' ABCDEFabcdefOghHlLopPrRsSuUyYzx"
while len(cases) < 6 * len(SCALES) + 60:
    width = rng.randint(8, 520)
    height = rng.randint(8, 160)
    digits = rng.randint(1, 12)
    # Segments under 10 px (thinner than 2 px) are left out: no panel draws
    # them, and there egui's one-pixel edge feathering is most of the shape.
    if min(width * 5 // (digits * 6 + 1), height * 5 // 12) < 10:
        continue
    length = rng.randint(0, digits + 2)
    text = "".join(rng.choice(alphabet) for _ in range(length)).rstrip() or "0"
    cases.append(f"{width} {height} {digits} {rng.choice(SCALES)} {text}")

print("# width height digits scale text (oracle/lcd/gen_cases.py)")
print("\n".join(cases))
