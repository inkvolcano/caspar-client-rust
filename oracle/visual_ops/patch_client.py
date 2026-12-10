#!/usr/bin/env python3
"""Adds the item-187 capture hooks to a scratch C++ client checkout.

Main.cpp gets two calls that do nothing unless CASPAR_VISUAL_TARGET is set:
visualApplyFixture() after the database is initialised, and
visualSchedule(&window) after the window is shown. VisualCapture.cpp joins
the shell target. Running it twice changes nothing.

The CMake build leaves the Light style sheets out of its resources (C++
known issue 51; the qmake/.qrc build that ships has them), so Light would be
drawn as plain Fusion. They are added to the scratch checkout's resource
list so the Light pictures compare against the Light the client ships with.
"""
import pathlib
import shutil
import sys

client = pathlib.Path(sys.argv[1])
here = pathlib.Path(__file__).resolve().parent
shell = client / "src" / "Shell"
shutil.copy(here / "VisualCapture.cpp", shell / "VisualCapture.cpp")

main = shell / "Main.cpp"
text = main.read_text()
if "visualSchedule" not in text:
    decl = "void visualApplyFixture();\nvoid visualSchedule(MainWindow* window);\n\n"
    text = text.replace("int main(int argc, char* argv[])", decl + "int main(int argc, char* argv[])", 1)
    init = "    DatabaseManager::getInstance().initialize();\n"
    assert text.count(init) == 1, "initialize() call not found once"
    text = text.replace(init, init + "    visualApplyFixture();\n")
    show = "    window.show();\n"
    assert text.count(show) == 1, "window.show() not found once"
    text = text.replace(show, show + "    visualSchedule(&window);\n")
    main.write_text(text)

cmake = shell / "CMakeLists.txt"
text = cmake.read_text()
if "VisualCapture.cpp" not in text:
    text = text.replace("    Main.cpp\n)", "    Main.cpp\n    VisualCapture.cpp\n)", 1)
    assert "VisualCapture.cpp" in text
    cmake.write_text(text)
widgets = client / "src" / "Widgets" / "CMakeLists.txt"
text = widgets.read_text()
light = "".join(f'    "Stylesheets/Light/{name}.css"\n' for name in ("Default", "Extended", "Windows"))
if "Stylesheets/Light/Default.css" not in text:
    anchor = '    "Stylesheets/Flat/Windows.css"\n'
    assert text.count(anchor) == 1, "Flat/Windows.css resource line not found once"
    text = text.replace(anchor, anchor + light, 1)
    widgets.write_text(text)

print("patched", client)
