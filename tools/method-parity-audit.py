#!/usr/bin/env python3
"""Method-level parity: every public method and signal of the C++ client has a Rust counterpart.

    python3 tools/method-parity-audit.py <casparcg-client checkout> > docs/method-parity.md
    python3 tools/method-parity-audit.py --check <casparcg-client checkout>   # exit 1 on any gap

Walks the headers of the areas in AREAS, lists every public method, slot and signal (Qt signals
count wherever they are declared) and every class, and looks for the Rust counterpart in the
crates the area maps to. A member counts as ported when

  * its name, in Rust spelling, is defined there (`fn`, type, variant, field or const), with the
    usual renames: `getFoo` -> `foo`/`get_foo`, `isFoo` -> `is_foo`/`foo`, a signal `fooChanged`
    -> a variant/fn or the signal's name as a string (caspar-commands queues signals by name);
  * ALIASES names the Rust item it became (the item must exist, or the audit says so); or
  * the owning crate's DIFFERENCES.md, under a heading containing "Method parity", names it as
    `Class::method` (or `Class::*` for a whole class) with the reason it has no counterpart.

Anything else is a gap and is listed first in the report.
"""

import os
import re
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def strip(src):
    """C++ source without comments, preprocessor lines and literal contents (one pass, so `"tcp://"` stays a string)."""
    tok = re.compile(
        r'R"(\w*)\((?:.|\n)*?\)\1"|//[^\n]*|/\*(?:.|\n)*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])+\''
    )
    src = tok.sub(
        lambda m: "" if m.group(0).startswith("/") else ('""' if m.group(0)[0] in 'R"' else "''"), src
    )
    return re.sub(r"^\s*#[^\n]*(\\\n[^\n]*)*", "", src, flags=re.M)


KW = {
    "if",
    "for",
    "while",
    "switch",
    "return",
    "sizeof",
    "Q_OBJECT",
    "Q_DECLARE_METATYPE",
    "Q_ENUM",
    "Q_PROPERTY",
    "static_assert",
}


def parse(path):
    s = strip(open(path, encoding="utf-8", errors="replace").read())
    out = []  # (scope, name, kind)
    i = 0
    n = len(s)
    # stack entries: (kind, name, access)
    stack = []
    buf = ""

    def scope():
        return "::".join(e[1] for e in stack if e[1])

    def access():
        for e in reversed(stack):
            if e[0] in ("class", "struct"):
                return e[2]
            if e[0] == "namespace":
                return "public"
            if e[0] == "other":
                return None
        return "public"

    def stmt(text, has_body):
        t = " ".join(text.split())
        if not t:
            return
        top = stack[-1] if stack else None
        if top and top[0] == "enum":
            return
        acc = access()
        sig = "Q_SIGNAL" in t or (top and top[0] in ("class", "struct") and top[2] == "signals")
        if acc is None:
            return
        if acc != "public" and not sig:
            return
        t2 = re.sub(
            r"\b(Q_SIGNAL|Q_SLOT|Q_INVOKABLE|virtual|static|inline|explicit|constexpr|friend|CORE_EXPORT|CASPAR_EXPORT|COMMON_EXPORT|\w+_EXPORT|Q_DECL_\w+)\b",
            "",
            t,
        )
        if "operator" in t2 or t2.startswith("using ") or t2.startswith("typedef"):
            return
        if t2.lstrip().startswith(("class ", "struct ", "enum ", "namespace ")) and "(" not in t2:
            return
        m = re.search(r"([~\w]+)\s*\(", t2)
        if not m:
            return
        # make sure the '(' belongs to a declarator, not an initializer: no '=' before it
        pre = t2[: m.start()]
        if "=" in pre:
            return
        name = m.group(1)
        if name in KW or name.startswith("~"):
            return
        sc = scope()
        last = sc.split("::")[-1] if sc else ""
        if name == last:
            return  # ctor
        if pre.strip() == "" and top and top[0] in ("class", "struct"):
            return  # macro-ish
        if pre.strip() == "" and not top:
            return
        kind = (
            "signal"
            if sig
            else (
                "slot"
                if "Q_SLOT" in t or (top and top[0] in ("class", "struct") and top[2] == "slots")
                else "method"
            )
        )
        out.append((sc, name, kind))

    while i < n:
        c = s[i]
        if c == "{":
            head = " ".join(buf.split())
            m = re.search(r"\b(class|struct)\s+(?:\w+_EXPORT\s+)?(\w+)(?:\s+final)?\s*(?::[^;]*)?$", head)
            m2 = re.search(r"\bnamespace\s*(\w*)\s*$", head)
            m3 = re.search(r"\benum\b", head)
            if m and "(" not in head.split(m.group(0))[0][-1:] and not re.search(r"\)\s*$", head):
                stack.append([m.group(1), m.group(2), "private" if m.group(1) == "class" else "public"])
                buf = ""
                i += 1
                continue
            if m2:
                stack.append(["namespace", m2.group(1), "public"])
                buf = ""
                i += 1
                continue
            if m3 and "(" not in head:
                stack.append(["enum", "", None])
                buf = ""
                i += 1
                continue
            # function body or initializer: skip balanced
            if re.search(r"\)\s*(const)?\s*(override|final|noexcept)?\s*(->[^{]*)?$", head) or re.search(
                r"\)\s*(const)?\s*(override)?\s*:.*$", head
            ):
                stmt(head, True)
            d = 1
            i += 1
            while i < n and d:
                if s[i] == "{":
                    d += 1
                elif s[i] == "}":
                    d -= 1
                i += 1
            # brace-initializer member: continue buffering until ';'
            if not re.search(r"\)", head):
                buf = head + "{}"
                continue
            buf = ""
            continue
        if c == "}":
            if stack:
                stack.pop()
            buf = ""
            i += 1
            # skip trailing ';'
            continue
        if c == ";":
            stmt(buf, False)
            buf = ""
            i += 1
            continue
        if c == ":" and stack and stack[-1][0] in ("class", "struct"):
            m = re.search(
                r"\b(public|private|protected)\s*(slots|Q_SLOTS)?\s*$|\b(signals|Q_SIGNALS)\s*$", buf
            )
            if m and s[i + 1 : i + 2] != ":" and s[i - 1 : i] != ":":
                if m.group(3):
                    stack[-1][2] = "signals"
                elif m.group(2):
                    stack[-1][2] = "slots" if m.group(1) == "public" else "private"
                else:
                    stack[-1][2] = m.group(1)
                buf = ""
                i += 1
                continue
        buf += c
        i += 1
    return out


# C++ header (path under src/, prefix match, longest wins) -> crates that port it.
AREAS = [
    ("Caspar/", ["caspar-amcp"]),
    ("Osc/", ["caspar-osc", "caspar-core"]),
    ("Gpi/", ["caspar-gpi"]),
    ("Repository/", ["caspar-repository"]),
    ("Web/", ["caspar-web"]),
    ("Ndi/", ["caspar-ndi"]),
    ("Core/Commands/", ["caspar-commands", "caspar-playout"]),
    ("Core/Animations/", ["caspar-commands"]),
    ("Core/CloneGroupRegistry", ["caspar-commands"]),
    ("Core/TriggerBankRegistry", ["caspar-commands"]),
    ("Core/Models/", ["caspar-db"]),
    ("Core/DatabaseManager", ["caspar-db"]),
    ("Core/Events/Action/", ["caspar-panel-action"]),
    ("Core/OscSubscription", ["caspar-osc", "caspar-core"]),
    ("Core/", ["caspar-core"]),
    ("Common/Playout", ["caspar-common", "caspar-playout"]),
    ("Common/", ["caspar-common"]),
]
SKIP_FILES = {"Shared.h"}

# Class::member -> (crate, Rust name) where the Rust name is not a respelling of the C++ one.
ALIASES = {
    "AmcpDevice::*": ("caspar-amcp", "AmcpConnection"),
    "AmcpDevice::connectDevice": ("caspar-amcp", "connect"),
    "AmcpDevice::disconnectDevice": ("caspar-amcp", "disconnect"),
    "CasparDevice::*": ("caspar-amcp", "commands"),  # builders in commands, replies in notify::DeviceEvent
    "CasparDevice::resolveIpAddress": ("caspar-amcp", "Resolver"),
    "AsRun::*": ("caspar-common", "as_run_log"),
    "Loudness::*": ("caspar-common", "loudness_meter"),
    "Ograf::*": ("caspar-common", "ograf_manifest"),
    "FindReplaceRules::isWordCharacter": ("caspar-common", "is_word_unit"),
    "WidgetHeaderCSS::*": ("caspar-common", "widget_header_css"),
    "WidgetHeaderCSS::generate": ("caspar-common", "widget_header_css"),
    "LayoutPreset::scopePanel": ("caspar-common", "SCOPE_PANEL"),
    "LayoutPreset::scopeSimple": ("caspar-common", "SCOPE_SIMPLE"),
    "MeterBallistics::clipLevel": ("caspar-common", "clip_db"),
    "Playout::toString": ("caspar-common", "as_str"),
    "Playout::fromString": ("caspar-common", "from_name"),
    "Playout::createConstantList": ("caspar-common", "ENUM_CONSTANTS"),
    "Playout::enumConstants": ("caspar-common", "ENUM_CONSTANTS"),
    "Detail::*": ("caspar-common", "choice"),
    "Detail::choice": ("caspar-common", "choice"),
    "ServerConfigXml::move": ("caspar-common", "move_element"),
    "ServerReleases::parseGitHubReleases": ("caspar-common", "parse_github_releases"),
    "Timecode::fromTime": ("caspar-common", "from_seconds"),  # and from_time_of_day for the QTime overload
    "CloneGroupRegistry::registerCommand": ("caspar-commands", "register"),
    "CloneGroupRegistry::unregisterCommand": ("caspar-commands", "unregister"),
    "AbstractCommand::*": ("caspar-commands", "CommandBase"),
    "AbstractPlayoutCommand::executeCommand": ("caspar-playout", "execute"),
    "TriggerBankRegistry::bankTriggered": ("caspar-commands", "Triggered"),
    "DatabaseManager::*": ("caspar-db", "Database"),
    "AddRudnownItemEvent::*": ("caspar-core", "AddRundownItemEvent"),
    "AddRudnownItemEvent::getLibraryModel": ("caspar-core", "model"),
    "LibraryItemSelectedEvent::getLibraryModel": ("caspar-core", "model"),
    "RundownItemSelectedEvent::getLibraryModel": ("caspar-core", "model"),
    "CurrentItemChangedEvent::getCurrentItem": ("caspar-core", "current"),
    "CurrentItemChangedEvent::getPreviousItem": ("caspar-core", "previous"),
    "gpio_device::*": ("caspar-gpi", "SerialPortDevice"),
    "gpio_device::get_num_gpi_ports": ("caspar-gpi", "request_count"),
    "gpio_device::get_num_gpo_ports": ("caspar-gpi", "request_count"),
    "serial_port_device::get_num_gpi_ports": ("caspar-gpi", "request_count"),
    "serial_port_device::get_num_gpo_ports": ("caspar-gpi", "request_count"),
    "NdiManager::sourcesChanged": ("caspar-ndi", "subscribe"),
    "NdiReceiver::videoFrameReceived": ("caspar-ndi", "VideoFrame"),
    "NdiReceiver::loudnessMeasured": ("caspar-ndi", "Loudness"),
    "OscControlListener::messageReceived": ("caspar-osc", "OscEvent"),
    "OscMonitorListener::messageReceived": ("caspar-osc", "OscEvent"),
    "OscWebSocketListener::messageReceived": ("caspar-osc", "OscEvent"),
    "RepositoryChangeModel::*": ("caspar-repository", "RepositoryChange"),
    "RrupDevice::*": ("caspar-repository", "RepositoryDevice"),
    "HttpResponseLog::responseReceived": ("caspar-web", "subscribe"),
}

# Members that have a Rust counterpart but are not yet reachable in the running client. Too large to
# fix inside the audit; each is a work item for the main thread.
FOLLOW_UPS = [
    (
        "CloneGroupRegistry::registerCommand, CloneGroupRegistry::syncFromSource",
        "caspar_commands::clone_group::CloneGroupRegistry is ported and tested, but no rundown or shell "
        "code holds one. In the original, AbstractCommand::setCloneGroupId registers every command with "
        "a clone group id, and RundownWidgetHelper.h:571 calls syncFromSource when an item's properties "
        "change, so editing one clone updates its siblings. The Rust client copies clone group ids on "
        "paste (caspar-rundown clipboard.rs) but never syncs them. Owner: the rundown host "
        "(caspar-ui rundown_host / CoreRundownVm) or caspar-rundown.",
    ),
]

RUST_KEYWORDS = {
    "loop": "looping",
    "type": "kind",
    "move": "moved",
    "match": "matches",
    "ref": "reference",
    "self": "this",
    "box": "boxed",
    "use": "usage",
    "fn": "func",
    "mod": "module",
    "impl": "implementation",
    "where": "location",
    "in": "input",
    "as": "as_",
    "async": "asynchronous",
    "await": "wait",
    "dyn": "dynamic",
    "final": "last",
    "override": "overridden",
    "priv": "private",
    "static": "fixed",
    "struct": "structure",
    "trait": "traits",
    "unsafe": "not_safe",
    "yield": "give",
    "crate": "package",
}


def snake(name):
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", s)
    return s.lower()


def candidates(cls, name, kind):
    out = {snake(name), name}
    for p in ("get", "is", "has", "set"):
        m = re.match(p + r"([A-Z].*)$", name)
        if m:
            rests = [snake(m.group(1))]
            if rests[0] in RUST_KEYWORDS:
                rests.append(RUST_KEYWORDS[rests[0]])
            for rest in rests:
                out.add(p + "_" + rest)
                # a setter needs set_x or a public field; a getter may be plain x
                out.add("pub:" + rest if p == "set" else rest)
    if snake(name) in RUST_KEYWORDS:
        out.add(RUST_KEYWORDS[snake(name)])
    if kind == "signal":
        out.add(name[0].upper() + name[1:])  # enum variant
        out.add('"%s"' % name)  # queued by name
        m = re.match(r"(\w+)Changed$", name)
        if m:
            out.add(snake(m.group(1)) + "_changed")
    m = re.match(r"fire(\w+?)(Event)?$", name)
    if m:  # EventManager::fire(Event::X(XEvent)) or a bare Event::X
        out.update({m.group(1), m.group(1) + "Event", '"%s"' % (m.group(1)[0].lower() + m.group(1)[1:])})
    m = re.match(r"cached([A-Z]\w*)$", name)
    if m:  # ColorCache / ChannelColor statics became fields or plain getters
        out.add(snake(m.group(1)))
    for c in list(out):  # list getters: getTween -> get_tweens
        if c.startswith("get_"):
            out.update({c + "s", c[:-1] + "ies" if c.endswith("y") else c + "es"})
    out.add(re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name).lower())  # isValidIPv4 -> is_valid_ipv4
    return out


def strip_rust(src):
    """Drops comments; string literals stay (raw strings too), so `"/*"` in a string is not a comment."""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
        elif src.startswith("/*", i):
            depth, i = 1, i + 2
            while i < n and depth:
                if src.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif src.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
        elif (
            c == "r"
            and re.match(r'r#*"', src[i : i + 8])
            and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_"))
        ):
            m = re.match(r'r(#*)"', src[i:])
            end = src.find('"' + m.group(1), i + len(m.group(0)))
            end = n if end < 0 else end + 1 + len(m.group(1))
            out.append(
                '"' + re.sub(r"[^\w]", " ", src[i + len(m.group(0)) : end - 1 - len(m.group(1))]) + '"'
            )
            i = end
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            out.append(src[i : j + 1])
            i = j + 1
        elif c == "'" and re.match(r"'(\\.[^']*|[^\\'])'", src[i : i + 12]):
            m = re.match(r"'(\\.[^']*|[^\\'])'", src[i : i + 12])
            out.append("' '")
            i += len(m.group(0))
        else:
            out.append(c)
            i += 1
    return "".join(out)


class RustIndex:
    def __init__(self, crate):
        self.defs = set()
        self.strings = set()
        self.pub_fields = set()
        base = os.path.join(ROOT, "crates", crate, "src")
        for dirpath, _, files in os.walk(base):
            for f in files:
                if not f.endswith(".rs"):
                    continue
                raw = open(os.path.join(dirpath, f), encoding="utf-8").read()
                code = strip_rust(raw)
                self.strings.update('"%s"' % s for s in re.findall(r'"(\w+)"', code))
                code = re.sub(r'"(?:\\.|[^"\\])*"', '""', code, flags=re.S).replace("r#", "")
                self.defs.update(re.findall(r"\bfn\s+(\w+)", code))
                self.defs.update(
                    re.findall(
                        r"\b(?:struct|enum|trait|type|const|static|mod|union|macro_rules!)\s+(\w+)", code
                    )
                )
                # fields and variants: an identifier at the start of a line followed by : ( { or ,
                self.defs.update(
                    re.findall(
                        r"^\s*(?:pub(?:\([^)]*\))?\s+)?([A-Za-z_]\w*)\s*(?::[^:]|\(|\{|,|$)", code, flags=re.M
                    )
                )
                # identifiers handed to declaring macros, e.g. event!(Name, ...)
                self.defs.update(re.findall(r"^\s*([A-Z]\w*)\s*(?:\{|\(|,|;|=>)", code, flags=re.M))
                # names handed to function-defining macros, e.g. single_value!(set_volume, set_volume_tween, ..)
                for args in re.findall(r"\b\w+!\s*\(([^()]*)\)", code):
                    self.defs.update(re.findall(r"\b([a-z_]\w*)\b", args))
                self.pub_fields.update(
                    re.findall(r"^\s*pub(?:\([^)]*\))?\s+([a-z_]\w*)\s*:[^:]", code, flags=re.M)
                )
                self.pub_fields.update(re.findall(r"[A-Z]\w*\s*\{\s*(?:pub\s+)?([a-z_]\w*)\s*:[^:]", code))
                # one-line field lists, e.g. value_events! { SaveMenuEvent { enabled: bool } }
                self.defs.update(re.findall(r"[A-Z]\w*\s*\{\s*(?:pub\s+)?([a-z_]\w*)\s*:[^:]", code))

    def has(self, ident):
        if ident.startswith("pub:"):
            return ident[4:] in self.pub_fields
        return ident in (self.strings if ident.startswith('"') else self.defs)


def parity_reasons(crate):
    """Class::member names a crate's DIFFERENCES.md explains under a 'Method parity' heading."""
    path = os.path.join(ROOT, "crates", crate, "DIFFERENCES.md")
    if not os.path.exists(path):
        return {}
    reasons = {}
    on = False
    for line in open(path, encoding="utf-8"):
        if line.startswith("#"):
            on = "method parity" in line.lower()
            continue
        if on:
            for name in re.findall(r"`(\w+::(?:\w+|\*))`", line):
                reasons[name] = line.strip()
    return reasons


def area_of(rel):
    best = None
    for prefix, crates in AREAS:
        if rel.startswith(prefix) and (best is None or len(prefix) > len(best[0])):
            best = (prefix, crates)
    return best


def commit_of(path):
    try:
        import subprocess

        return subprocess.run(
            ["git", "-C", path, "rev-parse", "--short=8", "HEAD"], capture_output=True, text=True, check=True
        ).stdout.strip()
    except Exception:
        return "unknown"


def main(argv):
    check = "--check" in argv
    args = [a for a in argv[1:] if not a.startswith("--")]
    if not args:
        sys.exit(__doc__)
    src = os.path.join(args[0], "src")
    indexes = {}
    reasons = {}
    rows = []  # (rel, area crates, scope, name, kind, status, where)
    headers = []
    for top in ("Caspar", "Osc", "Gpi", "Repository", "Web", "Ndi", "Core", "Common"):
        for dirpath, _, files in os.walk(os.path.join(src, top)):
            for f in files:
                if f.endswith(".h") and f not in SKIP_FILES:
                    headers.append(os.path.relpath(os.path.join(dirpath, f), src).replace(os.sep, "/"))
    for rel in sorted(headers):
        prefix, crates = area_of(rel)
        for c in crates:
            if c not in indexes:
                indexes[c] = RustIndex(c)
                reasons.update({k: (c, v) for k, v in parity_reasons(c).items()})
        members = list(dict.fromkeys(parse(os.path.join(src, rel))))
        classes = list(dict.fromkeys(m[0] for m in members))
        stem = os.path.basename(rel)[:-2]
        if not members:
            classes = [stem]
        entries = [(cls, None, "class") for cls in classes if cls] + [(s, n, k) for s, n, k in members]
        for scope, name, kind in entries:
            cls = scope.split("::")[-1] if scope else stem
            key = "%s::%s" % (cls, name if name else "*")
            status = where = None
            if key in ALIASES:
                crate, ident = ALIASES[key]
                if crate in indexes or os.path.isdir(os.path.join(ROOT, "crates", crate)):
                    idx = indexes.setdefault(crate, RustIndex(crate))
                    if idx.has(ident):
                        status, where = "alias", "%s `%s`" % (crate, ident)
                if status is None:
                    status, where = "gap", "alias `%s` not found in %s" % (ident, crate)
            elif key in reasons or "%s::*" % cls in reasons:
                crate, _ = reasons.get(key) or reasons["%s::*" % cls]
                status, where = "reason", "%s/DIFFERENCES.md" % crate
            else:
                cands = (
                    {cls, snake(cls), re.sub(r"(?:^|_)([a-z])", lambda m: m.group(1).upper(), cls)}
                    if name is None
                    else candidates(cls, name, kind)
                )
                for c in crates:
                    hit = sorted(
                        (x for x in cands if indexes[c].has(x)), key=lambda x: (x != snake(name or cls), x)
                    )
                    if hit:
                        status, where = "ported", "%s `%s`" % (c, hit[0])
                        break
                if status is None:
                    status, where = "gap", ", ".join(crates)
            rows.append((rel, crates, cls, name or "(class)", kind, status, where))

    gaps = [r for r in rows if r[5] == "gap"]
    if check:
        for r in gaps:
            print("%s  %s::%s (%s)  %s" % (r[0], r[2], r[3], r[4], r[6]))
        print("%d members, %d gaps" % (len(rows), len(gaps)), file=sys.stderr)
        return 1 if gaps else 0

    out = []
    w = out.append
    w("# Method-level parity: protocols, core and common rules")
    w("")
    w("Generated by `python3 tools/method-parity-audit.py <casparcg-client>`; do not edit by hand.")
    w("Original: inkvolcano/casparcg-client at `%s`." % commit_of(args[0]))
    w("Every public method, slot and signal (and every class) declared in the headers of src/Caspar,")
    w("src/Osc, src/Gpi, src/Repository, src/Web, src/Ndi, src/Core and src/Common, and where the Rust")
    w("port has it. *ported* = same name in Rust spelling in the crate; *alias* = renamed (ALIASES in the")
    w('script); *reason* = no counterpart, explained in the crate\'s DIFFERENCES.md under "Method parity".')
    w("The check is by name: it proves a counterpart exists, not that it behaves the same (the oracles and")
    w("ported tests do that) or that the client calls it (see *Follow-ups*).")
    w("")
    by_area = defaultdict(lambda: defaultdict(int))
    for r in rows:
        top = (
            "/".join(r[0].split("/")[:2])
            if r[0].startswith("Core/") and r[0].count("/") > 1
            else r[0].split("/")[0]
        )
        by_area[top][r[5]] += 1
    w("| Area | Members | Ported | Alias | Reason | Gap |")
    w("|---|---:|---:|---:|---:|---:|")
    tot = defaultdict(int)
    for a in sorted(by_area):
        d = by_area[a]
        n = sum(d.values())
        for k, v in d.items():
            tot[k] += v
        w("| %s | %d | %d | %d | %d | %d |" % (a, n, d["ported"], d["alias"], d["reason"], d["gap"]))
    w(
        "| **All** | %d | %d | %d | %d | %d |"
        % (sum(tot.values()), tot["ported"], tot["alias"], tot["reason"], tot["gap"])
    )
    w("")
    w("## Gaps")
    w("")
    if gaps:
        for r in gaps:
            w("- `%s` `%s::%s` (%s): looked in %s" % (r[0], r[2], r[3], r[4], r[6]))
    else:
        w("None.")
    w("")
    w("## Follow-ups")
    w("")
    w("Ported, but not reachable in the running client yet:")
    w("")
    for members, text in FOLLOW_UPS:
        w("- `%s`: %s" % (members.replace(", ", "`, `"), text))
    w("")
    w("## Every member")
    w("")
    by_header = defaultdict(list)
    for r in rows:
        by_header[r[0]].append(r)
    for rel in sorted(by_header):
        w("### %s" % rel)
        w("")
        same = [r for r in by_header[rel] if r[5] == "ported"]
        other = [r for r in by_header[rel] if r[5] != "ported"]
        if same:
            crates = sorted({r[6].split(" ")[0] for r in same})
            w(
                "Same name in %s: %s."
                % (
                    ", ".join(crates),
                    ", ".join(
                        "`%s`" % (r[2] if r[3] == "(class)" else "%s::%s" % (r[2], r[3])) for r in same
                    ),
                )
            )
            w("")
        if other:
            w("| Member | Kind | Status | Rust |")
            w("|---|---|---|---|")
            for r in other:
                w("| `%s::%s` | %s | %s | %s |" % (r[2], r[3], r[4], r[5], r[6]))
            w("")
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
