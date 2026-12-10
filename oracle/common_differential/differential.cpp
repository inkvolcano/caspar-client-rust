// caspar-common differential check (item 168): answers the random batch B and
// batch C cases in cases.jsonl (written by gen_cases.py) with the original
// client's own src/Common headers, compiled against Qt 6. Each case comes back
// as the same JSON object with the original's answer added, one a line;
// crates/caspar-common/tests/differential.rs replays them against the port.
//
// Batch C kinds carry the fields oracle/common_batch_c writes, so the port side
// is the one oracle_batch_c.rs already checks. Batch B kinds are new:
//
//   json             QJsonDocument::fromJson, then compact text or "error: " + errorString
//   clip             ClipWindow::from on four doubles (hex bits); out = five hex bits
//   ndi-command      NdiInputRules::command
//   ndi-list         NdiInputRules::parseList
//   ndi-complete     NdiInputRules::replyComplete
//   presenter-host   PresenterOutputRules::hostForUrl
//   presenter-url    PresenterOutputRules::pageUrl
//   presenter-play   PresenterOutputRules::playCommand
//   presenter-clear  PresenterOutputRules::clearCommand
//   image-file       ReferenceImage::isImageFile
//   image-hover      ReferenceImage::hoverSize, "WxH"
//   image-note       ReferenceImage::hoverHtml("", note)
//   image-hint       ReferenceImage::hoverWithHint("", note, hint)
//   mediainfo        MediaInfoSummary::summarize, [still false, still true]
//   mediainfo-rate   MediaInfoSummary::rateText (input as hex bits)
//   mediainfo-length MediaInfoSummary::lengthText (input as hex bits)
//   ograf-library    [OgrafLibrary::itemNameFor(path), displayNameFor(name, path)]
//   preview-data     TemplatePreviewData::dataString
//   preview-js       TemplatePreviewData::jsString
//   preview-debug    TemplatePreviewData::debugDataAsJson
//   preview-fit      TemplatePreviewData::fitScript(fit(pw, ph, dw, dh), dw, dh)
//   scan-notice      TemplateScan::skippedNotice
//   scan-strip       TemplateScan::withoutBase64Payloads on the UTF-8 bytes
//   capture-find     ReferenceCaptureRules::findSource
//   capture-still    ReferenceCaptureRules::stillCommand(channel, stillName(stamp))
//   github-releases  ServerReleases::parseGitHubReleases (item 331), each build's fields
//
// Build and run with oracle/common_differential/build.sh.

#include "Common/ClientRelease.h"
#include "Common/ClipWindow.h"
#include "Common/LayoutPreset.h"
#include "Common/LogLines.h"
#include "Common/MediaInfoSummary.h"
#include "Common/NdiInputRules.h"
#include "Common/OgrafLibrary.h"
#include "Common/PresenterOutputRules.h"
#include "Common/ReferenceCaptureRules.h"
#include "Common/ReferenceImage.h"
#include "Common/ServerConfigSchema.h"
#include "Common/ServerConfigXml.h"
#include "Common/ServerReleases.h"
#include "Common/TemplatePreviewData.h"
#include "Common/TemplateScan.h"

#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QTextStream>

#include <cstring>

static QString bits(double value)
{
    quint64 b;
    std::memcpy(&b, &value, sizeof b);
    return QString::number(b, 16);
}

static double fromBits(const QJsonValue& v)
{
    const quint64 b = v.toString().toULongLong(nullptr, 16);
    double d;
    std::memcpy(&d, &b, sizeof d);
    return d;
}

static QJsonObject documentJson(const ServerConfigXml::Document& d)
{
    return QJsonObject{ { "ok", d.ok }, { "error", d.error }, { "line", d.errorLine },
                        { "written", d.ok ? ServerConfigXml::write(d) : QString() } };
}

static QStringList strings(const QJsonValue& v)
{
    QStringList out;
    for (const QJsonValue& s : v.toArray())
        out << s.toString();
    return out;
}

static bool answer(QJsonObject& r)
{
    const QString k = r["k"].toString();
    const QString in = r["in"].toString();
    // ---- batch B
    if (k == "json")
    {
        QJsonParseError error;
        const QJsonDocument doc = QJsonDocument::fromJson(in.toUtf8(), &error);
        r["out"] = error.error != QJsonParseError::NoError ? "error: " + error.errorString()
                                                           : QString::fromUtf8(doc.toJson(QJsonDocument::Compact));
    }
    else if (k == "clip")
    {
        const QJsonArray a = r["in"].toArray();
        const ClipWindow::Window w = ClipWindow::from(fromBits(a[0]), fromBits(a[1]), fromBits(a[2]), fromBits(a[3]));
        r["out"] = QJsonArray{ bits(w.in), bits(w.out), bits(w.length), bits(w.elapsed), bits(w.remaining) };
    }
    else if (k == "ndi-command")
        r["out"] = NdiInputRules::command(r["action"].toString(), r["channel"].toInt(), r["layer"].toInt(), r["source"].toString(),
                                          r["transition"].toString(), r["duration"].toInt(), r["tween"].toString(),
                                          r["direction"].toString(), r["low"].toBool());
    else if (k == "ndi-list")
        r["out"] = QJsonArray::fromStringList(NdiInputRules::parseList(in));
    else if (k == "ndi-complete")
        r["out"] = NdiInputRules::replyComplete(in);
    else if (k == "presenter-host")
        r["out"] = PresenterOutputRules::hostForUrl(in);
    else if (k == "presenter-url")
        r["out"] = PresenterOutputRules::pageUrl(r["host"].toString(), r["port"].toInt(), r["token"].toString());
    else if (k == "presenter-play")
        r["out"] = PresenterOutputRules::playCommand(r["channel"].toInt(), r["layer"].toInt(), r["url"].toString());
    else if (k == "presenter-clear")
        r["out"] = PresenterOutputRules::clearCommand(r["channel"].toInt(), r["layer"].toInt());
    else if (k == "image-file")
        r["out"] = ReferenceImage::isImageFile(in);
    else if (k == "image-hover")
    {
        const QSize s = ReferenceImage::hoverSize(QSize(r["w"].toInt(), r["h"].toInt()));
        r["out"] = QString("%1x%2").arg(s.width()).arg(s.height());
    }
    else if (k == "image-note")
        r["out"] = ReferenceImage::hoverHtml("", r["note"].toString());
    else if (k == "image-hint")
        r["out"] = ReferenceImage::hoverWithHint("", r["note"].toString(), r["hint"].toString());
    else if (k == "mediainfo")
        r["out"] = QJsonArray{ MediaInfoSummary::summarize(in.toUtf8(), false), MediaInfoSummary::summarize(in.toUtf8(), true) };
    else if (k == "mediainfo-rate")
        r["out"] = MediaInfoSummary::rateText(fromBits(r["in"]));
    else if (k == "mediainfo-length")
        r["out"] = MediaInfoSummary::lengthText(fromBits(r["in"]));
    else if (k == "ograf-library")
        r["out"] = QJsonArray{ OgrafLibrary::itemNameFor(r["path"].toString()),
                               OgrafLibrary::displayNameFor(r["name"].toString(), r["path"].toString()) };
    else if (k == "preview-data")
    {
        QList<QPair<QString, QString>> fields;
        for (const QJsonValue& f : r["fields"].toArray())
            fields << qMakePair(f.toArray()[0].toString(), f.toArray()[1].toString());
        r["out"] = TemplatePreviewData::dataString(fields, r["json"].toBool(), r["upper"].toBool(), r["nl"].toInt());
    }
    else if (k == "preview-js")
        r["out"] = TemplatePreviewData::jsString(in);
    else if (k == "preview-debug")
        r["out"] = TemplatePreviewData::debugDataAsJson(in);
    else if (k == "preview-fit")
    {
        const int dw = r["dw"].toInt(), dh = r["dh"].toInt();
        r["out"] = TemplatePreviewData::fitScript(TemplatePreviewData::fit(r["pw"].toInt(), r["ph"].toInt(), dw, dh), dw, dh);
    }
    else if (k == "scan-notice")
        r["out"] = TemplateScan::skippedNotice(qint64(r["in"].toDouble()));
    else if (k == "scan-strip")
        r["out"] = QString::fromUtf8(TemplateScan::withoutBase64Payloads(in.toUtf8()));
    else if (k == "capture-find")
        r["out"] = ReferenceCaptureRules::findSource(strings(r["sources"]), r["name"].toString());
    else if (k == "capture-still")
        r["out"] = ReferenceCaptureRules::stillCommand(r["channel"].toInt(),
                                                       ReferenceCaptureRules::stillName(qint64(r["stamp"].toDouble())));
    // ---- batch C, in oracle/common_batch_c's record shapes
    else if (k == "sanitise")
        r["out"] = LayoutPreset::sanitiseName(in);
    else if (k == "serialise")
    {
        QMap<QString, QString> values;
        const QJsonObject o = r["in"].toObject();
        for (auto it = o.constBegin(); it != o.constEnd(); ++it)
            values.insert(it.key(), it.value().toString());
        r["out"] = LayoutPreset::serialise(values);
    }
    else if (k == "deserialise")
    {
        QJsonObject result;
        const QMap<QString, QString> back = LayoutPreset::deserialise(in, r["scope"].toString());
        for (auto it = back.constBegin(); it != back.constEnd(); ++it)
            result.insert(it.key(), it.value());
        r["out"] = result;
    }
    else if (k == "release")
    {
        const ClientRelease::Version v = ClientRelease::parse(in);
        r["valid"] = v.valid;
        r["major"] = v.major;
        r["minor"] = v.minor;
        r["revision"] = v.revision;
        r["build"] = v.build;
        r["text"] = v.text;
        r["describe"] = ClientRelease::describe(v);
    }
    else if (k == "source")
    {
        r["out"] = ClientRelease::normaliseSource(in);
        r["allowed"] = ClientRelease::isAllowedSource(in);
    }
    else if (k == "sha")
        r["out"] = ClientRelease::sha256For("app.zip", in);
    else if (k == "loglines")
    {
        QJsonArray entries;
        for (const LogLines::Entry& entry : LogLines::parse(in))
            entries.append(QJsonObject{ { "time", entry.time }, { "level", QString(entry.level) }, { "text", entry.text },
                                        { "format", LogLines::format(entry) } });
        r["out"] = entries;
    }
    else if (k == "xml")
        r["out"] = documentJson(ServerConfigXml::parse(in));
    else if (k == "value")
    {
        const QList<ServerConfigSchema::Field> fields = ServerConfigSchema::fieldsFor(r["kind"].toString());
        if (fields.isEmpty())
            return false;
        const ServerConfigSchema::Field& f = fields.at(r["pick"].toInt() % fields.size());
        r["path"] = f.path;
        r["out"] = ServerConfigSchema::valueProblem(f, in, QStringList() << "my1080");
    }
    else if (k == "version")
        r["out"] = int(ServerConfigSchema::versionFromText(in));
    else if (k == "carry")
    {
        const ServerReleases::CarriedConfig carried = ServerReleases::carryConfig(in, r["folder"].toString());
        r["xml"] = carried.xml;
        r["changed"] = QJsonArray::fromStringList(carried.changed);
    }
    else if (k == "tag")
        r["out"] = ServerReleases::versionFromTag(in);
    else if (k == "github-releases")
    {
        QJsonArray builds;
        for (const ServerReleases::Build& b : ServerReleases::parseGitHubReleases(in.toUtf8()))
            builds.append(QJsonObject{ { "kind", b.kind == ServerReleases::Kind::PreRelease ? "pre" : "stable" },
                                       { "version", b.version }, { "title", b.title },
                                       { "date", b.date.isValid() ? b.date.toUTC().toString(Qt::ISODate) : QString() },
                                       { "size", QString::number(b.size) }, { "url", b.url }, { "notes", b.notes },
                                       { "sha256", b.sha256 } });
        r["out"] = builds;
    }
    else if (k == "size")
        r["out"] = QString::number(ServerReleases::listingSize(in));
    else
    {
        QTextStream(stderr) << "unknown kind " << k << "\n";
        std::exit(1);
    }
    return true;
}

int main(int argc, char* argv[])
{
    if (argc != 3)
    {
        QTextStream(stderr) << "usage: differential <cases.jsonl> <answers.jsonl>\n";
        return 2;
    }
    QFile cases(QString::fromLocal8Bit(argv[1]));
    QFile out(QString::fromLocal8Bit(argv[2]));
    if (!cases.open(QIODevice::ReadOnly) || !out.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return 1;
    int written = 0;
    while (!cases.atEnd())
    {
        const QByteArray line = cases.readLine().trimmed();
        if (line.isEmpty())
            continue;
        QJsonObject record = QJsonDocument::fromJson(line).object();
        if (!answer(record))
            continue;
        out.write(QJsonDocument(record).toJson(QJsonDocument::Compact));
        out.write("\n");
        written++;
    }
    QTextStream(stderr) << written << " answers\n";
    return 0;
}
