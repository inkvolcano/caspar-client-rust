#!/usr/bin/env python3
"""Compare every user-visible string of the C++ client with the string literals of the Rust port.

    python3 tools/strings-audit.py <casparcg-client checkout> [<rust checkout> ...] > docs/strings.md

The first Rust checkout is this repository (default: the directory above tools/). Further checkouts
(worktrees of open pull requests) are scanned too, so a string a pending PR adds counts as ported.

What counts as user-visible in the C++:
  * .ui files: text, title, toolTip, windowTitle, placeholderText, statusTip, whatsThis, suffix,
    prefix, specialValueText and tab titles, combo/list items and table/tree header labels;
  * .cpp/.h/.mm: every string literal inside tr(), the QMessageBox/QInputDialog/QFileDialog statics,
    the text setters (setText, setToolTip, setWindowTitle, ...), addAction/addMenu/addItem/addTab/
    addButton/showMessage, and the constructors of QLabel, QPushButton, QCheckBox, QGroupBox,
    QRadioButton, QToolButton, QMenu, QAction and the item-view item classes.
Strings without a letter, resource paths and object names are skipped. The client does not use Qt
Linguist (no .ts files), so there are no translations to carry over: the English text is the text.

Matching, best first (the first that succeeds is reported):
  exact      the Rust source has the same literal;
  mnemonic   equal once Qt's '&' mnemonics are removed ("&Open" is shown as "Open");
  format     equal once %1..%n and Rust {..} placeholders are treated alike;
  case       equal ignoring case and runs of whitespace (reported: the wording differs);
  fragments  every fixed piece of a %-template (4+ chars) is in some Rust literal of the crate;
  similar    a Rust literal of the owning crate is at least 85% similar (reported with both texts);
  missing    none of the above.
Matches are looked for in the owning crate first (the crate of the work item that ports the C++
file, see tools/coverage-audit.py), then anywhere in the workspace ("found in" names the crate).
"""

import difflib
import importlib.util
import os
import re
import sys
from collections import defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))

# Work item (as classified by coverage-audit.py) -> the crates that port it.
ITEM_CRATES = {
    "amcp": ["caspar-amcp"],
    "common0": ["caspar-common"], 1: ["caspar-common"], 2: ["caspar-common"], 3: ["caspar-common"],
    4: ["caspar-osc"], 5: ["caspar-gpi"], 6: ["caspar-web", "caspar-repository"], 7: ["caspar-db"],
    8: ["caspar-commands"], 9: ["caspar-ndi"], 10: ["caspar-rundown"], 11: ["caspar-ui", "caspar-client"],
    12: ["caspar-core"], 13: ["caspar-playout"], 14: ["caspar-playout"], 15: ["caspar-panel-inspector"],
    16: ["caspar-panel-library"], 17: ["caspar-panel-rundown"], 18: ["caspar-panel-status"],
    19: ["caspar-panel-settings", "caspar-settings"], 20: ["caspar-preview"], 21: ["caspar-sheets"],
    22: ["caspar-ops"], 23: ["caspar-updater"], 24: ["caspar-push"],
}
# Files coverage-audit.py leaves unowned, with the backlog item that now owns them.
EXTRA_OWNERS = {
    "src/Widgets/Rundown/OpenRundownFromUrlDialog": (58, ["caspar-ui", "caspar-panel-rundown"]),
    "src/Widgets/Action/ActionWidget": (59, ["caspar-panel-action"]),
    "src/Widgets/Rundown/RundownWidgetHelper": (17, ["caspar-panel-rundown", "caspar-common"]),
    "src/Widgets/Rundown/RundownItemFactory": (57, ["caspar-commands"]),
}
# Rows of the report checked by hand (2026-12-10, item 55), and what was found. Keep this list short:
# remove an entry once the owning crate is fixed and the row reads "exact".
FINDINGS = [
    ("caspar-push", "src/Push/PushWindow.cpp:273",
     "TARGETS_TOOLTIP in main.rs uses `\\` line continuations, which strip the next line's leading spaces, so "
     "the aligned address table loses its two-space indent and the continuation line its 32-space indent."),
    ("caspar-panel-status", "src/Widgets/HttpResponsePanelWidget.ui:39",
     "The panel heading reads \"HTTP Log\"; the original (and PanelRegistry, and the Settings check box "
     "\"Show only last response in Http Log\") say \"Http Log\"."),
    ("(all crates)", "file dialogs",
     "Only caspar-push opens native file dialogs. The other crates hand file picking to the host, so the "
     "dialog captions and filters (\"Import Preset\", \"Preset (*.xml)\", \"Save Rundown\", \"Rundown (*.xml)\", "
     "\"Install Into\", \"Open casparcg.config\", \"Pictures (%1)\", ...) appear nowhere. The host's file "
     "picker must take the caption and filter from the caller; the rows marked getOpenFileName/"
     "getSaveFileName/getExistingDirectory below are the texts to pass."),
    ("caspar-playout / caspar-panel-rundown", "src/Widgets/Rundown/RundownMovieWidget.cpp:1236",
     "The FROZEN badge and its tooltip, the gateway rows' \"← Return\" button and the shell-command-disabled "
     "tooltip are not drawn by the rundown view yet."),
]
# Texts the original never puts on screen, or that the port draws with widgets rather than as one literal,
# checked by hand (item 72). (C++ file, text prefix) -> why. Reported as "not shown", not "missing".
NOT_SHOWN = {
    ("src/Widgets/ServerStatusPanelWidget.cpp", "Every setting in this server's casparcg.config."):
        "a QAction tooltip in a QMenu; QMenu never shows action tooltips (toolTipsVisible is off), item 402",
    ("src/Widgets/ServerStatusPanelWidget.cpp", "Installing a server build is only done on Windows."):
        "a QAction tooltip in a QMenu; QMenu never shows action tooltips (toolTipsVisible is off), item 402",
    ("src/Widgets/ShotboxPanelWidget.cpp", "%1 on %2"):
        "tooltip on a label that is WA_TransparentForMouseEvents, so Qt never shows it (the row frame's note shows), item 402",
    ("src/Widgets/Inspector/InspectorTemplateWidget.ui", "Flash layer"):
        "hidden in the constructor (labelFlashlayerField->hide())",
    ("src/Push/PushWindow.cpp", "token"):
        "a JSON key (entry.value(\"token\")); the Token cell shows the value, the header is \"Token\"",
    ("src/Widgets/SettingsDialog.ui", "Id"): "column 0 of the device and OSC output trees is hidden",
    ("src/Widgets/SettingsDialog.ui", "Icon"): "header text replaced with \"\" in the constructor",
    ("src/Widgets/ImportDeviceDialog.ui", "Icon"): "header text replaced with \"\" in the constructor",
    ("src/Widgets/SettingsDialog.ui", "* It is recommended"):
        "labelSettingsInformation's text is replaced in the constructor (INFO_LINE in settings_dialog.rs)",
    ("src/Widgets/AboutDialog.ui", "<!DOCTYPE HTML"):
        "Qt rich text; info_dialogs.rs::about_ui draws the same sentences and links as labels",
    ("src/Widgets/StatusBarWidget.cpp", "<span style="):
        "rich-text markup around time and message; status_bar.rs draws them as two labels",
    ("src/Widgets/ReadinessDialog.cpp", "The rundown is gone - open one and check again."):
        "runChecks calls refresh() right after, which replaces it with \"The rundown is gone.\"",
    ("src/Widgets/Rundown/RundownBlendModeWidget.ui", "Blending"):
        "placeholder: the constructor sets labelLabel to the item's label",
    ("src/Widgets/Library/LibraryWidget.ui", "Id"): "the Library trees have headerVisible false",
    ("src/Widgets/Library/LibraryWidget.ui", "DeviceName"): "the Library trees have headerVisible false",
    ("src/Widgets/Library/LibraryWidget.ui", "ThumbnailId"): "the Library trees have headerVisible false",
    ("src/Widgets/Rundown/OpenRundownFromUrlDialog.ui", "Icon"):
        "header text replaced with \"\" in the constructor",
    ("src/Widgets/Rundown/OpenRundownFromUrlDialog.ui", "Url"): "column 3 is hidden in the constructor",
}

SKIP_DIRS = ("src/lib", "src/Tests", "src/CMakeModules")

UI_PROPS = {"text", "title", "toolTip", "windowTitle", "placeholderText", "statusTip", "whatsThis",
            "suffix", "prefix", "specialValueText", "windowIconText", "accessibleName"}

# Calls whose literal arguments are shown to the user. Value: which arguments to read
# ("all", or "first" = the first argument that holds a literal, for calls whose later arguments are data).
CALLS = {name: "all" for name in (
    "tr setText setToolTip setWindowTitle setPlaceholderText setTitle setStatusTip setWhatsThis setSuffix "
    "setPrefix setSpecialValueText setInformativeText setDetailedText setLabelText setButtonText "
    "setTabText setTabToolTip setItemText setHeaderLabels setHorizontalHeaderLabels "
    "setVerticalHeaderLabels setHeaderLabel addAction addMenu addTab insertTab addButton showMessage "
    "setCancelButtonText setOkButtonText setWindowIconText addSection setAccessibleName "
    "information warning critical question about getText getItem getInt getDouble getMultiLineText "
    "getOpenFileName getOpenFileNames getSaveFileName getExistingDirectory "
    "QLabel QPushButton QCheckBox QGroupBox QRadioButton QToolButton QMenu QAction QListWidgetItem "
    "QTableWidgetItem QTreeWidgetItem QMessageBox QProgressDialog").split()}
CALLS.update({"addItem": "first", "insertItem": "first", "addItems": "all"})
# Static calls that are only UI when qualified (warning/information are common names).
QUALIFIED = {"information": "QMessageBox", "warning": "QMessageBox", "critical": "QMessageBox",
             "question": "QMessageBox", "about": "QMessageBox", "getText": "QInputDialog",
             "getItem": "QInputDialog", "getInt": "QInputDialog", "getDouble": "QInputDialog",
             "getMultiLineText": "QInputDialog"}


def load_coverage():
    spec = importlib.util.spec_from_file_location("coverage_audit", os.path.join(HERE, "coverage-audit.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# ---------------------------------------------------------------------------------------------- C++

def c_unescape(body):
    """Decode a C narrow string literal body (the source is UTF-8; \\x escapes are bytes)."""
    out = bytearray()
    i = 0
    simple = {"n": b"\n", "t": b"\t", "r": b"\r", "0": b"\0", "\\": b"\\", '"': b'"', "'": b"'", "?": b"?",
              "a": b"\a", "b": b"\b", "f": b"\f", "v": b"\v"}
    while i < len(body):
        c = body[i]
        if c != "\\":
            out += c.encode("utf-8")
            i += 1
            continue
        n = body[i + 1] if i + 1 < len(body) else ""
        if n == "x":
            m = re.match(r"[0-9a-fA-F]+", body[i + 2:])
            out.append(int(m.group(0), 16) & 0xFF)
            i += 2 + len(m.group(0))
        elif n == "u" or n == "U":
            ln = 4 if n == "u" else 8
            out += chr(int(body[i + 2:i + 2 + ln], 16)).encode("utf-8")
            i += 2 + ln
        elif n in "01234567" and n != "0" or (n == "0" and re.match(r"0[0-7]", body[i + 1:i + 3])):
            m = re.match(r"[0-7]{1,3}", body[i + 1:])
            out.append(int(m.group(0), 8) & 0xFF)
            i += 1 + len(m.group(0))
        else:
            out += simple.get(n, n.encode("utf-8"))
            i += 2
    return out.decode("utf-8", errors="replace")


def cpp_tokens(text):
    """Yield (kind, value, line) with kind in ident, str, punct. Comments and char literals are dropped."""
    i, line, n = 0, 1, len(text)
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
        elif c.isspace():
            i += 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            line += text.count("\n", i, j)
            i = j
        elif c == "#" and (i == 0 or text[i - 1] == "\n" or text[:i].rstrip(" \t").endswith("\n")):
            j = i
            while True:  # preprocessor line, with continuations
                k = text.find("\n", j)
                if k < 0:
                    k = n
                    break
                if text[k - 1] == "\\":
                    j = k + 1
                    continue
                break
            line += text.count("\n", i, k)
            i = k
        elif c == '"' or (c in "uUL" and re.match(r'(u8|u|U|L)?R?"', text[i:i + 4])) or (c == "R" and text.startswith('R"', i)):
            m = re.match(r'(u8|u|U|L)?(R?)"', text[i:])
            if not m or (i > 0 and (text[i - 1].isalnum() or text[i - 1] == "_")):
                # identifier that happens to start with u/U/L/R
                m2 = re.match(r"\w+", text[i:])
                yield ("ident", m2.group(0), line)
                i += len(m2.group(0))
                continue
            start = i + len(m.group(0))
            if m.group(2):
                d = re.match(r'[^(\s]*', text[start:]).group(0)
                end = text.find(")" + d + '"', start)
                body = text[start + len(d) + 1:end]
                yield ("str", body, line)
                line += body.count("\n")
                i = end + len(d) + 2
            else:
                j = start
                while j < n and text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                yield ("str", c_unescape(text[start:j]), line)
                i = j + 1
        elif c == "'":
            j = i + 1
            while j < n and text[j] != "'":
                j += 2 if text[j] == "\\" else 1
            i = j + 1
        elif c.isalpha() or c == "_":
            m = re.match(r"\w+", text[i:])
            yield ("ident", m.group(0), line)
            i += len(m.group(0))
        elif c.isdigit():
            m = re.match(r"[\w.']+", text[i:])
            i += len(m.group(0))
        else:
            if text.startswith("::", i):
                yield ("punct", "::", line)
                i += 2
            else:
                yield ("punct", c, line)
                i += 1


def merge_adjacent(tokens):
    out = []
    for t in tokens:
        if t[0] == "str" and out and out[-1][0] == "str":
            out[-1] = ("str", out[-1][1] + t[1], out[-1][2])
        else:
            out.append(t)
    return out


WRAPPERS = {"QString", "QStringLiteral", "QLatin1String", "QLatin1StringView", "QStringView", "(", ")"}


def arg_strings(arg):
    """User-visible strings of one call argument (a token list). A top-level `a + b + c` that joins
    literals with values becomes one template, the values written %0 ("Saved to " + path -> "Saved to %0")."""
    operands, cur, depth = [], [], 0
    for t in arg:
        if t[1] in ("(", "["):
            depth += 1
        elif t[1] in (")", "]"):
            depth -= 1
        if t[1] == "+" and depth == 0:
            operands.append(cur)
            cur = []
        else:
            cur.append(t)
    operands.append(cur)

    def pure(op):
        core = [t for t in op if t[1] not in WRAPPERS or t[0] == "str"]
        return core[0] if len(core) == 1 and core[0][0] == "str" else None

    found = []
    if len(operands) > 1 and any(pure(op) for op in operands):
        text, line = "", None
        for op in operands:
            lit = pure(op)
            if lit:
                text += lit[1]
                line = line or lit[2]
            else:
                text += "%0"
                found += [t for t in op if t[0] == "str"]
        found.insert(0, ("str", text, line))
        return found
    return [t for t in arg if t[0] == "str"]


DATE_FORMAT = re.compile(r"^[yMdHhmsAaptz:\-./ ,']+$")


def cpp_strings(text):
    """(line, call, string) for each user-visible literal of a C++ file."""
    toks = merge_adjacent(list(cpp_tokens(text)))
    found = []
    for i, (kind, val, line) in enumerate(toks):
        if kind != "ident" or val not in CALLS:
            continue
        q = QUALIFIED.get(val)
        if q and not (i >= 2 and toks[i - 1][1] == "::" and toks[i - 2][1] == q):
            continue
        j = i + 1
        if val.startswith("Q") and j < len(toks) and toks[j][0] == "ident":  # QLabel label("...")
            j += 1
        if j >= len(toks) or toks[j][1] not in "({":
            continue
        # Split the arguments at top-level commas; skip braces inside (lambda bodies have calls of their own).
        stack, k, args, cur = [], j, [], []
        while k < len(toks):
            t = toks[k]
            if t[1] in ("(", "{", "["):
                stack.append(t[1])
                if len(stack) == 1:
                    k += 1
                    continue
            elif t[1] in (")", "}", "]"):
                stack.pop()
                if not stack:
                    break
            elif t[1] == "," and len(stack) == 1:
                args.append(cur)
                cur = []
                k += 1
                continue
            if "{" not in stack[1:]:
                cur.append(t)
            k += 1
        args.append(cur)
        per_arg = [arg_strings(a) for a in args]
        if CALLS[val] == "first":
            per_arg = [next((a for a in per_arg if a), [])]
        for a in per_arg:
            for t in a:
                if not DATE_FORMAT.match(t[1]):
                    found.append((t[2], val, t[1]))
    return found


def xml_unescape(s):
    s = re.sub(r"&#x([0-9a-fA-F]+);", lambda m: chr(int(m.group(1), 16)), s)
    s = re.sub(r"&#([0-9]+);", lambda m: chr(int(m.group(1))), s)
    for a, b in (("&lt;", "<"), ("&gt;", ">"), ("&quot;", '"'), ("&apos;", "'"), ("&amp;", "&")):
        s = s.replace(a, b)
    return s


def ui_strings(text):
    """(line, property, string) for the user-visible properties of a Qt Designer file."""
    found = []
    for m in re.finditer(r'<(property|attribute) name="(\w+)"[^>]*>\s*<string((?:\s[^>]*?)?)(?:/>|>(.*?)</string>)',
                         text, re.S):
        tag, prop, attrs, body = m.groups()
        body = body or ""
        if prop not in UI_PROPS:
            continue
        if 'notr="true"' in attrs and prop not in ("text", "title", "toolTip", "windowTitle", "placeholderText"):
            continue
        line = text.count("\n", 0, m.start()) + 1
        found.append((line, prop, xml_unescape(body)))
    return found


# --------------------------------------------------------------------------------------------- Rust

def rust_unescape(body):
    out, i = [], 0
    while i < len(body):
        c = body[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        n = body[i + 1]
        if n == "\n":  # line continuation: skip the newline and the next line's leading whitespace
            i += 2
            while i < len(body) and body[i] in " \t\n\r":
                i += 1
        elif n == "u":
            j = body.index("}", i)
            out.append(chr(int(body[i + 3:j], 16)))
            i = j + 1
        elif n == "x":
            out.append(chr(int(body[i + 2:i + 4], 16)))
            i += 4
        else:
            out.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(n, n))
            i += 2
    return "".join(out)


def rust_literals(text):
    """(line, string) for every string literal of a Rust file. Comments, byte strings and `#[cfg(test)]`
    modules are skipped: ported tests quote the original's text, which must not count as the UI using it."""
    i, line, n, found = 0, 1, len(text), []
    depth, pending_test, test_depth = 0, False, None

    class Out:
        @staticmethod
        def append(x):
            if test_depth is None:
                found.append(x)

    out = Out
    while i < n:
        c = text[i]
        if c == "{":
            if pending_test == "mod" and test_depth is None:
                test_depth = depth
            pending_test = False if pending_test == "mod" else pending_test
            depth += 1
            i += 1
        elif c == "}":
            depth -= 1
            if test_depth is not None and depth == test_depth:
                test_depth = None
            i += 1
        elif c == ";" and pending_test == "mod":
            pending_test = False
            i += 1
        elif text.startswith("#[cfg(test)]", i):
            pending_test = True
            i += len("#[cfg(test)]")
        elif c == "\n":
            line += 1
            i += 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            line += text.count("\n", i, j)
            i = j
        elif (c in "rb" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_"))
              and re.match(r'(br|b|r|c|cr)#*"', text[i:i + 70])):
            m = re.match(r'(br|b|r|c|cr)(#*)"', text[i:])
            prefix, hashes = m.group(1), m.group(2)
            start = i + len(m.group(0))
            if "r" in prefix:
                end = text.find('"' + hashes, start)
                body = text[start:end]
                i = end + 1 + len(hashes)
            else:
                j = start
                while text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                body = rust_unescape(text[start:j])
                i = j + 1
            if "b" not in prefix:
                out.append((line, body))
            line += text.count("\n", start, i)
        elif c == '"':
            j = i + 1
            while text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append((line, rust_unescape(text[i + 1:j])))
            line += text.count("\n", i, j)
            i = j + 1
        elif c == "'":
            # char literal or lifetime
            if text.startswith("\\", i + 1):
                j = text.find("'", i + 3)
                i = j + 1
            elif i + 2 < n and text[i + 2] == "'":
                i += 3
            elif i + 1 < n and ord(text[i + 1]) > 127:  # 'é'
                j = text.find("'", i + 1)
                i = j + 1 if 0 < j - i <= 3 else i + 1
            else:
                i += 1
        elif c.isalnum() or c == "_":
            m = re.match(r"\w+", text[i:])
            if pending_test is True:
                pending_test = "mod" if m.group(0) == "mod" else (True if m.group(0) == "pub" else False)
            i += len(m.group(0))
        else:
            i += 1
    return found


# ------------------------------------------------------------------------------------------ matching

def strip_mnemonic(s):
    return re.sub(r"&(.)", lambda m: m.group(1), s)


def skeleton(s, rust=False):
    if rust:
        s = re.sub(r"\{\{|\}\}|\{[^{}]*\}", lambda m: {"{{": "{", "}}": "}"}.get(m.group(0), "\x00"), s)
    else:
        s = re.sub(r"%L?[0-9]{1,2}", "\x00", s)
    return s


def loose(s):
    return re.sub(r"\s+", " ", s).strip().lower()


class Index:
    """All literals of one crate (or of the whole workspace), indexed for each match level."""

    def __init__(self):
        self.exact = {}
        self.mnem = {}
        self.fmt = {}
        self.case = {}
        self.case_text = {}
        self.items = []

    def add(self, s, where):
        self.exact.setdefault(s, where)
        self.mnem.setdefault(strip_mnemonic(s), where)
        sk = skeleton(s, rust=True)
        self.fmt.setdefault(sk, where)
        self.fmt.setdefault(strip_mnemonic(sk), where)
        self.case.setdefault(loose(sk.replace("\x00", "{}")), where)
        self.case_text.setdefault(loose(sk.replace("\x00", "{}")), s)
        self.items.append((s, where))


def find(text, idx, loose_ok=True):
    if text in idx.exact:
        return "exact", idx.exact[text], None
    plain = strip_mnemonic(text)
    if plain in idx.mnem or plain in idx.exact:
        return "mnemonic", idx.mnem.get(plain) or idx.exact[plain], None
    sk = skeleton(text)
    if sk in idx.fmt or strip_mnemonic(sk) in idx.fmt:
        return "format", idx.fmt.get(sk) or idx.fmt[strip_mnemonic(sk)], None
    k = loose(strip_mnemonic(sk).replace("\x00", "{}"))
    if loose_ok and k in idx.case and not re.fullmatch(r"[a-z_]+", idx.case_text[k]):  # not a lowercase key
        return "case", idx.case[k], None
    return None


def find_fragments(text, idx):
    pieces = [p.strip() for p in skeleton(strip_mnemonic(text)).split("\x00")]
    pieces = [p for p in pieces if len(p) >= 4]
    if "\x00" not in skeleton(text) or not pieces:
        return None
    where = None
    for p in pieces:
        hit = next((w for s, w in idx.items if p in s), None)
        if not hit:
            return None
        where = where or hit
    return "fragments", where, None


def find_similar(text, idx, cutoff=0.85):
    target = strip_mnemonic(text)
    best, best_r = None, cutoff
    sm = difflib.SequenceMatcher(autojunk=False)
    sm.set_seq2(target)
    for s, w in idx.items:
        if abs(len(s) - len(target)) > max(4, len(target) * 0.3):
            continue
        if "{" in s and len(s) < 400:
            pattern = "".join(".+?" if p == "\x00" else re.escape(p) for p in re.split("(\x00)", skeleton(s, rust=True)))
            fixed = len(skeleton(s, rust=True).replace("\x00", ""))
            if ("\x00" in skeleton(s, rust=True) and fixed >= max(3, len(target) / 2)
                    and re.fullmatch(pattern, target, re.S)):
                return "format", w, None
        sm.set_seq1(s)
        if sm.real_quick_ratio() < best_r or sm.quick_ratio() < best_r:
            continue
        r = sm.ratio()
        if r >= best_r:
            best, best_r = (s, w), r
    if best:
        return "similar", best[1], best[0]
    return None


# ------------------------------------------------------------------------------------------- report

def md(s, limit=160):
    s = s.replace("\\", "\\\\").replace("|", "\\|").replace("\n", "⏎").replace("\t", "⇥").replace("`", "\\`")
    s = s.replace("<", "&lt;").replace(">", "&gt;").replace("*", "\\*").replace("_", "\\_")
    return s if len(s) <= limit else s[:limit - 1] + "…"


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    client = sys.argv[1]
    rust_roots = sys.argv[2:] or [os.path.dirname(HERE)]
    cov = load_coverage()

    # Rust literals, per crate, from every root (later roots add the crates of open PRs).
    crate_idx = defaultdict(Index)
    all_idx = Index()
    crate_roots = defaultdict(set)
    for ri, root in enumerate(rust_roots):
        for crate in sorted(os.listdir(os.path.join(root, "crates"))):
            src = os.path.join(root, "crates", crate)
            if not os.path.isdir(src):
                continue
            crate_roots[crate].add(ri)
            for dirpath, dirs, names in os.walk(src):
                dirs[:] = [d for d in dirs if d not in ("target", "tests", "benches", "examples")]
                for name in sorted(names):
                    if not name.endswith(".rs"):
                        continue
                    path = os.path.join(dirpath, name)
                    rel = os.path.relpath(path, os.path.join(root, "crates"))
                    with open(path, encoding="utf-8", errors="replace") as fh:
                        for line, s in rust_literals(fh.read()):
                            crate_idx[crate].add(s, (crate, rel, line))
                            all_idx.add(s, (crate, rel, line))

    # C++ strings.
    rows = []  # (cpp file, line, context, text, owner item, owner crates)
    for top in ("src",):
        for dirpath, dirs, names in os.walk(os.path.join(client, top)):
            rel_dir = os.path.relpath(dirpath, client)
            if rel_dir.startswith(SKIP_DIRS):
                dirs[:] = []
                continue
            dirs.sort()
            for name in sorted(names):
                rel = os.path.join(rel_dir, name)
                if not name.endswith((".cpp", ".h", ".mm", ".ui")):
                    continue
                with open(os.path.join(client, rel), encoding="utf-8", errors="replace") as fh:
                    text = fh.read()
                found = ui_strings(text) if name.endswith(".ui") else cpp_strings(text)
                stem = os.path.splitext(rel)[0]
                if stem in EXTRA_OWNERS:
                    item, crates = EXTRA_OWNERS[stem]
                else:
                    item = cov.classify(rel, client)
                    crates = ITEM_CRATES.get(item, [])
                seen = {}
                for line, ctx, s in found:
                    if not re.search(r"[^\W\d_]", s) or s.startswith((":/", "qrc:", '<img src="data:')):
                        continue
                    if ctx == "windowTitle" and s in ("Form", "Dialog", "Widget"):  # Designer default, never shown
                        continue
                    if s in seen:  # one row per text and file; the contexts are joined
                        r = rows[seen[s]]
                        if ctx not in r[2].split(", "):
                            rows[seen[s]] = (r[0], r[1], r[2] + ", " + ctx) + r[3:]
                        continue
                    seen[s] = len(rows)
                    rows.append((rel, line, ctx, s, item, crates))

    results = []
    for rel, line, ctx, s, item, crates in rows:
        ported = [c for c in crates if c in crate_idx]
        res = None
        for c in ported:
            res = find(s, crate_idx[c]) or find_fragments(s, crate_idx[c])
            if res:
                break
        if not res:
            r2 = find(s, all_idx, loose_ok=False)
            if r2:
                res = (r2[0], r2[1], None)
        # A text checked by hand as never shown wins over a near miss: a similar literal elsewhere
        # in the crate (e.g. a property key) is not the text on screen.
        if not res:
            why = next((w for (f, t), w in NOT_SHOWN.items() if f == rel and s.startswith(t)), None)
            if why and ported:
                res = ("not shown", None, why)
        if not res:
            for c in ported:
                res = find_similar(s, crate_idx[c])
                if res:
                    break
        if not res:
            res = ("missing" if ported else "not ported", None, None)
        results.append((rel, line, ctx, s, item, crates, ported) + res)

    out = []
    w = out.append
    w("# User-visible strings")
    w("")
    w("Every user-visible string of the C++ client (Qt Designer `.ui` files, `tr()`, message boxes, file and")
    w("input dialogs, text setters, actions, menus and widget constructors) and whether the Rust crate that")
    w("ports its file uses the same wording. Generated by `tools/strings-audit.py`; see its header for what")
    w("is collected and how strings are matched. The C++ client has no Qt Linguist translations, so the")
    w("English text below is the whole of its localisation.")
    w("")
    w("Re-run after each merge wave:")
    w("")
    w("    python3 tools/strings-audit.py <casparcg-client checkout> . [<worktree of an open PR> ...] > docs/strings.md")
    w("")
    w("Status: **exact**/**mnemonic**/**format** are the same wording (mnemonic: Qt's `&` accelerator removed;")
    w("format: `%1` vs `{}`); **case** differs only in case or spacing; **fragments** is a template whose")
    w("fixed parts all appear; **not shown** is a text the original never puts on screen, or one the port")
    w("draws from widgets rather than one literal (`NOT_SHOWN` in the tool gives the reason, checked by hand);")
    w("**similar** is a near miss (the Rust text is shown and needs checking);")
    w("**missing** means the owning crate exists but has no such text; **not ported** means the owning")
    w("crate does not exist yet.")
    w("")
    w("Rust checkouts scanned: " + ", ".join(f"`{os.path.basename(os.path.abspath(r))}`" for r in rust_roots) + ".")
    w("")
    w(f"Rust sources scanned: {len(rust_roots)} checkout(s), {len(crate_idx)} crates, "
      f"{len(all_idx.items):,} string literals. C++: {len(results):,} user-visible strings.")
    w("")

    w("## Hand-checked findings")
    w("")
    w("Rows read against both sources. The rest of the report is mechanical.")
    w("")
    w("| Crate | C++ | Finding |")
    w("|---|---|---|")
    for crate, where, note in FINDINGS:
        w(f"| {crate} | `{where}` | {note.replace('|', '\\|')} |")
    w("")

    # Summary by crate.
    statuses = ["exact", "mnemonic", "format", "case", "fragments", "not shown", "similar", "missing", "not ported"]
    by_owner = defaultdict(lambda: defaultdict(int))
    for r in results:
        owner = ", ".join(r[5]) or "(unowned)"
        by_owner[owner][r[7]] += 1
    w("## Summary by owning crate")
    w("")
    w("| Owning crate | " + " | ".join(statuses) + " | Total | Same wording |")
    w("|---|" + "---:|" * (len(statuses) + 2))
    tot = defaultdict(int)
    for owner in sorted(by_owner):
        d = by_owner[owner]
        n = sum(d.values())
        same = sum(d[s] for s in statuses[:3] + ["fragments", "not shown"])
        for s in statuses:
            tot[s] += d[s]
        w(f"| {owner} | " + " | ".join(str(d[s] or "") for s in statuses) + f" | {n} | {100 * same // n}% |")
    n = sum(tot.values())
    same = sum(tot[s] for s in statuses[:3] + ["fragments", "not shown"])
    w("| **all** | " + " | ".join(str(tot[s]) for s in statuses) + f" | {n} | {100 * same // n}% |")
    w("")
    w("\"Same wording\" counts exact, mnemonic, format, fragments and not shown. Strings found only in another crate count")
    w("as ported (the column \"Found in\" below names that crate); a host crate often draws text that the")
    w("original keeps in the widget's own file.")
    w("")

    # Gaps to act on: wording differences and missing strings in crates that exist.
    w("## Wording differences (case, similar)")
    w("")
    diffs = [r for r in results if r[7] in ("case", "similar")]
    if not diffs:
        w("None.")
    else:
        w("| Owning crate | C++ | C++ text | Rust | Rust text |")
        w("|---|---|---|---|---|")
        for r in diffs:
            rust_text = r[9] if r[9] is not None else ""
            loc = f"`{r[8][1]}:{r[8][2]}`" if r[8] else ""
            if r[7] == "case":
                rust_text = "(differs in case or spacing only)"
            w(f"| {', '.join(r[5])} | `{r[0]}:{r[1]}` | {md(r[3])} | {loc} | {md(rust_text)} |")
    w("")

    w("## Missing from crates that exist")
    w("")
    w("Grouped by owning crate and C++ file. A crate that ports only the logic of a file (not its widget)")
    w("is expected to miss that file's widget text until the panel or shell crate that draws it lands;")
    w("those rows still show which strings the UI owner must add.")
    w("")
    missing = defaultdict(lambda: defaultdict(list))
    for r in results:
        if r[7] == "missing":
            missing[", ".join(r[5])][r[0]].append(r)
    if not missing:
        w("None.")
    for owner in sorted(missing):
        files = missing[owner]
        cnt = sum(len(v) for v in files.values())
        w(f"<details><summary>{owner}: {cnt} strings in {len(files)} files</summary>")
        w("")
        for f in sorted(files):
            w(f"- `{f}`")
            for r in files[f]:
                w(f"  - {r[1]} ({r[2]}): {md(r[3], 200)}")
        w("")
        w("</details>")
        w("")

    w("## Not ported yet")
    w("")
    w("Strings whose owning crate is not in the scanned checkouts. Counts only; the full list is in the table below.")
    w("")
    np_ = defaultdict(lambda: defaultdict(int))
    for r in results:
        if r[7] == "not ported":
            np_[", ".join(r[5]) or f"item {r[4]}"][r[0]] += 1
    if not np_:
        w("None.")
    for owner in sorted(np_):
        files = np_[owner]
        w(f"- **{owner}**: {sum(files.values())} strings in " + ", ".join(f"`{f}` ({c})" for f, c in sorted(files.items())))
    w("")

    w("## Every string")
    w("")
    by_file = defaultdict(list)
    for r in results:
        by_file[r[0]].append(r)
    for f in sorted(by_file):
        rs = by_file[f]
        ok = sum(1 for r in rs if r[7] in ("exact", "mnemonic", "format", "fragments", "not shown"))
        w(f"<details><summary><code>{f}</code>: {ok}/{len(rs)} same wording ({', '.join(rs[0][5]) or 'unowned'})</summary>")
        w("")
        w("| Line | Where | Text | Status | Found in |")
        w("|---:|---|---|---|---|")
        for r in rs:
            loc = ""
            if r[8]:
                loc = f"`{r[8][1]}:{r[8][2]}`"
            elif r[7] == "not shown":
                loc = md(r[9])
            w(f"| {r[1]} | {r[2]} | {md(r[3])} | {r[7]} | {loc} |")
        w("")
        w("</details>")
        w("")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
