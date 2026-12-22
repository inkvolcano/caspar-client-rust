// Forced include for MSVC (see CMakeLists.txt): Visual Studio 2026's STL
// (_MSC_VER 1950 and later) no longer has the stdext checked array
// iterators that Qt 6.5.3's QT_MAKE_(UN)CHECKED_ARRAY_ITERATOR use. A plain
// pointer is what they unwrap to anyway.
#pragma once
#if defined(_MSC_VER) && _MSC_VER >= 1950
#include <cstddef>
namespace stdext {
template <class T>
inline T* make_checked_array_iterator(T* p, std::size_t) { return p; }
template <class T>
inline T* make_unchecked_array_iterator(T* p) { return p; }
} // namespace stdext
#endif
