// LD_PRELOAD probe for the C++ client: PROBE_MS after start (8000 by
// default) it prints every panel of the side columns (the children of a
// QSplitter's widgets) with its geometry and size hints, on stderr. The C++
// client is not changed or rebuilt. See README.md.
#include <QtCore/QCoreApplication>
#include <QtCore/QTimer>
#include <QtWidgets/QApplication>
#include <QtGui/QScreen>
#include <QtWidgets/QSplitter>
#include <QtWidgets/QWidget>
#include <QtWidgets/QLayout>
#include <cstdio>
#include <cstdlib>

static void dump()
{
    for (QWidget* top : QApplication::topLevelWidgets()) {
        if (!top->isVisible()) continue;
        std::fprintf(stderr, "PROBE top %s %s %dx%d\n", top->metaObject()->className(),
                     qPrintable(top->objectName()), top->width(), top->height());
        // The window's minimum (what a window manager holds it to) and the
        // screen's available size (what the column scale is worked from).
        QSize min = top->minimumSize().isEmpty() ? top->minimumSizeHint() : top->minimumSize();
        std::fprintf(stderr, "PROBE topmin %dx%d\n", min.width(), min.height());
        if (top->screen() != nullptr) {
            QRect a = top->screen()->availableGeometry();
            std::fprintf(stderr, "PROBE screen %dx%d\n", a.width(), a.height());
        }
        for (QSplitter* s : top->findChildren<QSplitter*>()) {
            for (int i = 0; i < s->count(); i++) {
                QWidget* col = s->widget(i);
                QPoint cp = col->mapTo(top, QPoint(0, 0));
                std::fprintf(stderr, "PROBE col %d %s at %d,%d %dx%d min %d splitter %s\n", i, col->metaObject()->className(), cp.x(), cp.y(), col->width(), col->height(),
                             col->minimumSizeHint().width(), qPrintable(s->objectName()));
                for (QObject* o : col->children()) {
                    QWidget* w = qobject_cast<QWidget*>(o);
                    if (!w || !w->isVisible()) continue;
                    QPoint p = w->mapTo(top, QPoint(0, 0));
                    std::fprintf(stderr, "PROBE   %s '%s' at %d,%d %dx%d hint %d min %d minHint %d max %d minw %d minHintw %d vpol %d vstretch %d\n",
                                 w->metaObject()->className(), qPrintable(w->objectName()),
                                 p.x(), p.y(), w->width(), w->height(), w->sizeHint().height(),
                                 w->minimumHeight(), w->minimumSizeHint().height(), w->maximumHeight(),
                                 w->minimumWidth(), w->minimumSizeHint().width(),
                                 int(w->sizePolicy().verticalPolicy()), w->sizePolicy().verticalStretch());
                }
            }
        }
    }
}

static void start()
{
    int ms = std::getenv("PROBE_MS") ? std::atoi(std::getenv("PROBE_MS")) : 8000;
    QTimer::singleShot(ms, qApp, &dump);
}
Q_COREAPP_STARTUP_FUNCTION(start)
