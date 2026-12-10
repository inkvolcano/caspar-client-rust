# oracle/web

`build.sh /path/to/casparcg-client` compiles and runs:

| Program | Drives | Golden file |
|---|---|---|
| `web_url_oracle` | `QUrl`, `QUrlQuery` exactly as `HttpRequest::sendGet`/`sendPost` and a redirect use them, over the corpus from `web_url_corpus.py` | `crates/caspar-web/tests/data/url_golden.txt` |
| `web_http_oracle` | the original `src/Web/HttpRequest.cpp` and `HttpResponseLog.cpp` on `QNetworkAccessManager`, against an in-process scripted server (`tests/data/http_scenarios.txt`) | `crates/caspar-web/tests/data/http_golden.txt` |
| `web_http_oracle` again, three times | 1,500 random scenarios from `web_http_random.py 1500 178` (item 178); `web_http_variants.py` keeps run 1 as the golden file and other answers Qt gave as variants | `crates/caspar-web/tests/data/differential/` |

Fuzzing beyond the committed corpus:

```
python3 oracle/web/web_url_corpus.py 50000 7 | oracle/build/web/web_url_oracle > /tmp/g.txt
CASPAR_WEB_URL_GOLDEN=/tmp/g.txt cargo test -p caspar-web --test url_oracle
```

Random HTTP scenarios beyond the committed ones (any count and seed; three
runs so Qt's timing noise shows up as variants):

```
python3 oracle/web/web_http_random.py 4000 7 > /tmp/s.txt
for r in 1 2 3; do WEB_ORACLE_SETTLE_MS=40 LANG=C oracle/build/web/web_http_oracle /tmp/s.txt > /tmp/r$r.txt; done
python3 oracle/web/web_http_variants.py /tmp/g.txt /tmp/v.txt /tmp/r1.txt /tmp/r2.txt /tmp/r3.txt
CASPAR_WEB_DIFF_SCENARIOS=/tmp/s.txt CASPAR_WEB_DIFF_GOLDEN=/tmp/g.txt CASPAR_WEB_DIFF_VARIANTS=/tmp/v.txt \
    cargo test -p caspar-web --test differential -- --nocapture
```

The random hosts never resolve anywhere but the loopback, and `.invalid`
names fail without leaving the machine. The server listens on IPv4 only, so
IPv6 hosts are refused on every system.
