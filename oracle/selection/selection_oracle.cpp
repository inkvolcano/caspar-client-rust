// Which rows are selected and which is current after every rundown
// operation, in the original's own rundown (work item 425). Built by
// build.sh against the client's libraries (widgets, core, ...): the real
// RundownTreeWidget, its RundownTreeBaseWidget and item widgets, nothing
// stubbed.
//
//   selection_oracle <cases>
//
// A case starts with "=== name" and a new, active RundownTreeWidget in a
// window that has the focus. Each line after it is one step:
//
//   new <TYPE> <label>      a Library item added (AddRudnownItemEvent ->
//                           insertRundownItem), as a double click in the
//                           Library adds it
//   select <cur> <p>...     the rows at the paths <p> (top level "2", in a
//                           group "2.0", deeper "2.0.1") are selected in
//                           that order, then <cur> is made current without
//                           touching the selection ("-" for none)
//   key <name>              a key pressed in the rundown, with its modifiers
//                           held as an operator holds them, through Qt's
//                           own input path (QTest on the QWindow), so that
//                           QGuiApplication::keyboardModifiers() is what it
//                           is in the client while the key is handled:
//                             delete     Delete
//                             cut        Ctrl+X
//                             copy       Ctrl+C
//                             paste      Ctrl+V
//                             duplicate  Ctrl+Shift+D
//                             up         Ctrl+Up
//                             down       Ctrl+Down
//                             out        Ctrl+Left
//                             into       Ctrl+Right
//                             group      Ctrl+G
//                             ungroup    Ctrl+U
//                             undo       Ctrl+Z (Edit > Undo's shortcut)
//                             redo       Ctrl+Y (Edit > Redo's shortcut)
//                             reload     Ctrl+L (Rundown > Reload Rundown)
//   save                    the rundown is written to a file that becomes
//                           the tab's file (what Reload reads)
//   drag <p> <place>        the selected rows dragged inside the rundown and
//                           let go at the row <p> (or "-") with the drop
//                           spot <place>: before, after, into (p is the
//                           group's first row), intoempty (p is the empty
//                           group) or end; dropMimeData as dropEvent calls it
//   show <p>                Find and Replace's Show for a hit in the row <p>
//                           (FindReplaceDialog::showSelected)
//   expand <p> / collapse <p>
//                           the group at <p> opened or closed by its arrow
//
// After each step it prints the rows and the selection:
//
//   rows <A,B,Group+[C,D],E>  sel=<paths in document order>
//   pick=<paths in selectedItems() order> cur=<path>
//
// (a group's + or - is whether it is open). Paths of a row that is not
// there print as "?". crates/caspar-ui/tests/selection_differential.rs
// replays the same steps on the Rust window's rundown and must print the
// same.

#include <algorithm>

#include <QtCore/QFile>
#include <QtCore/QMimeData>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtGui/QAction>
#include <QtGui/QClipboard>
#include <QtGui/QUndoStack>
#include <QtSql/QSqlDatabase>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include "DatabaseManager.h"
#include "EventManager.h"
#include "DeviceManager.h"
#include "GpiManager.h"
#include "Models/LibraryModel.h"
#include "Models/DeviceModel.h"
#include "Models/ConfigurationModel.h"
#include "Commands/AbstractCommand.h"
#include "Rundown/AbstractRundownWidget.h"

// Everything the two headers below include, first and as it is, so that
// only those two classes are opened up.
#include "DropRules.h"
#include "Global.h"
#include "OscSubscription.h"
#include "GpiDevice.h"
#include "RepositoryDevice.h"
#include <QtWidgets/QHeaderView>
#include "Models/RepositoryChangeModel.h"
#include "Events/AddPresetItemEvent.h"
#include "Events/SaveAsPresetEvent.h"
#include "Events/Inspector/ChannelChangedEvent.h"
#include "Events/Inspector/AutoPlayChangedEvent.h"
#include "Events/Rundown/RepositoryRundownEvent.h"
#include "Events/Rundown/AddRudnownItemEvent.h"
#include "Events/Rundown/AutoPlayNextRundownItemEvent.h"
#include "Events/Rundown/AutoPlayRundownItemEvent.h"
#include "Events/Rundown/CompactViewEvent.h"
#include "Events/Rundown/ExecutePlayoutCommandEvent.h"
#include "Events/Rundown/ExecuteRundownItemEvent.h"
#include "Events/Rundown/AllowRemoteTriggeringEvent.h"
#include "Events/Rundown/RemoveItemFromAutoPlayQueueEvent.h"
#include "Events/Rundown/ClearCurrentPlayingItemEvent.h"
#include "Events/Rundown/SaveRundownEvent.h"
#include "Events/Rundown/CopyItemPropertiesEvent.h"
#include "Events/Rundown/PasteItemPropertiesEvent.h"
#include "Events/Rundown/InsertRepositoryChangesEvent.h"
#include "Events/Rundown/CurrentItemChangedEvent.h"
#include "Events/Rundown/AssignBankEvent.h"
#include "Events/Rundown/RundownItemSelectedEvent.h"
#include <functional>
#include <QtCore/QModelIndexList>
#include <QtCore/QRect>
#include <QtCore/QXmlStreamWriter>
#include <QtCore/QPointer>
#include <QtCore/QVector>
#include <QtCore/QEvent>
#include <QtCore/QMap>
#include <QtCore/QSet>
#include <QtCore/QPair>
#include <QtCore/QSharedPointer>
#include <QtGui/QDragEnterEvent>
#include <QtGui/QDropEvent>
#include <QtGui/QKeyEvent>
#include <QtGui/QMouseEvent>
#include <QtGui/QPixmap>
#include <QtWidgets/QMenu>
#include <QtWidgets/QTreeWidgetItem>
#include <QtWidgets/QWidget>
#include <QtNetwork/QNetworkReply>
#include <QtNetwork/QNetworkAccessManager>

// The drop spot, the paste offset and the tab's file are private; nothing of
// them is changed but what a drop and a save change.
#define private public
#define protected public
#include "Rundown/RundownTreeBaseWidget.h"
#include "ui_RundownTreeWidget.h"
#include "Rundown/RundownTreeWidget.h"
#undef protected
#undef private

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

static AbstractRundownWidget* widgetOf(QTreeWidget* tree, QTreeWidgetItem* item)
{
    return item == nullptr ? nullptr : dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(item, 0));
}


// Whether deleting the selected rows one by one in pick order (or the reverse)
// meets a row that a group picked before it already deleted.
static bool deletesTwice(RundownTreeBaseWidget* tree, bool reverse)
{
    QList<QTreeWidgetItem*> picked = tree->selectedItems();
    if (reverse)
        std::reverse(picked.begin(), picked.end());
    for (int i = 0; i < picked.size(); i++)
        for (int j = 0; j < i; j++)
            for (QTreeWidgetItem* up = picked[i]->parent(); up != nullptr; up = up->parent())
                if (up == picked[j])
                    return true;
    return false;
}

static QString labelOf(QTreeWidget* tree, QTreeWidgetItem* item)
{
    AbstractRundownWidget* widget = widgetOf(tree, item);
    if (widget == nullptr || widget->getLibraryModel() == nullptr)
        return "?";
    return widget->getLibraryModel()->getLabel();
}

static QTreeWidgetItem* at(QTreeWidget* tree, const QString& path)
{
    QTreeWidgetItem* item = tree->invisibleRootItem();
    for (const QString& part : path.split('.'))
    {
        bool ok = false;
        const int row = part.toInt(&ok);
        if (!ok || row < 0 || row >= item->childCount())
            return nullptr;
        item = item->child(row);
    }
    return item;
}

static QString pathOf(QTreeWidgetItem* item)
{
    if (item == nullptr)
        return "-";
    QStringList parts;
    for (QTreeWidgetItem* i = item; i != nullptr; i = i->parent())
    {
        QTreeWidgetItem* parent = i->parent();
        const int row = parent == nullptr ? (i->treeWidget() == nullptr ? -1 : i->treeWidget()->indexOfTopLevelItem(i))
                                          : parent->indexOfChild(i);
        if (row < 0)
            return "?";
        parts.prepend(QString::number(row));
    }
    return parts.join('.');
}

static QString rows(QTreeWidget* tree, QTreeWidgetItem* parent)
{
    QStringList list;
    for (int i = 0; i < parent->childCount(); i++)
    {
        QTreeWidgetItem* item = parent->child(i);
        QString text = labelOf(tree, item);
        AbstractRundownWidget* widget = widgetOf(tree, item);
        if (widget != nullptr && widget->isGroup())
            text += QString(item->isExpanded() ? "+" : "-") + "[" + rows(tree, item) + "]";
        list << text;
    }
    return list.join(',');
}

static void documentOrder(QTreeWidgetItem* parent, QList<QTreeWidgetItem*>& list)
{
    for (int i = 0; i < parent->childCount(); i++)
    {
        list << parent->child(i);
        documentOrder(parent->child(i), list);
    }
}

static void print(QTreeWidget* tree)
{
    QList<QTreeWidgetItem*> all;
    documentOrder(tree->invisibleRootItem(), all);
    const QList<QTreeWidgetItem*> selected = tree->selectedItems();
    QStringList sel;
    for (QTreeWidgetItem* item : all)
        if (selected.contains(item))
            sel << pathOf(item);
    QStringList pick;
    for (QTreeWidgetItem* item : selected)
        pick << pathOf(item);
    out << "  rows " << rows(tree, tree->invisibleRootItem())
        << " sel=" << (sel.isEmpty() ? QString("-") : sel.join(','))
        << " pick=" << (pick.isEmpty() ? QString("-") : pick.join(','))
        << " cur=" << pathOf(tree->currentItem()) << "\n";
    out.flush();
}

struct Keys
{
    Qt::Key key;
    Qt::KeyboardModifiers mods;
};

static bool keyFor(const QString& name, Keys& keys)
{
    const Qt::KeyboardModifiers ctrl = Qt::ControlModifier;
    if (name == "delete") keys = {Qt::Key_Delete, Qt::NoModifier};
    else if (name == "cut") keys = {Qt::Key_X, ctrl};
    else if (name == "copy") keys = {Qt::Key_C, ctrl};
    else if (name == "paste") keys = {Qt::Key_V, ctrl};
    else if (name == "duplicate") keys = {Qt::Key_D, ctrl | Qt::ShiftModifier};
    else if (name == "up") keys = {Qt::Key_Up, ctrl};
    else if (name == "down") keys = {Qt::Key_Down, ctrl};
    else if (name == "out") keys = {Qt::Key_Left, ctrl};
    else if (name == "into") keys = {Qt::Key_Right, ctrl};
    else if (name == "group") keys = {Qt::Key_G, ctrl};
    else if (name == "ungroup") keys = {Qt::Key_U, ctrl};
    else if (name == "undo") keys = {Qt::Key_Z, ctrl};
    else if (name == "redo") keys = {Qt::Key_Y, ctrl};
    else if (name == "reload") keys = {Qt::Key_L, ctrl};
    else return false;
    return true;
}

static DropRules::Place placeFor(const QString& name, bool& ok)
{
    ok = true;
    if (name == "before") return DropRules::Place::Before;
    if (name == "after") return DropRules::Place::After;
    if (name == "into") return DropRules::Place::Into;
    if (name == "intoempty") return DropRules::Place::IntoEmpty;
    if (name == "end") return DropRules::Place::End;
    ok = false;
    return DropRules::Place::End;
}

struct Case
{
    QWidget* window = nullptr;
    RundownTreeWidget* tab = nullptr;
    QString file;
};

static QString step(Case& c, const QString& line)
{
    const QStringList f = line.split(' ', Qt::SkipEmptyParts);
    if (f.isEmpty())
        return "bad step";
    RundownTreeWidget* tab = c.tab;
    RundownTreeBaseWidget* tree = tab->treeWidget();
    const QString op = f[0];

    if (op == "new" && f.size() == 3)
    {
        // LibraryModel(id, label, name, deviceName, type, thumbnailId, timecode)
        EventManager::getInstance().fireAddRudnownItemEvent(LibraryModel(0, f[2], f[2], "Studio A", f[1], 0, ""));
        settle();
        return QString();
    }
    if (op == "select" && f.size() >= 2)
    {
        QList<QTreeWidgetItem*> items;
        for (int i = 2; i < f.size(); i++)
        {
            QTreeWidgetItem* item = at(tree, f[i]);
            if (item == nullptr)
                return "no row";
            items << item;
        }
        QTreeWidgetItem* current = nullptr;
        if (f[1] != "-" && (current = at(tree, f[1])) == nullptr)
            return "no row";
        tree->clearSelection();
        for (QTreeWidgetItem* item : items)
            item->setSelected(true);
        tree->setCurrentItem(current, 0, QItemSelectionModel::NoUpdate);
        settle();
        return QString();
    }
    if (op == "key" && f.size() == 2)
    {
        Keys keys;
        if (!keyFor(f[1], keys))
            return "bad key";
        // Ctrl+Left on a group inside a group reads the children of the row
        // it has just taken out of the tree and crashes (known issue 95).
        QTreeWidgetItem* current = tree->currentItem();
        AbstractRundownWidget* currentWidget = widgetOf(tree, current);
        if (f[1] == "out" && current != nullptr && current->parent() != nullptr && currentWidget != nullptr &&
            currentWidget->isGroup() && current->childCount() > 0)
            return "skipped (crash)";
        // Ctrl+Up/Down on a group clones its rows one level deep: a group
        // inside it comes back empty (known issue 97). The port keeps the
        // rows; not run.
        if ((f[1] == "up" || f[1] == "down") && currentWidget != nullptr && currentWidget->isGroup())
            for (int i = 0; i < current->childCount(); i++)
                if (current->child(i)->childCount() > 0)
                    return "skipped (#97)";
        // Delete and Cut delete the selected rows in pick order, and a
        // group's rows with it: a row picked after a group it is in is
        // deleted twice (known issue 96).
        if ((f[1] == "delete" || f[1] == "cut") && deletesTwice(tree, false))
            return "skipped (crash)";
        tree->setFocus();
        settle();
        QTest::keyClick(c.window->windowHandle(), keys.key, keys.mods);
        settle();
        // A plain key after, so no modifier stays "held" in
        // QGuiApplication::keyboardModifiers() for the next step.
        QTest::keyClick(c.window->windowHandle(), Qt::Key_F35);
        settle();
        return QString();
    }
    if (op == "save" && f.size() == 1)
    {
        QFile file(c.file);
        if (!file.open(QFile::WriteOnly | QFile::Truncate))
            return "save failed";
        file.write(tree->serializeTree().toUtf8());
        file.close();
        tab->activeRundown = c.file;
        return QString();
    }
    if (op == "drag" && f.size() == 3)
    {
        bool ok = false;
        const DropRules::Place place = placeFor(f[2], ok);
        if (!ok)
            return "bad place";
        QTreeWidgetItem* item = nullptr;
        if (f[1] != "-" && (item = at(tree, f[1])) == nullptr)
            return "no row";
        // Only the spots placeFor can aim at: before or after a row, into an
        // open group with rows (the spot is its first row), into an empty group,
        // and the end below the last row.
        {
            AbstractRundownWidget* widget = item == nullptr ? nullptr : widgetOf(tree, item);
            const bool group = widget != nullptr && widget->isGroup();
            bool valid = item != nullptr;
            if (place == DropRules::Place::End)
                valid = item == nullptr;
            else if (place == DropRules::Place::Into)
                valid = item != nullptr && item->parent() != nullptr && item->parent()->isExpanded() &&
                        item->parent()->child(0) == item;
            else if (place == DropRules::Place::IntoEmpty)
                valid = group && item->childCount() == 0;
            if (!valid)
                return "no spot";
        }
        // A drag within the rundown deletes the dragged rows last picked
        // first: a row picked before a group it is in is deleted twice
        // (known issue 96).
        if (deletesTwice(tree, true))
            return "skipped (crash)";
        // A drag starts on a row, which the press selects: there is always
        // something to drag.
        if (tree->selectedItems().isEmpty())
            return "nothing dragged";
        // The port's deliberate difference (crates/caspar-ui/DIFFERENCES.md,
        // ui/several-rows-dropped-upper-half): pasteXml reads the anchor's row
        // again for each row, and the anchor moves down as rows land above
        // it, so several rows dropped before a row (or as a group's first
        // rows) landed on both sides of it. Not run.
        if ((place == DropRules::Place::Before || place == DropRules::Place::Into) &&
            tree->selectedItems().count() > 1)
            return "skipped (difference)";
        // The port's deliberate difference ui/drag-leaves-clipboard-alone:
        // the original's drag went through the clipboard (copySelectedItems),
        // so Ctrl+V after a drag pasted the dragged rows. What was copied is
        // put back after the drop, as the port leaves it.
        const QString clipboard = qApp->clipboard()->text();
        const bool wasCut = RundownTreeBaseWidget::s_isCutOperation;
        // mouseMoveEvent: the selection is copied and dragged.
        tree->copySelectedItems();
        QMimeData* mime = new QMimeData();
        mime->setData("application/rundown-item", qApp->clipboard()->text().toUtf8());
        RundownTreeBaseWidget::dragSourceWidget = tree;
        // dropEvent: the spot, dropMimeData, then the drop group opens.
        tree->dropSpot.item = item;
        tree->dropSpot.place = place;
        tree->dropMimeData(nullptr, 0, mime, Qt::CopyAction);
        if (tree->dropGroup != nullptr && tree->dropGroup->childCount() > 0)
        {
            tree->dropGroup->setExpanded(true);
            if (AbstractRundownWidget* group = widgetOf(tree, tree->dropGroup))
                group->setExpanded(true);
            tree->updateAllGroupWidgets();
        }
        tree->dropSpot = RundownTreeBaseWidget::DropSpot();
        tree->dropGroup = nullptr;
        tree->pasteOffset = 1;
        RundownTreeBaseWidget::dragSourceWidget = nullptr;
        delete mime;
        qApp->clipboard()->setText(clipboard);
        RundownTreeBaseWidget::s_isCutOperation = wasCut;
        settle();
        return QString();
    }
    if (op == "show" && f.size() == 2)
    {
        QTreeWidgetItem* item = at(tree, f[1]);
        if (item == nullptr)
            return "no row";
        // FindReplaceDialog::showSelected, from a click in its list.
        tree->setCurrentItem(item);
        tree->scrollToItem(item);
        settle();
        return QString();
    }
    if ((op == "expand" || op == "collapse") && f.size() == 2)
    {
        QTreeWidgetItem* item = at(tree, f[1]);
        AbstractRundownWidget* widget = widgetOf(tree, item);
        if (widget == nullptr || !widget->isGroup())
            return "no group";
        // The arrow: QTreeView expands the item, and RundownTreeWidget's
        // itemExpanded / itemCollapsed set the group widget to match.
        if (op == "expand")
            tree->expandItem(item);
        else
            tree->collapseItem(item);
        settle();
        return QString();
    }
    return "bad step";
}

int main(int argc, char* argv[])
{
    if (argc < 2)
    {
        fprintf(stderr, "usage: %s <cases>\n", argv[0]);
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

    QWidget window;
    window.resize(600, 900);
    QVBoxLayout* layout = new QVBoxLayout(&window);

    Case c;
    c.window = &window;
    c.file = home.filePath("rundown.xml");

    // Edit > Undo / Redo and Rundown > Reload Rundown, as window shortcuts
    // (the client's are on the main window's menus).
    QAction undo("Undo", &window);
    undo.setShortcut(QKeySequence("Ctrl+Z"));
    QObject::connect(&undo, &QAction::triggered, [&c]() { c.tab->treeWidget()->undoStack()->undo(); });
    QAction redo("Redo", &window);
    redo.setShortcut(QKeySequence("Ctrl+Y"));
    QObject::connect(&redo, &QAction::triggered, [&c]() { c.tab->treeWidget()->undoStack()->redo(); });
    QAction reload("Reload Rundown", &window);
    reload.setShortcut(QKeySequence("Ctrl+L"));
    QObject::connect(&reload, &QAction::triggered, [&c]() { c.tab->reloadRundown(); });
    window.addAction(&undo);
    window.addAction(&redo);
    window.addAction(&reload);

    window.show();
    window.activateWindow();
    if (!QTest::qWaitForWindowActive(&window))
        fprintf(stderr, "the window did not become active\n");
    DeviceManager::getInstance().initialize();
    settle();

    for (const QString& line : readLines(QString::fromLocal8Bit(argv[1])))
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("=== "))
        {
            if (c.tab != nullptr)
            {
                c.tab->treeWidget()->clearSelection();
                c.tab->treeWidget()->setCurrentItem(nullptr);
                c.tab->treeWidget()->removeAllItems();
                settle();
                delete c.tab;
                settle();
            }
            QFile::remove(c.file);
            // Each case starts with nothing copied.
            qApp->clipboard()->clear();
            RundownTreeBaseWidget::s_isCutOperation = false;
            c.tab = new RundownTreeWidget(&window);
            layout->addWidget(c.tab);
            c.tab->show();
            c.tab->setActive(true);
            c.tab->treeWidget()->setFocus();
            settle();
            out << line << "\n";
            continue;
        }
        if (c.tab == nullptr)
            continue;
        out << "> " << line << "\n";
        const QString problem = step(c, line);
        if (!problem.isEmpty())
        {
            out << problem << "\n";
            continue;
        }
        print(c.tab->treeWidget());
    }
    out.flush();
    // The managers' destructors crash at exit (see oracle/visual_inspector).
    std::_Exit(0);
}
