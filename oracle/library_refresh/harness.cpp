// What the original client's Library keeps across a refresh (work item 427,
// crates/caspar-panel-library/src/refresh_tests.rs).
//
//   library_refresh > crates/caspar-panel-library/tests/golden/library_refresh.golden
//
// The original's own LibraryWidget, DatabaseManager and EventManager over a
// fixed fixture (one server, 300 clips, 60 images, 40 templates, 12 stored
// data rows, 8 presets). A script of operator moves and refreshes runs on it;
// after each step the harness writes, for every list, what is selected, the
// current row, the first row in view, the scroll bar and the row count, plus
// the open page, the search text, the Tools tree's expanded categories and
// which widget has keyboard focus.
//
// A "refresh" is what LibraryManager does when a server's lists come back:
// the database rows change and MediaChanged / TemplateChanged / DataChanged
// fire, but only for the lists that changed (LibraryManager::mediaChanged
// etc.); deviceRemoved fires all three; the thumbnail worker fires
// MediaChanged when it ends even when nothing changed.
//
// Built by build.sh, linked with the client's `shell` target objects like
// oracle/library_differential.

#include "Global.h"
#include "DatabaseManager.h"
#include "DeviceManager.h"
#include "EventManager.h"
#include "Library/LibraryWidget.h"
#include "Models/ConfigurationModel.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QToolBox>
#include <QtWidgets/QTreeWidget>

#include <cstdio>
#include <cstdlib>

static QTextStream out(stdout);

static void exec(QSqlQuery& sql)
{
    if (!sql.exec())
    {
        fprintf(stderr, "fixture: %s: %s\n", qPrintable(sql.lastQuery()), qPrintable(sql.lastError().text()));
        std::_Exit(3);
    }
}

static void settle(int ms = 30)
{
    QElapsedTimer t;
    t.start();
    do
        QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
    while (t.elapsed() < ms);
}

enum { AUDIO = 1, DATA = 2, MOVIE = 3, STILL = 4, TEMPLATE = 5 };

static int nextId = 1;

static void item(const QString& name, int type)
{
    QSqlQuery sql;
    sql.prepare("INSERT INTO Library (Id, Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) "
                "VALUES(:Id, :Name, 1, :TypeId, 0, '00:00:10:00', 0, '')");
    sql.bindValue(":Id", nextId++);
    sql.bindValue(":Name", name);
    sql.bindValue(":TypeId", type);
    exec(sql);
}

static void removeItem(const QString& name)
{
    QSqlQuery sql;
    sql.prepare("DELETE FROM Library WHERE Name = :Name");
    sql.bindValue(":Name", name);
    exec(sql);
}

static void preset(const QString& name)
{
    QSqlQuery sql;
    sql.prepare("INSERT INTO Preset (Id, Name, Value) VALUES(:Id, :Name, '<items/>')");
    sql.bindValue(":Id", nextId++);
    sql.bindValue(":Name", name);
    exec(sql);
}

static const char* NAMES[] = { "tools", "audio", "images", "templates", "videos", "data", "presets" };
static const char* TREES[] = {
    "treeWidgetTool", "treeWidgetAudio", "treeWidgetImage", "treeWidgetTemplate",
    "treeWidgetVideo", "treeWidgetData", "treeWidgetPreset"
};
static const int PAGES[] = {
    Library::TOOLS_PAGE_INDEX, Library::AUDIO_PAGE_INDEX, Library::STILL_PAGE_INDEX, Library::TEMPLATE_PAGE_INDEX,
    Library::MOVIE_PAGE_INDEX, Library::DATA_PAGE_INDEX, Library::PRESET_PAGE_INDEX
};

static LibraryWidget* library;

static QTreeWidget* tree(int p) { return library->findChild<QTreeWidget*>(TREES[p]); }

static int pageOf(const QString& name)
{
    for (int p = 0; p < 7; p++)
        if (name == NAMES[p])
            return p;
    fprintf(stderr, "no page %s\n", qPrintable(name));
    std::_Exit(3);
}

static QTreeWidgetItem* row(int p, const QString& name)
{
    const QList<QTreeWidgetItem*> found = tree(p)->findItems(name, Qt::MatchExactly | Qt::MatchRecursive);
    if (found.isEmpty())
    {
        fprintf(stderr, "no row %s in %s\n", qPrintable(name), NAMES[p]);
        std::_Exit(3);
    }
    return found.first();
}

static QString nameOf(QTreeWidgetItem* item) { return item == nullptr ? QString("-") : item->text(0); }

static void dump(const QString& label)
{
    out << "== " << label << "\n";
    QToolBox* toolBox = library->findChild<QToolBox*>("toolBoxLibrary");
    int open = 0;
    for (int p = 0; p < 7; p++)
        if (PAGES[p] == toolBox->currentIndex())
            open = p;
    out << "page|" << NAMES[open] << "\n";
    out << "filter|" << library->findChild<QLineEdit*>("lineEditFilter")->text() << "\n";

    QWidget* focus = QApplication::focusWidget();
    out << "focus|" << (focus == nullptr ? QString("-") : focus->objectName()) << "\n";

    for (int p = 0; p < 7; p++)
    {
        QTreeWidget* t = tree(p);
        QStringList selected;
        for (QTreeWidgetItem* item : t->selectedItems())
            selected << item->text(0);
        selected.sort();
        // The top row is only known for a list that has been laid out, which
        // the tool box does for the open page.
        const bool shown = t->isVisible();
        out << NAMES[p] << "|rows=" << t->topLevelItemCount()
            << "|current=" << nameOf(t->currentItem())
            << "|selected=" << (selected.isEmpty() ? QString("-") : selected.join(","))
            << "|top=" << (shown ? nameOf(t->itemAt(1, 1)) : QString("hidden"))
            << "|scroll=" << t->verticalScrollBar()->value();
        if (p == 0)
        {
            QStringList collapsed;
            for (int i = 0; i < t->topLevelItemCount(); i++)
                if (!t->topLevelItem(i)->isExpanded())
                    collapsed << t->topLevelItem(i)->text(0);
            out << "|collapsed=" << (collapsed.isEmpty() ? QString("-") : collapsed.join(","));
        }
        out << "\n";
    }
    out.flush();
}

int main(int argc, char* argv[])
{
    QApplication application(argc, argv);

    const QString dbPath = QString("%1/library_refresh.s3db").arg(QDir::tempPath());
    QFile::remove(dbPath);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(dbPath);
    if (!database.open())
        qFatal("cannot open %s", qPrintable(dbPath));
    DatabaseManager::getInstance().initialize();
    EventManager::getInstance().initialize();

    {
        QSqlQuery sql;
        sql.exec("DELETE FROM Device");
        sql.exec("DELETE FROM Library");
        sql.exec("DELETE FROM Preset");
        sql.prepare("INSERT INTO Device (Id, Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
                    "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                    "VALUES(1, 'Server', '127.0.0.9', 1, '', '', '', '', 'No', 0, '', 0, 0, '', '', '')");
        exec(sql);
    }
    for (int i = 0; i < 300; i++)
        item(QString("CLIP%1").arg(i, 3, 10, QChar('0')), MOVIE);
    for (int i = 0; i < 60; i++)
        item(QString("IMAGE%1").arg(i, 2, 10, QChar('0')), STILL);
    for (int i = 0; i < 40; i++)
        item(QString("TEMPLATE%1").arg(i, 2, 10, QChar('0')), TEMPLATE);
    for (int i = 0; i < 12; i++)
        item(QString("DATA%1").arg(i, 2, 10, QChar('0')), DATA);
    for (int i = 0; i < 8; i++)
        preset(QString("PRESET%1").arg(i));

    library = new LibraryWidget();
    library->resize(290, 640);
    library->show();
    library->activateWindow();
    QApplication::setActiveWindow(library);
    DeviceManager::getInstance().initialize();
    settle(100);
    dump("loaded");

    QFile script(argc > 1 ? argv[1] : ":/none");
    QStringList steps;
    if (argc > 1 && script.open(QFile::ReadOnly))
        steps = QString::fromUtf8(script.readAll()).split('\n');

    QToolBox* toolBox = library->findChild<QToolBox*>("toolBoxLibrary");
    QLineEdit* filter = library->findChild<QLineEdit*>("lineEditFilter");
    for (const QString& line : steps)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QStringList f = line.split('|');
        const QString what = f.at(0);
        if (what == "page")
        {
            toolBox->setCurrentIndex(PAGES[pageOf(f.at(1))]);
        }
        else if (what == "click")
        {
            // A plain click: current, selected alone, focus.
            QTreeWidget* t = tree(pageOf(f.at(1)));
            t->setFocus();
            t->setCurrentItem(row(pageOf(f.at(1)), f.at(2)), 0, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
        }
        else if (what == "ctrl-click")
        {
            QTreeWidget* t = tree(pageOf(f.at(1)));
            t->setCurrentItem(row(pageOf(f.at(1)), f.at(2)), 0, QItemSelectionModel::Toggle | QItemSelectionModel::Rows);
        }
        else if (what == "top")
        {
            // Scrolled so this row is the first in view.
            tree(pageOf(f.at(1)))->scrollToItem(row(pageOf(f.at(1)), f.at(2)), QAbstractItemView::PositionAtTop);
        }
        else if (what == "bottom")
        {
            QTreeWidget* t = tree(pageOf(f.at(1)));
            t->verticalScrollBar()->setValue(t->verticalScrollBar()->maximum());
        }
        else if (what == "collapse")
        {
            // A click on the category row: it becomes current, then
            // toggleExpandItem (itemClicked) closes it and clears the selection.
            QTreeWidget* t = tree(0);
            t->setFocus();
            QTreeWidgetItem* category = row(0, f.at(1));
            t->setCurrentItem(category, 0, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
            emit t->itemClicked(category, 0);
        }
        else if (what == "filter")
        {
            filter->setText(f.at(1));
            emit filter->returnPressed();
        }
        else if (what == "add")
        {
            item(f.at(1), f.at(2).toInt());
        }
        else if (what == "remove")
        {
            removeItem(f.at(1));
        }
        else if (what == "fire")
        {
            for (const QString& event : f.mid(1))
            {
                if (event == "media")
                    EventManager::getInstance().fireMediaChangedEvent(MediaChangedEvent());
                else if (event == "template")
                    EventManager::getInstance().fireTemplateChangedEvent(TemplateChangedEvent());
                else if (event == "data")
                    EventManager::getInstance().fireDataChangedEvent(DataChangedEvent());
                else if (event == "preset")
                    EventManager::getInstance().firePresetChangedEvent(PresetChangedEvent());
            }
        }
        else
        {
            fprintf(stderr, "unknown step %s\n", qPrintable(line));
            std::_Exit(3);
        }
        settle(30);
        if (what != "add" && what != "remove")
            dump(line);
    }

    out.flush();
    fflush(stdout);
    database.close();
    QFile::remove(dbPath);
    std::_Exit(0);
}
