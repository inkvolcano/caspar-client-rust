#!/usr/bin/env python3
"""Checks that the Rust packages install what the C++ client's packages do.

    python3 -I packaging/check-parity.py <casparcg-client checkout>

Compares packaging/ (and the window icon in caspar-ui) with the original's
src/Packaging.cmake, src/Shell/CMakeLists.txt, src/Shell/Images and resources/:

- the app icon at every size (.ico, .icns, the 200 px .png) is the same file,
  and the window icon is the original's Widgets/Images/CasparCG.png;
- the Linux desktop entry and its install paths are the same;
- the macOS Info.plist has the same keys and values, apart from the version
  and minimum-system keys listed in packaging/README.md, and the same
  entitlements;
- neither side registers file types, URL schemes or MIME types, and neither
  ships an installer with shortcuts or an uninstaller on Windows (the C++
  CPack NSIS block is commented out; the release is a zip).

If the original starts doing any of these, the check fails so the port follows.
Exits 1 with one line per difference.
"""

import plistlib
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent

# Keys the Rust plist fills in on purpose (packaging/README.md, macOS).
PLIST_DIFFERENCES = {"CFBundleVersion", "CFBundleShortVersionString", "LSMinimumSystemVersion"}
# Keys that would register file types, URL schemes or services.
REGISTRATION_KEYS = {
    "CFBundleDocumentTypes",
    "CFBundleURLTypes",
    "UTExportedTypeDeclarations",
    "UTImportedTypeDeclarations",
    "NSServices",
}

problems = []


def problem(text):
    problems.append(text)


def same_bytes(ours, theirs):
    if not ours.is_file():
        problem(f"missing {ours.relative_to(ROOT)}")
    elif not theirs.is_file():
        problem(f"the original has no {theirs}")
    elif ours.read_bytes() != theirs.read_bytes():
        problem(f"{ours.relative_to(ROOT)} differs from the original's {theirs.name}")


def uncommented(text):
    return "\n".join(line.split("#", 1)[0] for line in text.splitlines())


def main(argv):
    if len(argv) != 2:
        print(__doc__.strip().splitlines()[2].strip(), file=sys.stderr)
        return 2
    orig = Path(argv[1])
    images = orig / "src/Shell/Images"
    resources = orig / "resources"
    packaging = (orig / "src/Packaging.cmake").read_text()
    live = uncommented(packaging)

    # Icons: the exe resource, the bundle icon, the deb/AppImage icon, the window icon.
    same_bytes(HERE / "windows/CasparCG.ico", images / "CasparCG.ico")
    same_bytes(HERE / "macos/CasparCG.icns", images / "CasparCG.icns")
    same_bytes(HERE / "linux/CasparCG.png", images / "CasparCG.png")
    # MainWindow::setWindowIcon and the About box use :/Graphics/Images/CasparCG.png
    # from Widgets.qrc (512 px with transparency), not the Shell picture.
    same_bytes(ROOT / "crates/caspar-ui/assets/CasparCG.png", orig / "src/Widgets/Images/CasparCG.png")

    # Linux: the same desktop entry at the same paths.
    same_bytes(HERE / "linux/casparcg-client.desktop", resources / "linux/casparcg-client.desktop")
    deb = (HERE / "linux/make-deb.sh").read_text()
    for dest in re.findall(r"INSTALL\(FILES\s+\"[^\"]*/([^/\"]+)\"\s+DESTINATION\s+(\S+?)/?\)", live, re.I):
        name, folder = dest
        path = f"$PKG/usr/{folder}/{name}"
        if path not in deb:
            problem(f"make-deb.sh does not install {name} at /usr/{folder}/ as the C++ deb does")
    if '"$PKG/usr/bin/casparcg-client"' not in deb:
        problem("make-deb.sh does not install /usr/bin/casparcg-client")
    if not re.search(r'OUTPUT_NAME\s+"casparcg-client"', (orig / "src/Shell/CMakeLists.txt").read_text()):
        problem("the original's executable is no longer called casparcg-client")
    for desktop in [HERE / "linux/casparcg-client.desktop", resources / "linux/casparcg-client.desktop"]:
        if re.search(r"^MimeType=", desktop.read_text(), re.M):
            problem(f"{desktop} registers MIME types")
    for extra in list(HERE.rglob("*.xml")) + list(resources.rglob("*.xml")):
        problem(f"{extra} may register MIME types")

    # macOS: same Info.plist apart from the listed keys, same entitlements.
    theirs = plistlib.loads((resources / "macos/Info.plist").read_bytes())
    template = (HERE / "macos/Info.plist.in").read_text()
    ours = plistlib.loads(re.sub(r"@[A-Z_]+@", "x", template).encode())
    for key in sorted(set(theirs) | set(ours)):
        if key in PLIST_DIFFERENCES:
            if key not in ours:
                problem(f"Info.plist.in lacks {key}")
            continue
        if key in REGISTRATION_KEYS:
            problem(f"Info.plist {key} registers types ({'original' if key in theirs else 'ours'})")
        if theirs.get(key) != ours.get(key):
            problem(f"Info.plist {key}: original {theirs.get(key)!r}, ours {ours.get(key)!r}")
    same_bytes(HERE / "macos/entitlements.plist", resources / "macos/entitlements.plist")

    # Windows: a zip, no installer, so no shortcuts and no uninstaller.
    if re.search(r"\bNSIS\b|\bWIX\b|\bINNOSETUP\b", live):
        problem("the original's Packaging.cmake builds a Windows installer now: port its shortcuts and uninstaller")
    for installer in ("*.nsi", "*.wxs", "*.iss"):
        for found in list(HERE.rglob(installer)) + list(orig.rglob(installer)):
            problem(f"installer script {found}: the C++ release has none")

    for line in problems:
        print(line)
    if not problems:
        print("packaging matches the original")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
