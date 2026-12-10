#!/usr/bin/env python3
"""Method-level parity of the Rundown, Inspector and Library widgets (work item 93).

    python3 tools/method-parity-widgets.py <casparcg-client checkout> > docs/method-parity/widgets.md

Lists every method, slot and signal declared in src/Widgets/{Rundown,Inspector,Library}/*.h,
every context menu action (addAction) and every key the .cpp files handle (Qt::Key_*), and
resolves each one to where the Rust port has it, or to the stated reason it has none. Each
resolution is checked against the Rust sources: a named function must exist, a DIFFERENCES.md
phrase must be there, and an Inspector slot's command setters must be properties the Inspector
crate writes. What no rule resolves, or whose check fails, is listed first as a gap.

The rules are RULES below, first match wins. Exit status 1 if there are gaps, so CI or a
reviewer can run it with `--check`.
"""

import glob
import os
import re
import sys
from collections import OrderedDict, defaultdict

RUST = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
AREAS = ["Rundown", "Inspector", "Library"]


# ---------------------------------------------------------------------------
# C++ inventory
# ---------------------------------------------------------------------------

def strip_comments(src):
    src = re.sub(r"/\*.*?\*/", "", src, flags=re.S)
    return re.sub(r"//[^\n]*", "", src)


def class_bodies(src):
    for m in re.finditer(r"\bclass\s+(?:\w+_EXPORT\s+)?(\w+)\s*(?::[^{;]*)?\{", src):
        i = j = m.end()
        depth = 1
        while depth and j < len(src):
            if src[j] == "{":
                depth += 1
            elif src[j] == "}":
                depth -= 1
            j += 1
        yield m.group(1), src[i:j - 1]


def declarations(body):
    """(section, name) for each function declared at the top level of a class body."""
    flat, depth = [], 0
    for ch in body:
        if ch == "{":
            depth += 1
        if depth == 0:
            flat.append(ch)
        if ch == "}":
            depth -= 1
            if depth == 0:
                flat.append(";")
    sec = "private"
    for chunk in "".join(flat).split(";"):
        s = chunk
        labels = list(re.finditer(
            r"\b(public|protected|private|signals|Q_SIGNALS)\s*(Q_SLOTS|slots)?\s*:(?!:)", s))
        for lb in labels:
            sec = "signal" if lb.group(1) in ("signals", "Q_SIGNALS") else \
                lb.group(1) + (" slot" if lb.group(2) else "")
        if labels:
            s = s[labels[-1].end():]
        s = s.replace("Q_OBJECT", "").strip()
        one = sec
        qs = re.match(r"(Q_SLOT|Q_SIGNAL|Q_INVOKABLE)\s+", s)
        if qs:
            one = {"Q_SLOT": sec.split()[0] + " slot", "Q_SIGNAL": "signal"}.get(qs.group(1), sec)
            s = s[qs.end():]
        if s.startswith(("friend", "using", "typedef", "enum", "struct", "Q_", "static std::function")):
            continue
        fm = re.search(r"(~?\w+)\s*\(", s)
        if fm:
            yield one, fm.group(1)


def inventory(client):
    items = []  # (area, file, class, kind, name)
    for area in AREAS:
        for h in sorted(glob.glob(os.path.join(client, "src/Widgets", area, "*.h"))):
            src = strip_comments(open(h, encoding="utf-8", errors="replace").read())
            seen = set()
            for cls, body in class_bodies(src):
                for sec, name in declarations(body):
                    if name.startswith("~") or (cls, name) in seen:
                        continue
                    seen.add((cls, name))
                    kind = "ctor" if name == cls else sec
                    items.append((area, os.path.basename(h), cls, kind, name))
        for cpp in sorted(glob.glob(os.path.join(client, "src/Widgets", area, "*.cpp"))):
            cls = os.path.basename(cpp)[:-4]
            src = strip_comments(open(cpp, encoding="utf-8", errors="replace").read())
            seen = set()
            for m in re.finditer(r"addAction\(([^;]*?)\)\s*;", src):
                args = m.group(1)
                texts = re.findall(r'"((?:[^"\\]|\\.)*)"', args)
                texts = [t for t in texts if not t.startswith(":/")]
                if not texts or texts[0] in seen:
                    continue
                seen.add(texts[0])
                items.append((area, os.path.basename(cpp), cls, "menu", texts[0]))
            for line in src.split("\n"):
                if "Qt::Key_" not in line or "Key_unknown" in line:
                    continue
                for key in re.findall(r"Qt::Key_(\w+)", line):
                    mods = sorted(set(re.findall(r"Qt::(Control|Shift|Alt|Keypad)Modifier", line)))
                    name = "+".join(mods + [key])
                    if name not in seen:
                        seen.add(name)
                        items.append((area, os.path.basename(cpp), cls, "key", name))
            for m in re.finditer(r'QKeySequence\(\s*(?:"([^"]+)"|QKeySequence::(\w+)|Qt::Key_(\w+))', src):
                name = m.group(1) or m.group(2) or m.group(3)
                if name not in seen:
                    seen.add(name)
                    items.append((area, os.path.basename(cpp), cls, "key", name))
            for m in re.finditer(r"new QShortcut\(\s*(?:QKeySequence::(\w+)|Qt::Key_(\w+))", src):
                name = m.group(1) or m.group(2)
                if name not in seen:
                    seen.add(name)
                    items.append((area, os.path.basename(cpp), cls, "key", name))
    return items


# ---------------------------------------------------------------------------
# Rust side
# ---------------------------------------------------------------------------

_files = {}


def rust_text(pattern):
    """The concatenated text of the Rust files a glob (relative to the repo) names."""
    if pattern not in _files:
        paths = sorted(set(p for one in pattern.split("|")
                           for p in glob.glob(os.path.join(RUST, one), recursive=True)))
        _files[pattern] = "\n".join(open(p, encoding="utf-8").read() for p in paths)
    return _files[pattern]


def snake(name):
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", s)
    return s.lower()


def has(pattern, spec):
    """spec is fn:NAME (a function), sym:NAME (a word), or text:LITERAL."""
    kind, _, what = spec.partition(":")
    text = rust_text(pattern)
    if not text:
        return False
    if kind == "fn":
        return re.search(r"\bfn\s+" + re.escape(what) + r"\b", text) is not None
    if kind == "sym":
        return re.search(r"\b" + re.escape(what) + r"\b", text) is not None
    return what in text


RUNDOWN = "crates/caspar-rundown/src/**/*.rs"
PANEL_RUNDOWN = "crates/caspar-panel-rundown/src/**/*.rs"
INSPECTOR = "crates/caspar-panel-inspector/src/**/*.rs"
LIBRARY = "crates/caspar-panel-library/src/**/*.rs"
PLAYOUT = "crates/caspar-playout/src/**/*.rs"
COMMANDS = "crates/caspar-commands/src/**/*.rs"
COMMON = "crates/caspar-common/src/**/*.rs"
CORE = "crates/caspar-core/src/**/*.rs"
UI = "crates/caspar-ui/src/**/*.rs"
ONAIR = "crates/caspar-onair/src/**/*.rs"
RUNDOWN_IO = "crates/caspar-rundown-io/src/**/*.rs"
TABS = "crates/caspar-rundown-tabs/src/**/*.rs"
OWNED = "|".join([RUNDOWN, PANEL_RUNDOWN, INSPECTOR, LIBRARY])
ALL = "crates/*/src/**/*.rs"


class Rule:
    def __init__(self, cls, name, how, kind=None):
        self.cls = re.compile(cls + r"\Z")
        self.name = re.compile(name + r"\Z")
        self.kind = re.compile(kind + r"\Z") if kind else None
        self.how = how

    def matches(self, cls, kind, name):
        return (self.cls.match(cls) and self.name.match(name)
                and (self.kind is None or self.kind.match(kind)))


# Resolutions. Each returns (status, where) with status one of
#   ported    a Rust counterpart exists and was found
#   host      the panel/logic exists; the shell has to call it (owner named)
#   qt        Qt plumbing with no meaning outside Qt (egui redraws from data)
#   differs   a stated reason in a DIFFERENCES.md, which was found
#   gap       not reachable; listed first in the report

def subst(text, cls, name):
    m = re.match(r"(?:Rundown|Inspector)(\w+?)Widget$", cls)
    t = m.group(1) if m else cls
    return (text.replace("{snake}", snake(name)).replace("{name}", name)
            .replace("{rest}", re.sub(r"^[a-z]+", "", name))
            .replace("{type}", snake(t)))


class Fn:
    """Found in the Rust files: each spec in `specs` must exist."""
    def __init__(self, pattern, *specs, note=""):
        self.pattern, self.specs, self.note = pattern, specs, note

    def __call__(self, cls, kind, name):
        specs = [subst(s, cls, name) for s in self.specs]
        missing = [s for s in specs if not has(self.pattern, s)]
        where = "`" + "`, `".join(s.split(":", 1)[1] for s in specs) + "` in " + \
            self.pattern.replace("/src/**/*.rs", "").replace("crates/", "").replace("|", ", ")
        if self.note:
            where += " - " + self.note
        if missing:
            return "gap", "expected " + where + " (missing: " + ", ".join(missing) + ")"
        return "ported", where


TYPE_FILE = {
    "deck_link_input": "decklink_input",
    "http_get": "http",
    "http_post": "http",
    "auto_play_gateway": "gateway",
    "command_gateway": "gateway",
    "focus_gateway": "gateway",
}


class Playout:
    """An item widget's execute*: the function of that name, or the item's `execute`
    (which takes the PlayoutType), in the item type's caspar-playout module."""
    def __call__(self, cls, kind, name):
        t = subst("{type}", cls, name)
        t = TYPE_FILE.get(t, t)
        pattern = f"crates/caspar-playout/src/*/{t}.rs"
        if not rust_text(pattern):
            return "gap", f"no caspar-playout module `{t}.rs` for `{name}`"
        for fn in (snake(name), "execute"):
            if has(pattern, "fn:" + fn):
                return "ported", f"`{fn}` in caspar-playout {t}.rs"
        if has(pattern, "text:mixer_item!"):
            return "ported", f"`execute` (mixer.rs, `mixer_item!`) for caspar-playout {t}.rs"
        return "gap", f"caspar-playout {t}.rs has neither `{snake(name)}` nor `execute`"


class Host(Fn):
    """The logic is ported and found; the shell does not call it yet."""
    def __call__(self, cls, kind, name):
        status, where = Fn.__call__(self, cls, kind, name)
        return ("host" if status == "ported" else status), where


class Same:
    """A function of the same name, in snake case, in one of the patterns."""
    def __init__(self, *patterns):
        self.patterns = patterns or (OWNED,)

    def __call__(self, cls, kind, name):
        for p in self.patterns:
            if has(p, "fn:" + snake(name)):
                return "ported", "`" + snake(name) + "` in " + \
                    p.replace("/src/**/*.rs", "").replace("crates/", "").replace("|", ", ")
        return None


class Qt:
    def __init__(self, why):
        self.why = why

    def __call__(self, cls, kind, name):
        return "qt", self.why


class Differs:
    def __init__(self, path, phrase, summary):
        self.path, self.phrase, self.summary = path, phrase, summary

    def __call__(self, cls, kind, name):
        try:
            text = " ".join(open(os.path.join(RUST, self.path), encoding="utf-8").read().split())
            ok = " ".join(self.phrase.split()) in text
        except OSError:
            ok = False
        where = self.summary + " (" + self.path.replace("crates/", "") + ")"
        return ("differs", where) if ok else ("gap", "stated reason missing: " + where)


class Pending:
    """Being ported elsewhere: an open pull request (a number) or a running work item."""
    def __init__(self, owner, what):
        self.owner, self.what = owner, what

    def __call__(self, cls, kind, name):
        owner = f"PR #{self.owner}, open" if isinstance(self.owner, int) else self.owner
        return "pending", f"{self.what} ({owner})"


class Gap:
    def __init__(self, why):
        self.why = why

    def __call__(self, cls, kind, name):
        return "gap", self.why


class Props:
    """An Inspector slot: every command setter its body calls must be a property the
    Inspector crate reads or writes (`"name"` appears in its sources)."""
    client = None

    def __call__(self, cls, kind, name):
        body = cpp_body(self.client, cls, name)
        if body is None:
            return None
        props = []
        for s in re.findall(r"\b(?:command|cmd|c)\s*(?:->|\.)\s*set(\w+)\s*\(", body):
            p = s[0].lower() + s[1:]
            if p not in props:
                props.append(p)
        if not props:
            return None
        text = rust_text(INSPECTOR) + rust_text(COMMANDS)
        missing = [p for p in props if '"' + p + '"' not in text]
        where = "properties " + ", ".join("`" + p + "`" for p in props)
        if missing:
            return "gap", where + "; not written by the Inspector: " + ", ".join(missing)
        return "ported", where + " (panel-inspector)"


_bodies = {}


def cpp_body(client, cls, name):
    key = (cls, name)
    if key in _bodies:
        return _bodies[key]
    body = None
    for area in AREAS:
        path = os.path.join(client, "src/Widgets", area, cls + ".cpp")
        if not os.path.exists(path):
            continue
        src = strip_comments(open(path, encoding="utf-8", errors="replace").read())
        parts = []
        for m in re.finditer(r"\b" + cls + r"::" + name + r"\s*\([^)]*\)[^;{]*\{", src):
            i = j = m.end()
            depth = 1
            while depth and j < len(src):
                depth += {"{": 1, "}": -1}.get(src[j], 0)
                j += 1
            parts.append(src[i:j])
        body = "\n".join(parts) if parts else None
    _bodies[key] = body
    return body


# ---------------------------------------------------------------------------
# Rules (first match wins)
# ---------------------------------------------------------------------------

ROW = r"(?!RundownTree|RundownWidget\Z|RundownTimingBar|RundownItemFactory)(Abstract)?Rundown\w*Widget"
TREE = r"RundownTree(Base)?Widget"

RULES = [
    # --- Qt plumbing, any class ---------------------------------------------------------
    Rule(r"\w+", r"blockAllSignals", Qt("blocks Qt signals while a form loads; egui has no signals")),
    Rule(r"\w+", r"(paintEvent|showEvent|hideEvent|resizeEvent|eventFilter|mimeTypes|supportedDropActions|dragLeaveEvent|dragMoveEvent|getInstance)",
         Qt("Qt event/mime plumbing; egui reads input and paints each frame")),
    Rule(r"\w+", r"(mousePressEvent|mouseMoveEvent)",
         Qt("drag start bookkeeping (press position, drag distance); egui's drag sense does it")),
    Rule(r"\w+", r"(setTreeItem|updateVisuals|setupMenus|setupUiMenu|setupTabWidget|setupSearchBar|addEdgeButtons|sectionItem|setDefaultVisibleWidgets|templateSettingsPanel)",
         Qt("widget construction; the egui panel draws the same parts from data")),

    # --- Rundown item widgets (one per item type) --------------------------------------
    Rule(ROW, r"Rundown\w+Widget", Fn(COMMANDS, "fn:create", note="the new row's data (item_factory); panel-rundown rows.rs draws it"), kind="ctor"),
    Rule(ROW, r"clone", Fn(RUNDOWN, "fn:duplicate_selected_items", "fn:to_data", note="rows are copied as ItemData, command and all")),
    Rule(ROW, r"isGroup", Fn(RUNDOWN, "fn:is_group")),
    Rule(ROW, r"isInGroup", Fn(RUNDOWN, "fn:parent", "fn:depth")),
    Rule(ROW, r"setInGroup", Qt("the tree position is the row's parent in caspar-rundown Tree; nothing to store")),
    Rule(ROW, r"getCommand", Fn(RUNDOWN, "fn:command", "fn:command_mut")),
    Rule(ROW, r"getLibraryModel", Fn(RUNDOWN, "sym:device_name", "sym:type_name", note="Item holds the library model's type, label, name and device")),
    Rule(ROW, r"(getColor|setColor)", Fn(COMMANDS, "sym:color", note="ItemData.color, saved with the row; panel-rundown draws RundownItem.color")),
    Rule(ROW, r"readProperties", Fn(COMMANDS, "fn:read_items", "fn:read_properties")),
    Rule(ROW, r"writeProperties", Fn(COMMANDS, "fn:serialise_rundown", "fn:write_properties")),
    Rule(ROW, r"setActive", Fn(PANEL_RUNDOWN, "sym:active", note="RundownItem.active (the rundown's active tab)")),
    Rule(ROW, r"setCompactView", Fn(PANEL_RUNDOWN, "fn:row_height", "sym:compact_view")),
    Rule(ROW, r"setExpanded", Fn(RUNDOWN, "fn:set_expanded")),
    Rule(ROW, r"setUsed", Fn(RUNDOWN, "fn:set_used")),
    Rule(ROW, r"setSelected", Fn(RUNDOWN, "fn:select", "fn:selected")),
    Rule(ROW, r"setRundownDisabled", Fn(RUNDOWN, "fn:effective_disabled")),
    Rule(ROW, r"clearDelayedCommands", Fn(PLAYOUT, "fn:clear_delayed_commands", note="clear_delayed.rs, one per item type; caspar-onair Engine::clear_delayed_commands")),
    Rule(ROW, r"executeCommand", Fn(RUNDOWN, "fn:execute_command", note="dispatch; Effect::Execute is turned into the item's commands by caspar-playout")),
    Rule(ROW, r"executeOscCommand", Fn(RUNDOWN, "fn:item_remote_trigger", note="a group's own /control/<id>/... triggers execute the group's row")),
    Rule(ROW, r"allowGpiChanged", Fn(PANEL_RUNDOWN, "fn:status_icons", "sym:allow_gpi")),
    Rule(ROW, r"remoteTriggerIdChanged", Fn(RUNDOWN, "fn:item_controls", note="caspar-ui RemoteTriggers subscribes to the rows' current addresses")),
    Rule(ROW, r"(autoLoopChanged|autoLoopDelayChanged)", Fn(RUNDOWN, "fn:set_delay_seconds", "fn:restart_countdown", "fn:stop", note="autoloop.rs; the timers run in caspar-onair (PR #91)")),
    Rule(ROW, r"targetChanged", Fn(INSPECTOR, "fn:target_edited", note="the Inspector writes the media name to the command")),
    Rule(ROW, r"setThumbnail", Qt("dead in the original: the thumbnail label is hidden in the constructor and nothing shows it")),
    Rule(r"RundownMovieWidget", r"updateOscWidget", Fn(RUNDOWN, "fn:osc_update", note="item_state.rs: end-of-clip autoplay; the time display is Playback")),
    Rule(r"RundownFileRecorderWidget", r"(updateOscWidget|(frame|fps|path)SubscriptionReceived)", Gap("file recorder rows: the FILERECORDER frame/fps/path OSC is not subscribed in caspar-ui, so the row shows no recording time and no PlaybackProgressEvent reaches the Activity panel")),
    Rule(r"RundownAudioWidget", r"((time|clip|fps|name|paused|loopOsc)SubscriptionReceived|fireProgressEvent|clipTime)", Gap("audio rows: the OSC time/clip/fps/name/paused/loop of the layer is not subscribed in caspar-ui onair_host.rs (only movies are), so no PlaybackProgressEvent (\"AUDIO\") reaches the Activity panel and the live run sheet has no clip time for audio")),
    Rule(r"RundownShellCommandWidget", r"(updateCommandLabel|commandLineChanged)", Fn(PANEL_RUNDOWN, "fn:label_text", "text:SHELLCOMMAND", note="the row shows the command line, with a no-entry sign when shell commands are off")),
    Rule(r"RundownTemplateWidget", r"(dragEnterEvent|dropEvent)", Fn(PANEL_RUNDOWN, "sym:AddTemplateData", note="stored data dropped on the selected template row")),
    Rule(r"RundownMovieWidget", r"(checkFrozen|setFrozen)", Fn(PANEL_RUNDOWN, "sym:frozen", "text:FROZEN", note="the host sets RundownItem.frozen from caspar_common::frozen_rules")),
    Rule(ROW, r"execute\w*", Playout()),
    Rule(ROW, r"(perform\w+|ndiCommand)", Playout()),
    Rule(ROW, r"(labelChanged|targetChanged|deviceChanged|channelChanged|videolayerChanged|delayChanged|durationChanged|outputChanged|notesChanged|gpiOutputPortChanged|commandLineChanged|allowGpiChanged|remoteTriggerIdChanged|autoPlayChanged|autoLoopChanged|autoLoopDelayChanged|transitionDurationChanged|tweenChanged|triggerOnNextChanged|deferChanged|loopChanged|useAutoChanged|loadTween|loadTransition|loadDirection|transitionChanged|directionChanged|urlChanged|rundownItemSelected|updateCommandLabel|updateDurationLabel|setThumbnail|updateOscWidget|checkEmptyUrl|checkEmptyOutput)",
         Qt("the row copies an Inspector edit into its labels; panel-rundown draws RundownItem, which the host fills from the command, every frame")),
    Rule(ROW, r"checkEmptyDevice", Qt("dead in the original: compares the device label with \"Device: \", which it never holds")),
    Rule(ROW, r"(checkGpiConnection|gpiConnectionStateChanged)", Fn(PANEL_RUNDOWN, "fn:status_icons", "sym:gpi_connected")),
    Rule(ROW, r"(checkDeviceConnection|deviceConnectionStateChanged|deviceAdded)", Fn(PANEL_RUNDOWN, "fn:status_icons", "sym:device_connected")),
    Rule(ROW, r"(configureOscSubscriptions|queueOscSubscriptions)", Fn(RUNDOWN, "fn:item_controls", "fn:item_control_addresses", note="the item's /control/<id>/... addresses")),
    Rule(ROW, r"\w+ControlSubscriptionReceived", Fn(RUNDOWN, "fn:item_remote_trigger", "fn:from_address")),
    Rule(ROW, r"preview", Fn(RUNDOWN, "fn:preview_event")),
    Rule(ROW, r"(time|clip|fps|name|paused|loop|loopOsc|frame|path)SubscriptionReceived", Fn(ONAIR, "fn:movie_osc", "sym:MovieOscMessage", note="caspar-ui onair_host.rs subscribes each movie row's layer; Engine::movie_osc")),
    Rule(ROW, r"(requestEndOfClipAutoPlay)", Fn(RUNDOWN, "fn:request_end_of_clip")),
    Rule(ROW, r"(fireProgressEvent|updateProgress)", Fn(ONAIR, "sym:StartProgress", "sym:MovieProgress", note="Output::Progress (stills) and Output::MovieProgress, to the Activity panel")),
    Rule(ROW, r"clipTime", Fn(UI, "sym:ClipTime", note="caspar-ui host/live_run_sheet.rs fills the live run sheet's clip countdown from the movie's OSC")),
    Rule(ROW, r"setTimecode", Fn(COMMANDS, "sym:timecode", note="ItemData.timecode")),
    Rule(ROW, r"(setComputedLength|updateGroupInfo)", Fn(RUNDOWN, "fn:group_info")),
    Rule(ROW, r"fireGroupPlay", Fn(RUNDOWN, "fn:execute_command", note="group play in playout_engine")),
    Rule(ROW, r"shellCommandsAllowed", Fn(PLAYOUT, "text:AllowShellCommands")),
    Rule(ROW, r"rebuildExitButtons", Fn(PANEL_RUNDOWN, "fn:exit_buttons", "sym:SelectGatewayExit", note="one button per exit on an entrance, \u2190 Return on an exit")),
    Rule(ROW, r"gatewayExitsChanged", Fn(PANEL_RUNDOWN, "sym:exits", note="the buttons are drawn from the row's exit list every frame")),
    Rule(ROW, r"requestFocusJumpToEntrance", Fn(PANEL_RUNDOWN, "sym:ReturnToEntrance")),
    Rule(ROW, r"(dragEnterEvent|dropEvent)", Fn(PANEL_RUNDOWN, "sym:ImageFile", note="a picture dropped on a row")),

    # --- RundownTreeBaseWidget (the tree: editing, clipboard, drops, undo) -------------
    Rule(TREE, r"RundownTreeBaseWidget|RundownTreeWidget", Fn(RUNDOWN, "fn:new", "sym:Rundown"), kind="ctor"),
    Rule(TREE, r"(getCompactView|setCompactView|compactView)", Fn(PANEL_RUNDOWN, "sym:compact_view", "sym:CompactView")),
    Rule(TREE, r"(readProperties|writeProperties|serializeTree|serialiseRundown)", Fn(COMMANDS, "fn:serialize_tree", "fn:serialise_rundown", "fn:read_items")),
    Rule(TREE, r"pasteSelectedItems", Fn(RUNDOWN, "fn:paste_clipboard")),
    Rule(TREE, r"pasteXml", Fn(RUNDOWN, "fn:paste", note="rows come in as ItemData read by caspar-commands read_items")),
    Rule(TREE, r"lastParseError", Fn(COMMANDS, "sym:PtreeError", note="read_items returns the parse error")),
    Rule(TREE, r"lastPasteCount", Fn(RUNDOWN, "fn:last_paste_count")),
    Rule(TREE, r"pasteItemPropertiesNoData", Fn(RUNDOWN, "fn:paste_item_properties", note="keep_data = true")),
    Rule(TREE, r"copyItemProperties", Fn(RUNDOWN, "fn:copy_selected_items", note="the copied rows are the properties source")),
    Rule(TREE, r"(applyDisabledVisual|refreshDisabledVisual)", Fn(RUNDOWN, "fn:effective_disabled", note="panel-rundown fades disabled rows")),
    Rule(TREE, r"checkEmptyRundown", Fn(RUNDOWN, "fn:is_empty")),
    Rule(TREE, r"checRepositoryChanges", Fn(RUNDOWN, "fn:has_repository_changes")),
    Rule(TREE, r"(updateGroupWidget|updateAllGroupWidgets)", Fn(RUNDOWN, "fn:group_info", note="computed when the group row is drawn")),
    Rule(TREE, r"(dropMimeData|dropEvent|dragEnterEvent)", Fn(PANEL_RUNDOWN, "sym:Drop", "fn:resolve_drop")),
    Rule(TREE, r"(dropPasteOffset|dropIntoGroup|resolveDropSpot|aimAtDropSpot)", Fn(PANEL_RUNDOWN, "fn:resolve_drop", note="DropRules Place, applied by Rundown::paste")),
    Rule(TREE, r"droppedImagePath", Fn(PANEL_RUNDOWN, "sym:ImageFile", "sym:is_image_file", note="caspar_common::reference_image::is_image_file")),
    Rule(TREE, r"(beginUndoSnapshot|endUndoSnapshot)", Fn(RUNDOWN, "fn:begin_undo", "fn:end_undo")),
    Rule(TREE, r"getItemDepth", Fn(RUNDOWN, "fn:depth")),
    Rule(TREE, r"lastVisibleItem", Fn(PANEL_RUNDOWN, "fn:visible_rows")),
    Rule(TREE, r"(currentItemStoryId|removeRepositoryItem|containsStoryId|addRepositoryItem)", Fn(RUNDOWN, "fn:apply_repository_changes", "fn:add_repository_change", note="repository.rs, story ids on the rows")),
    Rule(TREE, r"repositoryRundown", Fn(RUNDOWN, "fn:add_repository_change")),
    Rule(TREE, r"undoLimitChanged", Fn(RUNDOWN, "fn:set_undo_limit")),
    Rule(TREE, r"(libraryItemDropped|presetItemDropped|itemsChanged)", Fn(PANEL_RUNDOWN, "sym:LibraryItem", note="signals to the host: the drop comes out as RundownAction::Drop"), kind="signal"),
    Rule(TREE, r"keyPressEvent", Fn(PANEL_RUNDOWN, "fn:key_command")),

    # --- RundownTreeWidget (one rundown tab) ------------------------------------------
    Rule(TREE, r"(openRundown|saveRundown|reloadRundown|checkForSave|serialiseRundown|writeAutoSaveCopy|autoSaveStemFor|openAutoSaveCopy)",
         Fn(RUNDOWN_IO, "fn:open", "fn:save_to", "fn:reload", "fn:check_for_save", "fn:write_auto_save_copy", "fn:auto_save_stem_for", "fn:open_auto_save_copy", note="caspar-rundown-io; caspar-ui host/rundown_file.rs RundownFiles calls it")),
    Rule(TREE, r"(openRundownFromUrl|doOpenRundownFromUrl)", Fn(PANEL_RUNDOWN, "fn:open", "fn:download_rundown", note="open_from_url.rs")),
    Rule(TREE, r"(getActiveRundown|setActive)", Fn(PANEL_RUNDOWN, "sym:focused_pane", "sym:SelectTab")),
    Rule(TREE, r"getTimingBar", Fn(PANEL_RUNDOWN, "fn:compute", note="timing.rs")),
    Rule(TREE, r"getAllowRemoteTriggering", Fn(RUNDOWN, "fn:allow_remote_triggering")),
    Rule(TREE, r"allowRemoteTriggering", Fn(RUNDOWN, "fn:set_allow_remote_triggering")),
    Rule(TREE, r"finishAppending", Fn(RUNDOWN, "fn:append_to_group")),
    Rule(TREE, r"(treeWidget|findTopLevelTreeItem)", Fn(RUNDOWN, "fn:tree", "fn:top_level")),
    Rule(TREE, r"(checkMissingMedia)", Fn(PANEL_RUNDOWN, "fn:scan", "fn:apply_scan")),
    Rule(TREE, r"(markSimpleModeItems)", Fn(PANEL_RUNDOWN, "fn:marks", "sym:show_in_simple_mode")),
    Rule(TREE, r"(hasGatewayExit|startAutoPlayFromGatewayExit|relayCommandToGatewayExit|hasFocusGatewayPartner|executeFocusJump)", Same(RUNDOWN)),
    Rule(TREE, r"getGatewayEntrances", Fn(RUNDOWN, "fn:gateway_entrances")),
    Rule(TREE, r"getGatewayExitLabels", Fn(RUNDOWN, "fn:gateway_exit_labels")),
    Rule(TREE, r"findGatewayExitInTree", Fn(RUNDOWN, "fn:find_gateway_exit")),
    Rule(TREE, r"findGatewayPartnerInTree", Fn(RUNDOWN, "fn:find_gateway_partner")),
    Rule(TREE, r"findAllGatewayExitsInTree", Fn(RUNDOWN, "fn:find_all_gateway_exits")),
    Rule(TREE, r"(requestCrossTabGateway|requestCrossTabGatewayRelay|requestCrossTabFocusGateway)", Fn(RUNDOWN, "sym:CrossTabGateway", "sym:CrossTabGatewayRelay", "sym:CrossTabFocusGateway", note="Effect values for whoever holds every tab")),
    Rule(TREE, r"(wireGatewayWidget|wireAllGatewayWidgets)", Qt("connects each gateway row's Qt signals to the tab")),
    Rule(TREE, r"handleFocusJumpToEntrance", Fn(RUNDOWN, "fn:focus_jump_to_entrance")),
    Rule(TREE, r"(gpiBindingChanged)", Fn(CORE, "sym:GpiBindings", note="caspar-core gpi bindings")),
    Rule(TREE, r"gpiPortTriggered", Fn(UI, "fn:deliver", note="caspar-ui ShellGpi::deliver -> Rundown::execute_command (GpiPulse)")),
    Rule(TREE, r"sendItemSelected", Fn(UI, "fn:rundown_selection", "sym:RESEND_MS", note="caspar-ui host/inspector.rs: the same selection again within 500 ms (and the same inspector target generation) is not sent")),
    Rule(TREE, r"insertRundownItem", Fn(RUNDOWN, "fn:insert_item")),
    Rule(TREE, r"(insertPresetItem|addPresetItem)", Fn(RUNDOWN, "fn:paste", note="a preset's XML is read and pasted after the current row")),
    Rule(TREE, r"(colorizeItems|contextMenuColorTriggered|colorLookup)", Fn(PANEL_RUNDOWN, "sym:Colorize", note="the colour names are menus.rs COLORS")),
    Rule(TREE, r"(resetOscSubscriptions|configureOscSubscriptions)", Fn(RUNDOWN, "sym:RUNDOWN_CONTROL_ADDRESSES", note="remote.rs; caspar-ui RemoteTriggers subscribes")),
    Rule(TREE, r"chainToNextTopLevelItem", Fn(RUNDOWN, "fn:auto_play_next_item", note="playout_engine.rs chains at the end of a group")),
    Rule(TREE, r"setAutoPlayHighlight", Fn(RUNDOWN, "fn:auto_play_highlight")),
    Rule(TREE, r"setAutostepHighlight", Fn(RUNDOWN, "fn:autostep_highlight")),
    Rule(TREE, r"(shouldPreviewRedirect)", Fn(RUNDOWN, "fn:execute_command", note="the preview redirect is inside execute_command")),
    Rule(TREE, r"updatePreviewChannelBadgeForSelection", Fn(PANEL_RUNDOWN, "sym:preview_channel", "sym:preview_redirect", note="selected rows show the server's preview channel while the redirect is on")),
    Rule(TREE, r"add\w+Item", Fn(PANEL_RUNDOWN, "sym:AddItem", "sym:TOOLS_LIBRARY", note="Tools menu -> ContextCommand::AddItem(type)")),
    Rule(TREE, r"addRudnownItem", Fn(RUNDOWN, "fn:insert_item", note="AddRudnownItemEvent from the Library/Tools")),
    Rule(TREE, r"addGatewayExit", Fn(RUNDOWN, "fn:add_gateway_exit")),
    Rule(TREE, r"contextMenuRundownTriggered", Fn(PANEL_RUNDOWN, "sym:ContextCommand")),
    Rule(TREE, r"autoLoopEnableTriggered", Fn(PANEL_RUNDOWN, "sym:SetAutoLoop")),
    Rule(TREE, r"autoLoopDelayPresetTriggered", Fn(PANEL_RUNDOWN, "sym:SetAutoLoopDelay")),
    Rule(TREE, r"autoLoopDelayCustomTriggered", Fn(PANEL_RUNDOWN, "fn:custom_delay_dialog", "sym:SetAutoLoopDelay", note="the QInputDialog::getInt; OK sends SetAutoLoopDelay")),
    Rule(TREE, r"customContextMenuRequested", Fn(PANEL_RUNDOWN, "fn:context_menu_state")),
    Rule(TREE, r"contextMenuNewTriggered", Qt("empty in the original")),
    Rule(TREE, r"(currentItemChanged|itemClicked|itemSelectionChanged)", Fn(RUNDOWN, "fn:select", note="panel-rundown RundownAction::Select")),
    Rule(TREE, r"itemDoubleClicked", Fn(PANEL_RUNDOWN, "sym:SetExpanded", note="a double click opens or closes a group")),
    Rule(TREE, r"executePreview", Fn(RUNDOWN, "sym:Preview", note="F8 path: PlayoutType::Preview through execute_command")),
    Rule(TREE, r"(executePlayoutCommand|executeRundownItem)", Fn(RUNDOWN, "fn:execute_command", note="ExecutePlayoutCommandEvent / ExecuteRundownItemEvent")),
    Rule(TREE, r"saveAsPreset", Fn(TABS, "fn:save_as_preset", "fn:finish_save_as_preset", note="ContextCommand::SaveAsPreset -> Workspace::save_as_preset")),
    Rule(TREE, r"(removeItemFromAutoPlayQueue|clearCurrentPlayingItem|autoPlayRundownItem|autoPlayChanged|autoPlayNextRundownItem|autostepModeChanged|assignBank|bankTriggered|removeSelectedItems|selectItemBelow|selectItemAbove|duplicateSelectedItems|copySelectedItems|setUsed|setAllUsed|isLocked|setLocked|appendToGroup|executeCommand)", Same(RUNDOWN)),
    Rule(TREE, r"(playNowIfChannel|up|down|stop|play|playNow|load|pause|next|update|invoke|preview|clear|clearVideolayer|clearChannel)ControlSubscriptionReceived", Fn(RUNDOWN, "fn:remote_control", "fn:from_address")),
    Rule(TREE, r"goToEdge", Fn(RUNDOWN, "fn:select_edge_item")),
    Rule(TREE, r"(markItemAsUsed|markItemAsUnused)", Fn(RUNDOWN, "fn:set_used")),
    Rule(TREE, r"(markAllItemsAsUsed|markAllItemsAsUnused)", Fn(RUNDOWN, "fn:set_all_used")),
    Rule(TREE, r"pasteItemProperties", Fn(RUNDOWN, "fn:paste_item_properties")),
    Rule(TREE, r"(createLinkedClone|unlinkClone|absorbTransforms|extractTransforms|pasteAsLinkedClones|groupItems|ungroupItems|moveItemUp|moveItemDown|moveItemIntoGroup|moveItemOutOfGroup|moveCurrentItemInto|toggleDisableSelectedItems|removeAllItems|selectEdgeItem|hasItemBelow|applyRepositoryChanges|addRepositoryChange|restoreFromSnapshot|isUndoRestoring|pushSnapshotStep|undoStack|setExpanded)", Same(RUNDOWN)),
    Rule(TREE, r"(repositoryConnectionStateChanged|repositoryChanged|insertRepositoryChanges)", Fn(UI, "fn:pump_changes", "fn:insert_changes", "fn:is_connected", note="caspar-ui host/repository.rs RepositorySource")),
    Rule(TREE, r"clearDelayedCommands", Fn(ONAIR, "fn:clear_delayed_commands", note="the original's slot hangs off EventManager::clearDelayedCommands, which nothing fires")),
    Rule(TREE, r"refreshUnitLabels", Fn(PANEL_RUNDOWN, "fn:format_delay", "fn:format_duration", note="the unit settings are read when each row is drawn")),
    Rule(TREE, r"channelChanged", Fn(RUNDOWN, "fn:group_info", note="group summaries are recomputed when drawn")),

    # --- RundownWidget (the panel: tabs, split view, menu, search) ---------------------
    Rule(r"RundownWidget", r"RundownWidget", Fn(PANEL_RUNDOWN, "sym:RundownPanel"), kind="ctor"),
    Rule(r"RundownWidget", r"(checkForSaveBeforeQuit|autoSaveDirectory|pendingAutoSaves|autoSaveEnabled|autoSaveMinutes|autoSaveOriginalPath|clearAutoSaves|applyAutoSaveSettings|autoSaveTick)",
         Fn(RUNDOWN_IO, "fn:quit_prompt", "fn:directory", "fn:pending", "fn:enabled", "fn:minutes", "fn:original_path", "fn:clear", "fn:apply", "fn:tick", note="caspar-rundown-io AutoSave; caspar-ui host/rundown_file.rs drives it")),
    Rule(r"RundownWidget", r"undoGroup", Fn(RUNDOWN, "fn:undo", "fn:redo", note="one undo stack per Rundown; the shell's Edit menu picks the active tab's")),
    Rule(r"RundownWidget", r"(activeTreeWidget|paneOf|otherPane|totalTabCount|activeRundownChanged|selectTab)", Fn(PANEL_RUNDOWN, "sym:focused_pane", "sym:SelectTab", "sym:FocusPane")),
    Rule(r"RundownWidget", r"startTabDrag", Fn(PANEL_RUNDOWN, "sym:MoveTab", note="tabs move by their context menu; see DIFFERENCES.md")),
    Rule(r"RundownWidget", r"navigateToSearchResult", Fn(PANEL_RUNDOWN, "sym:Reveal")),
    Rule(r"RundownWidget", r"(searchTextChanged|searchNext|searchPrev|showSearch|hideSearch)", Fn(PANEL_RUNDOWN, "fn:find", "fn:next", "fn:prev", note="search.rs")),
    Rule(r"RundownWidget", r"setFocusedPane", Fn(PANEL_RUNDOWN, "sym:FocusPane")),
    Rule(r"RundownWidget", r"(toggleSplitView|splitHorizontal|splitVertical|closeSplitView|updateSplitMenuState)", Fn(PANEL_RUNDOWN, "sym:SplitHorizontal", "sym:SplitVertical", "sym:CloseSplit")),
    Rule(r"RundownWidget", r"(deleteTabFromPane|closeRundown|closeCurrentRundown|deleteRundown)", Fn(PANEL_RUNDOWN, "fn:close_effect", "sym:CloseTab")),
    Rule(r"RundownWidget", r"moveTabToOtherPane", Fn(PANEL_RUNDOWN, "sym:MoveTabToOtherPane")),
    Rule(r"RundownWidget", r"connectRundownTreeSignals", Qt("Qt signal wiring between tabs")),
    Rule(r"RundownWidget", r"(handleCrossTabGateway|handleCrossTabGatewayRelay|handleCrossTabFocusGateway)",
         Fn("crates/caspar-rundown-tabs/src/**/*.rs", "fn:handle_cross_tab_gateway", "fn:handle_cross_tab_gateway_relay", "fn:handle_cross_tab_focus_gateway",
            note="Workspace::pump; the window follows them in the same call (HostedPanels::follow_gateways, item 264)")),
    Rule(r"RundownWidget", r"(refreshOpenRecent|openRecentMenuActionTriggered|clearOpenRecent)", Fn(PANEL_RUNDOWN, "sym:OpenRecent", "sym:ClearRecent")),
    Rule(r"RundownWidget", r"(openRundownFromDisk|createNewRundown|saveRundownToDisk|saveAsRundownToDisk|reloadCurrentRundown|newRundownMenu|openRundownMenu|newRundown|openRundown|saveRundown|reloadRundown|reloadRundownMenu)",
         Fn(PANEL_RUNDOWN, "sym:New", "sym:Open", "sym:Save", "sym:SaveAs", "sym:Reload", note="menu entries exist; file I/O is item 49's")),
    Rule(r"RundownWidget", r"(openRundownFromRepo|openRundownFromUrlMenu|openRundownFromUrl)", Fn(PANEL_RUNDOWN, "sym:OpenFromRepository", "fn:open", note="open_from_url.rs")),
    Rule(r"RundownWidget", r"(markItemAsUsed|markItemAsUnused|markAllItemsAsUsed|markAllItemsAsUnused)(InRundown)?", Fn(PANEL_RUNDOWN, "sym:MarkAsUsed", "sym:MarkAllAsUsed")),
    Rule(r"RundownWidget", r"(copyItemProperties|pasteItemProperties|pasteItemPropertiesNoData)", Fn(PANEL_RUNDOWN, "sym:CopyItemProperties", "sym:PasteItemProperties", "sym:PasteItemPropertiesNoData")),
    Rule(r"RundownWidget", r"(gpiBindingChanged)", Fn(CORE, "sym:GpiBindings")),
    Rule(r"RundownWidget", r"(compactView)", Fn(PANEL_RUNDOWN, "sym:CompactView")),
    Rule(r"RundownWidget", r"(remoteTriggering|allowRemoteTriggering)", Fn(PANEL_RUNDOWN, "sym:AllowRemoteTriggering")),
    Rule(r"RundownWidget", r"lockRundown", Fn(PANEL_RUNDOWN, "sym:Lock")),
    Rule(r"RundownWidget", r"insertRepositoryChanges", Fn(PANEL_RUNDOWN, "sym:InsertRepositoryChanges")),
    Rule(r"RundownWidget", r"repositoryRundown", Fn(TABS, "fn:set_repository_rundown", "fn:is_repository_rundown")),

    # --- the smaller Rundown classes ---------------------------------------------------
    Rule(r"AbstractRundownWidget", r"cloneItem", Differs("crates/caspar-rundown/DIFFERENCES.md", "Moving or grouping a row keeps the row", "rows are moved, not rebuilt through cloneItem")),
    Rule(r"RundownTimingBar", r"RundownTimingBar|recompute|timedItems|walk|itemSeconds", Fn(PANEL_RUNDOWN, "fn:compute", "fn:item_seconds", note="timing.rs; recomputed when drawn")),
    Rule(r"RundownTimingBar", r"(hardOut|setHardOut|hardOutEdited)", Fn(PANEL_RUNDOWN, "fn:edited_hard_out", "fn:hard_out_input_allowed", "sym:SetHardOut")),
    Rule(r"RundownTimingBar", r"refreshClock", Fn(PANEL_RUNDOWN, "fn:ends_label", "fn:hard_out_over")),
    Rule(r"RundownItemFactory", r"\w+", Fn(COMMANDS, "fn:create", note="caspar_commands::item_factory")),
    Rule(r"MissingMediaScanner", r"\w+", Fn(PANEL_RUNDOWN, "fn:scan", "fn:apply_scan", note="markers.rs ports the scan whole")),
    Rule(r"(ReferenceImageMarker|SimpleModeMarker)", r"\w+", Differs("crates/caspar-panel-rundown/DIFFERENCES.md", "each mark is a function of the row", "marks are drawn from each row's data (markers::marks), no sweeps")),
    Rule(r"OpenRundownFromUrlDialog", r"\w+", Fn(PANEL_RUNDOWN, "fn:open_with", "fn:path", "fn:key", "fn:click", note="open_from_url.rs")),
    Rule(TREE, r"autoPlayRundownItem", Fn(RUNDOWN, "fn:auto_play_item")),
    Rule(TREE, r"autoPlayNextRundownItem", Fn(RUNDOWN, "fn:auto_play_next_item")),

    # --- Library -----------------------------------------------------------------------
    Rule(r"\w+TreeBaseWidget", r"repositoryRundown", Fn(LIBRARY, "fn:on_repository_rundown", "fn:is_locked")),
    Rule(r"(Audio|Data|Image|Template|Tool|Video|Preset)TreeBaseWidget", r"\w+TreeBaseWidget", Fn(LIBRARY, "fn:tree_ui"), kind="ctor"),
    Rule(r"PresetTreeBaseWidget", r"(removeSelectedPresets|keyPressEvent)", Fn(LIBRARY, "fn:remove_selected_presets", "fn:delete_key")),
    Rule(r"(Audio|Data|Image|Template|Tool|Video|Preset)TreeBaseWidget", r"(mouseMoveEvent)", Fn(LIBRARY, "fn:start_drag", "fn:library_items")),
    Rule(r"LibraryWidget", r"LibraryWidget", Fn(LIBRARY, "fn:new", "fn:ui"), kind="ctor"),
    Rule(r"LibraryWidget", r"repositoryRundown", Fn(LIBRARY, "fn:on_repository_rundown")),
    Rule(r"LibraryWidget", r"(customContextMenu\w*Requested|contextMenu\w*Triggered)", Fn(LIBRARY, "fn:context_menu", "fn:menu_action")),
    Rule(r"LibraryWidget", r"(buildSortControl)", Differs("crates/caspar-panel-library/DIFFERENCES.md", "The sort control is shown", "the original never shows the sort combo; the port does")),
    Rule(r"LibraryWidget", r"(setupTools)", Fn(LIBRARY, "fn:tools")),
    Rule(r"LibraryWidget", r"(checkEmptyFilter)", Fn(LIBRARY, "fn:filter_row_ui")),
    Rule(r"LibraryWidget", r"(appendOgrafGraphics)", Fn(LIBRARY, "fn:load_ograf_manifest")),
    Rule(r"LibraryWidget", r"(currentItemChanged|itemDoubleClicked)", Fn(LIBRARY, "fn:current_item_changed", "fn:double_click")),
    Rule(r"LibraryWidget", r"(dropChannel|dropVideolayer)", Fn(LIBRARY, "fn:drop_channel", "fn:drop_videolayer")),
    Rule(r"DeviceFilterWidget", r"DeviceFilterWidget|getDeviceFilter|itemPressed|deviceAdded|deviceRemoved", Fn(LIBRARY, "fn:device_filter", "fn:device_added", "fn:device_removed", "fn:press")),

    # --- Inspector ---------------------------------------------------------------------
    Rule(r"Inspector\w+Widget", r"\w+Changed|reset\w+", Props()),
    Rule(r"Inspector\w+Widget", r"reset\w+", Differs("crates/caspar-panel-inspector/DIFFERENCES.md", "The dead `reset*` slots are not ported", "wired to labels that never emit linkActivated")),
    Rule(r"Inspector\w+Widget", r"Inspector\w+Widget", Fn(INSPECTOR, "sym:FormSpec", "fn:default_sections", note="each widget is a section (FormSpec rows or its own struct)"), kind="ctor"),
    Rule(r"Inspector\w+Widget", r"load(Tween|Transition|Direction|BlendMode|Chroma|Format|OscOutput)", Fn(INSPECTOR, "sym:{rest}", note="combo items from ListKind::{rest}, read through the host")),
    Rule(r"Inspector\w+Widget", r"(setPositionValues|setScaleAndPositionValues)", Fn(INSPECTOR, "fn:set_positions", "fn:resolution")),
    Rule(r"Inspector\w+Widget", r"checkEmpty(Url|Output|Path|CommandLine)", Fn(INSPECTOR, "sym:FIREBRICK", note="an empty required field is drawn firebrick")),
    Rule(r"InspectorOutputWidget", r"checkEmpty(Device|Target)", Fn(INSPECTOR, "fn:device_warn", "fn:target_warn")),
    Rule(r"InspectorOutputWidget", r"getCurrentFps", Fn(INSPECTOR, "fn:current_fps")),
    Rule(r"InspectorOutputWidget", r"(deviceAdded|deviceRemoved|deviceNameChanged)", Fn(INSPECTOR, "fn:devices_changed")),
    Rule(r"InspectorOutputWidget", r"(mediaChanged|templateChanged)", Fn(INSPECTOR, "fn:library_changed")),
    Rule(r"InspectorOutputWidget", r"toggle(Delay|Duration)Unit", Fn(INSPECTOR, "fn:toggle_unit")),
    Rule(r"InspectorOscOutputWidget", r"getOscFilters", Fn(INSPECTOR, "fn:osc_filters")),
    Rule(r"InspectorGatewayWidget", r"updateConditionVisibility", Fn(INSPECTOR, "fn:is_gateway_entrance")),
    Rule(r"InspectorGroupWidget", r"(buildWatchRows|fillWatchFolders|showWatchStatus)", Fn(INSPECTOR, "fn:load_watch", "fn:fill_folders", "fn:watch_status")),
    Rule(r"InspectorHttp(Get|Post)Widget|InspectorTemplateWidget", r"(addRow|editRow|removeRow|duplicateSelectedItem|copySelectedItem|pasteSelectedItem|currentItemChanged|itemDoubleClicked)",
         Fn(INSPECTOR, "fn:key_value_table", "sym:TableActions", "fn:remove_current", "fn:copy_text", "fn:paste")),
    Rule(r"InspectorHttp(Get|Post)Widget", r"(updateHttpDataModels)", Fn(INSPECTOR, "fn:update_models")),
    Rule(r"InspectorHttp(Get|Post)Widget", r"showAddHttp\w+DataDialog", Fn(INSPECTOR, "fn:show_add_http_data_dialog")),
    Rule(r"InspectorTemplateWidget", r"(updateTemplateDataModels)", Fn(INSPECTOR, "fn:update_models")),
    Rule(r"InspectorTemplateWidget", r"(buildExpectedBox|renderExpectedRow|renderExpectedFreshness|pinExpectedBoxHeight|currentTemplateFieldValue)", Fn(INSPECTOR, "fn:render_expected", "fn:expected_ui", "fn:freshness")),
    Rule(r"InspectorTemplateWidget", r"(sheetRowsReady|sheetRowsFailed)", Fn(INSPECTOR, "fn:fetch_sheet_rows", "fn:poll_expected")),
    Rule(r"InspectorTemplateWidget", r"(resizeDataTreeToContents)", Qt("sizes the QTreeWidget to its rows; the egui table is laid out each frame (max_rows)")),
    Rule(r"Inspector(Template|Invoke)Widget", r"contentChanged", Fn(INSPECTOR, "fn:read_template_text", "fn:discover_functions", note="the template's file is read again when it changes")),
    Rule(r"InspectorInvokeWidget", r"(clearInvokeRows|syncInvokesToCommand|addInvokeRow|removeInvokeRow|invokeTextChanged|invokeRadioChanged)", Fn(INSPECTOR, "fn:sync", "fn:remove_last", "fn:insert_after_current", note="invoke.rs")),
    Rule(r"InspectorInvokeWidget", r"(moveInvokeRow|dragInvokeRowTo)", Fn(INSPECTOR, "fn:move_row")),
    Rule(r"InspectorInvokeWidget", r"scanTemplateFunctions", Fn(INSPECTOR, "fn:discover_functions", "fn:remember_template_functions")),
    Rule(r"InspectorInvokeWidget", r"invokePlayClicked", Fn(INSPECTOR, "fn:invoke")),
    Rule(r"InspectorMetadataWidget", r"showReference", Fn(INSPECTOR, "fn:reference_preview", "sym:hover_size", note="the hover shows the picture again, fitted by caspar_common::reference_image::hover_size")),
    Rule(r"InspectorNdiInputWidget", r"fillSources", Fn(INSPECTOR, "fn:find_sources", "fn:ndi_sources")),
    Rule(r"InspectorSolidColorWidget", r"colorDialogClicked", Fn(INSPECTOR, "fn:argb_hex", "fn:parse_argb_hex", note="egui colour picker")),
    Rule(r"InspectorSimpleModeWidget", r"\w+", Fn(INSPECTOR, "sym:showInSimpleMode", "sym:treatAsDropdown", "sym:treatAsShotbox", note="sections.rs simple mode")),
    Rule(r"InspectorSelection", r"\w+", Fn(INSPECTOR, "fn:selection", "fn:set_all", "fn:multi_select_banner", note="multi-selection edits apply to every selected item")),
    Rule(r"InspectorTransformWidget", r"\w+", Fn(INSPECTOR, "fn:has_transform", "fn:load", "fn:data", note="sections.rs TransformSection")),
    Rule(r"InspectorWidget", r"InspectorWidget", Fn(INSPECTOR, "sym:InspectorPanel"), kind="ctor"),
    Rule(r"InspectorWidget", r"toggleExpandCollapse", Fn(INSPECTOR, "fn:toggle_collapsed")),
    Rule(r"InspectorWidget", r"toggleExpandItem", Fn(INSPECTOR, "fn:toggle_section")),
    Rule(r"KeyValueDialog", r"KeyValueDialog|setTitle|modeChanged|getKey|getValue|getMode|getCycleValues", Fn(INSPECTOR, "sym:KeyValueDialog", "fn:key", "fn:value", "fn:mode", "fn:cycle_values", "fn:cycle_values_visible")),
    Rule(r"NumericValueDelegate", r"\w+", Fn(INSPECTOR, "fn:stepper_cell", "fn:step_value", "fn:is_numeric", note="the template table's stepper column")),
    Rule(r"TargetComboBaseWidget", r"\w+", Fn(INSPECTOR, "fn:target_edited", "fn:fill_target_combo")),
    Rule(r"(HttpDataTreeBaseWidget|TemplateDataTreeBaseWidget)", r"\w+", Fn(INSPECTOR, "fn:drop_row", "fn:key_value_table", note="rows reorder by drag (HTTP); see DIFFERENCES.md for the template table")),
    Rule(r"LibraryWidget", r"toggleExpandCollapse", Fn(LIBRARY, "fn:toggle_collapsed")),

    # --- undo helpers and small private classes in the headers --------------------------
    Rule(r"(UndoScope|TreeSnapshotCommand)", r"\w+", Fn(RUNDOWN, "fn:begin_undo", "fn:push_snapshot_step", "fn:restore_from_snapshot", note="undo.rs snapshot steps")),
    Rule(r"BottomRowResizer", r"\w+", Qt("keeps the bottom row's width in step with the tree's viewport; egui lays rows out each frame")),
    Rule(r"FrameStatusOverlay", r"\w+", Fn(PANEL_RUNDOWN, "fn:status_icons", note="status icons drawn on the row")),

    # --- context menus ----------------------------------------------------------------
    # The shell's rundown model (caspar-ui rundown_vm.rs) still answers these with "waits for
    # the part of the client that does it"; the panel offers them and the rundown logic exists.
    Rule(r"RundownTreeWidget", r"Add Gateway Exit", Fn(RUNDOWN, "fn:add_gateway_exit", note="rundown_vm.rs ContextCommand::AddGatewayExit (item 151)"), kind="menu"),
    Rule(r"RundownTreeWidget", r"Enable Auto-Loop|Every \d+ seconds|Custom Delay\.\.\.", Fn(PANEL_RUNDOWN, "sym:SetAutoLoop", "sym:SetAutoLoopDelay", "fn:custom_delay_dialog", note="caspar-ui rundown_vm.rs hands them to caspar-rundown auto_loop_menu and on-air (item 151)"), kind="menu"),
    Rule(r"RundownTreeWidget", r"Save as Preset\.\.\.", Fn(TABS, "fn:save_as_preset"), kind="menu"),
    Rule(r"RundownWidget", r"New Rundown|Open Rundown\.\.\.|Save|Save As\.\.\.|Reload Rundown|Close Rundown|Clear Menu", Fn(UI, "sym:NewRundown", "sym:OpenRundown", "sym:Save", "sym:SaveAs", "sym:ReloadRundown", "sym:CloseRundown", "sym:ClearOpenRecent", note="rundown_vm.rs and app.rs run them on caspar-rundown-tabs/-io"), kind="menu"),
    Rule(r"RundownWidget", r"Split Horizontal|Split Vertical|Close Split|Move Left|Move Right|Move to Other Pane", Fn(TABS, "fn:split_horizontal", "fn:split_vertical", "fn:close_split_view", "fn:move_tab", "fn:move_tab_to_other_pane"), kind="menu"),
    Rule(r"RundownWidget", r"Open Rundown from repository\.\.\.|Insert Repository Changes", Fn(UI, "sym:OpenRundownFromRepository", "sym:InsertRepositoryChanges", note="host/repository.rs"), kind="menu"),
    Rule(r"RundownWidget", r"Allow Remote Triggering", Fn(RUNDOWN, "fn:set_allow_remote_triggering", note="rundown_vm.rs MenuCommand::AllowRemoteTriggering -> Workspace::toggle_allow_remote_triggering"), kind="menu"),
    Rule(r"RundownTreeWidget", r".*", Fn(PANEL_RUNDOWN, "text:\"{name}\"", note="menus.rs / panel.rs context menu"), kind="menu"),
    Rule(r"RundownWidget", r"Move Left|Move Right|Move to Other Pane", Fn(PANEL_RUNDOWN, "fn:tab_menu", "text:\"{name}\""), kind="menu"),
    Rule(r"RundownWidget", r".*", Fn(PANEL_RUNDOWN, "text:\"{name}\"", note="the panel's dropdown menu"), kind="menu"),
    Rule(r"LibraryWidget", r".*", Fn(LIBRARY, "text:\"{name}\""), kind="menu"),
    Rule(r"InspectorWidget", r"Collapse", Fn(INSPECTOR, "text:\"Collapse\""), kind="menu"),

    # --- keys -------------------------------------------------------------------------
    Rule(r"RundownTreeBaseWidget", r".*", Fn(PANEL_RUNDOWN, "fn:key_command", note="keys.rs, branch for branch"), kind="key"),
    Rule(r"RundownTreeWidget", r"F\d+|ShiftModifier\+F2|Shift\+F2", Fn(RUNDOWN, "fn:execute_command", note="F-key playout comes in as PlayoutType (caspar-ui shortcuts)"), kind="key"),
    Rule(r"RundownPlayoutCommandWidget", r".*", Fn(PLAYOUT, "text:PlayoutCommand", note="the Playout Command item fires the F-key playout"), kind="key"),
    Rule(r"RundownWidget", r"Ctrl\+\]|Ctrl\+\[", Fn(UI, "sym:NextRundownTab", "sym:PreviousRundownTab", note="caspar-ui shortcuts.rs"), kind="key"),
    Rule(r"RundownWidget", r"Find", Fn(UI, "sym:ShowSearch", note="caspar-ui shortcuts.rs; panel-rundown also takes Ctrl+F"), kind="key"),
    Rule(r"RundownWidget", r"Left|Right", Fn(PANEL_RUNDOWN, "fn:double_tap_pane", note="double-tap Left/Right in split view moves to the other pane"), kind="key"),
    Rule(r"RundownWidget", r"Escape", Fn(PANEL_RUNDOWN, "text:egui::Key::Escape"), kind="key"),
    Rule(r"OpenRundownFromUrlDialog", r".*", Fn(PANEL_RUNDOWN, "fn:key", note="open_from_url.rs"), kind="key"),
    Rule(r"PresetTreeBaseWidget", r"Delete", Fn(LIBRARY, "fn:delete_key"), kind="key"),
    Rule(r"Inspector(Http(Get|Post)|Template)Widget", r".*", Fn(INSPECTOR, "fn:key_value_table", "text:egui::Key::Delete", "text:egui::Key::Enter", "text:egui::Key::D", "text:egui::Event::Paste"), kind="key"),
    Rule(r"KeyValueDialog", r"Enter", Differs("crates/caspar-panel-inspector/DIFFERENCES.md", "Keypad Enter does not accept the key/value dialog", "egui has one Enter for both keys"), kind="key"),
    # @RULES@
]


AREA_CRATES = {
    "Rundown": (RUNDOWN, PANEL_RUNDOWN),
    "Inspector": (INSPECTOR,),
    "Library": (LIBRARY,),
}


def resolve(area, cls, kind, name):
    for rule in RULES:
        if rule.matches(cls, kind, name):
            got = rule.how(cls, kind, name)
            if got is not None:
                return got
    if kind in ("menu", "key"):
        return "gap", "no rule"
    got = Same(*AREA_CRATES[area])(cls, kind, name)
    if got is not None:
        return got
    return "gap", "no rule"


ORDER = ["gap", "pending", "host", "differs", "qt", "ported"]
LABEL = {
    "gap": "Gap",
    "pending": "Being ported elsewhere",
    "host": "Ported, host to call",
    "differs": "Differs (stated)",
    "qt": "Qt only",
    "ported": "Ported",
}


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if not args:
        sys.exit(__doc__)
    client = args[0]
    Props.client = client
    items = inventory(client)
    rows = []
    for area, f, cls, kind, name in items:
        status, where = resolve(area, cls, kind, name)
        rows.append((area, f, cls, kind, name, status, where))

    out = []
    w = out.append
    w("# Method-level parity: Rundown, Inspector and Library widgets")
    w("")
    w("Generated by `python3 tools/method-parity-widgets.py <casparcg-client>` (work item 93).")
    w("Every method, slot and signal declared in `src/Widgets/{Rundown,Inspector,Library}/*.h`,")
    w("every context menu action (`addAction`) and every key the widgets handle (`Qt::Key_*`,")
    w("`QKeySequence`, `QShortcut`), and where the Rust port has it. Each Rust name below was")
    w("found in the sources when this page was generated; the rules are `RULES` in the script.")
    w("")
    w("- **Ported**: the counterpart exists in the crate named.")
    w("- **Ported, host to call**: the panel or rundown logic exists, the shell does not call it")
    w("  yet; the owner is named.")
    w("- **Being ported elsewhere**: in an open pull request, or owned by a running work item.")
    w("- **Differs (stated)**: no counterpart, for the reason in that crate's DIFFERENCES.md.")
    w("- **Qt only**: Qt plumbing (signal blocking, widget construction, repaint and drag")
    w("  bookkeeping) that egui, drawing every frame from data, has no use for.")
    w("- **Gap**: not reachable in the port.")
    w("")
    totals = defaultdict(int)
    for r in rows:
        totals[r[5]] += 1
    w("| Status | Count |")
    w("|---|---:|")
    for s in ORDER:
        w(f"| {LABEL[s]} | {totals[s]} |")
    w(f"| **Total** | **{len(rows)}** |")
    w("")
    for s in ("gap", "pending", "host"):
        sel = [r for r in rows if r[5] == s]
        w(f"## {LABEL[s]} ({len(sel)})")
        w("")
        if not sel:
            w("None.")
            w("")
            continue
        w("| C++ | Kind | Rust / reason |")
        w("|---|---|---|")
        for area, f, cls, kind, name, status, where in sel:
            w(f"| `{cls}::{name}` | {kind} | {where} |")
        w("")
    w("## Everything, by class")
    w("")
    by_class = OrderedDict()
    for r in rows:
        by_class.setdefault((r[0], r[2]), []).append(r)
    for (area, cls), rs in by_class.items():
        w(f"### {area}/{cls}")
        w("")
        w("| C++ | Kind | Status | Rust / reason |")
        w("|---|---|---|---|")
        for area, f, cls, kind, name, status, where in rs:
            w(f"| `{name}` | {kind} | {LABEL[status]} | {where} |")
        w("")
    sys.stdout.write("\n".join(out))
    if "--check" in sys.argv and totals["gap"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
