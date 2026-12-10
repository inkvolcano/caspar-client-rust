#!/usr/bin/env python3
"""Writes the locale name cases: `name<TAB>raw` lines (QLocale(raw)) and
`env<TAB>LC_ALL<TAB>LC_MESSAGES<TAB>LANG<TAB>LANGUAGE` lines (QLocale::system()
on Linux). Seeded, so the file is the same every run."""
import random
r = random.Random(4242)
langs = ["nl", "de", "en", "sr", "zh", "pt", "no", "nb", "iw", "in", "xx", "tlh", "eo", "fil", "yue",
         "az", "uz", "pa", "eng", "dut", "NL", "Zh", "C", "c", "", "e", "abcd", "es", "fr", "ca", "ku"]
scripts = ["Latn", "Cyrl", "Hans", "Hant", "Arab", "latn", "LATN", "Armn", "Xxxx", "Deva"]
terrs = ["NL", "BE", "US", "DE", "ME", "TW", "HK", "SG", "001", "419", "nl", "XX", "IR", "PK", "ZZ", "UTF"]
tails = ["", ".UTF-8", "@latin", "@euro", ".ISO-8859-1", ":fr", "_extra", "-x"]
seps = ["_", "-"]
def raw():
    parts = [r.choice(langs)]
    if r.random() < 0.4: parts.append(r.choice(scripts))
    if r.random() < 0.7: parts.append(r.choice(terrs))
    s = parts[0]
    for p in parts[1:]: s += r.choice(seps) + p
    return s + r.choice(tails)
seen = set()
fixed = ["C", "POSIX", "C.UTF-8", "nl_NL.UTF-8", "sr@latin", "zh-Hans-CN", "de_US", "de_DE@euro", "ca_ES@valencia", "no", "en_US:fr"]
out = [f"name\t{x}" for x in fixed]
while len(out) < 400:
    x = raw()
    if x in seen: continue
    seen.add(x); out.append(f"name\t{x}")
def env():
    pick = lambda: r.choice(["", "", "C", "POSIX", raw(), raw()])
    return "\t".join(["env", pick(), pick(), pick(), r.choice(["", raw(), raw() + ":" + raw(), ":" + raw(), "nl", "en", "de"])])
out += [env() for _ in range(150)]
print("\n".join(out))
