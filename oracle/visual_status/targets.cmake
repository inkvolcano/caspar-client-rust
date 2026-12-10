# The status-panels visual oracle, defined at the end of the original
# client's top-level CMake project (see hook.cmake). Links the same libraries
# as Shell/casparcg-client.
set(CMAKE_AUTOMOC ON)
qt_add_executable(visual_status "${CMAKE_CURRENT_LIST_DIR}/visual_status.cpp")
target_include_directories(visual_status PRIVATE
    ${CMAKE_SOURCE_DIR}
    ${CMAKE_SOURCE_DIR}/Caspar
    ${CMAKE_SOURCE_DIR}/Common
    ${CMAKE_SOURCE_DIR}/Core
    ${CMAKE_SOURCE_DIR}/Gpi
    ${CMAKE_SOURCE_DIR}/Ndi
    ${CMAKE_SOURCE_DIR}/Osc
    ${CMAKE_SOURCE_DIR}/Repository
    ${CMAKE_SOURCE_DIR}/Web
    ${CMAKE_SOURCE_DIR}/Widgets
    ${CMAKE_BINARY_DIR}/Common
    ${CMAKE_BINARY_DIR}/Widgets
    ${CMAKE_BINARY_DIR}/Widgets/widgets_autogen/include
)
target_link_libraries(visual_status PRIVATE
    caspar common core gpi ndi osc repository web widgets
    Qt::Core Qt::Gui Qt::Multimedia Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat
    ${Boost_LIBRARIES} ${LIBVLC_LIBRARY} ${LIBVLCCORE_LIBRARY}
)
# The fonts the client's executable carries (Shell/CMakeLists.txt).
qt_add_resources(visual_status "visual_status_fonts"
    PREFIX "/Appearances"
    BASE "${CMAKE_SOURCE_DIR}/Shell"
    FILES
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-Bold.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-BoldItalic.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-ExtraBold.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-ExtraBoldItalic.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-Italic.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-Light.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-LightItalic.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-Regular.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-Semibold.ttf"
        "${CMAKE_SOURCE_DIR}/Shell/Fonts/OpenSans-SemiboldItalic.ttf"
)
