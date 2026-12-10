// Auto-scroll of the rundown tree while something is dragged over it, as the
// C++ client's RundownTreeBaseWidget gets it from QAbstractItemView.
//
// The tree is set up the way RundownTreeWidget.ui and RundownTreeBaseWidget
// set theirs up (ScrollPerPixel, DragDrop, no Qt drop indicator, hidden
// header) and takes drags the way RundownTreeBaseWidget does: its
// dragEnterEvent accepts without QAbstractItemView's (so the view never enters
// DraggingState) and its dragMoveEvent calls QTreeWidget's.
//
// Reads cases from stdin and writes what the scroll bar does:
//
//   case <name> rows=<n> row=<px> size=<w>x<h> [scroll=<v>] [mode=pixel|item]
//   enter <x> <y> | move <x> <y> | leave | drop <x> <y>
//   ticks <n>       fire the auto-scroll timer up to n times, stopping when it stops
//
// The timer is fired by hand (a QTimerEvent with its id, found through the
// event dispatcher) so the output does not depend on how fast this machine is.
#include <QtCore/QAbstractEventDispatcher>
#include <QtCore/QMimeData>
#include <QtCore/QTextStream>
#include <QtGui/QDragEnterEvent>
#include <QtWidgets/QApplication>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QTreeWidget>

#include <cstdio>

class Tree : public QTreeWidget
{
public:
    explicit Tree(bool perPixel)
    {
        setVerticalScrollMode(perPixel ? QAbstractItemView::ScrollPerPixel : QAbstractItemView::ScrollPerItem);
        setDragEnabled(true);
        setDragDropMode(QAbstractItemView::DragDrop);
        setDropIndicatorShown(false);
        setRootIsDecorated(false);
        setIndentation(20);
        setHeaderHidden(true);
        header()->setDefaultSectionSize(150);
        setColumnCount(1);
    }

    void dragEnterEvent(QDragEnterEvent* event) override { event->acceptProposedAction(); }
    void dragMoveEvent(QDragMoveEvent* event) override { QTreeWidget::dragMoveEvent(event); }

    void layoutNow() { doItemsLayout(); updateGeometries(); }
};

// The auto-scroll timer: the view's only timer with a 50 or 150 ms interval.
static int autoScrollTimer(QObject* view)
{
    for (const auto& t : QAbstractEventDispatcher::instance()->registeredTimers(view))
        if (t.interval == 50 || t.interval == 150)
            return t.timerId;
    return 0;
}

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    QTextStream in(stdin);
    QTextStream out(stdout);

    Tree* tree = nullptr;
    QMimeData mime;
    mime.setData("application/rundown-item", "<items/>");

    auto settle = [&]() {
        QCoreApplication::sendPostedEvents();
        tree->layoutNow();
    };
    auto running = [&]() { return autoScrollTimer(tree) != 0; };
    auto value = [&]() { return tree->verticalScrollBar()->value(); };

    while (!in.atEnd())
    {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QStringList w = line.split(' ', Qt::SkipEmptyParts);
        const QString op = w[0];

        if (op == "case")
        {
            delete tree;
            int rows = 0, row = 0, width = 0, height = 0, scroll = 0;
            bool perPixel = true;
            for (const QString& kv : w.mid(2))
            {
                const QString k = kv.section('=', 0, 0), v = kv.section('=', 1);
                if (k == "rows") rows = v.toInt();
                else if (k == "row") row = v.toInt();
                else if (k == "size") { width = v.section('x', 0, 0).toInt(); height = v.section('x', 1).toInt(); }
                else if (k == "scroll") scroll = v.toInt();
                else if (k == "mode") perPixel = v == "pixel";
            }
            tree = new Tree(perPixel);
            for (int i = 0; i < rows; i++)
            {
                auto* item = new QTreeWidgetItem(QStringList(QString("Row %1").arg(i + 1)));
                item->setSizeHint(0, QSize(100, row));
                tree->addTopLevelItem(item);
            }
            tree->setFrameShape(QFrame::NoFrame);
            tree->resize(width, height);
            tree->show();
            settle();
            tree->verticalScrollBar()->setValue(scroll);
            out << "case " << w.value(1) << " viewport=" << tree->viewport()->width() << "x" << tree->viewport()->height()
                << " max=" << tree->verticalScrollBar()->maximum() << " page=" << tree->verticalScrollBar()->pageStep()
                << " hpage=" << tree->horizontalScrollBar()->pageStep() << " value=" << value() << "\n";
        }
        else if (op == "enter" || op == "move" || op == "drop")
        {
            const QPointF pos(w.value(1).toInt(), w.value(2).toInt());
            if (op == "enter")
            {
                QDragEnterEvent enter(pos.toPoint(), Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
                QApplication::sendEvent(tree->viewport(), &enter);
                // Qt follows every enter with a move at the same place.
                QDragMoveEvent move(pos.toPoint(), Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
                QApplication::sendEvent(tree->viewport(), &move);
            }
            else if (op == "move")
            {
                QDragMoveEvent move(pos.toPoint(), Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
                QApplication::sendEvent(tree->viewport(), &move);
            }
            else
            {
                QDropEvent drop(pos, Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
                QApplication::sendEvent(tree->viewport(), &drop);
            }
            out << line << " -> " << (running() ? "running" : "idle") << " value=" << value() << "\n";
        }
        else if (op == "leave")
        {
            QDragLeaveEvent leave;
            QApplication::sendEvent(tree->viewport(), &leave);
            out << line << " -> " << (running() ? "running" : "idle") << " value=" << value() << "\n";
        }
        else if (op == "ticks")
        {
            const int n = w.value(1).toInt();
            out << "ticks";
            for (int i = 0; i < n; i++)
            {
                const int id = autoScrollTimer(tree);
                if (id == 0)
                    break;
                QTimerEvent tick(id);
                QApplication::sendEvent(tree, &tick);
                out << " " << value();
                if (!running())
                {
                    out << " stop";
                    break;
                }
            }
            out << "\n";
        }
        out.flush();
    }
    delete tree;
    return 0;
}
