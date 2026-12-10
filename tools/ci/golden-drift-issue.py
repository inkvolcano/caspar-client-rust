#!/usr/bin/env python3
"""Open, update or close the golden-drift issue after the nightly oracle run.

The "Oracle nightly" job rebuilds every oracle against the latest
inkvolcano/casparcg-client main and leaves the regenerated golden files in
the work tree. This script reads that work tree and keeps exactly one open
issue labelled `golden-drift` in step with it:

* golden files changed, or an oracle failed to build or run: open the issue,
  or, when one is open and the drift differs from what it reports, rewrite
  its body and add a comment saying what changed;
* nothing changed and nothing failed: close the open issue, if any, with a
  comment naming the commit it was checked against.

A drift that is already reported is left alone, so a change nobody has
ported yet does not produce a comment every night.

    tools/ci/golden-drift-issue.py --client target/oracle/casparcg-client \\
        --failed-file target/oracle-logs/failed.txt --tests-outcome failure \\
        --run-url https://github.com/o/r/actions/runs/1

Needs only Python 3 and git. Talks to GitHub through `gh api` (GH_TOKEN set
by the workflow). `--dry-run` prints the report and the action instead.
"""

from __future__ import annotations

import argparse
import difflib
import gzip
import hashlib
import importlib.util
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

LABEL = "golden-drift"
LABEL_COLOR = "d93f0b"
LABEL_DESCRIPTION = "A golden file changed when the oracles were rebuilt against casparcg-client main"
TITLE = "Golden files drifted from casparcg-client main"
ORIGINAL_REPO = "inkvolcano/casparcg-client"
FINGERPRINT = re.compile(r"<!-- golden-drift-fingerprint: ([0-9a-f]{64}) -->")

# Where golden files live. Everything an oracle writes outside these is
# scratch (build dirs are gitignored anyway).
GOLDEN_ROOTS = ("crates/", "oracle/")
# Files that record where a golden file came from, not what it says. They
# change on every new commit of the original, so they are context, not drift.
PROVENANCE = re.compile(r"(^|/)([A-Z_]*ORIGINAL_COMMIT|[A-Za-z0-9_.-]+\.ORIGINAL_COMMIT|QT_VERSION)$")

# GitHub refuses issue bodies over 65,536 characters.
BODY_LIMIT = 60_000
PER_FILE_LINES = 80


def git(*args: str, cwd: Path | None = None, check: bool = True) -> str:
    out = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if check and out.returncode != 0:
        raise SystemExit(f"git {' '.join(args)} failed: {out.stderr.strip()}")
    return out.stdout


@dataclass
class Drift:
    changed: list[str] = field(default_factory=list)   # tracked, modified
    added: list[str] = field(default_factory=list)     # untracked, new
    deleted: list[str] = field(default_factory=list)   # tracked, gone
    failed: list[str] = field(default_factory=list)    # oracle names
    provenance: dict[str, tuple[str, str]] = field(default_factory=dict)  # path -> (old, new)

    @property
    def empty(self) -> bool:
        return not (self.changed or self.added or self.deleted or self.failed)


def collect(repo: Path) -> Drift:
    drift = Drift()
    status = git("status", "--porcelain=v1", "-z", "--untracked-files=all", "--", *GOLDEN_ROOTS, cwd=repo)
    entries = status.split("\0")
    i = 0
    while i < len(entries):
        entry = entries[i]
        i += 1
        if len(entry) < 4:
            continue
        code, path = entry[:2], entry[3:]
        if code[0] == "R" or code[1] == "R":
            i += 1  # skip the rename source
        if PROVENANCE.search(path):
            if code != "??":
                old = git("show", f"HEAD:{path}", cwd=repo, check=False).strip()
                new = (repo / path).read_text(errors="replace").strip() if (repo / path).exists() else ""
                if old != new:
                    drift.provenance[path] = (old, new)
            continue
        # `git add -N` (the nightly's diff step) turns new files into " A".
        if code == "??" or "A" in code:
            drift.added.append(path)
        elif "D" in code:
            drift.deleted.append(path)
        else:
            drift.changed.append(path)
    for bucket in (drift.changed, drift.added, drift.deleted):
        bucket.sort()
    return drift


def read_failed(summary: Path | None, names: list[str], listing: Path | None = None) -> list[str]:
    """Oracle names from --failed, from --failed-file (one per line, as
    tools/ci/run-oracles.sh writes target/oracle-logs/failed.txt), plus rows of
    the runner's markdown table whose status cell says it failed or timed out."""
    failed = set(names)
    if listing and listing.exists():
        failed.update(l.strip() for l in listing.read_text(errors="replace").splitlines() if l.strip())
    if summary and summary.exists():
        for line in summary.read_text(errors="replace").splitlines():
            cells = [c.strip().strip("`*") for c in line.strip().strip("|").split("|")]
            if len(cells) < 2 or set(cells[0]) <= set("-: "):
                continue
            status = " ".join(cells[1:]).lower()
            if re.search(r"\b(fail(ed)?|timed? ?out|timeout|error)\b|❌|✗", status):
                failed.add(cells[0])
    return sorted(failed)


def text_of(repo: Path, path: str, rev: str | None) -> list[str] | None:
    """File contents as lines, gunzipped when the name ends in .gz; None if
    the file is binary or missing on that side."""
    if rev is None:
        p = repo / path
        if not p.exists():
            return None
        data = p.read_bytes()
    else:
        out = subprocess.run(["git", "show", f"{rev}:{path}"], cwd=repo, capture_output=True)
        if out.returncode != 0:
            return None
        data = out.stdout
    if path.endswith(".gz"):
        try:
            data = gzip.decompress(data)
        except OSError:
            return None
    if b"\0" in data[:8192]:
        return None
    return data.decode("utf-8", errors="replace").splitlines()


def file_diff(repo: Path, path: str) -> tuple[str, int, int]:
    """Unified diff (capped), lines added, lines removed."""
    old = text_of(repo, path, "HEAD") or []
    new = text_of(repo, path, None)
    if new is None and (repo / path).exists():
        return "(binary file changed)", 0, 0
    lines = list(difflib.unified_diff(old, new or [], f"a/{path}", f"b/{path}", lineterm="", n=2))
    plus = sum(1 for l in lines if l.startswith("+") and not l.startswith("+++"))
    minus = sum(1 for l in lines if l.startswith("-") and not l.startswith("---"))
    if len(lines) > PER_FILE_LINES:
        lines = lines[:PER_FILE_LINES] + [f"... {len(lines) - PER_FILE_LINES} more diff lines in the run's artifact"]
    return "\n".join(lines), plus, minus


def fingerprint(repo: Path, drift: Drift) -> str:
    """Stable over nights where the original moves but the golden output does
    not: hashes the golden content, never the commit it came from."""
    h = hashlib.sha256()
    for tag, paths in (("M", drift.changed), ("A", drift.added), ("D", drift.deleted)):
        for path in paths:
            h.update(f"{tag} {path}\n".encode())
            p = repo / path
            if p.exists():
                data = p.read_bytes()
                if path.endswith(".gz"):
                    try:
                        data = gzip.decompress(data)
                    except OSError:
                        pass
                h.update(hashlib.sha256(data).digest())
    for name in drift.failed:
        h.update(f"F {name}\n".encode())
    return h.hexdigest()


def owner_crate(path: str) -> str:
    parts = path.split("/")
    return parts[1] if parts[0] == "crates" and len(parts) > 1 else parts[0] + "/" + (parts[1] if len(parts) > 1 else "")


def fence(text: str) -> str:
    ticks = "```"
    while ticks in text:
        ticks += "`"
    return f"{ticks}diff\n{text}\n{ticks}"


def report(repo: Path, client: Path | None, drift: Drift, args: argparse.Namespace, fp: str) -> str:
    head = git("rev-parse", "HEAD", cwd=client).strip() if client else "unknown"
    subject = git("log", "-1", "--format=%s", cwd=client).strip() if client else ""
    olds = sorted({old for old, _ in drift.provenance.values() if re.fullmatch(r"[0-9a-f]{40}", old)})

    out = [
        f"<!-- golden-drift-fingerprint: {fp} -->",
        "Rebuilding the oracles against the latest "
        f"[`{ORIGINAL_REPO}`](https://github.com/{ORIGINAL_REPO}) main changed what the original "
        "client does in a way the Rust port's golden files do not record yet. "
        "Read the diffs, port the C++ change to the owning crate, then run that crate's "
        "`oracle/<name>/build.sh` and commit the regenerated golden files with the port.",
        "",
        f"- Original checked: [`{head[:12]}`](https://github.com/{ORIGINAL_REPO}/commit/{head}) {subject}",
    ]
    for old in olds:
        if old != head:
            out.append(
                f"- Golden files were last made from `{old[:12]}`: "
                f"[C++ changes since](https://github.com/{ORIGINAL_REPO}/compare/{old}...{head})"
            )
    if args.run_url:
        out.append(f"- Run: {args.run_url} (artifact `oracle-nightly` has the full `golden.diff` and every oracle's log)")
    if args.tests_outcome:
        verdict = {"success": "pass", "failure": "fail", "skipped": "were skipped", "cancelled": "were cancelled"}
        out.append(f"- Rust tests against the regenerated golden files: {verdict.get(args.tests_outcome, args.tests_outcome)}")
    out.append("")

    if drift.failed:
        out += ["### Oracles that failed", ""]
        out += [f"- `{name}`: see `oracle-logs/{name}.log` in the run's artifact" for name in drift.failed]
        out += ["", "A failed oracle usually means the C++ it compiles was renamed, moved or changed signature.", ""]

    # Shorter than the diffs and says where to start, so it goes first.
    where = where_to_look(repo, client, olds, head)
    if where:
        out += [where, ""]

    files = [(p, "changed") for p in drift.changed] + [(p, "new") for p in drift.added] + [(p, "deleted") for p in drift.deleted]
    if files:
        diffs = {p: file_diff(repo, p) if kind != "deleted" else ("(deleted)", 0, 0) for p, kind in files}
        out += ["### Golden files that changed", "", "| File | Crate | Change |", "|---|---|---|"]
        for p, kind in files:
            _, plus, minus = diffs[p]
            delta = f"+{plus} / -{minus}" if plus or minus else kind
            out.append(f"| `{p}` | {owner_crate(p)} | {delta} |")
        out.append("")
        for p, kind in files:
            text = diffs[p][0]
            if kind == "deleted" or text.startswith("("):
                continue
            block = ["<details><summary><code>" + p + "</code></summary>", "", fence(text), "", "</details>", ""]
            if sum(len(l) + 1 for l in out + block) > BODY_LIMIT - 200:
                out.append("_More diffs did not fit; the run's artifact has all of them._")
                break
            out += block
    return "\n".join(out)


def where_to_look(repo: Path, client: Path | None, olds: list[str], head: str) -> str:
    """The "Where to look" section from tools/cpp-diff-to-rust.py: which crates,
    oracles and DIFFERENCES.md files the C++ change since the pin touches. Left
    out when the tool is not there or cannot map the range; it never fails the
    report. Not part of the fingerprint, which hashes only golden files."""
    tool = repo / "tools" / "cpp-diff-to-rust.py"
    pins = [o for o in olds if o != head]
    if client is None or not pins or not tool.exists():
        return ""
    try:
        spec = importlib.util.spec_from_file_location("cpp_diff_to_rust", tool)
        mapper = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = mapper  # its dataclasses look their module up
        spec.loader.exec_module(mapper)
        return mapper.drift_section(client, pins[0], head, budget=BODY_LIMIT // 3)
    except Exception as err:  # noqa: BLE001 - the issue matters more than the map
        return f"_Could not map the C++ change to Rust files ({type(err).__name__}: {err})._"


def gh(*args: str, payload: dict | None = None) -> object:
    cmd = ["gh", "api", *args]
    if payload is not None:
        cmd += ["--input", "-"]
    out = subprocess.run(cmd, input=json.dumps(payload) if payload is not None else None, capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"gh api {' '.join(args)} failed: {out.stderr.strip() or out.stdout.strip()}")
    return json.loads(out.stdout) if out.stdout.strip() else None


def open_issue(repo_slug: str) -> dict | None:
    issues = gh(f"repos/{repo_slug}/issues?labels={LABEL}&state=open&per_page=100")
    issues = [i for i in issues if "pull_request" not in i]
    return min(issues, key=lambda i: i["number"]) if issues else None


def ensure_label(repo_slug: str) -> None:
    probe = subprocess.run(["gh", "api", f"repos/{repo_slug}/labels/{LABEL}"], capture_output=True)
    if probe.returncode != 0:
        gh(f"repos/{repo_slug}/labels", "-X", "POST",
           payload={"name": LABEL, "color": LABEL_COLOR, "description": LABEL_DESCRIPTION})


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo-dir", type=Path, default=Path.cwd(), help="caspar-client-rust work tree (default: cwd)")
    ap.add_argument("--client", type=Path, help="the casparcg-client checkout the oracles were built from")
    ap.add_argument("--failed", action="append", default=[], metavar="ORACLE", help="an oracle that failed (repeatable)")
    ap.add_argument("--failed-file", type=Path, help="failed oracle names, one per line (target/oracle-logs/failed.txt)")
    ap.add_argument("--failed-from", type=Path, help="the oracle runner's markdown summary table")
    ap.add_argument("--tests-outcome", help="outcome of the Rust test step (success, failure, ...)")
    ap.add_argument("--run-url", help="link to this workflow run")
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY"), help="owner/name for the issue")
    ap.add_argument("--report-out", type=Path, help="also write the report here")
    ap.add_argument("--dry-run", action="store_true", help="print the report and the action; touch no issue")
    args = ap.parse_args()

    repo = args.repo_dir.resolve()
    client = args.client.resolve() if args.client else None
    drift = collect(repo)
    drift.failed = read_failed(args.failed_from, args.failed, args.failed_file)
    fp = fingerprint(repo, drift)
    body = report(repo, client, drift, args, fp) if not drift.empty else ""
    if args.report_out:
        args.report_out.parent.mkdir(parents=True, exist_ok=True)
        args.report_out.write_text(body or "No golden drift.\n")

    head = git("rev-parse", "HEAD", cwd=client).strip()[:12] if client else "the latest main"
    where = f" ({args.run_url})" if args.run_url else ""

    if args.dry_run or not args.repo:
        if not args.repo and not args.dry_run:
            print("no --repo or GITHUB_REPOSITORY; acting as --dry-run", file=sys.stderr)
        print(body or "No golden drift.")
        print(f"\n[dry run] {'drift ' + fp[:12] if not drift.empty else 'clean'}", file=sys.stderr)
        return 0

    issue = open_issue(args.repo)
    if drift.empty:
        if issue:
            gh(f"repos/{args.repo}/issues/{issue['number']}/comments", "-X", "POST",
               payload={"body": f"Every golden file matches casparcg-client `{head}` again and every oracle built{where}. Closing."})
            gh(f"repos/{args.repo}/issues/{issue['number']}", "-X", "PATCH",
               payload={"state": "closed", "state_reason": "completed"})
            print(f"closed #{issue['number']}")
        else:
            print("no drift, no open issue")
        return 0

    if issue is None:
        ensure_label(args.repo)
        created = gh(f"repos/{args.repo}/issues", "-X", "POST",
                     payload={"title": TITLE, "body": body, "labels": [LABEL]})
        print(f"opened #{created['number']}")
        return 0

    seen = FINGERPRINT.search(issue.get("body") or "")
    if seen and seen.group(1) == fp:
        print(f"#{issue['number']} already reports this drift")
        return 0
    gh(f"repos/{args.repo}/issues/{issue['number']}", "-X", "PATCH", payload={"body": body})
    gh(f"repos/{args.repo}/issues/{issue['number']}/comments", "-X", "POST",
       payload={"body": f"The drift changed as of casparcg-client `{head}`{where}. The description above is updated."})
    print(f"updated #{issue['number']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
