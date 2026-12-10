# Included by the original's src/CMakeLists.txt right after its project() call
# (CMAKE_PROJECT_Solution_INCLUDE): adds the oracle target once every original
# target exists, without touching the original's files.
set(BUS_ORACLE_DIR "${CMAKE_CURRENT_LIST_DIR}")
cmake_language(DEFER CALL include "${BUS_ORACLE_DIR}/harness.cmake")
