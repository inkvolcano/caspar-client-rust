// The names auto-save and the recent-rundowns list depend on, per operating
// system, as the original client computes them (work item 221).
//
//   names_oracle <cases>
//
// Writes crates/caspar-rundown-io/tests/golden/names.txt. A case is one line:
//
//   stem <path>     RundownTreeWidget::autoSaveStemFor(path): the recovery
//                   copy's file name, on Unix and on Windows
//   marker <path>   the first line writeAutoSaveCopy puts in front of a copy,
//                   and what autoSaveOriginalPath reads back out of it
//   line <bytes>    AutoSaveNaming::originalPathFromLine on a first line as
//                   it may be found on disk (hand-edited, damaged)
//   home <value>    HOME set to <value> (`unset` removes it): QDir::homePath(),
//                   and from it the auto-save folder
//                   (RundownWidget::autoSaveDirectory) and the database that
//                   holds the OpenRecent table (Shell/Main.cpp)
//
// Paths are written with C escapes (\\ \t \r \n \xHH, \s for a space at either
// end); the bytes are UTF-8.
//
// Common/AutoSaveNaming.h is the original header, included unchanged.
// autoSaveStemFor is two lines of RundownTreeWidget.cpp (Rundown::DEFAULT_NAME
// is "New Rundown" in Common/Global.h), transcribed below.
//
// The Windows column runs the same header on Linux after doing to the path
// what Qt's QFileSystemEntry does on Windows before QFileInfo looks at it
// (qfilesystementry.cpp, Qt 6.4): '\' becomes '/', and a name with no
// separator that starts with a drive ("C:Show.xml") loses the drive. QChar's
// letter and number tables are the same on every platform. QDir::homePath()
// is only run for Unix (Linux and macOS share qfilesystemengine_unix.cpp);
// Windows asks the shell for the profile folder and is not reproduced here.

#include <QtCore/QByteArray>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QString>
#include <QtCore/QTextStream>

#include <cstdio>
#include <cstdlib>

#include "AutoSaveNaming.h"

static QByteArray unescape(const QByteArray& text)
{
    QByteArray out;
    for (int i = 0; i < text.size(); i++)
    {
        char c = text.at(i);
        if (c != '\\' || i + 1 >= text.size())
        {
            out.append(c);
            continue;
        }
        char e = text.at(++i);
        if (e == 'n') out.append('\n');
        else if (e == 't') out.append('\t');
        else if (e == 'r') out.append('\r');
        else if (e == 's') out.append(' ');
        else if (e == 'x' && i + 2 < text.size())
        {
            out.append(char(text.mid(i + 1, 2).toInt(nullptr, 16)));
            i += 2;
        }
        else out.append(e);
    }
    return out;
}

// Bytes back to the escaped form, so the golden file is plain text.
static QByteArray escape(const QByteArray& bytes)
{
    QByteArray out;
    for (int i = 0; i < bytes.size(); i++)
    {
        unsigned char c = (unsigned char)bytes.at(i);
        bool edge = (i == 0 || i == bytes.size() - 1);
        if (c == '\\') out.append("\\\\");
        else if (c == '\n') out.append("\\n");
        else if (c == '\t') out.append("\\t");
        else if (c == '\r') out.append("\\r");
        else if (c == ' ' && edge) out.append("\\s");
        else if (c < 0x20 || c == 0x7f) out.append(QByteArray("\\x") + QByteArray::number(c, 16).rightJustified(2, '0'));
        else out.append(char(c));
    }
    return out;
}

static QString stemFor(const QString& activeRundown)
{
    if (activeRundown == QString("New Rundown"))
        return AutoSaveNaming::stemFor(QString());
    return AutoSaveNaming::stemFor(activeRundown);
}

// What QFileSystemEntry hands QFileInfo on Windows.
static QString asOnWindows(const QString& path)
{
    // QDir::fromNativeSeparators, which does nothing when built for Linux.
    QString native = path;
    native.replace(QChar('\\'), QChar('/'));
    if (!native.contains(QChar('/')) && native.size() >= 2 && native.at(1) == QChar(':'))
        return native.mid(2);
    return native;
}

int main(int argc, char** argv)
{
    if (argc != 2)
    {
        std::fprintf(stderr, "usage: names_oracle <cases>\n");
        return 2;
    }

    QFile cases(QString::fromLocal8Bit(argv[1]));
    if (!cases.open(QIODevice::ReadOnly))
        return 1;

    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);

    while (!cases.atEnd())
    {
        QByteArray line = cases.readLine();
        if (line.endsWith('\n'))
            line.chop(1);
        if (line.isEmpty() || line.startsWith('#'))
        {
            out << line << "\n";
            continue;
        }

        int space = line.indexOf(' ');
        QByteArray verb = space < 0 ? line : line.left(space);
        QByteArray argument = space < 0 ? QByteArray() : unescape(line.mid(space + 1));
        out << line << "\n";

        if (verb == "stem")
        {
            QString path = QString::fromUtf8(argument);
            QString unix = stemFor(path);
            // An empty path is DEFAULT_NAME on both, and stays empty after
            // the Windows rewrite.
            QString windows = path.isEmpty() ? unix : stemFor(asOnWindows(path));
            if (windows.isEmpty())
                windows = stemFor(QString());
            out << "  unix: " << escape(unix.toUtf8()) << "\n";
            out << "  windows: " << escape(windows.toUtf8()) << "\n";
        }
        else if (verb == "marker")
        {
            QString path = QString::fromUtf8(argument);
            QByteArray payload;
            payload.append(AutoSaveNaming::marker());
            payload.append(path.toUtf8().toPercentEncoding());
            payload.append(" -->");
            QString back = AutoSaveNaming::originalPathFromLine(payload);
            out << "  line: " << escape(payload) << "\n";
            out << "  back: " << (back.isNull() ? QByteArray("null") : "\"" + escape(back.toUtf8()) + "\"") << "\n";
        }
        else if (verb == "line")
        {
            QString back = AutoSaveNaming::originalPathFromLine(argument);
            out << "  back: " << (back.isNull() ? QByteArray("null") : "\"" + escape(back.toUtf8()) + "\"") << "\n";
        }
        else if (verb == "home")
        {
            if (argument == "unset")
                unsetenv("HOME");
            else
                setenv("HOME", argument.constData(), 1);
            QString home = QDir::homePath();
            out << "  homePath: " << escape(home.toUtf8()) << "\n";
            out << "  autosave: " << escape(QString("%1/.CasparCG/Client/AutoSave").arg(home).toUtf8()) << "\n";
            out << "  database: " << escape(QString("%1/.CasparCG/Client/Database.s3db").arg(home).toUtf8()) << "\n";
        }
        else
        {
            std::fprintf(stderr, "unknown case: %s\n", line.constData());
            return 1;
        }
    }
    return 0;
}
