# The oracle: one executable linked like Shell/casparcg-client, plus Qt's
# private headers (the event dispatcher's timer list, for the virtual clock).
qt_add_executable(bus_oracle "${BUS_ORACLE_DIR}/bus_oracle.cpp")
add_external_dependencies(bus_oracle)
target_include_directories(bus_oracle PRIVATE
    ${CMAKE_BINARY_DIR}/Common
    ${CMAKE_SOURCE_DIR}
    ${CMAKE_SOURCE_DIR}/Caspar
    ${CMAKE_SOURCE_DIR}/Common
    ${CMAKE_SOURCE_DIR}/Core
    ${CMAKE_SOURCE_DIR}/Gpi
    ${CMAKE_SOURCE_DIR}/Osc
)
target_link_libraries(bus_oracle PRIVATE
    caspar common core gpi osc
    Qt::Core Qt::CorePrivate Qt::Gui Qt::Network Qt::Sql Qt::Widgets Qt::Core5Compat
    ${Boost_LIBRARIES} ${CMAKE_DL_LIBS}
)
