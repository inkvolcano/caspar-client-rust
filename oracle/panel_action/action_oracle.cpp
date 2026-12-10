// Oracle for crates/caspar-panel-action: builds the original ActionWidget.ui
// (via uic, exactly what ActionWidget's constructor does: setupUi and nothing
// else), applies a theme the way Shell/Main.cpp does on Linux, fills the list
// and prints what Qt lays out and paints.
//
//   action_oracle <client src> <theme>
#include "ui_ActionWidget.h"

#include <QApplication>
#include <QFile>
#include <QFontDatabase>
#include <QKeyEvent>
#include <QListWidget>
#include <QScrollBar>
#include <QStyle>
#include <QTabBar>
#include <QTabWidget>
#include <QTextLayout>
#include <QTextStream>

#include <cmath>

#include <cstdio>

static QString readAll(const QString& path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly))
        return QString();
    QTextStream s(&f);
    return s.readAll();
}

struct Scenario {
    const char* name;
    int width;
    int height;
    QStringList texts;
};

static void pixel(const char* field, const QImage& img, QPoint at)
{
    QRgb p = img.pixel(at);
    printf("%s %d %d %d\n", field, qRed(p), qGreen(p), qBlue(p));
}

int main(int argc, char** argv)
{
    QString src = argv[1];
    QString theme = argv[2];
    QApplication app(argc, argv);

    for (const char* face : {"Bold", "BoldItalic", "ExtraBold", "ExtraBoldItalic", "Italic", "Light",
                             "LightItalic", "Regular", "Semibold", "SemiboldItalic"})
        QFontDatabase::addApplicationFont(QString("%1/Shell/Fonts/OpenSans-%2.ttf").arg(src, face));
    app.setFont(QFont("Open Sans"));
    QString dir = QString("%1/Widgets/Stylesheets/%2/").arg(src, theme);
    QString sheet = readAll(dir + "Default.css") + readAll(dir + "Extended.css") + readAll(dir + "Linux.css");
    sheet += QString("\nQWidget { font-size: %1px; }").arg(12);
    app.setStyleSheet(sheet);

    QStringList nines;
    for (int i = 0; i < 13; ++i)
        nines << "123456789";

    QList<Scenario> scenarios = {
        {"empty", 499, 197, {}},
        {"nines-499", 499, 197, nines},
        {"nines-200", 200, 400, nines},
        {"nines-1000", 1000, 400, nines},
        {"mixed-320", 320, 400, {"A", "", "PLAY ALL CHANNELS NOW", "Stop", "Clear 1-1", "x", "Next"}},
        {"single-90", 90, 300, {"ONE", "TWO", "THREE"}},
        {"multiline-400", 400, 400, {"Top", "Two\nlines", "Three\nline\nlabel", "W", "1\n2\n3\n4", "five\nline\ntall\nlabel\nhere", "after"}},
        {"long-150", 150, 400, {"A label far wider than the whole list viewport", "B"}},
    };

    for (const Scenario& sc : scenarios) {
        QWidget w;
        Ui::ActionWidget ui;
        ui.setupUi(&w);
        for (const QString& t : sc.texts)
            ui.listWidgetAction->addItem(t);
        w.resize(sc.width, sc.height);
        w.show();
        app.processEvents();
        if (ui.listWidgetAction->count() > 0)
            ui.listWidgetAction->setCurrentRow(0);
        app.processEvents();

        printf("scenario %s %d %d\n", sc.name, sc.width, sc.height);
        QRect tab = ui.tabWidgetAction->tabBar()->tabRect(0);
        QPoint tabAt = ui.tabWidgetAction->tabBar()->mapTo(&w, tab.topLeft());
        printf("tab %s %d %d %d %d\n", qPrintable(ui.tabWidgetAction->tabText(0)), tabAt.x(), tabAt.y(), tab.width(), tab.height());
        QWidget* vp = ui.listWidgetAction->viewport();
        QPoint vpAt = vp->mapTo(&w, QPoint(0, 0));
        printf("viewport %d %d %d %d\n", vpAt.x(), vpAt.y(), vp->width(), vp->height());
        QScrollBar* vbar = ui.listWidgetAction->verticalScrollBar();
        QScrollBar* hbar = ui.listWidgetAction->horizontalScrollBar();
        printf("max_viewport %d\n", ui.listWidgetAction->maximumViewportSize().width());
        printf("scrollbar_extent %d\n", ui.listWidgetAction->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, vbar));
        printf("scroll %d %d vbar=%d hbar=%d\n", hbar->value(), vbar->value(), vbar->isVisible(), hbar->isVisible());
        for (int i = 0; i < ui.listWidgetAction->count(); ++i) {
            QListWidgetItem* item = ui.listWidgetAction->item(i);
            QRect r = ui.listWidgetAction->visualItemRect(item);
            QSize hint = ui.listWidgetAction->sizeHintForIndex(ui.listWidgetAction->model()->index(i, 0));
            // The natural width QStyledItemDelegate lays each line out at.
            QString t = item->text();
            t.replace(QLatin1Char('\n'), QChar::LineSeparator);
            QTextLayout layout(t, ui.listWidgetAction->font());
            QTextOption opt;
            opt.setWrapMode(QTextOption::NoWrap);
            layout.setTextOption(opt);
            layout.beginLayout();
            qreal widest = 0, height = 0;
            for (QTextLine line = layout.createLine(); line.isValid(); line = layout.createLine()) {
                line.setLineWidth(1e6);
                line.setPosition(QPointF(0, height));
                height += line.height();
                widest = qMax(widest, line.naturalTextWidth());
            }
            layout.endLayout();
            QString shown = item->text();
            shown.replace(QLatin1Char('\n'), QLatin1String("\\n"));
            printf("item %d text=%s text_size=%d,%d hint=%d,%d rect=%d,%d,%d,%d\n", i, qPrintable(shown),
                   (int)std::ceil(widest), (int)std::ceil(height), hint.width(), hint.height(),
                   r.x(), r.y(), r.width(), r.height());
        }

        for (int key : {int(Qt::Key_Up), int(Qt::Key_Down)}) {
            QListWidget* l = ui.listWidgetAction;
            printf("scenario_cursor %s", key == Qt::Key_Up ? "up" : "down");
            for (int i = 0; i < l->count(); ++i) {
                l->setCurrentRow(i);
                QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier);
                QApplication::sendEvent(l, &press);
                printf(" %d", l->currentRow());
            }
            printf("\n");
            l->setCurrentRow(0);
            l->verticalScrollBar()->setValue(0);
            l->horizontalScrollBar()->setValue(0);
            app.processEvents();
        }

        QColor text = ui.listWidgetAction->palette().color(QPalette::Text);
        printf("text_color %d %d %d %d\n", text.red(), text.green(), text.blue(), text.alpha());
        QColor high = ui.listWidgetAction->palette().color(QPalette::HighlightedText);
        printf("highlighted_text_color %d %d %d %d\n", high.red(), high.green(), high.blue(), high.alpha());
        QImage img = w.grab().toImage();
        pixel("list_background", img, QPoint(vpAt.x() + vp->width() - 3, vpAt.y() + vp->height() - 3));
        if (ui.listWidgetAction->count() > 1) {
            QRect r = ui.listWidgetAction->visualItemRect(ui.listWidgetAction->item(1));
            QPoint o = vpAt + r.topLeft();
            pixel("item_border", img, o + QPoint(r.width() / 2, 0));
            pixel("item_fill_top", img, o + QPoint(2, 2));
            pixel("item_fill_bottom", img, o + QPoint(2, r.height() - 3));
            QRect s = ui.listWidgetAction->visualItemRect(ui.listWidgetAction->item(0));
            QPoint so = vpAt + s.topLeft();
            pixel("selected_fill", img, so + QPoint(2, s.height() / 2));
            pixel("selected_border", img, so + QPoint(s.width() / 2, 0));
        }
    }

    // Every wrap point: one line per widget width, the item rects in content
    // coordinates (the scroll offset added back).
    QStringList sweep = {"A", "123456789", "PLAY ALL", "Stop", "1\n2\n3\n4", "Clear 1-1", "x", "Next", "LONGER LABEL HERE"};
    for (int width = 150; width <= 520; ++width) {
        QWidget w;
        Ui::ActionWidget ui;
        ui.setupUi(&w);
        for (const QString& t : sweep)
            ui.listWidgetAction->addItem(t);
        w.resize(width, 600);
        w.show();
        app.processEvents();
        QListWidget* l = ui.listWidgetAction;
        if (width == 150)
            for (int i = 0; i < l->count(); ++i) {
                QSize hint = l->sizeHintForIndex(l->model()->index(i, 0));
                printf("sweep_item %d hint=%d,%d\n", i, hint.width(), hint.height());
            }
        printf("sweep %d maxvp=%d vp=%d", width, l->maximumViewportSize().width(), l->viewport()->width());
        int dx = l->horizontalScrollBar()->value(), dy = l->verticalScrollBar()->value();
        for (int i = 0; i < l->count(); ++i) {
            QRect r = l->visualItemRect(l->item(i));
            printf(" %d,%d", r.x() + dx, r.y() + dy);
        }
        printf("\n");
        // Where Up and Down go from every tile (QListView::moveCursor through
        // the real key handling), for uneven tile sizes.
        for (int key : {int(Qt::Key_Up), int(Qt::Key_Down)}) {
            printf("cursor %d %s", width, key == Qt::Key_Up ? "up" : "down");
            for (int i = 0; i < l->count(); ++i) {
                l->setCurrentRow(i);
                QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier);
                QApplication::sendEvent(l, &press);
                printf(" %d", l->currentRow());
            }
            printf("\n");
        }
    }
    return 0;
}
