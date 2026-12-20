# Builds settings_differential, Qt's side of
# crates/caspar-settings/tests/differential_formats.rs (work item 171).
#
#   cmake -S oracle/settings/differential -B oracle/build/differential
#   cmake --build oracle/build/differential --config Release
#
# Needs only Qt 6 Core (Debian/Ubuntu: qt6-base-dev).
cmake_minimum_required(VERSION 3.16)
project(settings_differential CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 REQUIRED COMPONENTS Core)
add_executable(settings_differential ${CMAKE_CURRENT_LIST_DIR}/differential.cpp)
target_link_libraries(settings_differential PRIVATE Qt6::Core)
if(MSVC)
    # Visual Studio 2026 (the windows runners since December 2026) dropped
    # stdext::make_checked_array_iterator, which Qt 6.5.3's headers still
    # call; msvc_stdext.h puts back plain-pointer stand-ins.
    target_compile_options(settings_differential PRIVATE /utf-8 /Zc:__cplusplus /permissive-
        "/FI${CMAKE_CURRENT_LIST_DIR}/msvc_stdext.h")
endif()
