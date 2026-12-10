# The oracle: one executable linked like Shell/casparcg-client, plus Qt's
# private headers (the event dispatcher's timer list, see autoplay_oracle.cpp).
qt_add_executable(autoplay_oracle "${AUTOPLAY_ORACLE_DIR}/autoplay_oracle.cpp")
add_external_dependencies(autoplay_oracle)
target_include_directories(autoplay_oracle PRIVATE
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
target_link_libraries(autoplay_oracle PRIVATE
    caspar common core gpi ndi osc repository web widgets
    Qt::Core Qt::CorePrivate Qt::Gui Qt::Multimedia Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat
    ${Boost_LIBRARIES} ${LIBVLC_LIBRARY} ${LIBVLCCORE_LIBRARY} ${CMAKE_DL_LIBS}
)
