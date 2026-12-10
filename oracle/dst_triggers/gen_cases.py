#!/usr/bin/env python3
"""Writes cases.txt for the daylight-saving differential check (item 172).

Random, but seeded, so the file and the golden it produces are stable. Every
instant is UTC epoch milliseconds, so neither side has to agree on how to read
a local time.

  look <zone> <times> <t0> <deltas>   time triggers: a timer that looks at the
                                      clock at t0, then after each delta (ms;
                                      late, early, asleep, or stepped back)
  asrun <zone> <t0> <deltas>          as-run writer: a command sent at each
                                      instant (file it goes to, line written)
  versions <zone> <keep> <names>      rundown version file names: which are
                                      versions, newest first, and which go

Zones: Europe/Amsterdam (spring 02:00 -> 03:00, autumn 03:00 -> 02:00),
Australia/Sydney (southern: spring 02:00 -> 03:00 in October, autumn
03:00 -> 02:00 in April), America/Santiago (southern, changes at midnight),
Pacific/Auckland (southern, 02:45 changes) and Australia/Lord_Howe (southern,
half an hour). Run `python3 gen_cases.py`; it rewrites cases.txt beside it.
"""
import random
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

SEED = 172
ZONES = [
    ("Europe/Amsterdam", 2026),
    ("Australia/Sydney", 2026),
    ("America/Santiago", 2026),
    ("Pacific/Auckland", 2026),
    ("Australia/Lord_Howe", 2026),
]
LOOK_CASES = 6  # per change
ASRUN_CASES = 3
VERSION_CASES = 6


def transitions(zone, year):
    tz = ZoneInfo(zone)
    found = []
    t = datetime(year, 1, 1, tzinfo=timezone.utc)
    end = datetime(year + 1, 1, 1, tzinfo=timezone.utc)
    prev = t.astimezone(tz).utcoffset()
    while t < end:
        nxt = t + timedelta(minutes=15)
        off = nxt.astimezone(tz).utcoffset()
        if off != prev:
            found.append((int(nxt.timestamp()), (off - prev).total_seconds()))
            prev = off
        t = nxt
    assert len(found) == 2, (zone, found)
    return found


def wall(zone, secs):
    return datetime.fromtimestamp(secs, timezone.utc).astimezone(ZoneInfo(zone))


def trigger_times(rng, zone, change, shift):
    """Times of day near the change: in the skipped or repeated stretch, at
    its edges, either side, and a few anywhere."""
    before = wall(zone, change - 1)
    after = wall(zone, change)
    # The stretch the clock skips (spring) or shows twice (autumn), as wall
    # times: from the earlier of the two walls, for |shift| seconds.
    lo = min(before + timedelta(seconds=1), after).replace(tzinfo=None)
    span = int(abs(shift))
    times = set()
    for edge in (lo, lo + timedelta(seconds=span - 1), lo + timedelta(seconds=span),
                 lo - timedelta(seconds=1)):
        times.add(edge.time())
    while len(times) < 9:
        times.add((lo + timedelta(seconds=rng.randrange(-1800, span + 1800))).time())
    while len(times) < 12:
        times.add((lo + timedelta(seconds=rng.randrange(86400))).time())
    out = []
    for t in sorted(times):
        # Both spellings the client reads: H:mm:ss and HH:mm (when on a minute).
        if t.second == 0 and rng.random() < 0.3:
            out.append(f"{t.hour}:{t.minute:02}")
        else:
            out.append(f"{t.hour:02}:{t.minute:02}:{t.second:02}")
    return out


def deltas(rng, total_ms):
    out, used = [], 0
    while used < total_ms:
        r = rng.random()
        if r < 0.80:
            d = 1000 + rng.randrange(-3, 40)  # a precise timer, a little late
        elif r < 0.90:
            d = rng.randrange(1, 999)  # an extra tick (arming, a rundown opened)
        elif r < 0.95:
            d = rng.randrange(1500, 59000)  # a busy UI thread
        elif r < 0.97:
            d = rng.choice([60000, 60001, 61000, rng.randrange(61000, 900000)])  # asleep
        elif r < 0.99:
            d = -rng.randrange(1, 3000)  # the clock stepped back (NTP)
        else:
            d = 0
        out.append(d)
        used += max(d, 0)
    return out


def version_names(rng, zone, change, shift):
    names = []
    base = "Show"
    for _ in range(rng.randrange(4, 16)):
        secs = change + rng.randrange(-7200, 7200)
        names.append(f"{base} {wall(zone, secs).strftime('%Y-%m-%d %H%M%S')}.xml")
    # Wall times the clock never shows that day (a laptop that moved zone) and
    # ones it shows twice.
    lo = min(wall(zone, change - 1) + timedelta(seconds=1), wall(zone, change)).replace(tzinfo=None)
    for _ in range(rng.randrange(0, 4)):
        t = lo + timedelta(seconds=rng.randrange(int(abs(shift))))
        names.append(f"{base} {t.strftime('%Y-%m-%d %H%M%S')}.xml")
    if rng.random() < 0.3:
        names.append(names[0])  # the same second twice (an hour apart in autumn)
    if rng.random() < 0.5:
        names.append("Other 2026-01-01 000000.xml")
    rng.shuffle(names)
    return [n.replace(" ", "_") for n in names]


def main():
    rng = random.Random(SEED)
    out = []
    for zone, year in ZONES:
        for change, shift in transitions(zone, year):
            for _ in range(LOOK_CASES):
                t0 = (change + rng.randrange(-5400, -60)) * 1000 + rng.randrange(1000)
                times = trigger_times(rng, zone, change, shift)
                out.append(f"look {zone} {','.join(times)} {t0} {','.join(map(str, deltas(rng, 3 * 3600 * 1000)))}")
            for _ in range(ASRUN_CASES):
                t0 = (change - rng.randrange(3600, 7200)) * 1000 + rng.randrange(1000)
                steps = [rng.randrange(1, 600000) for _ in range(40)]
                out.append(f"asrun {zone} {t0} {','.join(map(str, steps))}")
            for _ in range(VERSION_CASES):
                keep = rng.choice([1, 3, 5, 10])
                out.append(f"versions {zone} {keep} {' '.join(version_names(rng, zone, change, shift))}")
    with open(__file__.replace("gen_cases.py", "cases.txt"), "w") as f:
        f.write("\n".join(out) + "\n")


main()
