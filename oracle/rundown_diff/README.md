# Rundown XML differential oracle (item 166)

`build.sh <casparcg-client> [cases] [seed]` builds `rundown_diff` from the
original's `Core/Commands` (as `oracle/rundown` does) and runs
`crates/caspar-rundown/tests/differential_xml.rs` against it on fresh random
rundowns, then rewrites the fixed-seed golden the test replays in CI
(`crates/caspar-rundown/tests/golden/differential_xml.docs.gz`). Needs
`qt6-base-dev`, `qt6-5compat-dev` and `libboost-dev`.

The random rundowns start from every item template in caspar-commands' compat
corpus (all 46 types, every property set) and change values, elements,
nesting, clone groups, trigger banks and the way the text is written (see the
test's module docs). For each one the test checks that Rust and C++ save the
same bytes, that each reads the other's save to the rows it has itself, and
that the window's `Rundown<Command>` saves what the file layer saves.

Replay a failure with the seed it prints:

    RUNDOWN_DIFF_ORACLE=oracle/rundown_diff/build/rundown_diff \
    RUNDOWN_DIFF_SEED=<seed> RUNDOWN_DIFF_CASES=<n> \
      cargo test -p caspar-rundown --test differential_xml live -- --ignored --nocapture

Failing inputs and both outputs are left in `target/rundown-diff-failures/`.

What the first runs found (all fixed, pinned by
`differences_found_against_the_original_stay_fixed`):

- `QString::fromStdWString` drops one leading U+FEFF from every string value
  the client reads (`caspar_commands::ptree::from_std_wstring`).
- `<grid>` is read as a float and converted to `int`; out of range that gives
  `INT_MIN` on x86-64, where Rust's `as` saturated. The arm64 builds of the
  original saturate instead, so `build.sh` refuses to run off x86-64 and the
  golden is always the x86-64 result (crates/caspar-commands/DIFFERENCES.md).
- When reading fails part-way, `pasteXml` returns before settling trigger
  banks; `Rundown<Command>::open_xml` settled them anyway.

Found in the C++ client: deleting a linked row while a single-member clone
group exists crashes it (`docs/known-issues-in-cpp-client.md`, #39). The
oracle therefore leaves its commands alive instead of deleting them.

After 37,000 random rundowns over eight seeds, both clients write the same
bytes for every one.
