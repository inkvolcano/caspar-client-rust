# Added to a checkout of the original client by build.sh: the client's own
# libraries, linked as Shell/CMakeLists.txt links casparcg-client.
cmake_minimum_required(VERSION 3.16)
project(layout_carryover LANGUAGES C CXX)
set(CMAKE_INCLUDE_CURRENT_DIR ON)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Core Gui Multimedia Network Sql Widgets Core5Compat Test)

qt_add_executable(layout_carryover layout_carryover.cpp ../Shell/Application.cpp ../Shell/Application.h)
add_external_dependencies(layout_carryover)

set(AUTOGEN_INCLUDE_DIR ${CMAKE_CURRENT_BINARY_DIR}/../Widgets/widgets_autogen/include)
target_include_directories(layout_carryover PRIVATE
    ${CMAKE_CURRENT_BINARY_DIR}/../Common
    ${CMAKE_CURRENT_BINARY_DIR}/../Widgets
    ${AUTOGEN_INCLUDE_DIR}
    ../Shell ../Caspar ../Common ../Core ../Gpi ../Osc ../Repository ../Web ../Widgets
)
target_link_libraries(layout_carryover PRIVATE
    caspar common core gpi ndi osc repository web widgets
    Qt::Core Qt::Gui Qt::Multimedia Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat Qt::Test
    ${Boost_LIBRARIES} ${LIBVLC_LIBRARY} ${LIBVLCCORE_LIBRARY}
)
