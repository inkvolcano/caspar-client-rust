// What the original client does when something it reads or writes is broken
// (work item 144). Each mode is one run of this program; build.sh runs them all
// and writes crates/caspar-e2e/tests/failure_modes/golden/original.txt.
//
//   db <file>               loadDatabase + DatabaseManager::initialize, as Main.cpp
//   db-locked <file>        the same while another connection holds an exclusive lock
//   db-locked-write <file>  initialize, then a settings write while it is locked
//   fresh <file>            a new database, as the client makes one (for fixtures)
//   rundown <file>          RundownTreeWidget::openRundown's read and parseRundownXml
//   server-config <file>    ServerConfigDialog::load's read and ServerConfigXml::parse
//   qfile-full <bytes>      QFile on a full disk (/dev/full): what write() and close() say
//   db-write <file>         Main.cpp's mkpath + loadDatabase + initialize, then a
//                           settings write read back (item 299: permissions)
//
// Every message the client logs is printed as "[L] text"; a qFatal ends the run
// as it ends the client.

#include "DatabaseManager.h"
#include "ServerConfigXml.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <cstdlib>
#include <sstream>
#include <unistd.h>

QString oracleDatabaseVersion() { return QString("262"); }

static void handler(QtMsgType type, const QMessageLogContext&, const QString& message)
{
    char level = 'D';
    switch (type)
    {
        case QtDebugMsg: level = 'D'; break;
        case QtInfoMsg: level = 'I'; break;
        case QtWarningMsg: level = 'W'; break;
        case QtCriticalMsg: level = 'C'; break;
        case QtFatalMsg: level = 'F'; break;
    }
    // Debug lines (timings, hashes) are not what this is about.
    if (level == 'D')
        return;
    std::printf("[%c] %s\n", level, qPrintable(message));
    if (type == QtFatalMsg)
    {
        std::printf("(the client stops here)\n");
        std::fflush(stdout);
        _exit(0);
    }
}

// Main.cpp loadDatabase, without the folder.
static void loadDatabase(const QString& location)
{
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(location);
    if (!database.open())
        qCritical("Unable to open database");
}

// Another program holding the file: a second connection in a write transaction
// that has taken the exclusive lock.
static QSqlDatabase holdExclusiveLock(const QString& location)
{
    QSqlDatabase other = QSqlDatabase::addDatabase("QSQLITE", "other");
    other.setDatabaseName(location);
    other.open();
    QSqlQuery query(other);
    if (!query.exec("BEGIN EXCLUSIVE"))
        std::printf("(could not take the lock: %s)\n", qPrintable(query.lastError().text()));
    return other;
}

// RundownTreeBaseWidget.cpp parseRundownXml, unchanged.
static bool parseRundownXml(std::wstringstream& stream, boost::property_tree::wptree& pt, QString* problem)
{
    try
    {
        boost::property_tree::xml_parser::read_xml(stream, pt);
    }
    catch (const std::exception& e)
    {
        if (problem != nullptr)
            *problem = QString::fromUtf8(e.what());

        return false;
    }

    if (pt.count(L"items") == 0)
    {
        if (problem != nullptr)
            *problem = QString("there is no <items> element, so this is not rundown data");

        return false;
    }

    return true;
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);
    setvbuf(stdout, nullptr, _IONBF, 0);

    const QString mode = argc > 1 ? argv[1] : QString();
    const QString path = argc > 2 ? QString::fromLocal8Bit(argv[2]) : QString();

    if (mode == "fresh" || mode == "db")
    {
        loadDatabase(path);
        DatabaseManager::getInstance().initialize();
        std::printf("(initialized; Theme is \"%s\")\n",
                    qPrintable(DatabaseManager::getInstance().getConfigurationByName("Theme").getValue()));
        return 0;
    }
    if (mode == "db-write")
    {
        // Main.cpp makes the folder first and does not look at the answer.
        const bool made = QDir().mkpath(QFileInfo(path).absolutePath());
        std::printf("(folder %s)\n", made ? "there" : "could not be made");
        loadDatabase(path);
        DatabaseManager::getInstance().initialize();
        std::printf("(initialized; Theme is \"%s\")\n",
                    qPrintable(DatabaseManager::getInstance().getConfigurationByName("Theme").getValue()));
        DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "Theme", "Light"));
        std::printf("(updateConfiguration returned; Theme is \"%s\")\n",
                    qPrintable(DatabaseManager::getInstance().getConfigurationByName("Theme").getValue()));
        return 0;
    }
    if (mode == "db-locked")
    {
        QSqlDatabase other = holdExclusiveLock(path);
        loadDatabase(path);
        DatabaseManager::getInstance().initialize();
        std::printf("(initialized)\n");
        return 0;
    }
    if (mode == "db-locked-write")
    {
        loadDatabase(path);
        DatabaseManager::getInstance().initialize();
        std::printf("(initialized; Theme is \"%s\")\n",
                    qPrintable(DatabaseManager::getInstance().getConfigurationByName("Theme").getValue()));
        QSqlDatabase other = holdExclusiveLock(path);
        DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "Theme", "Light"));
        std::printf("(updateConfiguration returned; Theme is \"%s\")\n",
                    qPrintable(DatabaseManager::getInstance().getConfigurationByName("Theme").getValue()));
        return 0;
    }
    if (mode == "rundown")
    {
        // RundownTreeWidget::openRundown's read.
        QFile file(path);
        if (!file.open(QFile::ReadOnly | QIODevice::Text))
        {
            std::printf("(not opened: nothing happens)\n");
            return 0;
        }
        QString data = QString::fromUtf8(file.readAll());
        if (data.startsWith(QChar(0xFEFF)))
            data.remove(0, 1);

        std::wstringstream wstringstream;
        wstringstream << data.toStdWString();
        boost::property_tree::wptree pt;
        QString reason;
        if (!parseRundownXml(wstringstream, pt, &reason))
        {
            const QString name = QFileInfo(path).fileName();
            qWarning("Could not read rundown %s: %s", qPrintable(path), qPrintable(reason));
            std::printf("status: Could not read %s\n", qPrintable(name));
            std::printf("box: Could not open rundown | %s\n",
                        qPrintable(QString("%1 could not be read.\n\n%2").arg(name, reason).replace("\n", "\\n")));
            return 0;
        }
        int items = 0;
        QStringList types;
        for (auto& value : pt.get_child(L"items"))
        {
            if (value.first != L"item")
                continue;
            items++;
            types << QString::fromStdWString(value.second.get(L"type", L""));
        }
        std::printf("(parsed: %d top-level items: %s)\n", items, qPrintable(types.join(",")));
        return 0;
    }
    if (mode == "server-config")
    {
        // ServerConfigDialog::load for a file that is there.
        QFile file(path);
        QString text;
        if (file.open(QIODevice::ReadOnly))
            text = QString::fromUtf8(file.readAll());
        ServerConfigXml::Document document = ServerConfigXml::parse(text);
        if (document.ok)
            std::printf("(readable)\n");
        else
            std::printf("say: %s\n",
                        qPrintable(QString("The file is not readable XML (%1, line %2), so it cannot be edited here. The server cannot read it either: "
                                           "fix it in a text editor, or rename it and Reload to start from a working one.")
                                       .arg(document.error).arg(document.errorLine)));
        return 0;
    }
    if (mode == "qfile-full")
    {
        // writeAutoSaveCopy and saveRundown write with QFile, which buffers.
        const QByteArray payload(path.toInt(), 'x');
        QFile part("/dev/full");
        const bool opened = part.open(QFile::WriteOnly | QFile::Truncate);
        const qint64 written = part.write(payload);
        std::printf("open: %s; write(%d bytes) returned %lld\n", opened ? "true" : "false", int(payload.size()), written);
        part.close();
        std::printf("after close: error %d \"%s\"\n", int(part.error()), qPrintable(part.errorString()));
        return 0;
    }

    std::fprintf(stderr, "unknown mode\n");
    return 2;
}
