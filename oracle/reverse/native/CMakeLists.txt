# Builds settings_reverse with Qt on Windows and macOS, where QSettings' native
# format is the registry or a plist (see .github/workflows/reverse-native.yml).
#
#   cmake -S oracle/reverse/native -B build -DCLIENT_SRC=<casparcg-client>/src
cmake_minimum_required(VERSION 3.16)
project(reverse_native CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 REQUIRED COMPONENTS Core)
add_executable(settings_reverse ${CMAKE_CURRENT_LIST_DIR}/../settings_reverse.cpp)
target_include_directories(settings_reverse PRIVATE ${CLIENT_SRC}/Common)
target_link_libraries(settings_reverse PRIVATE Qt6::Core)
if(MSVC)
    # msvc_stdext.h: what Qt 6.5.3's headers need of Visual Studio 2026.
    target_compile_options(settings_reverse PRIVATE /utf-8 /Zc:__cplusplus /permissive-
        "/FI${CMAKE_CURRENT_LIST_DIR}/../../settings/differential/msvc_stdext.h")
endif()
