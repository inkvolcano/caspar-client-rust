// Replays oracle/ops_differential/cases.jsonl (random, seeded, from
// gen_cases.py) through the original client's show-operation rules and
// writers, one JSON array of answers per case, in case order. Run by build.sh
// with TZ=UTC; crates/caspar-ops/tests/differential.rs replays the same cases
// through the port and compares.
//
//   ops_differential_oracle <cases.jsonl> <scratch folder>
//
// The rules are the original headers and TemplateInstaller.cpp, unchanged.
#include "Widgets/TemplateInstaller.h"
#include "Common/AsRunLog.h"
#include "Common/FindReplaceRules.h"
#include "Common/ReadinessRules.h"
#include "Common/RundownVersions.h"
#include "Common/ShotboxRules.h"
#include "Common/TimeTriggerRules.h"
#include "Common/WatchFolderRules.h"

#include <QtCore/QDir>
#include <QtCore/QDirIterator>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QXmlStreamWriter>

#include <cstdio>

static QJsonArray strings(const QStringList& list)
{
    QJsonArray out;
    for (const QString& s : list)
        out.append(s);
    return out;
}

static QStringList stringList(const QJsonValue& value)
{
    QStringList out;
    for (const QJsonValue& v : value.toArray())
        out << v.toString();
    return out;
}

static QJsonArray ints(const QList<int>& list)
{
    QJsonArray out;
    for (int i : list)
        out.append(i);
    return out;
}

static QDateTime at(const QJsonValue& ms)
{
    return QDateTime::fromMSecsSinceEpoch(qint64(ms.toDouble()));
}

static QString stamp(const QDateTime& when)
{
    return when.isValid() ? when.toString("yyyy-MM-dd HH:mm:ss.zzz") : QString();
}

static QJsonArray find(const QJsonArray& c)
{
    FindReplaceRules::Options options;
    options.matchCase = c[4].toBool();
    options.wholeWords = c[5].toBool();
    const QString text = c[1].toString(), what = c[2].toString(), with = c[3].toString();
    return QJsonArray{ints(FindReplaceRules::matches(text, what, options)),
                      FindReplaceRules::count(text, what, options),
                      FindReplaceRules::replaced(text, what, with, options),
                      FindReplaceRules::excerpt(text, what, options, c[6].toInt())};
}

static QJsonArray ready(const QJsonArray& c)
{
    QList<ReadinessRules::Item> items;
    for (const QJsonValue& v : c[1].toArray())
    {
        const QJsonArray a = v.toArray();
        ReadinessRules::Item item;
        item.id = a[0].toInt();
        item.label = a[1].toString();
        item.device = a[2].toString();
        item.channel = int(qint64(a[3].toDouble()));
        item.disabled = a[4].toBool();
        items << item;
    }
    const QJsonObject servers = c[2].toObject();
    QStringList asked;
    QList<ReadinessRules::Finding> findings = ReadinessRules::check(items, [&](const QString& name) {
        asked << name;
        ReadinessRules::Server server;
        if (servers.contains(name))
        {
            const QJsonArray a = servers[name].toArray();
            server.known = a[0].toBool();
            server.connected = a[1].toBool();
            for (const QJsonValue& ch : a[2].toArray())
                server.lockedChannels.insert(ch.toInt());
        }
        return server;
    });
    QJsonArray found;
    for (const ReadinessRules::Finding& f : findings)
        found.append(QJsonArray{int(f.kind), f.item, f.text});
    for (const QJsonValue& v : c[3].toArray())
    {
        const QJsonArray a = v.toArray();
        findings << ReadinessRules::Finding{ReadinessRules::Kind(a[0].toInt()), a[1].toInt(), a[2].toString()};
    }
    return QJsonArray{found, strings(asked), ReadinessRules::summary(findings)};
}

static QJsonArray versions(const QJsonArray& c)
{
    const QString path = c[1].toString();
    const QDateTime when = at(c[2]);
    const QStringList names = stringList(c[3]);
    QJsonArray times;
    for (const QString& name : names)
        times.append(stamp(RundownVersions::versionTime(path, name)));
    return QJsonArray{RundownVersions::folderFor(path), RundownVersions::versionName(path, when),
                      when.toString("ddd d MMM yyyy, HH:mm:ss"), times,
                      strings(RundownVersions::versionsAmong(path, names)),
                      strings(RundownVersions::beyondKept(path, names, c[4].toInt()))};
}

static QJsonArray shot(const QJsonArray& c)
{
    QString xml;
    QXmlStreamWriter writer(&xml);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    for (const QJsonValue& item : c[9].toArray())
    {
        writer.writeStartElement("item");
        for (const QJsonValue& field : item.toArray())
            writer.writeTextElement(field.toArray()[0].toString(), field.toArray()[1].toString());
        writer.writeEndElement();
    }
    writer.writeEndElement();
    writer.writeEndDocument();
    return QJsonArray{ShotboxRules::accepts(c[1].toString()), ShotboxRules::room(c[2].toInt()),
                      ShotboxRules::moveTarget(c[3].toInt(), c[4].toInt(), c[5].toInt()),
                      ShotboxRules::dropNotice(c[6].toInt(), c[7].toInt(), c[8].toInt()), xml,
                      writer.hasError()};
}

static QJsonArray time(const QJsonArray& c)
{
    const QTime t = TimeTriggerRules::parse(c[1].toString());
    const QDateTime now = at(c[2]), last = at(c[3]);
    return QJsonArray{TimeTriggerRules::normalised(c[1].toString()), TimeTriggerRules::countdown(t, now),
                      TimeTriggerRules::due(t, last, now)};
}

static QJsonArray asrun(const QJsonArray& c)
{
    const QString line = c[1].toString();
    const QDateTime when = at(c[3]);
    AsRun::Entry entry;
    QJsonValue parsed = QJsonValue::Null, csv = QJsonValue::Null;
    if (AsRun::fromCommand(line, entry))
    {
        parsed = QJsonArray{entry.channel, entry.layer, entry.action, entry.what};
        csv = AsRun::csvLine(when, c[2].toString(), entry, line);
    }
    const QStringList names = stringList(c[4]);
    QJsonArray dates;
    for (const QString& name : names)
    {
        const QDate d = AsRun::dateOf(name);
        dates.append(d.isValid() ? d.toString("yyyy-MM-dd") : QString());
    }
    return QJsonArray{strings(AsRun::words(line)), parsed, csv, AsRun::fileName(when.date()), dates,
                      strings(AsRun::expired(names, at(c[5]).date(), c[6].toInt()))};
}

static QJsonArray watch(const QJsonArray& c)
{
    QList<WatchFolderRules::Media> media;
    QStringList mediaNames;
    QJsonArray inFolder;
    const QString folder = c[2].toString();
    for (const QJsonValue& v : c[1].toArray())
    {
        const QJsonArray a = v.toArray();
        media << WatchFolderRules::Media{a[0].toString(), a[1].toString(), a[2].toString()};
        mediaNames << a[0].toString();
        inFolder.append(WatchFolderRules::inFolder(a[0].toString(), folder));
    }
    QJsonArray fresh;
    for (const WatchFolderRules::Media& m : WatchFolderRules::fresh(media, folder, stringList(c[3])))
        fresh.append(QJsonArray{m.name, m.type, m.timecode});
    return QJsonArray{WatchFolderRules::normaliseFolder(folder), inFolder, fresh,
                      strings(WatchFolderRules::gone(media, folder, stringList(c[4]))),
                      strings(WatchFolderRules::foldersOf(mediaNames)),
                      WatchFolderRules::joinSeen(stringList(c[3])),
                      strings(WatchFolderRules::splitSeen(c[5].toString()))};
}

static QJsonArray tpl(const QJsonArray& c, const QString& root)
{
    QDir(root).removeRecursively();
    QDir().mkpath(root);
    const QString pack = c[1].toString(), path = c[2].toString();
    QString error;
    const int status = TemplateInstaller::installFile(pack, path, QByteArray("x"), &error, c[4].toString());
    QStringList written;
    QDirIterator it(root, QDir::Files | QDir::Hidden | QDir::System, QDirIterator::Subdirectories);
    while (it.hasNext())
        written << QDir(root).relativeFilePath(it.next());
    written.sort();
    return QJsonArray{TemplateInstaller::isSafeSegment(pack), TemplateInstaller::isSafeRelativePath(path),
                      TemplateInstaller::isProtected(path), QDir::cleanPath(c[3].toString()), status,
                      status == 500 ? QString() : error, strings(written)};
}

int main(int argc, char** argv)
{
    QFile file(QString::fromLocal8Bit(argv[1]));
    file.open(QIODevice::ReadOnly);
    const QString root = QDir(QString::fromLocal8Bit(argv[2])).absoluteFilePath("root");
    qputenv("CASPARCG_TEST_TemplatePushPath", root.toUtf8());
    while (!file.atEnd())
    {
        const QByteArray line = file.readLine().trimmed();
        if (line.isEmpty())
            continue;
        const QJsonArray c = QJsonDocument::fromJson(line).array();
        const QString kind = c[0].toString();
        QJsonArray answer;
        if (kind == "find")
            answer = find(c);
        else if (kind == "ready")
            answer = ready(c);
        else if (kind == "versions")
            answer = versions(c);
        else if (kind == "shot")
            answer = shot(c);
        else if (kind == "time")
            answer = time(c);
        else if (kind == "asrun")
            answer = asrun(c);
        else if (kind == "watch")
            answer = watch(c);
        else if (kind == "tpl")
            answer = tpl(c, root);
        const QByteArray out = QJsonDocument(answer).toJson(QJsonDocument::Compact);
        std::fwrite(out.constData(), 1, size_t(out.size()), stdout);
        std::fputc('\n', stdout);
    }
    QDir(root).removeRecursively();
    return 0;
}
