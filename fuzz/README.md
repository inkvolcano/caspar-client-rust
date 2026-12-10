# Fuzzing

[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) targets for what the
client reads from outside. This directory is its own Cargo workspace, so the
root `cargo test --workspace` stays on stable.

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
cargo +nightly fuzz run -O amcp_reply -- -max_total_time=60 -max_len=4096
```

| Target | Reads | Checks besides "no panic" |
|---|---|---|
| `amcp_reply` | server bytes, cut into reads of any size -> `LineDecoder` -> `ReplyParser` -> `notify::interpret` | every reply ends with the parser reset |
| `media_listing` | `CLS` lines -> `media_listing::parse_line`, field readers, formatters | each sort order is antisymmetric, and `sort_by` with it does not panic |
| `rundown_xml` | saved-rundown text -> `rundown_timing::hard_out_in`, `xml::{encode,decode}`, undo snapshots | encoded text holds no markup characters; `unpack(pack(x)) == x` |
| `rundown_reader` | rundown file bytes -> `caspar_commands::rundown_file::open_rundown` (text mode, Boost-style `read_xml`, every item type's properties, bank settling), save, undo snapshot, preset drop, auto-save restore | a saved rundown saves the same once more after one round; a snapshot restores the rows it took |
| `osc_packet` | a UDP datagram -> oscpack's packet/bundle walk (`packet::process_packet`), the listeners' argument conversion, the control filter and the monitor batch | every string/blob argument lies inside the datagram; both listeners agree with `listen_packet` |
| `osc_websocket` | a WebSocket text frame -> the Qt JSON reader stand-in (`json::from_json`) -> `websocket::parse_text_message` | an event always has a path and arguments |
| `server_config_xml` | `casparcg.config` text -> `server_config_xml::parse` (on `xml_stream`), path lookups, `write` | what `write` produces parses again, and `write(parse(write(x))) == write(x)` |
| `rrup` | repository socket bytes, cut into reads of any size -> `RrupParser` -> `notification` | for valid UTF-8, the messages do not depend on how the stream was cut (invalid UTF-8 may, as with Qt's streaming decoder) |
| `http_response` | a web device's response, cut into reads of any size -> `http::ResponseParser`, `decompress`, `body_text` | head and body do not depend on how the stream was cut |
| `qurl` | a URL (and a relative one after a newline) -> qtcompat's `QUrl` (parse, IDNA, IP hosts, recoding, `resolved`) and the request it makes | a valid URL's string form parses to itself; the URL cannot break the request line or the Host header |
| `sheet_cache_request` | bytes a client sends the sheet cache server, cut into reads of 1-64 bytes -> `RequestReader` -> `handle` (cache reads/writes, `/strain`, `/bypass`, `/templates`, CORS preflight; from loopback, the LAN or a v4-mapped address) | the reader answers what `parse_request` answers on the first prefix that is not incomplete; every answer is one HTTP response whose Content-Length is its body |
| `osc_listeners` | UDP datagrams (length-prefixed in the input, cut to the receive buffer) -> both OSC listeners, with batches taken in between | control events are `/control...` from the sender; a monitor batch stays under its path limit, in `QMap` order, without `/control` |
| `osc_websocket_stream` | what a WebSocket client sends (optionally after a valid upgrade), in writes of any size -> `websocket::serve` on an in-memory stream | the connection ends once the client stops (no stall); events have a path and arguments |

A target can bring a libFuzzer dictionary (`dict/<target>.dict`) and seed
inputs (`seeds/<target>`: directories, one per line, relative to the
repository); the workflow passes both. `rundown_reader` uses the element names
of the rundown format and the hand-edited files of the compatibility corpus:

```sh
cd fuzz && cargo +nightly fuzz run -O rundown_reader corpus/rundown_reader \
    ../crates/caspar-commands/tests/compat/edited -- -dict=dict/rundown_reader.dict -max_len=4096
```

Seed corpora: the oracle inputs make good seeds (OSC `tests/data/packets.txt`
and `websocket.txt`, web `http_scenarios.txt` and `url_golden.txt`, repository
`rrup_script.txt`, and the `in` fields of caspar-common's
`tests/golden/batch_c.jsonl.gz` for the config). Put the decoded bytes, one
file each, in `fuzz/corpus/<target>/`.

The slow-client side of the listening servers (slowloris, too many
connections, huge bodies or messages) is not something libFuzzer can find;
it is tested over real sockets in `crates/caspar-sheets/tests/slow_clients.rs`
and `crates/caspar-osc/tests/slow_clients.rs` (item 371).

Bugs these targets found (2026-12-10), each with a regression test:

- `server_config_xml`: whitespace written as `&#9;`/`&#10;`/`&#13;` in a value
  changed on save, and a config using a namespace prefix was saved unreadable
  (both also in the C++ client: docs/known-issues-in-cpp-client.md #31, #32).
- `http_response`: a head ended by LF LF before a CRLF CRLF was split
  differently depending on how the response arrived (port only).
- `qurl`: an IPv6 zone id could carry a line break into the Host header (port
  only; Qt fails to connect first).

Known and kept: an undo snapshot drops a leading U+FEFF, because
`QString::fromUtf8` drops it in the original too. The client never writes one.

Coverage is a separate workflow (`.github/workflows/coverage.yml`):

```sh
cargo install cargo-llvm-cov
cargo llvm-cov --workspace --no-report
cargo llvm-cov report --json --summary-only --output-path coverage.json
python3 tools/llvm-cov-by-crate.py coverage.json
```
