# The harness: one executable linked like Shell/casparcg-client, with the
# Shell's fonts as resources so the Inspector renders in Open Sans.
qt_add_executable(inspector_visual "${VISUAL_HARNESS_DIR}/inspector_visual.cpp")
add_external_dependencies(inspector_visual)
target_include_directories(inspector_visual PRIVATE
    ${CMAKE_BINARY_DIR}/Common
    ${CMAKE_BINARY_DIR}/Widgets
    ${CMAKE_BINARY_DIR}/Widgets/widgets_autogen/include
    ${CMAKE_SOURCE_DIR}
    ${CMAKE_SOURCE_DIR}/Caspar
    ${CMAKE_SOURCE_DIR}/Common
    ${CMAKE_SOURCE_DIR}/Core
    ${CMAKE_SOURCE_DIR}/Gpi
    ${CMAKE_SOURCE_DIR}/Osc
    ${CMAKE_SOURCE_DIR}/Repository
    ${CMAKE_SOURCE_DIR}/Web
    ${CMAKE_SOURCE_DIR}/Widgets
)
target_link_libraries(inspector_visual PRIVATE
    caspar common core gpi ndi osc repository web widgets
    Qt::Core Qt::Gui Qt::Multimedia Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat
    ${Boost_LIBRARIES} ${LIBVLC_LIBRARY} ${LIBVLCCORE_LIBRARY}
)
file(GLOB VISUAL_FONTS "${CMAKE_SOURCE_DIR}/Shell/Fonts/*.ttf")
qt_add_resources(inspector_visual "VisualFonts" PREFIX "/Appearances" BASE "${CMAKE_SOURCE_DIR}/Shell"
    FILES ${VISUAL_FONTS})
