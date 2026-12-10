#!/usr/bin/env python3
"""Cases for selection_oracle: the hand-written ones, then random ones.

    gen_cases.py <cases.txt> <random cases> <seed>

The random cases build a rundown of three to seven Library rows, group some
of them, and then run random operations with random selections in between.
The generator does not follow the tree, so some paths name no row: both
sides print "no row" for those, which is checked too.
"""
import random
import sys

TYPES = ["MOVIE", "STILL", "TEMPLATE", "AUDIO"]
KEYS = ["delete", "cut", "copy", "paste", "duplicate", "up", "down", "out",
        "into", "group", "ungroup", "undo", "redo"]
PLACES = ["before", "after", "into", "intoempty", "end"]


def path(rng, rows):
    top = rng.randrange(rows + 1)
    if rng.random() < 0.3:
        return f"{top}.{rng.randrange(3)}"
    return str(top)


def case(rng, n):
    out = [f"=== random {n}"]
    labels = iter("ABCDEFGHIJKLMNOPQRSTUVWXYZ")
    rows = rng.randrange(3, 8)
    for _ in range(rows):
        out.append(f"new {rng.choice(TYPES)} {next(labels)}")
    saved = False
    for _ in range(rng.randrange(8, 20)):
        r = rng.random()
        if r < 0.35:
            picked = []
            for _ in range(rng.choice([1, 1, 1, 2, 2, 3])):
                p = path(rng, rows)
                if p not in picked:
                    picked.append(p)
            current = picked[0] if rng.random() < 0.85 else path(rng, rows)
            if rng.random() < 0.05:
                current = "-"
            out.append("select " + current + " " + " ".join(picked))
        elif r < 0.75:
            out.append("key " + rng.choice(KEYS))
        elif r < 0.83:
            place = rng.choice(PLACES)
            out.append(f"drag {'-' if place == 'end' else path(rng, rows)} {place}")
        elif r < 0.87:
            out.append("show " + path(rng, rows))
        elif r < 0.91:
            out.append(rng.choice(["expand ", "collapse "]) + str(rng.randrange(rows)))
        elif r < 0.96:
            label = next(labels, None)
            if label is not None:
                out.append(f"new {rng.choice(TYPES)} {label}")
                rows += 1
        elif not saved:
            out.append("save")
            saved = True
        else:
            out.append("key reload")
    return out


def main():
    hand, count, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    with open(hand, encoding="utf-8") as f:
        sys.stdout.write(f.read().rstrip("\n") + "\n")
    rng = random.Random(seed)
    for n in range(count):
        print("\n".join(case(rng, n + 1)))


if __name__ == "__main__":
    main()
