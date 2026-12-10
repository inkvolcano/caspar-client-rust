#!/usr/bin/env python3
"""Folds several runs of web_http_oracle over the same random scenarios into
the golden file of the caspar-web differential check (item 178).

    python3 web_http_variants.py golden.txt variants.txt run1.txt run2.txt ...

QNetworkAccessManager is not fully deterministic: a redirect is handed from
the HTTP thread to the reply and back, and a response delimited by the
server closing the connection races Qt's own reconnect, so now and then Qt
takes a fresh channel (which has not learnt the server's Basic challenge) or
sends a request twice. golden.txt is the first run; variants.txt holds, for
each scenario where a later run differed, the other outputs Qt gave. The
test accepts any output Qt gave.
"""
import sys


def load(path):
    out = {}
    order = []
    name = None
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("== "):
            name = line[3:]
            order.append(name)
            out[name] = []
        elif name is not None:
            out[name].append(line)
    return order, out


golden_path, variants_path, *runs = sys.argv[1:]
order, first = load(runs[0])
others = [load(r)[1] for r in runs[1:]]
for o in others:
    assert list(o) == order, "runs cover different scenarios"
with open(golden_path, "w", encoding="utf-8") as g:
    for name in order:
        g.write(f"== {name}\n")
        for line in first[name]:
            g.write(line + "\n")
unstable = 0
with open(variants_path, "w", encoding="utf-8") as v:
    for name in order:
        seen = [first[name]]
        for o in others:
            if o[name] not in seen:
                seen.append(o[name])
        if len(seen) > 1:
            unstable += 1
            for alt in seen[1:]:
                v.write(f"== {name}\n")
                for line in alt:
                    v.write(line + "\n")
print(f"{len(order)} scenarios, {unstable} where Qt gave more than one answer", file=sys.stderr)
