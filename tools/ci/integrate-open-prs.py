#!/usr/bin/env python3
"""Merge every open pull request into one throwaway branch, build and test it,
and report which pull requests clash (work item 361).

Parallel threads each open a pull request from main. Each one is green on its
own, but two of them can conflict, or merge cleanly and still break the build
or a test together. This finds that before the main thread merges them.

    tools/ci/integrate-open-prs.py fetch --repo inkvolcano/caspar-client-rust
    tools/ci/integrate-open-prs.py run --out target/integration
    tools/ci/integrate-open-prs.py issue --repo inkvolcano/caspar-client-rust \\
        --report target/integration/report.json --run-url https://...

`fetch` (needs GH_TOKEN) lists the open pull requests to the base branch whose
head branch is in this repository (oldest first; drafts too; one labelled
`no-integration` is left out), fetches their heads and the base, and writes
target/integration/prs.json. Pull requests from forks are never built: the
nightly would run anyone's build scripts and tests in main's context. The
token goes to git as a header for these fetches only, never into .git/config.

`run` needs no token and no network (keep it that way: it runs the open pull
requests' code):

1. Reads prs.json.
2. Starts the branch `integration` from origin/main and merges them in order,
   with the main thread's merge rules: a conflict in a Markdown file is
   resolved as a union of both sides, a conflict in Cargo.lock keeps the side
   already merged and the lockfile is rebuilt at the end. Any other conflict
   skips that pull request, and the pull requests it clashes with are found by
   merging it onto main with each earlier one alone (`git merge-tree`, no
   checkout). One that conflicts with main by itself is reported as that.
3. Runs every build and test command (`--check`, repeatable, in order) on
   the merged tree.
4. When a command fails, it reads which tests and compile errors failed, runs
   the command on main alone and keeps only the failures main does not have
   (a red main hides nothing). Then the pull requests that touch the failing
   crates are merged onto main one at a time, then two at a time, and the
   command is run again on each (`--probe-limit` runs at most); a probe counts
   as failing when it has one of those new failures. "Fails with #a alone" is
   the pull request's own failure; "fails only with #a + #b" is a clash.
5. Writes report.json and report.md to `--out`.

`issue` (needs GH_TOKEN with issues: write; run it from main's copy of this
script, never from the merged tree) keeps one open issue labelled `pr-integration` in step with the
report: opened or rewritten when the findings change, closed when every open
pull request merges and passes together.

Needs Python 3, git >= 2.38 and `gh` (GH_TOKEN). Nothing is pushed.
"""

from __future__ import annotations

import argparse
import hashlib
import itertools
import json
import os
import re
import shlex
import subprocess
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

LABEL = "pr-integration"
LABEL_COLOR = "fbca04"
LABEL_DESCRIPTION = "Open pull requests that conflict or fail when merged together (nightly integration)"
SKIP_LABEL = "no-integration"
TITLE = "Open pull requests that clash when merged together"
FINGERPRINT = re.compile(r"<!-- pr-integration-fingerprint: ([0-9a-f]{64}) -->")
BRANCH = "integration"
PROBE_BRANCH = "integration-probe"
BODY_LIMIT = 60_000
LOG_TAIL = 60

DEFAULT_CHECKS = [
    "cargo clippy --workspace --all-targets --all-features -- -D warnings",
    "cargo nextest run --profile ci --workspace --all-features",
    "cargo test --workspace --no-fail-fast --doc --all-features",
    # What .config/nextest.toml leaves out; the XTest one on a display of its own.
    "cargo test --workspace --no-fail-fast --all-features --test end_to_end --test opengl --test mac_menu_bar --test native_dialog_window",
    "xvfb-run -a -s '-screen 0 1920x1080x24' cargo test --workspace --no-fail-fast --all-features --test x11_xdnd",
    "xvfb-run -a cargo test --workspace --all-features --bin caspar-client shift",
]


# --------------------------------------------------------------------------- git


class Git:
    def __init__(self, cwd: Path):
        self.cwd = cwd

    def run(self, *args: str, check: bool = True, input: str | None = None) -> subprocess.CompletedProcess:
        out = subprocess.run(["git", *args], cwd=self.cwd, capture_output=True, text=True, input=input)
        if check and out.returncode != 0:
            raise RuntimeError(f"git {' '.join(args)} failed: {out.stderr.strip() or out.stdout.strip()}")
        return out

    def __call__(self, *args: str, check: bool = True) -> str:
        return self.run(*args, check=check).stdout


def is_union_file(path: str) -> bool:
    """Files the main thread resolves by keeping both sides: the Markdown lists
    (DIFFERENCES.md, docs indexes, changelogs) every thread appends to."""
    return path.lower().endswith(".md")


def is_lockfile(path: str) -> bool:
    return path == "Cargo.lock" or path.endswith("/Cargo.lock")


def resolvable(path: str) -> bool:
    return is_union_file(path) or is_lockfile(path)


LOCK_FIELD = re.compile(r'^(name|version|source) = "([^"]*)"$', re.M)


def lock_packages(text: str) -> dict[tuple[str, str, str], str]:
    """Cargo.lock's [[package]] blocks by (name, version, source)."""
    blocks = {}
    for chunk in text.split("\n[[package]]\n")[1:]:
        body = chunk.split("\n\n[", 1)[0].strip("\n")
        fields = dict(LOCK_FIELD.findall(body))
        blocks[(fields.get("name", ""), fields.get("version", ""), fields.get("source", ""))] = body
    return blocks


def union_lock(ours: str, theirs: str) -> str:
    """Both sides' packages, ours winning where both have one: cargo then
    only has to drop what nothing uses and never has to pick a release that
    neither main nor a pull request pinned (rebuild_lock checks that)."""
    header = ours.split("\n[[package]]\n", 1)[0].rstrip("\n")
    blocks = lock_packages(theirs)
    blocks.update(lock_packages(ours))
    def key(k):
        return (k[0], [int(p) if p.isdigit() else p for p in re.split(r"[.+-]", k[1])], k[2])
    parts = [header] + [f"[[package]]\n{blocks[k]}" for k in sorted(blocks, key=key)]
    return "\n\n".join(parts) + "\n"


def resolve_conflicts(git: Git) -> list[str]:
    """Resolve what the merge rules allow in the current conflicted merge.
    Returns the paths left unresolved (empty: the merge can be committed)."""
    unmerged = [p for p in git("diff", "--name-only", "--diff-filter=U", "-z").split("\0") if p]
    left = []
    for path in unmerged:
        stages = {}
        for line in git("ls-files", "-u", "-z", "--", path).split("\0"):
            if not line:
                continue
            meta, _, name = line.partition("\t")
            _, sha, stage = meta.split()
            stages[int(stage)] = sha
        if 2 not in stages or 3 not in stages:
            left.append(path)  # deleted on one side and changed on the other
            continue
        if is_lockfile(path):
            blob = lambda s: subprocess.run(["git", "cat-file", "blob", stages[s]], cwd=git.cwd,
                                            capture_output=True, check=True).stdout.decode()
            (git.cwd / path).write_text(union_lock(blob(2), blob(3)))
            git("add", "--", path)
        elif is_union_file(path):
            tmp = git.cwd / ".git" / "integration-merge"
            tmp.mkdir(exist_ok=True)
            files = []
            for stage, label in ((2, "ours"), (1, "base"), (3, "theirs")):
                f = tmp / label
                f.write_bytes(subprocess.run(["git", "cat-file", "blob", stages[stage]], cwd=git.cwd,
                                             capture_output=True, check=True).stdout if stage in stages else b"")
                files.append(str(f))
            subprocess.run(["git", "merge-file", "--union", *files], cwd=git.cwd, capture_output=True)
            (git.cwd / path).write_bytes(Path(files[0]).read_bytes())
            git("add", "--", path)
        else:
            left.append(path)
    return left


def merge_ref(git: Git, ref: str, message: str) -> list[str]:
    """Merge `ref` into HEAD with the merge rules. Returns the unresolved
    paths; on any, the merge is aborted and HEAD is unchanged."""
    out = git.run("merge", "--no-ff", "--no-edit", "-m", message, ref, check=False)
    if out.returncode == 0:
        return []
    if "CONFLICT" not in out.stdout + out.stderr:
        git.run("merge", "--abort", check=False)
        raise RuntimeError(f"merging {ref} failed: {out.stderr.strip() or out.stdout.strip()}")
    left = resolve_conflicts(git)
    if left:
        git.run("merge", "--abort", check=False)
        return left
    git("commit", "--no-edit", "-m", message)
    return []


def tree_conflicts(git: Git, *refs: str) -> list[str] | None:
    """Merge `refs` in memory, left to right, with the merge rules. None when
    they merge; otherwise the paths that cannot be resolved."""
    head = refs[0]
    for ref in refs[1:]:
        out = git.run("merge-tree", "--write-tree", "--name-only", "--no-messages", head, ref, check=False)
        lines = [l for l in out.stdout.splitlines() if l]
        if out.returncode not in (0, 1) or not lines:
            raise RuntimeError(f"git merge-tree {head} {ref}: {out.stderr.strip()}")
        tree, paths = lines[0], lines[1:]
        hard = [p for p in paths if not resolvable(p)]
        if hard:
            return hard
        # The tree has conflict markers in the resolvable files; good enough
        # to carry on finding conflicts in the other files.
        head = git("commit-tree", tree, "-p", head, "-p", ref, "-m", "probe").strip()
    return None


def changed_files(git: Git, base: str, ref: str) -> set[str]:
    return {p for p in git("diff", "--name-only", f"{base}...{ref}").splitlines() if p}


# ----------------------------------------------------------------------- report


@dataclass
class Pr:
    number: int
    title: str
    ref: str
    sha: str
    url: str = ""
    files: list[str] = field(default_factory=list)


@dataclass
class Conflict:
    pr: int
    paths: list[str]
    with_main: bool = False
    with_prs: list[int] = field(default_factory=list)
    # Clashes with a combination of earlier PRs, but with none of them alone.
    with_several: bool = False


@dataclass
class CheckFailure:
    command: str
    crates: list[str]
    log_tail: str
    # Each culprit: [pr] = fails with that PR alone on main, [a, b] = only together.
    culprits: list[list[int]] = field(default_factory=list)
    passes_on_main: bool | None = None
    # What failed on the merged tree and not on main (tests, compile errors).
    new_failures: list[str] = field(default_factory=list)
    failures_on_main: int = 0
    unexplained: bool = False
    probes_run: int = 0


@dataclass
class Report:
    base_sha: str
    prs: list[dict]
    merged: list[int] = field(default_factory=list)
    skipped: list[int] = field(default_factory=list)
    conflicts: list[dict] = field(default_factory=list)
    failures: list[dict] = field(default_factory=list)
    checks: list[dict] = field(default_factory=list)  # {command, ok, seconds}
    lock_rebuilt: bool = False
    # Registry releases the rebuilt Cargo.lock chose that no lockfile of main
    # or of a merged pull request pinned: nothing is built then.
    unpinned: list[str] = field(default_factory=list)
    forks: list[int] = field(default_factory=list)  # left out: fork, bot or outside author

    @property
    def clean(self) -> bool:
        return (not self.conflicts and not self.failures and not self.unpinned
                and all(c["ok"] for c in self.checks))


CRATE_PATH = re.compile(r"(?:^|[\s(\"'])((?:crates|tests|xtask)/[^\s:\"']+?\.rs)(?=[:\s\"']|$)", re.M)
FAILED_BIN = re.compile(r"error: test failed, to rerun pass `(?:-p (\S+) )?(--[a-z]+(?: \S+)?)?`")
COMPILE_CRATE = re.compile(r"error: could not compile `([^`]+)`")
RUNNING = re.compile(r"Running (?:unittests )?(\S+\.rs) \(")


NEXTEST_FAIL = re.compile(r"^\s*(?:FAIL|TIMEOUT|SIGSEGV|SIGABRT|SIGKILL|SIGBUS|ABORT|LEAK-FAIL)\s+\[[^\]]*\]\s+(?:\(\s*\d+/\d+\)\s+)?(\S+)\s+(\S+)", re.M)
LIBTEST_FAIL = re.compile(r"^test (\S+) \.\.\. FAILED$", re.M)
CUSTOM_FAIL = re.compile(r"^(\S[^:\n]*): (\d+) passed, (\d+) failed$", re.M)
COMPILE_ERROR = re.compile(r"^error(?:\[(E\d+)\])?: (.+)\n(?:.*\n)??\s*--> ([^:\n]+):", re.M)
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def failures_of(text: str, command: str = "") -> set[str]:
    """What failed in a cargo command's output, without line numbers (which
    move between trees): nextest and libtest test names, located compile and
    lint errors, crates that did not compile, harness=false summaries."""
    text = ANSI.sub("", text)
    found = {f"test {b} {n}" for b, n in NEXTEST_FAIL.findall(text)}
    binary = ""
    for line in text.splitlines():
        m = RUNNING.search(line)
        if m:
            binary = m.group(1)
        m = LIBTEST_FAIL.match(line)
        if m:
            found.add(f"test {binary} {m.group(1)}")
    found |= {f"test {name} ({failed} failed)" for name, _, failed in CUSTOM_FAIL.findall(text) if failed != "0"}
    located = COMPILE_ERROR.findall(text)
    found |= {f"error {path}: {msg}" for _, msg, path in located}
    if not located:
        found |= {f"could not compile {c}" for c in COMPILE_CRATE.findall(text)}
    return found


def crate_of(path: str, members: dict[str, str]) -> str | None:
    """The workspace member a path belongs to (longest member dir prefix)."""
    best = None
    for name, d in members.items():
        if path == d or path.startswith(d.rstrip("/") + "/"):
            if best is None or len(d) > len(members[best]):
                best = name
    return best


def workspace_members(repo: Path) -> dict[str, str]:
    """name -> directory relative to the repo, from `cargo metadata`; falls
    back to crates/<dir> when cargo is not usable."""
    out = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"],
                         cwd=repo, capture_output=True, text=True)
    if out.returncode != 0:
        out = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"],
                             cwd=repo, capture_output=True, text=True)
    members = {}
    if out.returncode == 0:
        for pkg in json.loads(out.stdout)["packages"]:
            d = Path(pkg["manifest_path"]).parent
            try:
                members[pkg["name"]] = str(d.relative_to(repo))
            except ValueError:
                pass
    else:
        for d in sorted((repo / "crates").glob("*/Cargo.toml")):
            members[d.parent.name] = f"crates/{d.parent.name}"
    return members


def failing_crates(log: str, members: dict[str, str]) -> list[str]:
    """Crates a failed cargo command names: compile errors, `-p <crate>` in
    test failure hints, and source paths in error locations."""
    names = set(COMPILE_CRATE.findall(log))
    names |= {m.group(1) for m in FAILED_BIN.finditer(log) if m.group(1)}
    for path in CRATE_PATH.findall(log):
        c = crate_of(path, members)
        if c:
            names.add(c)
    return sorted(n for n in names if n in members)


def touching(prs: list[Pr], crates: list[str], members: dict[str, str]) -> list[Pr]:
    dirs = [members[c].rstrip("/") + "/" for c in crates if c in members]
    hits = [p for p in prs if any(f.startswith(d) for f in p.files for d in dirs)]
    if hits:
        return hits
    # Nothing touches the failing crates themselves: a change in a dependency
    # or the workspace root broke them. Fall back to every merged PR.
    return list(prs)


def tail(text: str, n: int = LOG_TAIL) -> str:
    lines = text.rstrip().splitlines()
    keep = [l for l in lines if re.search(r"^(error|warning: unused|test .* FAILED|---- |thread '.*' panicked|failures:)", l)]
    return "\n".join((keep[-n:] if keep else lines[-n:]))


def fingerprint(report: Report) -> str:
    h = hashlib.sha256()
    for c in report.conflicts:
        h.update(f"C {c['pr']} {sorted(c['with_prs'])} {c['with_main']} {sorted(c['paths'])}\n".encode())
    for f in report.failures:
        h.update(f"F {f['command']} {f['crates']} {sorted(sorted(x) for x in f['culprits'])} {f['passes_on_main']} "
                 f"{sorted(f.get('new_failures', []))}\n".encode())
    for c in report.checks:
        h.update(f"K {c['command']} {c['ok']}\n".encode())
    return h.hexdigest()


def fence(text: str) -> str:
    ticks = "```"
    while ticks in text:
        ticks += "`"
    return f"{ticks}\n{text}\n{ticks}"


def render(report: Report, run_url: str | None, repo: str | None) -> str:
    prs = {p["number"]: p for p in report.prs}

    def ref(n: int) -> str:
        p = prs.get(n)
        return f"#{n}" + (f" ({p['title']})" if p else "")

    out = [
        f"<!-- pr-integration-fingerprint: {fingerprint(report)} -->",
        f"Every open pull request was merged in order onto main `{report.base_sha[:12]}`, then built and tested "
        "together (`tools/ci/integrate-open-prs.py`). Markdown conflicts were resolved as a union and "
        "Cargo.lock rebuilt, as the main thread merges.",
        "",
        f"- Open pull requests: {len(report.prs)}; merged together: {len(report.merged)}; "
        f"skipped for conflicts: {len(report.skipped)}",
    ]
    if report.forks:
        out.append("- Left out, never built here (a fork's branch, a bot such as Dependabot, or an author "
                   "who cannot push here): "
                   + ", ".join(f"#{n}" for n in report.forks))
    if run_url:
        out.append(f"- Run: {run_url} (artifact `pr-integration` has every log)")
    out.append("")
    if report.unpinned:
        out += ["### Not built: unpinned crate releases", "",
                "Rebuilding the merged Cargo.lock picked these releases, which neither main's nor any merged "
                "pull request's lockfile pins. The nightly does not build releases nobody has read; "
                "the pull requests whose Cargo.lock conflict need a rebase onto main.", "",
                ", ".join(f"`{x}`" for x in report.unpinned[:50]), ""]
    if report.conflicts:
        out += ["### Conflicts", "", "| Pull request | Conflicts with | Files |", "|---|---|---|"]
        for c in report.conflicts:
            if c["with_main"]:
                who = "main (rebase it)"
            elif c["with_prs"]:
                who = ", ".join(ref(n) for n in c["with_prs"])
            elif c["with_several"]:
                who = "several earlier PRs together"
            else:
                who = "?"
            files = ", ".join(f"`{p}`" for p in c["paths"][:8]) + (" ..." if len(c["paths"]) > 8 else "")
            out.append(f"| {ref(c['pr'])} | {who} | {files} |")
        out.append("")
    for c in report.checks:
        if c["ok"]:
            out.append(f"- `{c['command']}` passed ({c['seconds']:.0f} s)")
    if report.checks:
        out.append("")
    for f in report.failures:
        out += [f"### `{f['command']}` failed", ""]
        if f["crates"]:
            out.append("Crates: " + ", ".join(f"`{c}`" for c in f["crates"]))
        if f["passes_on_main"] is False and not f.get("new_failures"):
            out.append("- Everything that fails here fails on main alone too, so no pull request is to blame.")
        elif f["passes_on_main"] is False:
            out.append(f"- Main alone fails this too ({f.get('failures_on_main', 0)} failures); "
                       "only the failures main does not have are followed below.")
        if f.get("new_failures"):
            shown = f["new_failures"][:20]
            more = len(f["new_failures"]) - len(shown)
            out.append("- New on the merged tree: " + ", ".join(f"`{x}`" for x in shown)
                       + (f" and {more} more" if more > 0 else ""))
        for culprit in f["culprits"]:
            if len(culprit) == 1:
                out.append(f"- Fails with {ref(culprit[0])} alone on main.")
            else:
                out.append(f"- Fails only with {' + '.join(ref(n) for n in culprit)} together; each alone passes.")
        if f["unexplained"]:
            out.append(f"- No single pull request or pair explains it within {f['probes_run']} probe runs; "
                       "more than two clash, or the probe limit was reached.")
        out += ["", "<details><summary>Errors</summary>", "", fence(f["log_tail"]), "", "</details>", ""]
    if report.clean:
        out.append("Every open pull request merges and passes together.")
    body = "\n".join(out)
    if len(body) > BODY_LIMIT:
        body = body[:BODY_LIMIT - 100] + "\n\n_Cut to fit; the run's artifact has the full report._"
    return body


# --------------------------------------------------------------------------- run


def gh_json(*args: str, payload: dict | None = None):
    cmd = ["gh", "api", *args]
    if payload is not None:
        cmd += ["--input", "-"]
    out = subprocess.run(cmd, input=json.dumps(payload) if payload is not None else None,
                         capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"gh api {' '.join(args)} failed: {out.stderr.strip() or out.stdout.strip()}")
    return json.loads(out.stdout) if out.stdout.strip() else None


def open_prs(repo: str, base: str) -> list[dict]:
    prs, page = [], 1
    while True:
        batch = gh_json(f"repos/{repo}/pulls?state=open&base={base}&sort=created&direction=asc&per_page=100&page={page}")
        prs += batch
        if len(batch) < 100:
            return prs
        page += 1


TRUSTED_AUTHORS = {"OWNER", "MEMBER", "COLLABORATOR"}


def same_repo(pr: dict, repo: str) -> bool:
    """Whether the pull request's branch is in this repository. A fork's head
    repository differs (or is gone, null)."""
    head = (pr.get("head") or {}).get("repo") or {}
    return head.get("full_name", "").lower() == repo.lower()


def trusted(pr: dict, repo: str) -> bool:
    """Only pull requests that people who can push here wrote are built:
    a branch in this repository, an author who is an owner, member or
    collaborator, and not a bot. Dependabot's branches are in this repository
    too, but their new code is third-party crate releases nobody has read yet,
    which must not run in main's context (GitHub itself runs Dependabot's
    pull request workflows like a fork's)."""
    user = pr.get("user") or {}
    return (same_repo(pr, repo)
            and pr.get("author_association") in TRUSTED_AUTHORS
            and user.get("type") != "Bot"
            and not str(user.get("login", "")).endswith("[bot]"))


def token_header() -> list[str]:
    """git -c options that send GH_TOKEN for one command, so it never lands
    in .git/config where the code being built could read it."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        return []
    import base64
    basic = base64.b64encode(f"x-access-token:{token}".encode()).decode()
    return ["-c", f"http.https://github.com/.extraheader=AUTHORIZATION: basic {basic}"]


def run_check(command: str, cwd: Path, log: Path) -> tuple[bool, str, float]:
    start = time.monotonic()
    out = subprocess.run(command, shell=True, cwd=cwd, capture_output=True, text=True)
    text = out.stdout + out.stderr
    log.parent.mkdir(parents=True, exist_ok=True)
    log.write_text(f"$ {command}\n{text}")
    return out.returncode == 0, text, time.monotonic() - start


def rebuild_lock(repo: Path) -> bool:
    """Cargo.lock as the main thread rebuilds it: keep the merged one and let
    cargo add what the merged manifests ask for. True when it changed.
    `Integrator.unpinned` then refuses to build if cargo picked a release
    that neither main nor any merged pull request pinned."""
    before = (repo / "Cargo.lock").read_bytes() if (repo / "Cargo.lock").exists() else b""
    subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=repo, capture_output=True)
    after = (repo / "Cargo.lock").read_bytes() if (repo / "Cargo.lock").exists() else b""
    return before != after


class Integrator:
    def __init__(self, repo: Path, base_ref: str, checks: list[str], out: Path, probe_limit: int,
                 members: dict[str, str] | None = None):
        self.repo = repo
        self.git = Git(repo)
        self.base_ref = base_ref
        self.checks = checks
        self.out = out
        self.probe_limit = probe_limit
        self.members = members
        self.probes = 0
        self.baselines = 0

    def pinned(self, refs: list[str]) -> set[tuple[str, str, str]]:
        """(name, version, source) of every package the lockfiles at these
        commits pin, across the workspace's Cargo.lock files."""
        keys = set()
        for ref in refs:
            for path in ["Cargo.lock", *[p for p in self.git("ls-tree", "-r", "--name-only", ref).splitlines()
                                         if p.endswith("/Cargo.lock")]]:
                out = self.git.run("show", f"{ref}:{path}", check=False)
                if out.returncode == 0:
                    keys |= set(lock_packages(out.stdout))
        return keys

    def unpinned(self, refs: list[str]) -> list[str]:
        """Registry releases in the work tree's lockfiles that none of `refs`
        pinned. Path and git dependencies are the pull requests' own code."""
        allowed = self.pinned(refs)
        found = []
        for lock in [self.repo / "Cargo.lock", *self.repo.glob("*/Cargo.lock"), *self.repo.glob("*/*/Cargo.lock")]:
            if lock.exists() and "target" not in lock.parts:
                for k in lock_packages(lock.read_text()):
                    if k[2].startswith("registry+") and k not in allowed:
                        found.append(f"{k[0]} {k[1]}")
        return sorted(set(found))

    def checkout(self, branch: str, prs: list[Pr]) -> list[int]:
        """Branch from base with `prs` merged; returns the PR numbers that
        merged."""
        self.git("checkout", "-q", "-f", "-B", branch, self.base_ref)
        self.git("clean", "-fdq", "-e", "target/")
        merged = []
        for p in prs:
            if not merge_ref(self.git, p.sha, f"Integrate #{p.number}: {p.title}"):
                merged.append(p.number)
        if rebuild_lock(self.repo):
            self.git("commit", "-q", "-am", "Rebuild Cargo.lock")
        return merged

    def integrate(self, prs: list[Pr]) -> Report:
        base_sha = self.git("rev-parse", self.base_ref).strip()
        for p in prs:
            p.files = sorted(changed_files(self.git, base_sha, p.sha))
        report = Report(base_sha=base_sha, prs=[asdict(p) for p in prs])
        self.git("checkout", "-q", "-f", "-B", BRANCH, base_sha)
        merged: list[Pr] = []
        for p in prs:
            left = merge_ref(self.git, p.sha, f"Integrate #{p.number}: {p.title}")
            if not left:
                merged.append(p)
                report.merged.append(p.number)
                continue
            report.skipped.append(p.number)
            report.conflicts.append(asdict(self.explain_conflict(p, left, merged, base_sha)))
            print(f"#{p.number}: conflicts in {', '.join(left)}", file=sys.stderr)
        if rebuild_lock(self.repo):
            self.git("commit", "-q", "-am", "Rebuild Cargo.lock")
            report.lock_rebuilt = True
        integrated = self.git("rev-parse", "HEAD").strip()
        report.unpinned = self.unpinned([base_sha, *[p.sha for p in merged]])
        if report.unpinned:
            print(f"not built: the rebuilt Cargo.lock picked unpinned releases {report.unpinned}", file=sys.stderr)
            return report

        if self.members is None:
            self.members = workspace_members(self.repo)
        for i, command in enumerate(self.checks):
            ok, text, secs = run_check(command, self.repo, self.out / "logs" / f"check-{i}.log")
            report.checks.append({"command": command, "ok": ok, "seconds": secs})
            print(f"{'ok' if ok else 'FAILED'} ({secs:.0f} s): {command}", file=sys.stderr)
            if not ok:
                report.failures.append(asdict(self.explain_failure(command, text, merged)))
                # Back to the merged tree for the next command.
                self.git("checkout", "-q", "-f", integrated)
        self.git("checkout", "-q", "-f", integrated)
        return report

    def explain_conflict(self, pr: Pr, paths: list[str], merged: list[Pr], base: str) -> Conflict:
        c = Conflict(pr=pr.number, paths=paths)
        if tree_conflicts(self.git, base, pr.sha):
            c.with_main = True
            return c
        for other in merged:
            if not set(other.files) & set(pr.files):
                continue
            if tree_conflicts(self.git, base, other.sha, pr.sha):
                c.with_prs.append(other.number)
        c.with_several = not c.with_prs
        return c

    def probe(self, command: str, prs: list[Pr], tag: str, counted: bool = True) -> tuple[bool, set[str]] | None:
        """Run `command` on base + prs: (passed, failures). None when the
        probe budget is spent or the PRs do not merge on their own. The run
        on main alone (`counted=False`) is outside the budget: every failing
        check gets its baseline however many probes the others spent."""
        if counted and self.probes >= self.probe_limit:
            return None
        if counted:
            self.probes += 1
        self.baselines += 0 if counted else 1
        merged = self.checkout(PROBE_BRANCH, prs)
        if len(merged) != len(prs) or self.unpinned([self.base_ref, *[p.sha for p in prs]]):
            return None
        n = self.probes if counted else f"base{self.baselines}"
        ok, text, secs = run_check(command, self.repo, self.out / "logs" / f"probe-{n}-{tag}.log")
        print(f"probe {tag}: {'ok' if ok else 'FAILED'} ({secs:.0f} s)", file=sys.stderr)
        return ok, (set() if ok else failures_of(text, command) or {f"exit status of {command}"})

    def broke(self, command: str, prs: list[Pr], tag: str, new: set[str]) -> bool | None:
        """Whether base + prs has one of the `new` failures."""
        got = self.probe(command, prs, tag)
        if got is None:
            return None
        ok, failures = got
        return not ok and bool(failures & new)

    def explain_failure(self, command: str, text: str, merged: list[Pr]) -> CheckFailure:
        crates = failing_crates(text, self.members or {})
        f = CheckFailure(command=command, crates=crates, log_tail=tail(text))
        start = self.probes
        new = failures_of(text, command) or {f"exit status of {command}"}
        on_main = self.probe(command, [], "main", counted=False)
        if on_main is not None:
            f.passes_on_main = on_main[0]
            if not on_main[0]:
                f.failures_on_main = len(on_main[1])
                new -= on_main[1]
        f.new_failures = sorted(new)
        if not new:
            f.probes_run = self.probes - start
            return f
        new_crates = failing_crates("\n".join(new), self.members or {})
        if new_crates:
            crates = new_crates
        suspects = touching(merged, crates, self.members or {})
        alone_ok = []
        for p in suspects:
            broke = self.broke(command, [p], f"pr{p.number}", new)
            if broke is True:
                f.culprits.append([p.number])
            elif broke is False:
                alone_ok.append(p)
        # Pairs: a PR that touches a failing crate with any other merged PR.
        # Stops at the first pair that brings the failure back, or when the
        # budget is spent, so one failure does not use up every probe.
        if not f.culprits:
            seen = set()
            pairs = ((a, b) for a in alone_ok for b in merged if a is not b)
            for a, b in pairs:
                key = tuple(sorted((a.number, b.number)))
                if key in seen:
                    continue
                seen.add(key)
                pair = sorted((a, b), key=lambda x: x.number)
                broke = self.broke(command, pair, f"pr{key[0]}-pr{key[1]}", new)
                if broke is True:
                    f.culprits.append(list(key))
                    break
                if broke is None and self.probes >= self.probe_limit:
                    break
        f.probes_run = self.probes - start
        f.unexplained = not f.culprits
        return f


def cmd_fetch(args: argparse.Namespace) -> int:
    repo = args.repo_dir.resolve()
    git = Git(repo)
    auth = token_header()
    git(*auth, "fetch", "-q", "origin", f"+refs/heads/{args.base}:refs/remotes/origin/{args.base}")
    prs, forks = [], []
    for p in open_prs(args.repo, args.base):
        if any(l["name"] == SKIP_LABEL for l in p.get("labels", [])):
            continue
        if not trusted(p, args.repo):
            forks.append(p["number"])
            continue
        ref = f"refs/integration/pr-{p['number']}"
        git(*auth, "fetch", "-q", "origin", f"+refs/pull/{p['number']}/head:{ref}")
        prs.append(asdict(Pr(number=p["number"], title=p["title"], ref=ref,
                             sha=git("rev-parse", ref).strip(), url=p["html_url"])))
    if forks:
        print(f"left out (forks, bots, outside authors): {', '.join(f'#{n}' for n in forks)}", file=sys.stderr)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "prs.json").write_text(json.dumps({"base": f"origin/{args.base}", "prs": prs, "forks": forks},
                                                  indent=2) + "\n")
    print(f"{len(prs)} open pull requests", file=sys.stderr)
    return 0


def cmd_run(args: argparse.Namespace) -> int:
    repo = args.repo_dir.resolve()
    data = json.loads((args.prs or args.out / "prs.json").read_text())
    prs = [Pr(**p) for p in data["prs"]]
    if args.limit:
        prs = prs[:args.limit]
    integ = Integrator(repo, data["base"], args.check or DEFAULT_CHECKS, args.out, args.probe_limit)
    report = integ.integrate(prs)
    report.forks = data.get("forks", [])
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "report.json").write_text(json.dumps(asdict(report), indent=2) + "\n")
    (args.out / "report.md").write_text(render(report, args.run_url, None) + "\n")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as fh:
            fh.write("## Open pull requests merged together\n\n" + render(report, args.run_url, None) + "\n")
    print("clean" if report.clean else "clashes found", file=sys.stderr)
    return 0


def load_report(path: Path) -> Report:
    data = json.loads(path.read_text())
    return Report(**data)


def cmd_issue(args: argparse.Namespace) -> int:
    report = load_report(args.report)
    body = render(report, args.run_url, args.repo)
    if args.dry_run:
        print(body)
        return 0
    issues = [i for i in gh_json(f"repos/{args.repo}/issues?labels={LABEL}&state=open&per_page=100")
              if "pull_request" not in i]
    issue = min(issues, key=lambda i: i["number"]) if issues else None
    where = f" ({args.run_url})" if args.run_url else ""
    if report.clean:
        if issue:
            gh_json(f"repos/{args.repo}/issues/{issue['number']}/comments", "-X", "POST",
                    payload={"body": f"All {len(report.merged)} open pull requests merge and pass together "
                                     f"on main `{report.base_sha[:12]}`{where}. Closing."})
            gh_json(f"repos/{args.repo}/issues/{issue['number']}", "-X", "PATCH",
                    payload={"state": "closed", "state_reason": "completed"})
            print(f"closed #{issue['number']}")
        else:
            print("clean, no open issue")
        return 0
    if issue is None:
        if subprocess.run(["gh", "api", f"repos/{args.repo}/labels/{LABEL}"], capture_output=True).returncode != 0:
            gh_json(f"repos/{args.repo}/labels", "-X", "POST",
                    payload={"name": LABEL, "color": LABEL_COLOR, "description": LABEL_DESCRIPTION})
        made = gh_json(f"repos/{args.repo}/issues", "-X", "POST",
                       payload={"title": TITLE, "body": body, "labels": [LABEL]})
        print(f"opened #{made['number']}")
        return 0
    seen = FINGERPRINT.search(issue.get("body") or "")
    if seen and seen.group(1) == fingerprint(report):
        gh_json(f"repos/{args.repo}/issues/{issue['number']}", "-X", "PATCH", payload={"body": body})
        print(f"#{issue['number']} already reports these findings (body refreshed)")
        return 0
    gh_json(f"repos/{args.repo}/issues/{issue['number']}", "-X", "PATCH", payload={"body": body})
    gh_json(f"repos/{args.repo}/issues/{issue['number']}/comments", "-X", "POST",
            payload={"body": f"The findings changed{where}. The description above is updated."})
    print(f"updated #{issue['number']}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    fe = sub.add_parser("fetch", help="list same-repository open PRs, fetch them, write prs.json (needs GH_TOKEN)")
    fe.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY"), required=not os.environ.get("GITHUB_REPOSITORY"))
    fe.add_argument("--repo-dir", type=Path, default=Path.cwd())
    fe.add_argument("--base", default="main")
    fe.add_argument("--out", type=Path, default=Path("target/integration"))
    fe.set_defaults(func=cmd_fetch)
    r = sub.add_parser("run", help="merge, build, test and write the report (no token, no network)")
    r.add_argument("--repo-dir", type=Path, default=Path.cwd())
    r.add_argument("--prs", type=Path, help="what fetch wrote (default: <out>/prs.json)")
    r.add_argument("--check", action="append", metavar="COMMAND",
                   help=f"build/test command (repeatable; default: {' ; '.join(DEFAULT_CHECKS)})")
    r.add_argument("--probe-limit", type=int, default=12, help="most extra runs to find the PRs behind a failure")
    r.add_argument("--limit", type=int, help="only the N oldest open PRs (testing)")
    r.add_argument("--out", type=Path, default=Path("target/integration"))
    r.add_argument("--run-url")
    r.set_defaults(func=cmd_run)
    i = sub.add_parser("issue", help="open, update or close the pr-integration issue")
    i.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY"), required=not os.environ.get("GITHUB_REPOSITORY"))
    i.add_argument("--report", type=Path, default=Path("target/integration/report.json"))
    i.add_argument("--run-url")
    i.add_argument("--dry-run", action="store_true")
    i.set_defaults(func=cmd_issue)
    args = ap.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
