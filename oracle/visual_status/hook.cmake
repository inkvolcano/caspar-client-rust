# Loaded by build.sh as CMAKE_PROJECT_Solution_INCLUDE: once the original
# client's top-level CMakeLists.txt has run, includes targets.cmake there, so
# the oracle links the client's own libraries unchanged. (Deferred arguments
# are expanded when the call runs, hence the variable.)
set(VISUAL_STATUS_ORACLE "${CMAKE_CURRENT_LIST_DIR}/targets.cmake")
cmake_language(DEFER DIRECTORY "${CMAKE_SOURCE_DIR}" CALL include "${VISUAL_STATUS_ORACLE}")
