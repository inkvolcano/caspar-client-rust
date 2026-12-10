#!/usr/bin/env python3
"""Runs each case line from stdin through the Qt program and prints the line
with Qt's answer appended (tab-separated; empty fields kept)."""
import subprocess, sys
prog = sys.argv[1]
for line in sys.stdin.read().split("\n"):
    if not line:
        continue
    f = line.split("\t")
    if f[0] == "name":
        got = subprocess.run([prog, f[1]], capture_output=True, text=True).stdout.strip()
    else:
        env = {k: v for k, v in zip(["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"], f[1:5])}
        got = subprocess.run([prog], env=env, capture_output=True, text=True).stdout.strip()
    print(line + "\t" + got)
