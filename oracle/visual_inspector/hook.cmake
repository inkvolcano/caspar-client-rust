# Included by the original's src/CMakeLists.txt right after its project() call
# (CMAKE_PROJECT_Solution_INCLUDE): adds the harness target once every original
# target exists (deferred to the end of that file), without touching the
# original's files.
set(VISUAL_HARNESS_DIR "${CMAKE_CURRENT_LIST_DIR}")
cmake_language(DEFER CALL include "${VISUAL_HARNESS_DIR}/harness.cmake")
