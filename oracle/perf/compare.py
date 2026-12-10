#!/usr/bin/env python3
"""Put the Rust Criterion medians beside the C++ oracle's, as a Markdown table.

    cargo bench --workspace
    oracle/perf/build.sh /path/to/casparcg-client
    python3 oracle/perf/compare.py [oracle/perf/build/cpp.txt] [target/criterion]
"""
import json
import pathlib
import sys

cpp_file = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "oracle/perf/build/cpp.txt")
criterion = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else "target/criterion")


def fmt(ms):
    if ms is None:
        return "-"
    if ms < 1:
        return f"{ms * 1000:.0f} µs"
    return f"{ms:.1f} ms" if ms < 100 else f"{ms:.0f} ms"


rows = []
for line in cpp_file.read_text().splitlines():
    parts = line.split()
    if len(parts) != 3 or "/" not in parts[0]:
        continue
    bench, cpp = parts[0], float(parts[1])
    estimates = criterion / bench / "new" / "estimates.json"
    rust = None
    if estimates.exists():
        rust = json.loads(estimates.read_text())["median"]["point_estimate"] / 1e6
    ratio = "-" if rust is None else f"{cpp / rust:.1f}x"
    rows.append((bench, fmt(cpp), fmt(rust), ratio))

print("| Bench | C++ (median) | Rust (median) | C++ / Rust |")
print("|---|---:|---:|---:|")
for row in rows:
    print("| `%s` | %s | %s | %s |" % row)
