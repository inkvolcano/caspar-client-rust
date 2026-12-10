// Reverse compatibility oracle for files the Rust client leaves beside the
// rundowns and logs (work item 90), with the client's own header-only rules.
//
//   files_reverse versions <rundown file name> <names.txt>
//       RundownVersionsDialog's list: which files in "<rundown> versions" the
//       C++ client takes for this rundown's versions, newest first, when each
//       was saved, and which it would remove past the newest ten
//   files_reverse asrun <today yyyy-MM-dd> <keep days> <names.txt>
//       AsRunLogWriter: the day of each as-run file, and which it removes
//
// The names are what the Rust client wrote (crates/caspar-ops/tests/reverse.rs).

#include "RundownVersions.h"
#include "AsRunLog.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QTextStream>

#include <cstdio>

static QStringList names(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
    {
        fprintf(stderr, "cannot read %s\n", qPrintable(path));
        exit(2);
    }
    QStringList list;
    for (const QByteArray& line : file.readAll().split('\n'))
        if (!line.isEmpty())
            list << QString::fromUtf8(line);
    return list;
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);

    if (args.size() == 4 && args[1] == "versions")
    {
        const QString rundown = args[2];
        const QStringList files = names(args[3]);
        const QStringList versions = RundownVersions::versionsAmong(rundown, files);
        out << "versions " << versions.count() << "\n";
        for (const QString& v : versions)
            out << "  " << v << " | " << RundownVersions::versionTime(rundown, v).toString("yyyy-MM-dd HH:mm:ss") << "\n";
        const QStringList beyond = RundownVersions::beyondKept(rundown, files);
        out << "beyond kept " << beyond.count() << "\n";
        for (const QString& v : beyond)
            out << "  " << v << "\n";
        return 0;
    }
    if (args.size() == 5 && args[1] == "asrun")
    {
        const QDate today = QDate::fromString(args[2], "yyyy-MM-dd");
        const QStringList files = names(args[4]);
        for (const QString& f : files)
            out << f << " | " << AsRun::dateOf(f).toString("yyyy-MM-dd") << "\n";
        const QStringList expired = AsRun::expired(files, today, args[3].toInt());
        out << "expired " << expired.count() << "\n";
        for (const QString& f : expired)
            out << "  " << f << "\n";
        return 0;
    }
    fprintf(stderr, "usage: files_reverse versions <rundown> <names> | asrun <today> <keep> <names>\n");
    return 2;
}
