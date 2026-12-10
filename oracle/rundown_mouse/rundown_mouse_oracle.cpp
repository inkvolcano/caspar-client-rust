// Mouse clicks on the original's own rundown, recorded (work item 394).
// Built by build.sh against the client's libraries (widgets, core, ...): the
// real RundownTreeWidget, its RundownTreeBaseWidget and item widgets,
// nothing stubbed.
//
//   rundown_mouse_oracle <rundown.xml> <cases>
//
// Every case opens <rundown.xml> in a new RundownTreeWidget, with the focus
// on a line edit beside it, and runs its steps. The mouse goes through Qt's
// own input path (QTest on the QWindow: QWindowSystemInterface, so focus on
// press, double-click detection by time stamp and delivery to the item
// widget under the cursor are Qt's), one step at a time:
//
//   click <button> <mods> <target>
//   dclick <button> <mods> <target>
//
// <button> is left, right or middle; <mods> is -, ctrl, shift or ctrl+shift;
// <target> is a row's label (the point 60 px into the row from its left
// edge, half way down), <label>@indent (4 px from the tree's left edge, in
// the row: the indentation of a row inside a group), <label>@right (10 px
// from the row's right edge) or empty (20 px below the last row).
//
// After opening and after each step it prints:
//
//   selected=<labels in pick order> current=<label> focus=tree|other
//   expanded=<group>:<0|1>,... inspector=<label>/<commands> menu=<0|1>
//
// inspector is the last RundownItemSelectedEvent the Inspector was sent
// (its row and how many commands it carried; - before any); menu says
// whether the rundown's context menu opened (it is closed at once).
// crates/caspar-ui/tests/rundown_mouse.rs clicks the same in the Rust window
// and must print the same.

#include "DatabaseManager.h"
#include "EventManager.h"
#include "DeviceManager.h"
#include "GpiManager.h"
#include "Events/Rundown/RundownItemSelectedEvent.h"
#include "Models/LibraryModel.h"
#include "Models/DeviceModel.h"
#include "Models/ConfigurationModel.h"

#include "Commands/AbstractCommand.h"
#include "Rundown/AbstractRundownWidget.h"
#include "Rundown/RundownTreeBaseWidget.h"
#include "Rundown/RundownTreeWidget.h"

#include <QtCore/QFile>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtSql/QSqlDatabase>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMenu>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>

#include <cstdio>

static QTextStream out(stdout);

static QStringList readLines(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
    {
        fprintf(stderr, "cannot read %s\n", qPrintable(path));
        exit(2);
    }
    QStringList result;
    for (const QByteArray& line : file.readAll().split('\n'))
        result << QString::fromUtf8(line);
    return result;
}

static void settle()
{
    for (int i = 0; i < 4; i++)
    {
        QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
        QCoreApplication::processEvents();
    }
}

static QString labelOf(RundownTreeBaseWidget* tree, QTreeWidgetItem* item)
{
    if (item == nullptr)
        return "-";
    AbstractRundownWidget* widget = dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(item, 0));
    if (widget == nullptr || widget->getCommand() == nullptr)
        return "?";
    return widget->getLibraryModel()->getLabel();
}

static QList<QTreeWidgetItem*> allItems(QTreeWidget* tree)
{
    QList<QTreeWidgetItem*> items;
    for (int i = 0; i < tree->topLevelItemCount(); i++)
    {
        QTreeWidgetItem* top = tree->topLevelItem(i);
        items << top;
        for (int j = 0; j < top->childCount(); j++)
            items << top->child(j);
    }
    return items;
}

static QTreeWidgetItem* find(RundownTreeBaseWidget* tree, const QString& label)
{
    for (QTreeWidgetItem* item : allItems(tree))
        if (labelOf(tree, item) == label)
            return item;
    return nullptr;
}

struct Recorder : QObject
{
    QString inspector = "-";
    bool menu = false;

    void selected(const RundownItemSelectedEvent& event)
    {
        QString label = "?";
        if (event.getCommand() != nullptr)
        {
            AbstractRundownWidget* widget = dynamic_cast<AbstractRundownWidget*>(event.getSource());
            if (widget != nullptr)
                label = widget->getLibraryModel()->getLabel();
        }
        inspector = QString("%1/%2").arg(label).arg(event.getAllCommands().count());
    }
};

static void print(RundownTreeBaseWidget* tree, QLineEdit* other, Recorder& recorder)
{
    QStringList selected;
    for (QTreeWidgetItem* item : tree->selectedItems())
        selected << labelOf(tree, item);
    Q_UNUSED(other);
    const QString focus = QApplication::focusWidget() == tree ? "tree" : "other";
    QStringList expanded;
    for (int i = 0; i < tree->topLevelItemCount(); i++)
    {
        QTreeWidgetItem* top = tree->topLevelItem(i);
        AbstractRundownWidget* widget = dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(top, 0));
        if (widget != nullptr && widget->isGroup())
            expanded << QString("%1:%2").arg(labelOf(tree, top)).arg(top->isExpanded() ? 1 : 0);
    }
    out << "selected=" << (selected.isEmpty() ? QString("-") : selected.join(','))
        << " current=" << labelOf(tree, tree->currentItem())
        << " focus=" << focus
        << " expanded=" << expanded.join(',')
        << " inspector=" << recorder.inspector
        << " menu=" << (recorder.menu ? 1 : 0) << "\n";
    out.flush();
}

static QString step(QWidget& window, RundownTreeBaseWidget* tree, Recorder& recorder, const QString& line)
{
    const QStringList f = line.split(' ', Qt::SkipEmptyParts);
    if (f.size() != 4 || (f[0] != "click" && f[0] != "dclick"))
        return "bad step";

    Qt::MouseButton button = Qt::LeftButton;
    if (f[1] == "right")
        button = Qt::RightButton;
    else if (f[1] == "middle")
        button = Qt::MiddleButton;
    else if (f[1] != "left")
        return "bad button";

    Qt::KeyboardModifiers mods;
    if (f[2].contains("ctrl"))
        mods |= Qt::ControlModifier;
    if (f[2].contains("shift"))
        mods |= Qt::ShiftModifier;

    QWidget* viewport = tree->viewport();
    QPoint at;
    const QString target = f[3];
    if (target == "empty")
    {
        QList<QTreeWidgetItem*> items = allItems(tree);
        QRect last;
        for (QTreeWidgetItem* item : items)
        {
            QRect r = tree->visualItemRect(item);
            if (r.isValid() && r.bottom() > last.bottom())
                last = r;
        }
        at = QPoint(60, last.bottom() + 20);
    }
    else
    {
        const QString label = target.section('@', 0, 0);
        const QString where = target.section('@', 1);
        QTreeWidgetItem* item = find(tree, label);
        if (item == nullptr)
            return "no row " + label;
        const QRect r = tree->visualItemRect(item);
        if (where == "indent")
            at = QPoint(4, r.center().y());
        else if (where == "right")
            at = QPoint(r.right() - 10, r.center().y());
        else
            at = QPoint(r.left() + 60, r.center().y());
    }
    const QPoint inWindow = viewport->mapTo(&window, at);
    QWindow* handle = window.windowHandle();

    recorder.menu = false;
    // The context menu runs its own loop: close it from inside.
    QTimer closer;
    QObject::connect(&closer, &QTimer::timeout, [&recorder]() {
        if (QWidget* popup = QApplication::activePopupWidget())
        {
            recorder.menu = recorder.menu || qobject_cast<QMenu*>(popup) != nullptr;
            popup->close();
        }
    });
    closer.start(5);

    QTest::mouseMove(handle, inWindow);
    if (f[0] == "click")
        QTest::mouseClick(handle, button, mods, inWindow);
    else
        QTest::mouseDClick(handle, button, mods, inWindow);
    settle();
    // A plain move after, so no modifier stays "held" in
    // QGuiApplication::keyboardModifiers() for the next step.
    QTest::mouseMove(handle, inWindow + QPoint(1, 0));
    settle();
    closer.stop();
    return QString();
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: %s <rundown.xml> <cases>\n", argv[0]);
        return 2;
    }

    QTemporaryDir home;
    qputenv("HOME", home.path().toUtf8());
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");

    QApplication app(argc, argv);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(":memory:");
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Studio A", "127.0.0.1", 5250, "", "", "", "2.4.0",
                                                            "No", 2, "1080i5000,1080i5000", 0, 0));
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "HideWhatsNew", "true"));
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    Recorder recorder;
    QObject::connect(&EventManager::getInstance(), &EventManager::rundownItemSelected,
                     &recorder, [&recorder](const RundownItemSelectedEvent& e) { recorder.selected(e); });

    QWidget window;
    window.resize(600, 900);
    QVBoxLayout* layout = new QVBoxLayout(&window);
    QLineEdit* other = new QLineEdit(&window);
    layout->addWidget(other);
    window.show();
    window.activateWindow();
    if (!QTest::qWaitForWindowActive(&window))
        fprintf(stderr, "the window did not become active\n");
    DeviceManager::getInstance().initialize();
    settle();

    const QString rundown = QString::fromLocal8Bit(argv[1]);
    RundownTreeWidget* tab = nullptr;
    for (const QString& line : readLines(QString::fromLocal8Bit(argv[2])))
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("=== "))
        {
            if (tab != nullptr)
            {
                tab->treeWidget()->clearSelection();
                tab->treeWidget()->setCurrentItem(nullptr);
                tab->treeWidget()->removeAllItems();
                settle();
                delete tab;
                settle();
            }
            recorder.inspector = "-";
            recorder.menu = false;
            tab = new RundownTreeWidget(&window);
            layout->addWidget(tab);
            tab->show();
            tab->setActive(true);
            tab->openRundown(rundown);
            settle();
            other->setFocus();
            settle();
            out << line << "\n";
            print(tab->treeWidget(), other, recorder);
            continue;
        }
        out << "> " << line << "\n";
        const QString problem = step(window, tab->treeWidget(), recorder, line);
        if (!problem.isEmpty())
        {
            out << problem << "\n";
            continue;
        }
        print(tab->treeWidget(), other, recorder);
    }
    out.flush();
    // The managers' destructors crash at exit (see oracle/visual_inspector).
    std::_Exit(0);
}
