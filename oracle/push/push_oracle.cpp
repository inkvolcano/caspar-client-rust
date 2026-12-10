// The C++ push tool's own code, driven from a file and made to print what it
// produces: every URL and header a target builds, the byte counts it shows, the
// files it protects, Git blob names, the JSON Qt writes for commits and the
// assignments file, and the INI text QSettings writes for the saved clients.
//
//   push_oracle <cases>
//
// PushWindow.cpp and AssignmentsDialog.cpp are compiled unmodified from the
// original checkout. Private statics are opened up with the preprocessor.

#include <QtCore/QFile>
#include <QtCore/QJsonDocument>
#include <QtCore/QSettings>
#include <QtCore/QStringList>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtWidgets/QApplication>

#define private public
#define protected public
#include "Push/PushWindow.h"
#undef private
#undef protected

#include "Common/GitBlobSha.h"

static QTextStream out(stdout);

static QString show(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else shown += c;
    }
    return "[" + shown + "]";
}

// \r \n \t \\ and \xNN for a raw byte.
static QByteArray unescapeBytes(const QString& text)
{
    QByteArray bytes;
    const QByteArray utf8 = text.toUtf8();
    for (int i = 0; i < utf8.size(); i++)
    {
        if (utf8[i] == '\\' && i + 1 < utf8.size())
        {
            const char next = utf8[i + 1];
            if (next == 'r') { bytes += '\r'; i++; continue; }
            if (next == 'n') { bytes += '\n'; i++; continue; }
            if (next == 't') { bytes += '\t'; i++; continue; }
            if (next == '\\') { bytes += '\\'; i++; continue; }
            if (next == 'x' && i + 3 < utf8.size()) { bytes += char(utf8.mid(i + 2, 2).toInt(nullptr, 16)); i += 3; continue; }
        }
        bytes += utf8[i];
    }
    return bytes;
}

static QString unescape(const QString& text) { return QString::fromUtf8(unescapeBytes(text)); }

static void say(const QString& line, const QString& field, const QString& value)
{
    out << line << " :: " << field << " => " << show(value) << "\n";
}

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    if (argc < 2) return 2;

    QFile file(argv[1]);
    if (!file.open(QIODevice::ReadOnly)) return 2;

    QTemporaryDir settingsDir;
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, settingsDir.path());

    while (!file.atEnd())
    {
        const QString line = QString::fromUtf8(file.readLine()).chopped(1);
        if (line.isEmpty() || line.startsWith('#')) continue;

        const QStringList a = line.split('|');
        const QString& kind = a.at(0);

        if (kind == "target")
        {
            PushTarget t;
            t.name = a.value(2);
            t.token = "tok";
            t.readAddress(unescape(a.at(1)));
            say(line, "relay", t.relay ? "1" : "0");
            say(line, "github", t.github ? "1" : "0");
            say(line, "host", t.host);
            say(line, "port", QString::number(t.port));
            say(line, "ownerRepo", t.ownerRepo);
            say(line, "branch", t.branch);
            say(line, "api", t.api);
            say(line, "base", t.base());
            say(line, "label", t.label());
            say(line, "info", t.infoUrl());
            say(line, "canRemove", t.canRemove() ? "1" : "0");

            QNetworkRequest request;
            t.authorise(request);
            QStringList headers;
            for (const QByteArray& name : request.rawHeaderList())
                headers << QString::fromUtf8(name + ": " + request.rawHeader(name));
            say(line, "headers", headers.join("; "));
        }
        else if (kind == "urls")
        {
            PushTarget t;
            t.readAddress(unescape(a.at(1)));
            const QString pack = unescape(a.at(2));
            const QString path = unescape(a.at(3));
            say(line, "manifest", t.manifestUrl(pack));
            say(line, "upload", t.uploadUrl(pack, path));
            say(line, "remove", t.removeUrl(pack, path));
        }
        else if (kind == "bytes")
        {
            say(line, "human", PushWindow::humanBytes(a.at(1).toLongLong()));
        }
        else if (kind == "protected")
        {
            say(line, "protected", PushWindow::isProtected(unescape(a.at(1))) ? "1" : "0");
        }
        else if (kind == "blob")
        {
            say(line, "sha", gitBlobShaOf(unescapeBytes(a.at(1))));
        }
        else if (kind == "json")
        {
            // Everything after the second bar, bars included, is the document.
            const QByteArray source = unescapeBytes(line.section('|', 2));
            const QJsonDocument document = QJsonDocument::fromJson(source);
            say(line, a.at(1), QString::fromUtf8(document.toJson(
                a.at(1) == "indented" ? QJsonDocument::Indented : QJsonDocument::Compact)));
        }
        else if (kind == "ini")
        {
            // A value written the way saveSettings writes it, and the file read back.
            const QString path = settingsDir.filePath("case.ini");
            QFile::remove(path);
            {
                QSettings settings(path, QSettings::IniFormat);
                settings.setValue("source", unescape(a.at(1)));
                settings.setValue("targets", unescapeBytes(line.section('|', 2)));
            }
            QFile written(path);
            written.open(QIODevice::ReadOnly);
            say(line, "file", QString::fromUtf8(written.readAll()));
        }
    }

    out.flush();
    return 0;
}
