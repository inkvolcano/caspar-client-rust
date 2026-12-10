#!/usr/bin/env python3
"""Record the layout of every Qt Designer .ui file in the C++ client.

Usage: tools/ui-layout-audit.py /path/to/casparcg-client [out-dir]

Writes, under out-dir (default docs/ui-layout):
  ui-layout.json   machine-readable record of every .ui file
  <Form>.md        one page per .ui file: default size, layout tree, tab order,
                   tooltips and visible texts
  README.md        index with one line per file

What is recorded for each widget, layout, spacer and action: class, object
name, grid cell or box position, geometry, minimum/maximum size, size policy,
margins, spacing, stretch, text, title, tooltip, status tip, placeholder,
shortcut, focus policy, enabled, alignment, ranges. Tab order is the explicit
<tabstops> list when the file has one, otherwise Qt's default: the order uic
creates focusable widgets in, which is document order.
"""
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

# Classes that take keyboard focus by default (Qt::StrongFocus / TabFocus /
# WheelFocus). QLabel, QFrame, Line, plain QWidget, QGroupBox, QToolBox pages,
# QLCDNumber, QProgressBar take none unless focusPolicy says otherwise.
FOCUSABLE = {
    "QLineEdit", "QSpinBox", "QDoubleSpinBox", "QComboBox", "QCheckBox",
    "QRadioButton", "QPushButton", "QToolButton", "QSlider", "QDial",
    "QPlainTextEdit", "QTextEdit", "QTextBrowser", "QTreeWidget", "QTreeView",
    "QListWidget", "QListView", "QTableWidget", "QTableView", "QTabWidget",
    "QScrollArea", "QDateTimeEdit", "QTimeEdit", "QDateEdit", "QKeySequenceEdit",
    "QAbstractSpinBox", "QScrollBar",
}
NO_FOCUS = {"Qt::NoFocus"}

TEXT_PROPS = ["windowTitle", "title", "text", "toolTip", "statusTip", "whatsThis",
              "placeholderText", "shortcut", "suffix", "prefix", "specialValueText"]
SIMPLE_PROPS = ["enabled", "checked", "checkable", "readOnly", "focusPolicy",
                "minimum", "maximum", "singleStep", "value", "currentIndex",
                "orientation", "alignment", "frameShape", "frameShadow", "flat",
                "wordWrap", "layoutDirection", "contextMenuPolicy", "selectionMode",
                "dragDropMode", "alternatingRowColors", "rootIsDecorated",
                "headerVisible", "textVisible", "sizeType", "tabPosition",
                "widgetResizable", "decimals", "styleSheet", "scaledContents",
                "visible", "editable", "frame", "maxLength", "echoMode", "toolButtonStyle",
                "autoRaise", "tickPosition", "tickInterval", "font", "buddy"]
LAYOUT_PROPS = ["margin", "leftMargin", "topMargin", "rightMargin", "bottomMargin",
                "spacing", "horizontalSpacing", "verticalSpacing", "sizeConstraint",
                "stretch", "rowStretch", "columnStretch"]


def prop_value(p):
    v = list(p)[0] if len(p) else None
    if v is None:
        return None
    t = v.tag
    if t == "string":
        return v.text or ""
    if t in ("number", "double"):
        return float(v.text) if t == "double" else int(v.text)
    if t in ("bool",):
        return v.text == "true"
    if t in ("enum", "set", "cstring"):
        return v.text
    if t == "rect":
        return {c.tag: int(c.text) for c in v}
    if t == "size":
        return {c.tag: int(c.text) for c in v}
    if t == "sizepolicy":
        d = dict(v.attrib)
        for c in v:
            d[c.tag] = int(c.text)
        return d
    if t == "font":
        return {c.tag: c.text for c in v}
    if t in ("pixmap", "iconset"):
        return (v.text or "").strip() or {c.tag: c.text for c in v}
    if t == "color":
        return {c.tag: int(c.text) for c in v}
    if t == "palette" or t == "brush":
        return "<" + t + ">"
    return ET.tostring(v, encoding="unicode")


def props(el, names=None):
    out = {}
    for p in el.findall("property"):
        n = p.get("name")
        if names is None or n in names:
            out[n] = prop_value(p)
    return out


def node(el):
    """Turn a widget/layout/spacer/item element into a dict tree."""
    tag = el.tag
    if tag == "item":
        pos = {k: int(v) for k, v in el.attrib.items() if k in ("row", "column", "rowspan", "colspan")}
        children = [node(c) for c in el if c.tag in ("widget", "layout", "spacer")]
        child = children[0] if children else {}
        if pos:
            child["cell"] = pos
        return child
    d = {"kind": tag, "class": el.get("class", "Spacer" if tag == "spacer" else ""),
         "name": el.get("name", "")}
    if tag == "layout":
        d.update(props(el, LAYOUT_PROPS))
        for k in ("stretch", "rowstretch", "columnstretch", "rowminimumheight", "columnminimumwidth"):
            if el.get(k):
                d[k] = el.get(k)
    else:
        # Every property, so nothing a later comparison needs is lost.
        d.update(props(el))
        if el.get("native"):
            d["native"] = True
        # QTabWidget/QToolBox pages carry their labels as attributes
        for a in el.findall("attribute"):
            d.setdefault("attributes", {})[a.get("name")] = prop_value(a)
        # QTreeWidget/QComboBox items and columns
        cols = [props(c).get("text") for c in el.findall("column")]
        if cols:
            d["columns"] = cols
        items = [props(c).get("text") for c in el.findall("item") if c.find("widget") is None and c.find("layout") is None]
        if items and d["class"] in ("QComboBox", "QListWidget", "QTreeWidget"):
            d["items"] = items
    kids = []
    for c in el:
        if c.tag in ("widget", "layout", "spacer"):
            kids.append(node(c))
        elif c.tag == "item":
            if c.find("widget") is not None or c.find("layout") is not None or c.find("spacer") is not None:
                kids.append(node(c))
        elif c.tag in ("addaction", "action"):
            if c.tag == "action":
                a = {"kind": "action", "class": "QAction", "name": c.get("name")}
                a.update(props(c, TEXT_PROPS + ["checkable", "checked", "enabled", "visible"]))
                kids.append(a)
            else:
                kids.append({"kind": "addaction", "class": "", "name": c.get("name")})
    if kids:
        d["children"] = kids
    return d


def walk(d):
    yield d
    for c in d.get("children", []):
        yield from walk(c)


def focusable(d):
    if d["kind"] != "widget":
        return False
    fp = d.get("focusPolicy")
    if fp in NO_FOCUS:
        return False
    if d.get("enabled") is False:
        return True  # still in the chain, skipped at runtime while disabled
    return d["class"] in FOCUSABLE or (fp is not None)


def parse(path, root_dir):
    tree = ET.parse(path)
    ui = tree.getroot()
    top = ui.find("widget")
    rec = {
        "file": os.path.relpath(path, root_dir),
        "form": (ui.findtext("class") or "").strip(),
        "root": node(top),
    }
    stops = ui.find("tabstops")
    if stops is not None:
        rec["tabOrder"] = [s.text for s in stops.findall("tabstop")]
        rec["tabOrderSource"] = "explicit"
    else:
        rec["tabOrder"] = [w["name"] for w in walk(rec["root"]) if focusable(w) and w is not rec["root"]]
        rec["tabOrderSource"] = "document order"
    cpp, overrides = code_overrides(path)
    if cpp:
        rec["code"] = {"file": cpp, "overrides": [f"{n}: {t}" for n, t in overrides]}
    cw = ui.find("customwidgets")
    if cw is not None:
        rec["customWidgets"] = {c.findtext("class"): c.findtext("extends") for c in cw.findall("customwidget")}
    conns = ui.find("connections")
    if conns is not None and len(conns):
        rec["connections"] = [
            f"{c.findtext('sender')}.{c.findtext('signal')} -> {c.findtext('receiver')}.{c.findtext('slot')}"
            for c in conns.findall("connection")]
    return rec


# Calls in a form's own .cpp that change what the .ui file says: sizes, layout
# spacing and margins, tooltips, tab order, placeholders, layout surgery.
OVERRIDE_RE = re.compile(
    r"\b(setFixed(Size|Width|Height)|setMinimum(Size|Width|Height)|setMaximum(Size|Width|Height)"
    r"|resize|setGeometry|setContentsMargins|setSpacing|setStretch\w*|setSizePolicy|setToolTip"
    r"|setStatusTip|setTabOrder|setPlaceholderText|setClearButtonEnabled|setFocusPolicy"
    r"|setColumnWidth|setColumnHidden|setIndentation|setCornerWidget|addTab|insertTab"
    r"|removeWidget|removeItem|addWidget|insertWidget|addLayout|addStretch|setWindowTitle"
    r")\s*\(")


def code_overrides(ui_path):
    cpp = os.path.splitext(ui_path)[0] + ".cpp"
    if not os.path.exists(cpp):
        return None, []
    out = []
    with open(cpp, encoding="utf-8", errors="replace") as f:
        for no, line in enumerate(f, 1):
            t = line.strip()
            if t.startswith("//"):
                continue
            if OVERRIDE_RE.search(t):
                out.append((no, t if len(t) <= 160 else t[:157] + "..."))
    return os.path.basename(cpp), out


def fmt_size(s):
    return f"{s.get('width')}x{s.get('height')}"


def describe(d):
    bits = []
    if "cell" in d:
        c = d["cell"]
        cell = f"r{c.get('row', 0)}c{c.get('column', 0)}"
        if c.get("rowspan", 1) != 1 or c.get("colspan", 1) != 1:
            cell += f" span {c.get('rowspan', 1)}x{c.get('colspan', 1)}"
        bits.append(cell)
    if "geometry" in d:
        g = d["geometry"]
        bits.append(f"geom {g['x']},{g['y']} {g['width']}x{g['height']}")
    if "minimumSize" in d:
        bits.append("min " + fmt_size(d["minimumSize"]))
    if "maximumSize" in d:
        m = d["maximumSize"]
        if m.get("width") != 16777215 or m.get("height") != 16777215:
            bits.append("max " + fmt_size(m).replace("16777215", "∞"))
    if "sizeHint" in d:
        bits.append("hint " + fmt_size(d["sizeHint"]))
    if "sizePolicy" in d:
        sp = d["sizePolicy"]
        s = f"policy {sp.get('hsizetype')}/{sp.get('vsizetype')}"
        if sp.get("horstretch") or sp.get("verstretch"):
            s += f" stretch {sp.get('horstretch')}/{sp.get('verstretch')}"
        bits.append(s)
    for k in LAYOUT_PROPS:
        if k in d:
            bits.append(f"{k} {d[k]}")
    for k in ("stretch", "rowstretch", "columnstretch", "rowminimumheight", "columnminimumwidth"):
        if k in d and k not in LAYOUT_PROPS:
            bits.append(f"{k} {d[k]}")
    shown = {"kind", "class", "name", "cell", "geometry", "minimumSize", "maximumSize", "sizeHint",
             "sizePolicy", "children", "attributes", "items", "columns", "native", "toolTip",
             "statusTip", "whatsThis"} | set(LAYOUT_PROPS) | {"rowstretch", "columnstretch",
             "rowminimumheight", "columnminimumwidth"}
    for k, v in d.items():
        if k in shown or v is None:
            continue
        if isinstance(v, str):
            v = v.replace("Qt::", "")
            if k in TEXT_PROPS or k == "styleSheet":
                if not v:
                    continue
                v = json.dumps(v if len(v) <= 80 else v[:77] + "...", ensure_ascii=False)
        elif isinstance(v, dict):
            v = json.dumps(v, ensure_ascii=False)
        bits.append(f"{k} {v}")
    if "attributes" in d:
        for k, v in d["attributes"].items():
            if isinstance(v, str):
                if v:
                    bits.append(f'{k} "{v}"')
            elif v is not None:
                bits.append(f"{k} {v}")
    if "items" in d:
        bits.append("items " + json.dumps(d["items"], ensure_ascii=False))
    if "columns" in d:
        bits.append("columns " + json.dumps(d["columns"], ensure_ascii=False))
    return ", ".join(str(b) for b in bits)


def md_tree(d, depth, out):
    label = f"`{d['class']}`" + (f" **{d['name']}**" if d.get("name") else "")
    if d["kind"] == "spacer":
        label = f"spacer **{d['name']}**"
    if d["kind"] == "addaction":
        label = f"action ref **{d['name']}**"
    desc = describe(d)
    out.append("  " * depth + "- " + label + (f": {desc}" if desc else ""))
    for c in d.get("children", []):
        md_tree(c, depth + 1, out)


def md_page(rec):
    r = rec["root"]
    out = [f"# {rec['form']}", "", f"Source: `{rec['file']}`", ""]
    out.append("## Window")
    out.append("")
    out.append(f"- Root class: `{r['class']}`")
    if "geometry" in r:
        out.append(f"- Default size (Designer geometry): {r['geometry']['width']}x{r['geometry']['height']}")
    if "minimumSize" in r:
        out.append(f"- Minimum size: {fmt_size(r['minimumSize'])}")
    if "maximumSize" in r:
        out.append(f"- Maximum size: {fmt_size(r['maximumSize']).replace('16777215', '∞')}")
    if r.get("windowTitle"):
        out.append(f"- Window title: \"{r['windowTitle']}\"")
    out.append("")
    out.append("## Layout tree")
    out.append("")
    md_tree(r, 0, out)
    out.append("")
    out.append(f"## Tab order ({rec['tabOrderSource']})")
    out.append("")
    if rec["tabOrder"]:
        for i, n in enumerate(rec["tabOrder"], 1):
            out.append(f"{i}. `{n}`")
    else:
        out.append("No focusable widgets.")
    out.append("")
    tips = [(w["name"], w["toolTip"]) for w in walk(r) if w.get("toolTip")]
    tips += [(w["name"], w["statusTip"]) for w in walk(r) if w.get("statusTip")]
    out.append("## Tooltips")
    out.append("")
    if tips:
        out.append("| Widget | Tooltip |")
        out.append("|---|---|")
        for n, t in tips:
            cell = t.replace("|", "\\|").replace("\n", "<br>")
            out.append(f"| `{n}` | {cell} |")
    else:
        out.append("None in the .ui file (any tooltips are set in code).")
    out.append("")
    if rec.get("code"):
        out.append(f"## Overrides in code (`{rec['code']['file']}`)")
        out.append("")
        out.append("Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or")
        out.append("move widgets. Where they disagree with the tree above, the code wins at run time.")
        out.append("")
        if rec["code"]["overrides"]:
            out.append("```cpp")
            out.extend(rec["code"]["overrides"])
            out.append("```")
        else:
            out.append("None.")
        out.append("")
    if rec.get("connections"):
        out.append("## Designer connections")
        out.append("")
        for c in rec["connections"]:
            out.append(f"- {c}")
        out.append("")
    return "\n".join(out)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    src = sys.argv[1]
    out_dir = sys.argv[2] if len(sys.argv) > 2 else "docs/ui-layout"
    files = []
    for dp, _, fns in os.walk(os.path.join(src, "src")):
        for fn in fns:
            if fn.endswith(".ui"):
                files.append(os.path.join(dp, fn))
    files.sort(key=lambda p: os.path.relpath(p, src))
    recs = [parse(f, src) for f in files]
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "ui-layout.json"), "w", encoding="utf-8") as f:
        json.dump(recs, f, indent=1, ensure_ascii=False)
        f.write("\n")
    index = ["# .ui layout records", "",
             "Generated by `tools/ui-layout-audit.py` from the C++ client's Qt Designer files.",
             "Do not edit by hand; rerun the tool. Parity findings are in [PARITY.md](PARITY.md).", "",
             "| Form | File | Root | Default size | Min size | Focusable | Tab order | Tooltips | Code overrides |",
             "|---|---|---|---|---|---|---|---|---|"]
    for rec in recs:
        r = rec["root"]
        with open(os.path.join(out_dir, rec["form"] + ".md"), "w", encoding="utf-8") as f:
            f.write(md_page(rec))
        size = fmt_size(r["geometry"]) if "geometry" in r else ""
        mn = fmt_size(r["minimumSize"]) if "minimumSize" in r else ""
        ntips = sum(1 for w in walk(r) if w.get("toolTip"))
        index.append(f"| [{rec['form']}]({rec['form']}.md) | `{rec['file']}` | `{r['class']}` | {size} | {mn} | "
                     f"{len(rec['tabOrder'])} | {rec['tabOrderSource']} | {ntips} | "
                     f"{len(rec.get('code', {}).get('overrides', []))} |")
    with open(os.path.join(out_dir, "README.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(index) + "\n")
    print(f"{len(recs)} .ui files -> {out_dir}")


if __name__ == "__main__":
    main()
