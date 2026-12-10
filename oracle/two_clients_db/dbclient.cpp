// One C++ client's database, driven line by line (work item 291).
//
//   dbclient <database file>
//
// Opens the file as Main.cpp's loadDatabase does and runs the client's own,
// unchanged DatabaseManager on it. Then reads commands on stdin, one per line,
// and answers each with what the client logged and a line "." at the end:
//
//   open                  DatabaseManager::initialize()
//   get <name>            getConfigurationByName (the cached value)
//   disk <name>           getAllConfigurations()[name] (read from the file)
//   set <name> <value>    updateConfiguration
//   quit                  closes the database and ends
//
// crates/caspar-db/examples/dbclient.rs speaks the same lines for the Rust
// client, and scenario.py runs both against one file.

#include "DatabaseManager.h"

#include <QtCore/QCoreApplication>
#include <QtSql/QSqlDatabase>

#include <cstdio>
#include <iostream>
#include <string>
#include <unistd.h>

QString oracleDatabaseVersion() { return QString("262"); }

static void handler(QtMsgType type, const QMessageLogContext&, const QString& message)
{
    char level = 'D';
    switch (type)
    {
        case QtDebugMsg: return;
        case QtInfoMsg: level = 'I'; break;
        case QtWarningMsg: level = 'W'; break;
        case QtCriticalMsg: level = 'C'; break;
        case QtFatalMsg: level = 'F'; break;
    }
    std::printf("[%c] %s\n", level, qPrintable(message));
    if (type == QtFatalMsg)
    {
        std::printf("(the client stops here)\n.\n");
        std::fflush(stdout);
        _exit(0);
    }
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);
    setvbuf(stdout, nullptr, _IONBF, 0);

    {
        // Main.cpp loadDatabase.
        QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
        database.setDatabaseName(QString::fromLocal8Bit(argv[1]));
        if (!database.open())
            qCritical("Unable to open database");
    }

    std::string line;
    while (std::getline(std::cin, line))
    {
        const QStringList words = QString::fromStdString(line).split(' ', Qt::SkipEmptyParts);
        if (words.isEmpty())
            continue;
        const QString verb = words[0];
        if (verb == "open")
            DatabaseManager::getInstance().initialize();
        else if (verb == "get")
            std::printf("= %s\n", qPrintable(DatabaseManager::getInstance().getConfigurationByName(words[1]).getValue()));
        else if (verb == "disk")
            std::printf("= %s\n", qPrintable(DatabaseManager::getInstance().getAllConfigurations().value(words[1])));
        else if (verb == "set")
            DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, words[1], words.mid(2).join(' ')));
        else if (verb == "quit")
        {
            std::printf(".\n");
            QSqlDatabase::database().close();
            return 0;
        }
        else
            std::printf("(unknown command %s)\n", qPrintable(verb));
        std::printf(".\n");
    }
    return 0;
}
