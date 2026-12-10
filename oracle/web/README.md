# oracle/web

`build.sh /path/to/casparcg-client` compiles and runs:

| Program | Drives | Golden file |
|---|---|---|
| `web_url_oracle` | `QUrl`, `QUrlQuery` exactly as `HttpRequest::sendGet`/`sendPost` and a redirect use them, over the corpus from `web_url_corpus.py` | `crates/caspar-web/tests/data/url_golden.txt` |
| `web_http_oracle` | the original `src/Web/HttpRequest.cpp` and `HttpResponseLog.cpp` on `QNetworkAccessManager`, against an in-process scripted server (`tests/data/http_scenarios.txt`) | `crates/caspar-web/tests/data/http_golden.txt` |

Fuzzing beyond the committed corpus:

```
python3 oracle/web/web_url_corpus.py 50000 7 | oracle/build/web/web_url_oracle > /tmp/g.txt
CASPAR_WEB_URL_GOLDEN=/tmp/g.txt cargo test -p caspar-web --test url_oracle
```
