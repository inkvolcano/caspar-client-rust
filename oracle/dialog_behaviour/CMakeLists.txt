# Added to a checkout of the original client by build.sh: the client's own
# libraries, linked as Shell/CMakeLists.txt links casparcg-client.
cmake_minimum_required(VERSION 3.16)
project(dialog_behaviour_oracle LANGUAGES C CXX)
set(CMAKE_INCLUDE_CURRENT_DIR ON)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Core Gui Multimedia Network Sql Widgets Core5Compat)

qt_add_executable(dialog_behaviour_oracle dialog_behaviour_oracle.cpp ../Shell/Application.cpp ../Shell/Application.h)
add_external_dependencies(dialog_behaviour_oracle)

set(AUTOGEN_INCLUDE_DIR ${CMAKE_CURRENT_BINARY_DIR}/../Widgets/widgets_autogen/include)
target_include_directories(dialog_behaviour_oracle PRIVATE
    ${CMAKE_CURRENT_BINARY_DIR}/../Common
    ${CMAKE_CURRENT_BINARY_DIR}/../Widgets
    ${AUTOGEN_INCLUDE_DIR}
    ../Shell ../Caspar ../Common ../Core ../Gpi ../Osc ../Repository ../Web ../Widgets
)
target_link_libraries(dialog_behaviour_oracle PRIVATE
    caspar common core gpi ndi osc repository web widgets
    Qt::Core Qt::Gui Qt::Multimedia Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat
    ${Boost_LIBRARIES} ${LIBVLC_LIBRARY} ${LIBVLCCORE_LIBRARY}
)
qt_add_resources(dialog_behaviour_oracle "DialogBehaviourFonts"
    PREFIX "/Appearances"
    BASE ../Shell
    FILES
        ../Shell/Fonts/OpenSans-Bold.ttf ../Shell/Fonts/OpenSans-BoldItalic.ttf
        ../Shell/Fonts/OpenSans-ExtraBold.ttf ../Shell/Fonts/OpenSans-ExtraBoldItalic.ttf
        ../Shell/Fonts/OpenSans-Italic.ttf ../Shell/Fonts/OpenSans-Light.ttf
        ../Shell/Fonts/OpenSans-LightItalic.ttf ../Shell/Fonts/OpenSans-Regular.ttf
        ../Shell/Fonts/OpenSans-Semibold.ttf ../Shell/Fonts/OpenSans-SemiboldItalic.ttf
)
