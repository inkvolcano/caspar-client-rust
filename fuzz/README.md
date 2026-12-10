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

Still to add as their crates reach main: the OSC decoder (`caspar-osc`) and the
server config XML reader.

A target can bring a libFuzzer dictionary (`dict/<target>.dict`) and seed
inputs (`seeds/<target>`: directories, one per line, relative to the
repository); the workflow passes both. `rundown_reader` uses the element names
of the rundown format and the hand-edited files of the compatibility corpus:

```sh
cd fuzz && cargo +nightly fuzz run -O rundown_reader corpus/rundown_reader \
    ../crates/caspar-commands/tests/compat/edited -- -dict=dict/rundown_reader.dict -max_len=4096
```

Known and kept: an undo snapshot drops a leading U+FEFF, because
`QString::fromUtf8` drops it in the original too. The client never writes one.

Coverage is a separate workflow (`.github/workflows/coverage.yml`):

```sh
cargo install cargo-llvm-cov
cargo llvm-cov --workspace --no-report
cargo llvm-cov report --json --summary-only --output-path coverage.json
python3 tools/llvm-cov-by-crate.py coverage.json
```
