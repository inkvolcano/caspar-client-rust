# Builds dnd_peer, the Qt side of crates/caspar-dnd/tests/macos_qt.rs
# (work item 420): a Qt window that drags and takes drops in the C++
# client's formats the way the client does (QDrag::exec(Qt::CopyAction),
# QMimeData::setData), and reads and writes the clipboard through Qt's
# pasteboard code.
#
#   cmake -S oracle/dnd_mac -B oracle/build/dnd_mac
#   cmake --build oracle/build/dnd_mac --config Release
#
# Runs on any Qt 6 platform; the test that drives it is macOS only.
cmake_minimum_required(VERSION 3.16)
project(dnd_peer CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Widgets)
add_executable(dnd_peer ${CMAKE_CURRENT_LIST_DIR}/main.cpp)
target_link_libraries(dnd_peer PRIVATE Qt6::Widgets)
