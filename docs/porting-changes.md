# Porting a change from the C++ client

The C++ client (`inkvolcano/casparcg-client`) keeps changing after the port. This is the
playbook for carrying one of its changes into the Rust client: from the C++ commit to the Rust
files, the oracle, the regenerated golden files, the port itself and the paperwork.

The short version:

```
git -C /tmp/casparcg-client pull
python3 tools/cpp-diff-to-rust.py /tmp/casparcg-client --since-pin > /tmp/where.md
# read /tmp/where.md, then for each oracle it names:
oracle/<name>/build.sh /tmp/casparcg-client      # regenerate, read the golden diff
# port until cargo test passes, then DIFFERENCES.md / CHANGES / audits
```

## 0. Know where you start

Every golden file records the C++ commit it was made from in an `ORIGINAL_COMMIT` file beside
it (`crates/*/tests/**/ORIGINAL_COMMIT`, or `<name>.ORIGINAL_COMMIT` for one file). Those
commits are the port's "last synced" point. `docs/user/ORIGINAL_COMMIT` is the same for the
manual and changelog.

You learn about a change in one of two ways:

- **The nightly golden-drift issue** (label `golden-drift`, opened by the Oracle nightly job,
  `tools/ci/golden-drift-issue.py`). It names the C++ commit checked, links the compare from
  the pin, shows every golden file that changed, and, once the hook below is in, has a
  **Where to look** section with this playbook's step 1 already done.
- **nick tells you**, or you see a commit on the C++ main. Run step 1 yourself.

A change that touches no oracle never shows up in the drift issue. Run step 1 on every C++
commit range you port, not only on drift.

## 1. Map the change: `tools/cpp-diff-to-rust.py`

```
git clone https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client   # full history
python3 tools/cpp-diff-to-rust.py /tmp/casparcg-client --since-pin               # pin..HEAD
python3 tools/cpp-diff-to-rust.py /tmp/casparcg-client 073ece65..main            # any range
python3 tools/cpp-diff-to-rust.py /tmp/casparcg-client d7ff0134                  # one commit
python3 tools/cpp-diff-to-rust.py /tmp/casparcg-client --files src/Common/DropRules.h
python3 tools/cpp-diff-to-rust.py ... --format json                              # for scripts
```

For every C++ file under `src/` and `tools/` the range touches it prints:

| Field | Where it comes from |
|---|---|
| Work item and area | the rules in `tools/coverage-audit.py` (`classify`), the same ones that make `docs/coverage.md` |
| Crates | the item's crate, plus every crate the method-parity audits matched the class's members to, plus the crates whose golden files the matching oracles write |
| Rust files | the files that define most of the class's matched members (`docs/method-parity.md`, `docs/method-parity/widgets.md`, `docs/method-parity/shell.md`); a file named after the class (`RundownNdiInputWidget` -> `ndi_input.rs`) comes first |
| Names | the Rust names the audits matched, per crate: grep for them |
| Oracles | every `oracle/` program whose sources name the file, its header or source twin, or a glob over its folder (`Core/Commands/*.h`), with the command that rebuilds it and the golden files it writes |
| Stated differences | each `crates/*/DIFFERENCES.md` that names the class: read them before porting, the change may undo or move one |
| Not finished in the port | members the audits list as a gap, "host to call", "being ported elsewhere" or "Not yet": the change may land in code that does not run yet |

It reads the documents in this repository, so its answer is as current as the last run of the
audits. A file **no rule claims** is listed first: that is a new C++ file. Add a rule (and an
`ITEMS` entry if it is new work) to `tools/coverage-audit.py` before porting it, and re-run the
audit (step 6). The tool does not compile or run anything; it takes under a second.

Read the C++ diff itself next (`git -C /tmp/casparcg-client show <commit>`), all of it,
including the callers of anything whose signature changed. The map tells you where to look,
not what the change means.

## 2. Update the oracle

An oracle compiles the original's own code and prints what it does (`oracle/README.md`). For
each oracle the map names:

- **The change is in code the oracle already compiles.** Usually nothing to edit; go to step 3.
- **The oracle fails to build.** The C++ renamed, moved or changed a signature the oracle
  calls, or a cut (`extract.py`, `sed` ranges in `build.sh`) no longer finds its markers. Fix
  the oracle, never the original: the oracle must keep compiling the original unchanged
  (the only liberty is `#define private public`).
- **The change adds behaviour the oracle's cases do not reach** (a new item type, a new
  property, a new rule). Add cases: a line to the scenario or case list the oracle reads, or a
  call in its `*_oracle.cpp`. A new command type also needs a row in the rundown compatibility
  corpus (`oracle/rundown/`, whose `audit.py` fails when a `readProperties` element is missing).
- **No oracle covers it**, and the change is text on a wire or on disk, or a rule whose answer
  matters on air. Write one (developer guide, "Oracles", "Writing one") and add its row to
  `oracle/README.md`. UI-only changes (layout, colours, wording) do not need one; the screen
  and string audits (`tools/ui-parity-strings.py`, `tools/strings-audit.py`) cover wording.

## 3. Regenerate the golden files

```
oracle/<name>/build.sh /tmp/casparcg-client     # or oracle/build.sh /tmp/casparcg-client for all
git diff --stat crates/ oracle/
```

The per-oracle packages are in the developer guide ("Running them"). Oracles that clone the
original themselves (`common_rules`, `common_media`) check out their pinned commit; run them
with `ORIGINAL_COMMIT=main` (or the commit you are porting) to move the pin.

Read every golden diff. Each changed line is a behaviour change in the C++ client (or a new
case you added). Commit the regenerated files together with their updated `ORIGINAL_COMMIT`
in the same PR as the port: a golden file never moves ahead of the Rust code that matches it,
or `main` goes red.

Run the owning crates' tests now: `cargo test -p <crate>`. The failures are the to-do list.

## 4. Port

Change the Rust files the map named until the tests from step 3 pass. The usual rules apply
(developer guide, "How to port the next thing"):

- port the C++ change's tests with it: a new or changed `tools/test-*.cpp` or `src/Tests`
  check becomes a Rust test with the same wording (`docs/test-coverage.md` maps every check);
- same bytes on the wire and on disk; Qt quirks go through `qtcompat`;
- a new database change script lands in the C++ client first (PORTING.md, rule 3);
- if the change lands in a part the map lists as "Not finished in the port", port the logic
  into the crate that owns it and leave a note in the PR for whoever wires the host.

Changes to the rundown file format, the database or the settings also need the way back
checked: `oracle/reverse/build.sh` (the C++ client reading what Rust wrote) and the crate's
`tests/reverse.rs`.

## 5. Write it down

- **`crates/<name>/DIFFERENCES.md`**: when you port the change differently on purpose, or do
  not port part of it, say what and why. When the change removes a difference (the C++ fixed a
  bug the port already fixed), delete the entry. Operator-visible differences also go in
  `docs/user/migrating.md`.
- **`docs/known-issues-in-cpp-client.md`**: a bug the change introduces in the C++, with a
  reproduction. Do not patch the C++ repository.
- **Changelog**: carry the C++ changelog section over into `docs/user/CHANGES.md` and
  `CHANGES.html` (newest at the top, as the original does) and move `docs/user/ORIGINAL_COMMIT`.
  Manual sections the change touched go into `docs/user/MANUAL.html`. `cargo test -p
  caspar-docs` checks both changelog files list every feature.
  The three files must stay the C++ copies byte for byte apart from the Rust notes, which
  are marked `<!--rust-->...<!--/rust-->` (with `<!--cpp:...-->` before a note that
  replaces C++ words) in the HTML, and are the `## The Rust Client` section in
  `CHANGES.md`: copy the C++ text in unchanged, keep the notes, and run
  `python3 -I tools/ci/manual-parity.py /tmp/casparcg-client` (the CI `text-audits` job
  runs it, so move `docs/text-audits.ORIGINAL_COMMIT` with `docs/user/ORIGINAL_COMMIT`).
  A new Rust difference that the manual's words would get wrong gets a note there too.

## 6. Re-run the audits

```
python3 tools/coverage-audit.py /tmp/casparcg-client > docs/coverage.md
python3 tools/method-parity-audit.py /tmp/casparcg-client > docs/method-parity.md
python3 tools/method-parity-widgets.py /tmp/casparcg-client > docs/method-parity/widgets.md
python3 tools/method-parity-shell.py /tmp/casparcg-client > docs/method-parity/shell.md
python3 tools/test-port-audit.py /tmp/casparcg-client > docs/test-coverage.md
```

A new C++ member shows up as a gap; a new test check as `MISSING`. Fix or state each one (the
script's map, alias or waiver tables, with the reason). These documents are also what
`cpp-diff-to-rust.py` reads, so keeping them current keeps the next map right.

## 7. Open the PR

Name the C++ commits in the title or the first line (`Port casparcg-client d7ff0134: NDI
Input item`), paste the map's "Crates to change" and "Oracles to rebuild" tables in the
description, and list what you left out and where it is written down. Once it merges, the
next nightly finds no drift and closes the golden-drift issue by itself.

## The golden-drift issue hook

`tools/cpp-diff-to-rust.py` exposes `drift_section(client, old, head)`, which returns the
**Where to look** section, already cut to fit the issue body. `tools/ci/golden-drift-issue.py`
(PR #86) calls it at the end of `report()`, after the golden diffs, with the pin it already
reads from the `ORIGINAL_COMMIT` files and the checked commit:

```python
# in report(), before `return "\n".join(out)`
spec = importlib.util.spec_from_file_location("cpp_diff_to_rust", repo / "tools" / "cpp-diff-to-rust.py")
mapper = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = mapper  # its dataclasses look their module up
spec.loader.exec_module(mapper)
if client and olds:
    out += ["", mapper.drift_section(client, olds[0], head, budget=BODY_LIMIT // 3)]
```

Put the section before the diffs when the body is tight, since it is shorter and says where
to start. The nightly's checkout of the original needs the full history (`fetch-depth: 0`) so
the pin is there; without it the section says it could not map the change instead of failing
the job. Changing the section changes the issue body but not its fingerprint, which hashes
only the golden files.
