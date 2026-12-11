#!/usr/bin/env python3
"""Random QLocale number cases for locale_oracle (seeded, so the golden file
is reproducible): toInt and toDouble on text built from each locale's own
characters and the ones people type by mistake, toString of random values,
and how QLocale(name) resolves names.

    gen_locale_cases.py [seed] [count per locale] > locale_cases.txt
"""
import random
import sys

seed = int(sys.argv[1]) if len(sys.argv) > 1 else 277
count = int(sys.argv[2]) if len(sys.argv) > 2 else 300
rng = random.Random(seed)

# name: (decimal, group, minus, zero) as Qt has them, to build typical text.
LOCALES = {
    "C": (".", ",", "-", "0"),
    "nl_NL": (",", ".", "-", "0"),
    "de_DE": (",", ".", "-", "0"),
    "de_CH": (".", "’", "-", "0"),
    "fr_FR": (",", " ", "-", "0"),
    "sv_SE": (",", " ", "−", "0"),
    "es_ES": (",", ".", "-", "0"),
    "en_IN": (".", ",", "-", "0"),
    "en_US": (".", ",", "-", "0"),
    "ar_EG": ("٫", "٬", "؜-", "٠"),
    "fa_IR": ("٫", "٬", "‎−", "۰"),
    "ccp_BD": (".", ",", "-", "\U00011136"),
}


def esc(s):
    out = ""
    for c in s:
        o = ord(c)
        if o < 0x20 or o >= 0x7F or c in "\\|":
            for unit in c.encode("utf-16-le").hex(), :
                b = c.encode("utf-16-le")
                for i in range(0, len(b), 2):
                    out += "\\u%04x" % int.from_bytes(b[i:i + 2], "little")
        else:
            out += c
    return out


def digit(zero, d):
    return chr(ord(zero) + d)


def text_for(name):
    dec, group, minus, zero = LOCALES[name]
    kind = rng.random()
    if kind < 0.45:
        # A well-formed number, grouped or not, maybe broken a little.
        n = rng.choice([rng.randint(0, 9), rng.randint(0, 999), rng.randint(0, 99999), rng.randint(0, 10**10)])
        local = rng.random() < 0.3
        ds = "".join(digit(zero, int(c)) if local else c for c in str(n))
        if rng.random() < 0.5 and len(ds) > 3:
            parts = []
            while len(ds) > 3:
                parts.insert(0, ds[-3:])
                ds = ds[:-3]
            parts.insert(0, ds)
            ds = rng.choice([group, ",", ".", " ", "'"]).join(parts)
        if rng.random() < 0.5:
            ds += rng.choice([dec, dec, ".", ","]) + "".join(str(rng.randint(0, 9)) for _ in range(rng.randint(0, 4)))
        if rng.random() < 0.3:
            ds = rng.choice([minus, "-", "+", "−", " -"]) + ds
        if rng.random() < 0.1:
            ds += rng.choice(["e", "E", "e-", "e+3", "E2"]) + str(rng.randint(0, 400))
        if rng.random() < 0.1:
            ds = rng.choice([" ", "\t", " "]) + ds + rng.choice(["", " "])
        return ds
    if kind < 0.9:
        alphabet = list("0123456789") + [dec, group, minus, "+", "-", ".", ",", " ", "e", "E", " ", "'", digit(zero, 5)]
        return "".join(rng.choice(alphabet) for _ in range(rng.randint(0, 8)))
    return rng.choice(["inf", "INF", "-inf", "+inf", "nan", "-nan", "Nan", "1e400", "1e-400", "0e-400",
                       "", " ", "+", "-", ".", ",", "1,", "1.", ".5", ",5", "00", "-0", "2147483647",
                       "2147483648", "-2147483648", "-2147483649", "9223372036854775808", "1.000.000",
                       "1,000,000", "1 000", "12,34,567", "1 000", "1 000", "١٢"])


lines = ["# locale|kind|input"]
for name in LOCALES:
    for _ in range(count):
        lines.append("%s|%s|%s" % (name, rng.choice(["int", "double"]), esc(text_for(name))))
    for _ in range(count // 5):
        v = rng.choice([rng.uniform(-1e7, 1e7), rng.uniform(-3, 3), rng.randint(-10**6, 10**6) / 8, -0.001, 0.005, 0.125, 1.005])
        lines.append("%s|fmt_f%d|%r" % (name, rng.randint(0, 4), v))
        lines.append("%s|fmt_int|%d" % (name, rng.randint(-2**31, 2**31 - 1) // rng.choice([1, 1000, 10**6])))
for n in ["C", "POSIX", "C.UTF-8", "nl_NL.UTF-8", "nl_NL", "nl", "nl-BE", "de_DE@euro", "en_NL", "xx_YY", "xx",
          "", "fr_CA.ISO-8859-1", "zh_TW", "zh_HK", "sr_RS@latin", "pt", "es_419", "en_150", "ar", "fa"]:
    lines.append("C|name|%s" % esc(n))
print("\n".join(lines))
