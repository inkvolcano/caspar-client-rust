// Where Qt 6 opens a top-level window with no position of its own
// (QPlatformWindow::initialGeometry, which the Windows and macOS platform
// plugins call when they create a window), for the C++ main window's size.
//
//   opening_oracle <cursor x> <cursor y>
//
// Run under the offscreen platform with a screen configuration file; the
// cursor is in native pixels. Prints "<x>,<y> <screen>": the native top-left
// corner of the window's inside and the screen Qt chose.
#include <QCursor>
#include <QGuiApplication>
#include <QScreen>
#include <QWindow>
#include <private/qhighdpiscaling_p.h>
#include <qpa/qplatformscreen.h>
#include <qpa/qplatformwindow.h>
#include <cstdio>
#include <cstdlib>

int main(int argc, char** argv)
{
    QGuiApplication app(argc, argv);
    const QPoint native(std::atoi(argv[1]), std::atoi(argv[2]));
    for (QScreen* screen : QGuiApplication::screens())
    {
        if (screen->handle()->geometry().contains(native))
            // Through the primary screen: each offscreen screen has a cursor
            // of its own, and QCursor::pos() reads the primary's.
            QCursor::setPos(QGuiApplication::primaryScreen(), QHighDpi::fromNativePixels(native, screen));
    }

    // MainWindow.ui: <width>1460</width> <height>950</height>, no position.
    QWindow window;
    window.resize(1460, 950);
    const QScreen* chosen = nullptr;
    const QRect rect = QPlatformWindow::initialGeometry(
        &window, QHighDpi::toNativePixels(window.geometry(), &window), 640, 480, &chosen);
    std::printf("%d,%d %s\n", rect.x(), rect.y(), chosen ? qPrintable(chosen->name()) : "-");
    return 0;
}
