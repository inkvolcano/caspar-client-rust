// Runs the original client's own release, server-release, bug-report and
// process-control rules over tests/golden/updater_cases.txt and writes what
// they return, one line per case. crates/caspar-updater/tests/oracle.rs
// computes the same lines with the Rust port and compares.
//
// The headers are the original's, unmodified: Common/ClientRelease.h,
// Common/ServerReleases.h, Common/BugReportRules.h, and
// Widgets/ServerProcessControl.cpp (its non-Windows half, which is all the
// pure rules).
//
// Case file: one case per line, fields separated by tabs, \n \r \t \\ escaped.

#include "ClientRelease.h"
#include "ServerReleases.h"
#include "BugReportRules.h"
#include "ServerProcessControl.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QTextStream>
#include <QtCore/QTimeZone>

static QString unescape(const QString& text)
{
    QString out;
    for (int i = 0; i < text.size(); i++)
    {
        const QChar c = text.at(i);
        if (c == '\\' && i + 1 < text.size())
        {
            const QChar n = text.at(++i);
            if (n == 'n') out += '\n';
            else if (n == 'r') out += '\r';
            else if (n == 't') out += '\t';
            else out += n;
        }
        else
            out += c;
    }
    return out;
}

static QString escape(const QString& text)
{
    QString out;
    for (const QChar c : text)
    {
        if (c == '\\') out += "\\\\";
        else if (c == '\n') out += "\\n";
        else if (c == '\r') out += "\\r";
        else if (c == '\t') out += "\\t";
        else out += c;
    }
    return out;
}

static QString yes(bool value) { return value ? "true" : "false"; }

static QString version(const ClientRelease::Version& v)
{
    return QString("%1 %2 %3 %4 %5 [%6]").arg(yes(v.valid)).arg(v.major).arg(v.minor).arg(v.revision).arg(v.build).arg(v.text);
}

static QString build(const ServerReleases::Build& b)
{
    return QString("%1|%2|%3|%4|%5|%6|%7|%8|%9")
        .arg(ServerReleases::kindText(b.kind), b.version, b.title, b.branch, b.commit,
             b.date.isValid() ? (b.kind == ServerReleases::Kind::Nightly ? b.date.toString("yyyy-MM-dd HH:mm")
                                                                         : b.date.toUTC().toString("yyyy-MM-ddTHH:mm:ssZ"))
                              : QString("invalid"),
             QString::number(b.size), b.url, b.sha256)
        + "|" + b.notes;
}

static QString run(const QStringList& f)
{
    const QString name = f.at(0);
    auto a = [&f](int i) { return i < f.size() ? f.at(i) : QString(); };

    if (name == "parse") return version(ClientRelease::parse(a(1)));
    if (name == "describe") return ClientRelease::describe(ClientRelease::parse(a(1)));
    if (name == "isNewer") return yes(ClientRelease::isNewer(ClientRelease::parse(a(1)), ClientRelease::parse(a(2))));
    if (name == "choiceLabel") return ClientRelease::choiceLabel(ClientRelease::parse(a(1)), ClientRelease::parse(a(2)), a(3) == "1");
    if (name == "normaliseSource") return ClientRelease::normaliseSource(a(1));
    if (name == "isAllowedSource") return yes(ClientRelease::isAllowedSource(a(1)));
    if (name == "assetFor") return ClientRelease::assetFor(a(1), a(2).split('|'));
    if (name == "sha256For") return ClientRelease::sha256For(a(1), a(2));
    if (name == "isPlainFileName") return yes(ClientRelease::isPlainFileName(a(1)));
    if (name == "isSha256Hex") return yes(ClientRelease::isSha256Hex(a(1)));
    if (name == "parseRecord")
    {
        const ClientRelease::DownloadRecord r = ClientRelease::parseRecord(a(1));
        return QString("%1|%2|%3|%4|%5|%6").arg(yes(r.valid), r.tag, r.asset, r.sha256).arg(r.size).arg(r.when);
    }
    if (name == "recordText")
    {
        ClientRelease::DownloadRecord r;
        r.tag = a(1); r.asset = a(2); r.sha256 = a(3); r.size = a(4).toLongLong(); r.when = a(5);
        return ClientRelease::recordText(r);
    }
    if (name == "whatsNew") return ClientRelease::whatsNew(a(1));
    if (name == "whatsNewSince")
    {
        QList<ClientRelease::PublishedNotes> releases;
        for (int i = 3; i + 1 < f.size(); i += 2)
            releases.append({ ClientRelease::parse(f.at(i)), f.at(i + 1) });
        return ClientRelease::whatsNewSince(releases, ClientRelease::parse(a(1)), ClientRelease::parse(a(2)));
    }

    if (name == "versionFromTag") return ServerReleases::versionFromTag(a(1));
    if (name == "isNewerVersion") return yes(ServerReleases::isNewerVersion(a(1), a(2)));
    if (name == "listingSize") return QString::number(ServerReleases::listingSize(a(1)));
    if (name == "parseNightlyBranches") return ServerReleases::parseNightlyBranches(a(1)).join('|');
    if (name == "orderBranches") return ServerReleases::orderBranches(a(1).split('|')).join('|');
    if (name == "isRelativeConfigPath") return yes(ServerReleases::isRelativeConfigPath(a(1)));
    if (name == "configBackupName") return ServerReleases::configBackupName(QDate::fromString(a(1), "yyyy-MM-dd"));
    if (name == "carryConfig")
    {
        const ServerReleases::CarriedConfig c = ServerReleases::carryConfig(a(1), a(2));
        return c.xml + "\n--\n" + c.changed.join('\n');
    }
    if (name == "parseNightlyIndex")
    {
        QStringList out;
        for (const ServerReleases::Build& b : ServerReleases::parseNightlyIndex(a(1), a(2), a(3)))
            out << build(b) + " folder=" + ServerReleases::folderName(b);
        return out.join('\n');
    }
    if (name == "parseGitHubReleases")
    {
        QStringList out;
        const QList<ServerReleases::Build> builds = ServerReleases::parseGitHubReleases(a(1).toUtf8());
        for (const ServerReleases::Build& b : builds)
            out << build(b) + " folder=" + ServerReleases::folderName(b);
        out << "newest=" + ServerReleases::newestStable(builds).version;
        return out.join('\n');
    }

    if (name == "isSecretSetting") return yes(BugReportRules::isSecretSetting(a(1)));
    if (name == "logFileNames") return BugReportRules::logFileNames(QDate::fromString(a(1), "yyyy-MM-dd")).join('|');
    if (name == "reportFolderName") return BugReportRules::reportFolderName(QDateTime::fromString(a(1), "yyyy-MM-dd HH:mm"));
    if (name == "isClientCrashFolder") return yes(BugReportRules::isClientCrashFolder(a(1)));
    if (name == "isClientEvent") return yes(BugReportRules::isClientEvent(a(1)));
    if (name == "isClientDump") return yes(BugReportRules::isClientDump(a(1)));

    if (name == "samePath") return yes(ServerProcessControl::samePath(a(1), a(2)));
    if (name == "availabilityFor")
    {
        const ServerProcessControl::Availability s =
            ServerProcessControl::availabilityFor(a(1), a(2) == "1", a(3) == "1", a(4).toInt(), a(5).toInt());
        return QString("%1 %2 %3").arg(yes(s.canStart), yes(s.canStop), s.note);
    }

    // RepoPublisher's request bodies: QJsonDocument::Compact of an object
    // built from key/value pairs (string values).
    if (name == "jsonCompact")
    {
        QJsonObject object;
        for (int i = 1; i + 1 < f.size(); i += 2)
            object.insert(f.at(i), f.at(i + 1));
        return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
    }

    return "unknown case";
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc < 3)
        return 2;

    QFile in(QString::fromLocal8Bit(argv[1]));
    QFile outFile(QString::fromLocal8Bit(argv[2]));
    if (!in.open(QIODevice::ReadOnly) || !outFile.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return 2;

    QTextStream out(&outFile);
    for (const QString& line : QString::fromUtf8(in.readAll()).split('\n'))
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        QStringList fields;
        for (const QString& field : line.split('\t'))
            fields << unescape(field);
        out << line << "\t=>\t" << escape(run(fields)) << "\n";
    }
    return 0;
}
