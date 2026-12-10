// The original client's LibraryWidget over a random fixture database, for the
// Library differential test (work item 366,
// crates/caspar-panel-library/tests/differential.rs).
//
//   library_differential <case-file>
//
// The case file holds one case (the format is in differential.rs): servers,
// library rows, presets and settings to put in a fresh client database, then
// the operator's steps (a filter typed and Enter pressed, a pick in the server
// filter, a sort choice). After loading and after every step the harness
// writes what the Library shows: every row of every list, column by column,
// the tool box page titles, the server filter's entries and the sort choice.
//
// Built by build.sh: this file is compiled with the client's own `shell`
// target flags and linked with every object of that target except Main.cpp,
// so DatabaseManager, DeviceManager, EventManager and LibraryWidget are the
// original's, not copies. Devices point at 127.0.0.x port 1, so nothing
// answers and the lists are exactly the fixture's rows.

#include "Global.h"
#include "DatabaseManager.h"
#include "DeviceManager.h"
#include "EventManager.h"
#include "Library/LibraryWidget.h"
#include "MediaListing.h"
#include "Models/ConfigurationModel.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtWidgets/QApplication>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QToolBox>
#include <QtWidgets/QTreeWidget>

#include <cstdio>
#include <cstdlib>

static QTextStream out(stdout);

// As oracle/library/library_oracle.cpp writes text: every invisible character
// escaped, the field separator as \p.
static QString show(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else if (c == '|') shown += "\\p";
        else if (c.unicode() < 0x20 || c.unicode() == 0x7F)
            shown += QString("\\u%1").arg(c.unicode(), 4, 16, QChar('0'));
        else shown += c;
    }
    return shown;
}

// \r \n \t \\ \p (a bar); a field that is exactly \z is SQL NULL.
static QString unescape(const QString& text)
{
    QString result;
    for (int i = 0; i < text.size(); i++)
    {
        if (text[i] == '\\' && i + 1 < text.size())
        {
            const QChar next = text[i + 1];
            if (next == 'r') { result += '\r'; i++; continue; }
            if (next == 'n') { result += '\n'; i++; continue; }
            if (next == 't') { result += '\t'; i++; continue; }
            if (next == 'p') { result += '|'; i++; continue; }
            if (next == '\\') { result += '\\'; i++; continue; }
        }
        result += text[i];
    }
    return result;
}

static QVariant field(const QString& text)
{
    if (text == "\\z")
        return QVariant(QMetaType::fromType<QString>());
    return unescape(text);
}

static QVariant number(const QString& text)
{
    if (text == "\\z")
        return QVariant(QMetaType::fromType<qlonglong>());
    return text.toLongLong();
}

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

static const int PAGES[] = {
    Library::AUDIO_PAGE_INDEX, Library::STILL_PAGE_INDEX, Library::TEMPLATE_PAGE_INDEX,
    Library::MOVIE_PAGE_INDEX, Library::DATA_PAGE_INDEX, Library::PRESET_PAGE_INDEX
};

static const char* TREES[] = {
    "treeWidgetAudio", "treeWidgetImage", "treeWidgetTemplate",
    "treeWidgetVideo", "treeWidgetData", "treeWidgetPreset"
};

static void dump(LibraryWidget& library, const QString& label)
{
    out << "== " << show(label) << "\n";

    QComboBox* devices = library.findChild<QComboBox*>("comboBoxDeviceFilter");
    QLineEdit* devicesText = library.findChild<QLineEdit*>("lineEditDeviceFilter");
    QListWidget* deviceList = qobject_cast<QListWidget*>(devices->view());
    out << "servers|" << show(devicesText->text()) << "|" << (devices->styleSheet().isEmpty() ? 0 : 1);
    for (int i = 0; i < deviceList->count(); i++)
        out << "|" << show(deviceList->item(i)->text()) << "=" << (deviceList->item(i)->checkState() == Qt::Checked ? 1 : 0);
    out << "\n";

    QLineEdit* filter = library.findChild<QLineEdit*>("lineEditFilter");
    out << "filter|" << show(filter->text()) << "|" << (filter->styleSheet().isEmpty() ? 0 : 1) << "\n";

    // The order applySort uses: the stored setting. (The original's sort
    // combo is never shown, see below.)
    out << "sort|" << MediaListing::toKey(MediaListing::fromKey(
        DatabaseManager::getInstance().getConfigurationByName("LibrarySortBy").getValue())) << "\n";

    QToolBox* toolBox = library.findChild<QToolBox*>("toolBoxLibrary");
    for (int p = 0; p < 6; p++)
    {
        QTreeWidget* tree = library.findChild<QTreeWidget*>(TREES[p]);
        const int columns = PAGES[p] == Library::PRESET_PAGE_INDEX ? 3 : 7;
        out << "page|" << show(toolBox->itemText(PAGES[p])) << "\n";
        for (int r = 0; r < tree->topLevelItemCount(); r++)
        {
            QTreeWidgetItem* item = tree->topLevelItem(r);
            out << "row";
            for (int c = 0; c < columns; c++)
                out << "|" << show(item->text(c));
            out << "\n";
        }
    }
    out.flush();
}

int main(int argc, char* argv[])
{
    if (argc < 2)
    {
        fprintf(stderr, "usage: %s <case-file>\n", argv[0]);
        return 2;
    }

    QFile file(argv[1]);
    if (!file.open(QFile::ReadOnly))
    {
        fprintf(stderr, "cannot read %s\n", argv[1]);
        return 2;
    }
    QStringList lines = QString::fromUtf8(file.readAll()).split('\n');

    QApplication application(argc, argv);

    const QString dbPath = QString("%1.s3db").arg(argv[1]);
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
    }

    QStringList steps;
    for (const QString& line : lines)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QStringList f = line.split('|');
        const QString kind = f.at(0);
        QSqlQuery sql;
        if (kind == "config")
        {
            // Through the client's own setter: DatabaseManager caches the
            // Configuration table once read.
            DatabaseManager::getInstance().updateConfiguration(
                ConfigurationModel(0, unescape(f.at(1)), unescape(f.at(2))));
        }
        else if (kind == "server")
        {
            sql.prepare("INSERT INTO Device (Id, Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
                        "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                        "VALUES(:Id, :Name, :Address, 1, '', '', '', '', :Shadow, 0, '', 0, 0, '', '', '')");
            sql.bindValue(":Id", f.at(1).toLongLong());
            sql.bindValue(":Name", field(f.at(2)));
            sql.bindValue(":Address", field(f.at(3)));
            sql.bindValue(":Shadow", field(f.at(4)));
            exec(sql);
        }
        else if (kind == "item")
        {
            sql.prepare("INSERT INTO Library (Id, Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) "
                        "VALUES(:Id, :Name, :DeviceId, :TypeId, :ThumbnailId, :Timecode, :Size, :Timestamp)");
            sql.bindValue(":Id", f.at(1).toLongLong());
            sql.bindValue(":Name", field(f.at(2)));
            sql.bindValue(":DeviceId", f.at(3).toLongLong());
            sql.bindValue(":TypeId", f.at(4).toLongLong());
            sql.bindValue(":ThumbnailId", number(f.at(5)));
            sql.bindValue(":Timecode", field(f.at(6)));
            sql.bindValue(":Size", number(f.at(7)));
            sql.bindValue(":Timestamp", field(f.at(8)));
            exec(sql);
        }
        else if (kind == "preset")
        {
            sql.prepare("INSERT INTO Preset (Id, Name, Value) VALUES(:Id, :Name, :Value)");
            sql.bindValue(":Id", f.at(1).toLongLong());
            sql.bindValue(":Name", field(f.at(2)));
            sql.bindValue(":Value", field(f.at(3)));
            exec(sql);
        }
        else if (kind == "step")
            steps << line;
    }

    // As the client starts: the Library is built, then the servers are added
    // (DeviceFilterWidget hears deviceAdded), then loadLibrary runs from its
    // zero-delay timer.
    LibraryWidget library;
    library.resize(290, 640);
    DeviceManager::getInstance().initialize();
    settle();
    dump(library, "loaded");

    QLineEdit* filter = library.findChild<QLineEdit*>("lineEditFilter");
    QComboBox* devices = library.findChild<QComboBox*>("comboBoxDeviceFilter");
    QListWidget* deviceList = qobject_cast<QListWidget*>(devices->view());

    for (const QString& step : steps)
    {
        const QStringList f = step.split('|');
        const QString what = f.at(1);
        if (what == "filter")
        {
            // Typed (or pasted) and Enter pressed.
            filter->setText(unescape(f.at(2)));
            emit filter->returnPressed();
        }
        else if (what == "server")
        {
            const int index = f.at(2).toInt();
            if (index < deviceList->count())
                emit deviceList->itemPressed(deviceList->item(index));
        }
        else if (what == "sort")
        {
            // buildSortControl gives up because the constructor has already
            // replaced the grid layout it looks for, so the original shows no
            // sort combo (DIFFERENCES.md panel-library/sort-control-shown).
            // This is what the combo's activated handler does: store the key,
            // rebuild the media lists.
            DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "LibrarySortBy", f.at(2)));
            EventManager::getInstance().fireMediaChangedEvent(MediaChangedEvent());
        }
        settle(5);
        dump(library, step.mid(5));
    }

    out.flush();
    fflush(stdout);
    database.close();
    QFile::remove(dbPath);
    // The singletons crash in their destructors outside the full client
    // (docs: visual-parity harness), so leave without running them.
    std::_Exit(0);
}
