#!/usr/bin/env python3
"""Map every file of the C++ client's src/ and tools/ to the work item that ports it.

    python3 tools/coverage-audit.py <path to a casparcg-client checkout> > docs/coverage.md

The work items are the numbered items of the porting plan (parallel-work-items*.md in the
project files). Each rule below names one item; a file no rule claims is a gap and is listed
first in the report. After a merge wave, update ITEMS (status and PR) and re-run.
"""

import os
import re
import sys
from collections import defaultdict

# Work items: number -> (rust crate or area, status). Status is one of
#   "main"     merged into main
#   "PR #n"    open pull request
#   "started"  a thread is working on it, no PR yet
#   "backlog"  not started
#   "n/a"      not ported on purpose (see NOT_PORTED)
ITEMS = {
    "amcp": ("caspar-amcp", "main (#1, #4)"),
    "common0": ("caspar-common (Timecode, Xml, MediaListing, StreamCommand)", "main"),
    1: ("caspar-common batch A: rundown and operating rules", "main (#7)"),
    2: ("caspar-common batch B: media, audio, templates", "main (#14)"),
    3: ("caspar-common batch C: app, layout, releases, server config", "main (#28)"),
    4: ("caspar-osc (replaces lib/oscpack)", "main (#8, #29)"),
    5: ("caspar-gpi", "main (#5)"),
    6: ("caspar-web + caspar-repository", "main (#23)"),
    7: ("caspar-db (Sql, DatabaseManager, Core/Models)", "main (#3)"),
    8: ("caspar-commands (45 command types, XML)", "main (#64)"),
    9: ("caspar-ndi (runtime-loaded SDK)", "main (#2)"),
    10: ("caspar-rundown (rundown logic without widgets)", "main (#26)"),
    11: ("caspar-ui + caspar-client (shell, MainWindow, styles, assets)", "main (#6)"),
    12: ("caspar-core (event bus, managers, events)", "main (#19, #54)"),
    13: ("caspar-playout media items", "main (#12)"),
    14: ("caspar-playout control items", "main (#13)"),
    15: ("caspar-panel-inspector", "main (#40)"),
    16: ("caspar-panel-library", "main (#17, #39)"),
    17: ("caspar-panel-rundown (view)", "main (#21)"),
    18: ("caspar-panel-status", "main (#24)"),
    19: ("caspar-panel-settings", "main (#37)"),
    20: ("caspar-preview (live, preview, audio)", "main (#68)"),
    21: ("caspar-sheets (+ tools/php wire format)", "main (#58)"),
    22: ("caspar-ops (simple mode, shotbox, triggers)", "main (#31)"),
    23: ("caspar-updater (updates, server mgmt, bug reports)", "main (#35); end to end in PR #74"),
    24: ("caspar-push (second binary)", "main (#18)"),
    34: ("packaging: Windows", "main (#33)"),
    35: ("packaging: macOS and Linux", "main (#16)"),
    39: ("docs", "main (#36)"),
    57: ("RundownWidgetHelper -> caspar-common::rundown_helper", "main (#34)"),
    "57b": ("RundownItemFactory -> caspar-commands::item_factory", "PR #72 (open)"),
    58: ("OpenRundownFromUrlDialog -> caspar-panel-rundown::open_from_url", "main (#66)"),
    59: ("caspar-panel-action", "main (#56)"),
    60: ("tool invariants as Rust tests (cargo xtask check)", "main (#65)"),
    "n/a": ("not ported on purpose", "n/a"),
}

# Files that are C++-tooling only. Each has a reason; they get no Rust counterpart. Deliberate behaviour
# differences of ported code are in crates/<name>/DIFFERENCES.md, not here.
NOT_PORTED = {
    "tools/syntax-check.py": "compiles changed C++ with /Zs; cargo check does this",
    "tools/check-loops.py": "C++ dangling-temporary lint; the borrow checker rejects it",
    "tools/check-members.py": "C++ uninitialised-member lint; Rust has no uninitialised fields",
    "tools/check-cmake.py": "every source in CMake; cargo compiles every module it declares",
    "src/CMakeModules/FindLibVLC.cmake": "VLC lookup; the media decoder choice is item 20's",
    "src/Tests/main.cpp": "QtTest runner; cargo test",
    "src/Tests/CMakeLists.txt": "QtTest build; cargo test",
    "src/Common/Shared.h": "export macro",
    "src/Core/Shared.h": "export macro",
    "src/Widgets/Shared.h": "export macro",
    "src/Caspar/Shared.h": "export macro",
}

COMMON_A = ("RundownTiming RundownVersions TimeTriggerRules AsRunLog AutoSaveNaming UndoSnapshot "
            "InspectorUndoRules FindReplaceRules DropRules FrozenRules ReadinessRules StandingFailures "
            "RunSheetRules LiveRunSheetRules ShotboxRules CheckInTarget").split()
COMMON_B = ("AudioLevelTrack LoudnessMeter MeterBallistics MediaCheck MediaInfoSummary OgrafLibrary "
            "OgrafManifest TemplatePreviewData TemplateRoot TemplateScan ReferenceCaptureRules "
            "ReferenceImage WatchFolderRules ClipWindow NdiInputRules PresenterOutputRules").split()
COMMON_C = ("Global Playout ChannelBadge LayoutPreset PanelFit PanelPlacement PanelRegistry LogLines "
            "LogRetention BugReportRules StartupGuard HotkeyRelease GitBlobSha ClientRelease "
            "ServerReleases ServerConfigSchema ServerConfigXml").split()
COMMON_MAIN = "Timecode Xml MediaListing StreamCommand".split()
PLAYOUT_MEDIA = ("Movie Still Audio Template Html ImageScroller SolidColor DeckLinkInput NdiInput "
                 "RouteChannel RouteVideolayer FileRecorder Print ClearOutput FadeToBlack").split()
PLAYOUT_CONTROL = ("Anchor BlendMode Brightness Chroma Clip Commit Contrast Crop Fill Grid Keyer Levels "
                   "Opacity Perspective Reset Rotation Saturation Volume GpiOutput OscOutput HttpGet "
                   "HttpPost ShellCommand CustomCommand PlayoutCommand StopAutoLoops Separator "
                   "AutoPlayGateway CommandGateway FocusGateway").split()
RUNDOWN_VIEW = ("RundownTreeWidget RundownTreeBaseWidget RundownWidget RundownTimingBar SimpleModeMarker "
                "ReferenceImageMarker MissingMediaScanner").split()
RUNDOWN_LOGIC = "RundownGroupWidget RundownUndoCommands AbstractRundownWidget".split()
CORE = ("EventManager DeviceManager LibraryManager ThumbnailWorker GpiManager OscDeviceManager "
        "OscWebSocketManager").split()
WIDGETS = {
    11: "MainWindow PanelHelper PanelResizeHandle WheelGuard",
    15: "InspectorUndo SimpleInspectorWidget",
    16: "PresetDialog",
    18: ("ServerStatusPanelWidget ActivityPanelWidget PerformancePanelWidget HttpResponsePanelWidget "
         "StatusBarWidget LogViewerDialog ClockWidget OscTimeWidget DurationWidget HoverNote"),
    19: ("SettingsDialog AppearanceSettings DeviceDialog ImportDeviceDialog OscOutputDialog "
         "ServerConfigDialog ServerConfigFile LayoutEditorWidget LayoutPresetBar AboutDialog HelpDialog "
         "WhatsNewDialog SimpleIconDialog"),
    20: ("LiveWidget LiveDialog PreviewWidget PreviewContentWidget PreviewAudioAnalyser AudioMeterWidget "
         "AudioLevelsWidget LoudnessMonitor LoudnessReadout NdiViewerWidget NdiPanelWidget NdiSourceQuery "
         "PresenterOutputDialog ReferenceCapture FrozenOutputs"),
    21: ("SheetsPanelWidget SheetDataResolver SheetCacheServer SheetsActionsDialog SheetsProjectRegistry "
         "RelayClient RunSheet LiveRunSheet LiveRunSheetPage"),
    22: ("SimpleModeWidget ShotboxPanelWidget TriggerBanksPanelWidget TimeTriggers WatchFolders "
         "FindReplaceDialog ReadinessDialog RundownVersionsDialog SafeStart KeepAwake AsRunLogWriter "
         "MediaInfoClient TemplateInstaller"),
    23: ("UpdateDialog ServerDownloadDialog ServerReleaseWatcher ServerProcessControl ClientRestart "
         "RepoPublisher BugReport"),
}
WIDGET_ITEM = {name: item for item, names in WIDGETS.items() for name in names.split()}
QTTEST = {
    "ChannelColorTest": 3, "OscPacketGuardTest": 4, "OscSubscriptionRegistryTest": 4,
    "CommandSerializationTest": 8, "TemplateCommandTest": 8, "GatewayCommandTest": 8,
    "ShellCommandTest": 8, "CloneGroupRegistryTest": 8, "TriggerBankRegistryTest": 8,
    "KeyValueModelTest": 8, "EventManagerTest": 12, "DeviceManagerLockingTest": 12,
    "DeviceModelTest": 12, "XmlEncodeDecodeTest": "common0", "AutoSaveTest": 1,
}
# tools/ scripts that are not test suites of one header.
TOOLS = {
    "install-update": 23, "mock-github": 23, "test-updater": 23, "test-bootstrap": 23,
    "UPDATES": 23, "test-serverprocess": 23,
    "test-livestream": 20, "probe-livestream": 20, "test-mediaprobe": 20,
    "build-linux": 35, "build-macos": 35, "build-boost-macos": 35,
    "build-windows": 34, "publish-build": 34, "read-crash-dump": 34,
    "release-notes": 39, "check-changelog": 60, "README": 39,
    "check-all": 60, "check-panels": 60, "check-settings-tabs": 60,
}


def common_item(name):
    for item, names in ((1, COMMON_A), (2, COMMON_B), (3, COMMON_C), ("common0", COMMON_MAIN)):
        if name in names:
            return item
    return None


def tool_test_item(path, text):
    """A tools/test-*.cpp suite belongs to the item porting the first header it includes."""
    for inc in re.findall(r'#include\s*"([^"]+)"', text):
        name = os.path.basename(inc).split(".")[0]
        if "/Common/" in inc:
            return common_item(name)
        if "/Widgets/" in inc:
            return WIDGET_ITEM.get(name)
        if "/Push/" in inc:
            return 24
        if "DatabaseManager" in inc:
            return 7
    return None


def classify(path, root):
    if path in NOT_PORTED:
        return "n/a"
    d, base = os.path.split(path)
    stem = base.split(".")[0]
    if d.startswith("src/lib/oscpack"):
        return 4
    if d.startswith("src/lib/ndi"):
        return 9
    if d.startswith("src/Caspar"):
        return "amcp"
    if d == "src/Common":
        if stem in ("Version", "CMakeLists"):
            return 34
        return common_item(stem)
    if d == "src/Osc" or stem.startswith("OscSubscription"):
        return 4
    if d == "src/Gpi":
        return 5
    if d.startswith(("src/Web", "src/Repository")):
        return 6
    if d in ("src/Core/Sql", "src/Core/Models") or stem in ("DatabaseManager", "Core"):
        return 7  # Core.qrc only bundles the SQL scripts
    if d in ("src/Core/Commands", "src/Core/Animations") or stem in ("CloneGroupRegistry", "TriggerBankRegistry"):
        return 8
    if d == "src/Ndi":
        return 9
    if d in ("src/Widgets/Action", "src/Core/Events/Action"):
        return 59
    if d == "src/Core/Events/Action":
        return 59
    if d.startswith("src/Core/Events") or stem in CORE:
        return 12
    if d == "src/Core" and stem == "CMakeLists":
        return 34
    if d == "src/Widgets/Rundown":
        m = re.match(r"Rundown(\w+)Widget$", stem)
        if m and m.group(1) in PLAYOUT_MEDIA:
            return 13
        if m and m.group(1) in PLAYOUT_CONTROL:
            return 14
        if stem in RUNDOWN_VIEW:
            return 17
        if stem in RUNDOWN_LOGIC:
            return 10
        if stem == "RundownWidgetHelper":
            return 57
        if stem == "RundownItemFactory":
            return "57b"
        if stem == "OpenRundownFromUrlDialog":
            return 58
        if stem == "OpenRundownFromUrlDialog":
            return 58
        return None
    if d == "src/Widgets/Utils":
        return 10
    if d == "src/Widgets/Action" or d == "src/Core/Events/Action":
        return 59
    if d == "src/Widgets/Inspector":
        return 15
    if d == "src/Widgets/Library":
        return 16
    if d.startswith(("src/Widgets/Images", "src/Widgets/Stylesheets", "src/Shell")):
        return 11
    if d == "src/Widgets":
        if stem in ("Widgets", "CMakeLists"):
            return 11
        return WIDGET_ITEM.get(stem)
    if d == "src/Push":
        return 24
    if d == "src/Tests":
        return QTTEST.get(stem)
    if d.startswith("tools/php"):
        return 21
    if d == "src/CMakeModules" or path in ("src/CMakeLists.txt", "src/Packaging.cmake"):
        return 34
    if d == "tools":
        if stem in TOOLS:
            return TOOLS[stem]
        if stem.startswith("test-"):
            cpp = os.path.join(root, "tools", stem + ".cpp")
            if stem == "test-paths-stubs":
                return 22
            if os.path.exists(cpp):
                return tool_test_item(path, open(cpp, encoding="utf-8", errors="replace").read())
        return None
    return None


# What an item's PR leaves out, found by reading the PR against its files.
NOTES = {
    10: "Emits Effect::Execute; turning that into what each item type sends is items 13/14, wired up by item 28. "
        "Cross-tab gateways are answered by whoever holds all tabs (see ANALYSIS.md).",
    11: "The shell depends on caspar-panel-settings, caspar-panel-ndi, caspar-rundown, caspar-gpi, caspar-core and "
        "caspar-db. Every other panel crate is ported but not hosted yet; see 'Integration' below.",
    6: "caspar-web: cookies, Digest/NTLM/Negotiate auth and file:/data:/qrc: URLs are not ported (DIFFERENCES.md).",
}

# Ported crates whose behaviour is not reachable in the running client yet. Maintained by hand from
# caspar-ui's dependencies, the shell's queued menu commands and each crate's deps.rs stand-ins.
INTEGRATION = [
    "Inspector panel (caspar-panel-inspector) is not hosted in the shell; its deps.rs stands in for caspar-commands, caspar-core and caspar-db.",
    "caspar-ops (Shotbox, Trigger Banks, Simple Mode, Find/Replace, Readiness, Rundown Versions, Time Triggers, Watch Folders, SafeStart, KeepAwake, As-Run writer) is not hosted; deps.rs stands in for db, core, commands, rundown view and sheets.",
    "caspar-preview (Live, Preview, audio meters, loudness, presenter output, reference capture, frozen outputs) is not hosted; deps.rs stand-ins.",
    "caspar-sheets and caspar-panel-action are not hosted; caspar-sheets has deps.rs stand-ins.",
    "Rundown file I/O: New/Open/Save/Save As/Open Recent/Reload/Close, autosave and crash recovery are queued menu commands (wave-4 item 49, not started).",
    "Rundown tabs, presets import/export/save-as, item and property copy/paste through the system clipboard, split views and cross-tab gateways (wave-4 item 50, not started).",
    "caspar-repository (Open Rundown from Repository, Insert Repository Changes) is not wired into the shell.",
    "Help and Tools menus: Check for Updates, What's New, View Help, Show Log, Collect Bug Report are queued commands.",
    "Allow Remote Triggering, Lock Rundown, Disable Commands, Library Refresh and Mark as Used/Unused are queued commands.",
    "Stand-ins still in merged crates: deps.rs in caspar-panel-status, -rundown, -library, -settings, caspar-updater/src/deps, caspar-push, caspar-preview, caspar-sheets, caspar-ops, caspar-panel-inspector; fmt_f/fmt_g copies in caspar-common qt_extra.rs, caspar-panel-rundown and caspar-panel-status qt.rs.",
]

# Gaps the rules know about, with what is missing. Shown in the report.
GAP_NOTES = {}

# Files an item claims but whose behaviour no merged crate has yet (found by reading the crates).
PARTIAL = {
    "src/Shell/Mac/AppNap.mm": "App Nap is not disabled on macOS (NSActivityLatencyCritical | NSActivityUserInitiated); "
        "belongs in caspar-client (packaging PR #16 left it)",
    "src/Shell/Mac/AppNap.h": "see AppNap.mm",
}


def main():
    root = sys.argv[1]
    files = []
    for top in ("src", "tools"):
        for dirpath, dirs, names in os.walk(os.path.join(root, top)):
            dirs[:] = [x for x in dirs if x != "__pycache__"]
            files += [os.path.relpath(os.path.join(dirpath, n), root) for n in names]
    files.sort()

    by_item = defaultdict(list)
    for f in files:
        by_item[classify(f, root)].append(f)

    def lines(f):
        try:
            with open(os.path.join(root, f), "rb") as fh:
                return fh.read().count(b"\n")
        except OSError:
            return 0

    def text(f):
        return f.endswith((".cpp", ".h", ".mm", ".ui", ".py", ".php", ".sql", ".cmd", ".bat", ".ps1",
                           ".sh", ".css", ".cmake", ".txt", ".md", ".in", ".rc", ".qrc"))

    out = []
    w = out.append
    w("# Port coverage")
    w("")
    w("Every file in the C++ client's `src/` and `tools/`, mapped to the work item and crate that ports it.")
    w("Generated by `tools/coverage-audit.py` from a casparcg-client checkout; re-run it after each merge")
    w("wave and update the statuses at the top of the script. Line counts are text lines (images count 0).")
    w("")
    total_lines = sum(lines(f) for f in files if text(f))
    w(f"{len(files)} files, {total_lines:,} text lines.")
    w("")

    gaps = by_item.get(None, [])
    w("## Not yet owned by any work item")
    w("")
    if not gaps:
        w("None.")
    else:
        w("| File | Lines | What is missing |")
        w("|---|---:|---|")
        for f in gaps:
            note = GAP_NOTES.get(os.path.splitext(f)[0], "")
            w(f"| `{f}` | {lines(f) if text(f) else '-'} | {note} |")
    w("")

    w("## Claimed, but the behaviour is missing")
    w("")
    for f, why in PARTIAL.items():
        w(f"- `{f}`: {why}")
    w("")
    w("## Integration: ported but not reachable in the client")
    w("")
    for line in INTEGRATION:
        w(f"- {line}")
    w("")
    w("## By work item")
    w("")
    w("| Item | Crate / area | Status | Files | Lines |")
    w("|---|---|---|---:|---:|")
    order = [k for k in ITEMS if k in by_item]
    for k in order:
        crate, status = ITEMS[k]
        fs = by_item[k]
        n = sum(lines(f) for f in fs if text(f))
        w(f"| {k} | {crate} | {status} | {len(fs)} | {n:,} |")
    w("")
    done = sum(lines(f) for k in order if ITEMS[k][1].startswith("main") for f in by_item[k] if text(f))
    in_pr = sum(lines(f) for k in order if ITEMS[k][1].startswith("PR") for f in by_item[k] if text(f))
    w(f"Merged: {done:,} lines ({100 * done / total_lines:.1f}%). In open PRs: {in_pr:,} lines "
      f"({100 * in_pr / total_lines:.1f}%). These are source lines covered by an item, not a measure of "
      "how complete each PR is; see the per-item notes.")
    w("")

    w("## Per-item notes")
    w("")
    for k, note in NOTES.items():
        w(f"- **{k}** ({ITEMS[k][0]}): {note}")
    w("")

    w("## Not ported on purpose")
    w("")
    for f, why in NOT_PORTED.items():
        w(f"- `{f}`: {why}")
    w("")

    w("## Every file")
    w("")
    for k in order:
        crate, status = ITEMS[k]
        fs = by_item[k]
        w(f"<details><summary>Item {k}: {crate} ({status}), {len(fs)} files</summary>")
        w("")
        dirs = defaultdict(list)
        for f in fs:
            dirs[os.path.dirname(f)].append(f)
        for d, dfs in dirs.items():
            if all(not text(f) for f in dfs) and len(dfs) > 5:
                w(f"- `{d}/`: {len(dfs)} binary assets")
                continue
            for f in dfs:
                w(f"- `{f}`" + (f" ({lines(f)})" if text(f) else ""))
        w("")
        w("</details>")
        w("")
    sys.stdout.write("\n".join(out))


if __name__ == "__main__":
    main()
