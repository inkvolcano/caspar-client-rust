// A stand-in for LiveRunSheet, for tools/test-server.bat and tools/test-push.bat.
//
// SheetCacheServer has called LiveRunSheet since the live run sheet arrived
// (original commit ce061586), but neither .bat was given LiveRunSheet.cpp, so in
// the original they no longer link on any platform. LiveRunSheet.cpp itself
// pulls in the rundown widgets and the database, so it is not added either.
//
// The live run sheet is reported as switched off, which is its default, so the
// server answers exactly as it did before the feature existed. Nothing here is
// ever asked for a page or a snapshot while it is off.

#include "LiveRunSheet.h"

LiveRunSheet& LiveRunSheet::getInstance()
{
    // Never constructed and never used while isEnabled() is false.
    alignas(LiveRunSheet) static char storage[sizeof(LiveRunSheet)] = { 0 };
    return *reinterpret_cast<LiveRunSheet*>(storage);
}

bool LiveRunSheet::isEnabled()
{
    return false;
}

void LiveRunSheet::setEnabled(bool)
{
}

QByteArray LiveRunSheet::page()
{
    return QByteArray();
}

QByteArray LiveRunSheet::snapshot()
{
    return QByteArray();
}
