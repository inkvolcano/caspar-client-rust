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
    2: ("caspar-common batch B: media, audio, templates", "started"),
    3: ("caspar-common batch C: app, layout, releases, server config", "started"),
    4: ("caspar-osc (replaces lib/oscpack)", "PR #8"),
    5: ("caspar-gpi", "main (#5)"),
    6: ("caspar-web + caspar-repository", "started"),
    7: ("caspar-db (Sql, DatabaseManager, Core/Models)", "main (#3)"),
    8: ("caspar-commands (45 command types, XML)", "started"),
    9: ("caspar-ndi (runtime-loaded SDK)", "main (#2)"),
    10: ("caspar-rundown (rundown logic without widgets)", "started"),
    11: ("caspar-ui + caspar-client (shell, MainWindow, styles, assets)", "main (#6)"),
    12: ("caspar-core (event bus, managers, events)", "started"),
    13: ("caspar-playout media items", "started"),
    14: ("caspar-playout control items", "started"),
    15: ("caspar-panel-inspector", "started"),
    16: ("caspar-panel-library", "started"),
    17: ("caspar-panel-rundown (view)", "started"),
    18: ("caspar-panel-status", "started"),
    19: ("caspar-panel-settings", "started"),
    20: ("caspar-preview (live, preview, audio)", "started"),
    21: ("caspar-sheets (+ tools/php wire format)", "started"),
    22: ("caspar-ops (simple mode, shotbox, triggers)", "started"),
    23: ("caspar-updater (updates, server mgmt, bug reports)", "started"),
    24: ("caspar-push (second binary)", "started"),
    58: ("caspar-panel-rundown open_from_url (Open Rundown from URL)", "started"),
    34: ("packaging: Windows", "backlog"),
    35: ("packaging: macOS and Linux", "backlog"),
    39: ("docs", "backlog"),
    59: ("caspar-panel-action (ActionWidget, AddActionItemEvent)", "started"),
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
    "release-notes": 39, "check-changelog": 39, "README": 39,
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
        if stem == "OpenRundownFromUrlDialog":
            return 58
        return None
    if d == "src/Widgets/Utils":
        return 10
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
    58: "Dialog, listing and download only. Host glue in RundownWidget::openRundownFromUrl (new tab with the path as "
        "tooltip, pasteXml of the data, menu and status events, RundownRepository from the db) is not done yet.",
    5: "GpiManager glue is item 12's.",
    9: "NdiSourceQuery (NDI LIST) is item 20's; NdiInputRules is item 2's. Audio playback is behind the `playback` feature.",
    11: "Bundles 3 of the 10 OpenSans weights (Bold, Regular, Semibold); the italics, Light and ExtraBold are not used yet. "
        "Panels are placeholders until item 29. PanelRegistry/PanelFit are temporary copies until item 3 merges.",
    7: "Playout::PlayoutType is a local copy until item 3 merges.",
    10: "Branch claude/project-thread-hsncch, no PR yet. Covers the logic of RundownGroupWidget (not its painting), "
        "RundownUndoCommands, AbstractRundownWidget (as a trait), AutoLoopController and ItemScheduler. It emits "
        "Effect::Execute; turning that into what each item type sends is items 13/14, wired up in item 28.",
}

# Gaps the rules know about, with what is missing. Shown in the report.
GAP_NOTES = {
    "src/Widgets/Rundown/RundownWidgetHelper": "pure helpers (formatTimecode, humanReadableDuration, formatDelay, "
        "formatDuration, timecodeToSeconds, getChannelFps) fit caspar-common; badges/styles/config cache/pixmaps "
        "fit item 17. Item 10 has only logPlayoutAction names and the channel-lock check",
    "src/Widgets/Rundown/RundownItemFactory": "item type name -> item mapping; needs a Rust registry (item 8 or 17)",
    "tools/check-all": "one command running every suite; the Rust side needs a CI equivalent",
    "tools/check-panels": "panel id -> widget check; must become a Rust test once panels are wired (item 29)",
    "tools/check-settings-tabs": "every Settings tab scrolls; a test for caspar-panel-settings",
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
