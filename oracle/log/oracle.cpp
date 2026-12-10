// Runs the original client's log message handler (src/Shell/Main.cpp,
// messageHandler and logKeepDays, cut out of the file by build.sh) with a
// fixed set of messages, in a HOME the caller chose, and prints what it wrote.
//
//   oracle <home> <keepDays> [fatal]
//
// The log folder is filled first with files named for days relative to today
// (Client_<today-40>.log and so on) so pruning can be checked; the files left
// afterwards are printed as offsets.

#include <atomic>
#include <cstdio>
#include <cstdlib>

#include <QtCore/QDate>
#include <QtCore/QDateTime>
#include <QtCore/QDebug>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QMutex>
#include <QtCore/QString>
#include <QtCore/QStringList>
#include <QtCore/QThread>

#include "LogRetention.h"

#include "handler.inc"

static const int OFFSETS[] = {-40, -31, -30, -29, -1, 1};

int main(int argc, char** argv)
{
    if (argc < 3)
        return 2;
    qputenv("HOME", argv[1]);
    const int keep = atoi(argv[2]);
    const bool fatal = argc > 3 && QByteArray(argv[3]) == "fatal";

    const QString folder = QString("%1/.CasparCG/Client/Logs").arg(QDir::homePath());
    QDir().mkpath(folder);
    const QDate today = QDate::currentDate();
    for (int offset : OFFSETS)
    {
        QFile f(QDir(folder).filePath(QString("Client_%1.log").arg(today.addDays(offset).toString("yyyy-MM-dd"))));
        f.open(QIODevice::WriteOnly);
        f.write("old\n");
    }
    for (const char* name : {"Client_bad.log", "other.txt", "client_2000-01-01.log", "Client_2000-01-01.log.bak"})
    {
        QFile f(QDir(folder).filePath(name));
        f.open(QIODevice::WriteOnly);
    }
    // Today's file already has a line: the handler appends.
    {
        QFile f(QDir(folder).filePath(QString("Client_%1.log").arg(today.toString("yyyy-MM-dd"))));
        f.open(QIODevice::WriteOnly);
        f.write("before\n");
    }

    logKeepDays = keep;
    qInstallMessageHandler(messageHandler);

    qDebug("%s", "plain debug");
    qInfo("%s", "info line");
    qWarning("%s", "a warning");
    qCritical("%s", "critical: 400 ERROR");
    qDebug("%s", "");
    qDebug("%s", "unicode \xc3\xbc\xc3\xaf \xe2\x8f\xb1 \xf0\x9f\x8e\xac");
    qDebug("%s", "two\nlines");
    qDebug("%s", "trailing newline\n");
    qDebug("%s", "carriage\r\nreturn");
    qDebug("%s", "tab\there %1 %s");
    qWarning("%s", "  leading spaces");
    if (fatal)
        qFatal("%s", "fatal: the end");

    qInstallMessageHandler(nullptr);

    QStringList left = QDir(folder).entryList(QDir::Files, QDir::Name);
    QStringList shown;
    for (const QString& name : left)
    {
        bool matched = false;
        for (int offset : OFFSETS)
            if (name == QString("Client_%1.log").arg(today.addDays(offset).toString("yyyy-MM-dd")))
            {
                shown << QString("day%1%2").arg(offset < 0 ? "" : "+").arg(offset);
                matched = true;
            }
        if (name == QString("Client_%1.log").arg(today.toString("yyyy-MM-dd")))
        {
            shown << "today";
            matched = true;
        }
        if (!matched)
            shown << name;
    }
    shown.sort();
    printf("files: %s\n", qPrintable(shown.join(' ')));
    return 0;
}
