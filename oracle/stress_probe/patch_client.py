#!/usr/bin/env python3
"""Adds the items 287-289 probe (StressProbe.cpp) to a scratch C++ client
checkout: one call after window.show() in Main.cpp that does nothing unless
CASPAR_PROBE_DIR is set. Running it twice changes nothing; it sits beside
oracle/visual_ops's hook in the same checkout."""
import pathlib
import shutil
import sys

client = pathlib.Path(sys.argv[1])
here = pathlib.Path(__file__).resolve().parent
shell = client / "src" / "Shell"
shutil.copy(here / "StressProbe.cpp", shell / "StressProbe.cpp")

main = shell / "Main.cpp"
text = main.read_text()
if "probeSchedule" not in text:
    text = text.replace("int main(int argc, char* argv[])",
                        "void probeSchedule(MainWindow* window);\n\nint main(int argc, char* argv[])", 1)
    show = "    window.show();\n"
    assert text.count(show) == 1, "window.show() not found once"
    text = text.replace(show, show + "    probeSchedule(&window);\n")
    main.write_text(text)

cmake = shell / "CMakeLists.txt"
text = cmake.read_text()
if "StressProbe.cpp" not in text:
    text = text.replace("    Main.cpp\n", "    Main.cpp\n    StressProbe.cpp\n", 1)
    assert "StressProbe.cpp" in text
    cmake.write_text(text)
print("patched", client)
