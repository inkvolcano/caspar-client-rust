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

Still to add as their crates reach main: the OSC decoder (`caspar-osc`), the
full rundown XML reader (`caspar-core` command deserialisation) and the server
config XML reader.

Known and kept: an undo snapshot drops a leading U+FEFF, because
`QString::fromUtf8` drops it in the original too. The client never writes one.

Coverage is a separate workflow (`.github/workflows/coverage.yml`):

```sh
cargo install cargo-llvm-cov
cargo llvm-cov --workspace --no-report
cargo llvm-cov report --json --summary-only --output-path coverage.json
python3 tools/llvm-cov-by-crate.py coverage.json
```
