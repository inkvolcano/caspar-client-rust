#!/usr/bin/env python3
"""What the Rust window is expected to send, from what the C++ client sent.

    expected.py NAME < fixtures/NAME.transcript > expected.transcript

The Rust port fixes some on-air bugs of the C++ client on purpose (each one a
`DIFFERENCES.md` entry and a C++ known issue). Where a scenario shows one,
the C++ transcript is turned here into what the port sends instead, line by
line, so `rust.sh` can still compare byte for byte. Every rule names its
difference id; a rule that matches nothing in a transcript it is meant for is
an error, so a rule cannot outlive the behaviour it describes.
"""
import re
import sys


def route_videolayer_shadow(steps):
    """playout/route-videolayer-shadow-play-after-load (known issue 65): after
    a Load, the shadows get `PLAY <channel>-<layer>`, not `PLAY <layer>-<layer>`."""
    changed = 0
    for _, lines in steps:
        primary = [l for l in lines if re.fullmatch(r"PLAY \d+-\d+", l)]
        for i, line in enumerate(lines):
            m = re.fullmatch(r"shadow: PLAY (\d+)-(\d+)", line)
            if m and m.group(1) == m.group(2) and primary:
                lines[i] = "shadow: " + primary[0]
                changed += 1
    return changed


def pvw_chain_on_preview(steps):
    """rundown/pvw-auto-play-chain-stays-on-preview (known issue 66): with PVW
    on, the rows an auto-play group hands over to play on the preview channel
    (2) like its first row, not on channel 1."""
    changed = 0
    for _, lines in steps:
        for i, line in enumerate(lines):
            m = re.match(r"(?:shadow: )?PLAY 1-7[2-5] ", line)
            if m:
                lines[i] = line.replace("PLAY 1-", "PLAY 2-", 1)
                changed += 1
    return changed


def pvw_chain_delays_at_preview_rate(steps):
    """rundown/pvw-auto-play-chain-stays-on-preview (known issue 66), timing:
    on the preview channel the chain's delays count at its 59.94 fps, so
    Chain 2's 12-frame delay is 200 ms, not 480 ms at channel 1's 25 fps. Its
    durations are milliseconds (DurationUnit is not Frames): Chain 1 and 2
    last 30 ms. Chain 2 and 3 then play at +300 (C++: +500 and +600), within
    the time the driver collects for the F2 step, so they move up into it."""
    changed = 0
    for n, (_, lines) in enumerate(steps):
        if not any(l.startswith('PLAY 2-71 "') for l in lines) or n + 1 >= len(steps):
            continue
        later = steps[n + 1][1]
        moved = [l for l in later if re.match(r"(shadow: )?PLAY 2-7[23] ", l)]
        if len(moved) != 4:
            continue
        later[:] = [l for l in later if l not in moved]
        plays = [re.sub(r"\t\+\d+$", "\t+300", l) for l in moved if not l.startswith("shadow:")]
        shadows = [l for l in moved if l.startswith("shadow:")]
        first_shadow = next(i for i, l in enumerate(lines) if l.startswith("shadow:"))
        lines[first_shadow:first_shadow] = plays
        lines.extend(shadows)
        changed += 1
    return changed


def load_on_preview_then_play(steps):
    """playout/play-after-load-on-another-channel-sends-full-play (known issue
    67): F2 after Shift+F3 sends the full PLAY the Load sent, on channel 1."""
    changed = 0
    last_load = None
    for header, lines in steps:
        if header == "keyheld shift F3":
            last_load = next((l for l in lines if l.startswith("LOADBG 2-")), None)
            continue
        if header == "key F2" and last_load:
            full = "PLAY 1-" + last_load[len("LOADBG 2-"):]
            for i, line in enumerate(lines):
                if re.fullmatch(r"(shadow: )?PLAY 1-\d+", line):
                    lines[i] = line.replace(line.split("PLAY ")[1], full[len("PLAY "):])
                    changed += 1
        last_load = None
    return changed


RULES = {
    "playout_window": [],
    "playout_window_pvw": [("route", route_videolayer_shadow), ("chain", pvw_chain_on_preview),
                           ("chain timing", pvw_chain_delays_at_preview_rate)],
    "playout_window_more": [("load", load_on_preview_then_play)],
}


def main():
    name = sys.argv[1]
    text = sys.stdin.read()
    steps = []
    for line in text.split("\n"):
        if line.startswith("== "):
            steps.append([line[3:], []])
        elif steps:
            steps[-1][1].append(line)
    for what, rule in RULES.get(name, []):
        changed = rule(steps)
        if not changed:
            raise SystemExit("expected.py: rule %r changed nothing in %s" % (what, name))
    out = []
    for header, lines in steps:
        out.append("== " + header)
        out.extend(lines)
    sys.stdout.write("\n".join(out))


if __name__ == "__main__":
    main()
