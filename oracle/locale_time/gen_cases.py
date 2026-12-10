#!/usr/bin/env python3
"""Writes cases.txt: the instants and trigger times the locale/time-zone oracle
and crates/caspar-ui/tests/locale_time.rs both replay. Each zone gets its two
DST changes (or two ordinary days when it has none); every case is in UTC
epoch seconds so neither side has to agree on how to read a local time."""
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

ZONES = [
    # zone, year, [local wall times near its changes]
    ("Europe/Amsterdam", 2026, ["01:30", "01:59:59", "02:00", "02:00:01", "02:15", "02:30", "02:59:59", "03:00", "03:00:01", "03:30"]),
    ("America/New_York", 2026, ["01:30", "01:59:59", "02:00", "02:30", "02:59:59", "03:00", "03:00:01"]),
    ("Australia/Lord_Howe", 2026, ["01:45", "01:59:59", "02:00", "02:15", "02:29:59", "02:30", "02:30:01", "03:00"]),
    ("America/Sao_Paulo", 2018, ["23:30", "23:59:59", "0:00", "00:00:01", "00:30", "00:59:59", "01:00", "01:00:01"]),
    ("Europe/London", 2026, ["00:30", "00:59:59", "01:00", "01:30", "01:59:59", "02:00", "02:00:01"]),
    ("Asia/Kolkata", 2026, ["00:00", "05:30", "12:00", "23:59:59"]),
    ("UTC", 2026, ["00:00", "01:00", "02:30", "23:59:59"]),
]


def transitions(zone, year):
    tz = ZoneInfo(zone)
    found = []
    t = datetime(year, 1, 1, tzinfo=timezone.utc)
    end = datetime(year + 1, 3, 1, tzinfo=timezone.utc)
    prev = t.astimezone(tz).utcoffset()
    while t < end:
        nxt = t + timedelta(minutes=15)
        off = nxt.astimezone(tz).utcoffset()
        if off != prev:
            found.append(int(nxt.timestamp()))
            prev = off
        t = nxt
    found = [f for f in found if datetime.fromtimestamp(f, timezone.utc).astimezone(tz).year in (year, year + 1)]
    if not found:
        # No DST: two ordinary days.
        found = [int(datetime(year, 3, 29, 1, tzinfo=timezone.utc).timestamp()),
                 int(datetime(year, 10, 25, 1, tzinfo=timezone.utc).timestamp())]
    return found[:2]


def main():
    out = []
    for zone, year, times in ZONES:
        for t in transitions(zone, year):
            out.append(f"sim {zone} {t - 5400} 10800 1 {','.join(times)}")
            out.append(f"sim {zone} {t - 5400} 10800 7 {','.join(times)}")
            for d in (-86400, -3601, -3600, -1, 0, 1, 1800, 3599, 3600, 3601, 86400):
                out.append(f"fmt {zone} {t + d}")
            local = datetime.fromtimestamp(t, timezone.utc).astimezone(ZoneInfo(zone))
            day = local.date()
            for wall in times:
                parts = (wall.split(":") + ["00"])[:3]
                stamp = f"{day.isoformat()} {int(parts[0]):02}{parts[1]}{parts[2]}"
                out.append(f"parse {zone} {stamp.replace(' ', '_')}")
    with open(__file__.replace("gen_cases.py", "cases.txt"), "w") as f:
        f.write("\n".join(out) + "\n")


main()
