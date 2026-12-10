// Item 281: the system clipboard as the Qt client reads and writes it.
//
//   qt_clipboard set FILE   QClipboard::setText(FILE's UTF-8 text), as
//                           RundownTreeBaseWidget::copySelectedItems does, then
//                           serves it until another program takes the
//                           clipboard or 20 s pass. Prints "ready" once set.
//   qt_clipboard get        prints QClipboard::text() as UTF-8, as the
//                           client's paste reads it.
//
// Built by build.sh against the system's Qt 6 (qt6-base-dev). Runs on any Qt
// platform: xcb under Xvfb in CI, wayland with QT_QPA_PLATFORM=wayland.
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtGui/QClipboard>
#include <QtGui/QGuiApplication>

#include <cstdio>

int main(int argc, char* argv[])
{
    QGuiApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() >= 3 && args.at(1) == "set")
    {
        QFile file(args.at(2));
        if (!file.open(QIODevice::ReadOnly))
            return 2;
        const QString text = QString::fromUtf8(file.readAll());
        QClipboard* clipboard = QGuiApplication::clipboard();
        clipboard->setText(text);
        QObject::connect(clipboard, &QClipboard::dataChanged, &app, [&]() {
            if (clipboard->text() != text)
                app.quit();
        });
        QTimer::singleShot(20000, &app, &QGuiApplication::quit);
        std::fputs("ready\n", stdout);
        std::fflush(stdout);
        return app.exec();
    }
    if (args.size() >= 2 && args.at(1) == "get")
    {
        // Give the window system a moment, as a real paste comes after
        // the event loop has run.
        QTimer::singleShot(200, &app, &QGuiApplication::quit);
        app.exec();
        const QByteArray bytes = QGuiApplication::clipboard()->text().toUtf8();
        std::fwrite(bytes.constData(), 1, size_t(bytes.size()), stdout);
        return 0;
    }
    std::fputs("usage: qt_clipboard set FILE | get\n", stderr);
    return 1;
}
