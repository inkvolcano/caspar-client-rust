#!/usr/bin/env python3
"""Runs net_oracle's `proxy` verb for every line of proxy_cases.txt with
only that line's environment (`env -i`), and prints `<case> -> <answer>`.

    python3 run_proxy.py <net_oracle> proxy_cases.txt > golden
"""
import re
import subprocess
import sys

oracle, cases = sys.argv[1], sys.argv[2]
for raw in open(cases, encoding="utf-8"):
    line = raw.rstrip("\n")
    if not line.strip() or line.startswith("#"):
        continue
    env_text, url = [part.strip() for part in line.split(" | ", 1)]
    env = {"PATH": "/usr/bin:/bin", "QT_QPA_PLATFORM": "offscreen"}
    if env_text != "-":
        # NAME=value pairs separated by spaces; "\ " is a space inside a value.
        for pair in re.split(r"(?<!\\) ", env_text):
            name, value = pair.split("=", 1)
            env[name] = value.replace("\\ ", " ")
    out = subprocess.run([oracle, "proxy", url], env=env, capture_output=True, text=True, timeout=60).stdout.strip()
    answer = out.split(" ", 2)[2] if out.startswith("proxy ") else "?"
    print(f"{env_text} | {url} -> {answer}")
