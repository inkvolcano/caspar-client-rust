// The oracle for caspar-common batch A: runs the original C++ rules headers
// over every case in cases.txt and writes what they answer, so the Rust port
// can be held to the original's exact output.
//
// Build and run (Qt 6, `apt install qt6-base-dev`), from the repository root:
//
//   oracle/common_rules/run.sh
//
// which compiles this against a checkout of inkvolcano/casparcg-client and
// writes crates/caspar-common/tests/golden/common_rules.txt. The Rust test
// crates/caspar-common/tests/oracle_common_rules.rs replays that file.
//
// Each case is one line: a function name and its arguments, tab-separated.
// Each golden line is the case, then "=>", then the answer's fields. Fields are
// escaped: \\ \t \n \r and \u{HEX} for any other control character or a code
// point given by number. Lists are extra fields. Numbers that are doubles are
// written with %.17g so they read back exactly.

#include "Common/AsRunLog.h"
#include "Common/AutoSaveNaming.h"
#include "Common/CheckInTarget.h"
#include "Common/DropRules.h"
#include "Common/FindReplaceRules.h"
#include "Common/FrozenRules.h"
#include "Common/InspectorUndoRules.h"
#include "Common/LiveRunSheetRules.h"
#include "Common/ReadinessRules.h"
#include "Common/RunSheetRules.h"
#include "Common/RundownTiming.h"
#include "Common/RundownVersions.h"
#include "Common/ShotboxRules.h"
#include "Common/StandingFailures.h"
#include "Common/TimeTriggerRules.h"
#include "Common/UndoSnapshot.h"

#include <QtCore/QFile>
#include <QtCore/QTextStream>

#include <cstdio>
#include <functional>
#include <map>

static QString unescape(const QString& field)
{
    QString out;
    for (int i = 0; i < field.size(); i++)
    {
        const QChar c = field.at(i);
        if (c != '\\' || i + 1 >= field.size())
        {
            out += c;
            continue;
        }
        const QChar n = field.at(++i);
        if (n == 'n') out += '\n';
        else if (n == 't') out += '\t';
        else if (n == 'r') out += '\r';
        else if (n == '\\') out += '\\';
        else if (n == 'u' && i + 1 < field.size() && field.at(i + 1) == '{')
        {
            const int close = field.indexOf('}', i);
            const char32_t code = field.mid(i + 2, close - i - 2).toUInt(nullptr, 16);
            out += QString::fromUcs4(&code, 1);
            i = close;
        }
        else
        {
            out += '\\';
            out += n;
        }
    }
    return out;
}

static QString escape(const QString& text)
{
    QString out;
    for (int i = 0; i < text.size(); i++)
    {
        const QChar c = text.at(i);
        if (c.isHighSurrogate() && i + 1 < text.size() && text.at(i + 1).isLowSurrogate())
        {
            out += c;
            out += text.at(++i);
        }
        else if (c == '\\') out += "\\\\";
        else if (c == '\t') out += "\\t";
        else if (c == '\n') out += "\\n";
        else if (c == '\r') out += "\\r";
        else if (c.unicode() < 0x20 || c.unicode() == 0x7f || c.isSurrogate())
            out += "\\u{" + QString::number(c.unicode(), 16).toUpper() + "}";
        else out += c;
    }
    return out;
}

static QString number(double value)
{
    char buffer[64];
    std::snprintf(buffer, sizeof buffer, "%.17g", value);
    return QString::fromLatin1(buffer);
}

static QString yes(bool value) { return value ? "true" : "false"; }

static QDateTime dateTime(const QString& text)
{
    return QDateTime::fromString(text, "yyyy-MM-dd HH:mm:ss.zzz");
}

static QString dateTimeText(const QDateTime& value)
{
    return value.isValid() ? value.toString("yyyy-MM-dd HH:mm:ss.zzz") : QString("invalid");
}

static QTime timeArg(const QString& text)
{
    return text == "invalid" ? QTime() : QTime::fromString(text, "HH:mm:ss");
}

static FindReplaceRules::Options options(const QString& matchCase, const QString& wholeWords)
{
    FindReplaceRules::Options o;
    o.matchCase = matchCase == "true";
    o.wholeWords = wholeWords == "true";
    return o;
}

static LiveRunSheetRules::Pick pick(const QString& spec)
{
    // onAir,disabled,remaining,firedAt
    const QStringList p = spec.split(',');
    LiveRunSheetRules::Pick row;
    row.onAir = p.at(0) == "true";
    row.disabled = p.at(1) == "true";
    row.remaining = p.at(2).toDouble();
    row.firedAt = p.at(3).toLongLong();
    return row;
}

using Args = QStringList;
using Answer = QStringList;

static const std::map<QString, std::function<Answer(const Args&)>>& functions()
{
    static const std::map<QString, std::function<Answer(const Args&)>> all = {
        // RundownTiming
        {"timing.parseHardOut", [](const Args& a) { return Answer{QString::number(RundownTiming::parseHardOut(a[0]))}; }},
        {"timing.formatTimeOfDay", [](const Args& a) { return Answer{RundownTiming::formatTimeOfDay(a[0].toInt())}; }},
        {"timing.formatLength", [](const Args& a) { return Answer{RundownTiming::formatLength(a[0].toDouble())}; }},
        {"timing.overBy", [](const Args& a) { return Answer{number(RundownTiming::overBy(a[0].toInt(), a[1].toDouble(), a[2].toInt()))}; }},
        {"timing.clipSeconds", [](const Args& a) { return Answer{number(RundownTiming::clipSeconds(a[0].toDouble(), a[1].toInt(), a[2].toInt(), a[3].toDouble()))}; }},
        {"timing.durationSeconds", [](const Args& a) { return Answer{number(RundownTiming::durationSeconds(a[0].toInt(), a[1] == "true", a[2].toDouble()))}; }},
        {"timing.hardOutIn", [](const Args& a) { return Answer{RundownTiming::hardOutIn(a[0])}; }},

        // RundownVersions
        {"versions.folderFor", [](const Args& a) { return Answer{RundownVersions::folderFor(a[0])}; }},
        {"versions.versionName", [](const Args& a) { return Answer{RundownVersions::versionName(a[0], dateTime(a[1]))}; }},
        {"versions.versionTime", [](const Args& a) { return Answer{dateTimeText(RundownVersions::versionTime(a[0], a[1]))}; }},
        {"versions.versionsAmong", [](const Args& a) { return RundownVersions::versionsAmong(a[0], a.mid(1)); }},
        {"versions.beyondKept", [](const Args& a) { return RundownVersions::beyondKept(a[0], a.mid(2), a[1].toInt()); }},

        // TimeTriggerRules
        {"triggers.parse", [](const Args& a) { const QTime t = TimeTriggerRules::parse(a[0]); return Answer{t.isValid() ? t.toString("HH:mm:ss") : QString("invalid")}; }},
        {"triggers.normalised", [](const Args& a) { return Answer{TimeTriggerRules::normalised(a[0])}; }},
        {"triggers.next", [](const Args& a) { return Answer{dateTimeText(TimeTriggerRules::next(timeArg(a[0]), dateTime(a[1])))}; }},
        {"triggers.due", [](const Args& a) { return Answer{yes(TimeTriggerRules::due(timeArg(a[0]), a[1] == "invalid" ? QDateTime() : dateTime(a[1]), dateTime(a[2])))}; }},
        {"triggers.countdown", [](const Args& a) { return Answer{TimeTriggerRules::countdown(timeArg(a[0]), dateTime(a[1]))}; }},

        // AsRunLog
        {"asrun.words", [](const Args& a) { return AsRun::words(a[0]); }},
        {"asrun.fromCommand", [](const Args& a) {
            AsRun::Entry e;
            if (!AsRun::fromCommand(a[0], e))
                return Answer{"no"};
            return Answer{"yes", QString::number(e.channel), QString::number(e.layer), e.action, e.what};
        }},
        {"asrun.csvField", [](const Args& a) { return Answer{AsRun::csvField(a[0])}; }},
        {"asrun.csvLine", [](const Args& a) {
            AsRun::Entry e;
            AsRun::fromCommand(a[2], e);
            return Answer{AsRun::csvLine(dateTime(a[0]), a[1], e, a[2])};
        }},
        {"asrun.fileName", [](const Args& a) { return Answer{AsRun::fileName(QDate::fromString(a[0], "yyyy-MM-dd"))}; }},
        {"asrun.dateOf", [](const Args& a) { const QDate d = AsRun::dateOf(a[0]); return Answer{d.isValid() ? d.toString("yyyy-MM-dd") : QString("invalid")}; }},
        {"asrun.expired", [](const Args& a) { return AsRun::expired(a.mid(2), QDate::fromString(a[0], "yyyy-MM-dd"), a[1].toInt()); }},

        // AutoSaveNaming
        {"autosave.stemFor", [](const Args& a) { return Answer{AutoSaveNaming::stemFor(a[0])}; }},
        {"autosave.markerLineFor", [](const Args& a) {
            QByteArray line = AutoSaveNaming::marker();
            line.append(a[0].toUtf8().toPercentEncoding());
            line.append(" -->");
            return Answer{QString::fromLatin1(line)};
        }},
        // The line is given as Latin-1, one character a byte, so any bytes can be tried.
        {"autosave.originalPathFromLine", [](const Args& a) {
            const QString path = AutoSaveNaming::originalPathFromLine(a[0].toLatin1());
            return Answer{path.isNull() ? QString("null") : "path:" + path};
        }},

        // UndoSnapshot
        {"undo.pack", [](const Args& a) { return Answer{QString::fromLatin1(UndoSnapshot::pack(a[0]).toHex())}; }},
        {"undo.withoutPictures", [](const Args& a) { return Answer{UndoSnapshot::withoutPictures(a[0])}; }},
        {"undo.roundTrip", [](const Args& a) { return Answer{UndoSnapshot::unpack(UndoSnapshot::pack(a[0]))}; }},

        // InspectorUndoRules
        {"inspector.keyCanEdit", [](const Args& a) { return Answer{yes(InspectorUndoRules::keyCanEdit(a[0].toInt(nullptr, 0)))}; }},

        // FindReplaceRules
        {"find.matches", [](const Args& a) {
            Answer out;
            for (int at : FindReplaceRules::matches(a[0], a[1], options(a[2], a[3])))
                out << QString::number(at);
            return out;
        }},
        {"find.replaced", [](const Args& a) { return Answer{FindReplaceRules::replaced(a[0], a[1], a[2], options(a[3], a[4]))}; }},
        {"find.excerpt", [](const Args& a) { return Answer{FindReplaceRules::excerpt(a[0], a[1], options(a[2], a[3]), a[4].toInt())}; }},

        // DropRules
        {"drop.placeFor", [](const Args& a) {
            const DropRules::Place p = DropRules::placeFor(a[0] == "true", a[1].toInt(), a[2].toInt(), a[3].toInt(), a[4] == "true", a[5] == "true");
            static const char* names[] = {"Before", "After", "Into", "IntoEmpty", "End"};
            return Answer{names[int(p)], QString::number(DropRules::indicatorY(p, a[2].toInt(), a[2].toInt() + a[3].toInt() - 1)), QString::number(DropRules::pasteOffset(p))};
        }},

        // FrozenRules
        {"frozen.isFrozen", [](const Args& a) {
            return Answer{yes(FrozenRules::isFrozen(a[0].toLongLong(), a[1].toLongLong(), a[2].toDouble(), a[3].toDouble(), a[4] == "true", a[5] == "true", a[6].toLongLong()))};
        }},

        // ReadinessRules: items are "id,label,device,channel,disabled"; a server
        // is known when its name starts with K, connected when it holds a C, and
        // has channel 2 locked when it holds an L.
        {"readiness.check", [](const Args& a) {
            QList<ReadinessRules::Item> items;
            for (const QString& spec : a)
            {
                const QStringList p = spec.split(',');
                ReadinessRules::Item item;
                item.id = p[0].toInt();
                item.label = p[1];
                item.device = p[2];
                item.channel = p[3].toInt();
                item.disabled = p[4] == "true";
                items << item;
            }
            QStringList asked;
            const auto findings = ReadinessRules::check(items, [&asked](const QString& name) {
                asked << name;
                ReadinessRules::Server s;
                s.known = name.startsWith('K');
                s.connected = name.contains('C');
                if (name.contains('L'))
                    s.lockedChannels.insert(2);
                return s;
            });
            Answer out;
            out << "asked:" + asked.join('|');
            static const char* kinds[] = {"Server", "Locked", "Media", "Sheet"};
            for (const auto& f : findings)
                out << QString("%1:%2:%3").arg(kinds[int(f.kind)]).arg(f.item).arg(f.text);
            out << ReadinessRules::summary(findings);
            return out;
        }},
        {"readiness.summary", [](const Args& a) {
            QList<ReadinessRules::Finding> findings;
            const int counts[] = {a[0].toInt(), a[1].toInt(), a[2].toInt(), a[3].toInt()};
            for (int kind = 0; kind < 4; kind++)
                for (int i = 0; i < counts[kind]; i++)
                    findings << ReadinessRules::Finding{ReadinessRules::Kind(kind), 0, QString()};
            return Answer{ReadinessRules::summary(findings)};
        }},

        // StandingFailures
        {"standing.commandOf", [](const Args& a) { return Answer{StandingFailures::commandOf(a[0])}; }},

        // RunSheetRules
        {"runsheet.starts", [](const Args& a) {
            QList<double> lengths;
            for (const QString& l : a.mid(1))
                lengths << l.toDouble();
            Answer out = RunSheetRules::starts(lengths, a[0].toInt());
            out.prepend(number(RunSheetRules::total(lengths)));
            return out;
        }},

        // LiveRunSheetRules
        {"live.liveState", [](const Args& a) {
            const auto live = LiveRunSheetRules::liveState(a[0] == "true", a[1].toDouble(), a[2].toDouble(), a[3] == "true", a[4].toLongLong(), a[5].toDouble(), a[6].toLongLong());
            return Answer{LiveRunSheetRules::stateText(live.state), number(live.remaining)};
        }},
        {"live.pick", [](const Args& a) {
            QList<LiveRunSheetRules::Pick> rows;
            for (const QString& spec : a.mid(1))
                rows << pick(spec);
            return Answer{QString::number(LiveRunSheetRules::primaryOnAir(rows)), QString::number(LiveRunSheetRules::nextItem(rows, a[0].toInt()))};
        }},

        // ShotboxRules
        {"shotbox.accepts", [](const Args& a) { return Answer{yes(ShotboxRules::accepts(a[0]))}; }},
        {"shotbox.room", [](const Args& a) { return Answer{QString::number(ShotboxRules::room(a[0].toInt()))}; }},
        {"shotbox.moveTarget", [](const Args& a) { return Answer{QString::number(ShotboxRules::moveTarget(a[0].toInt(), a[1].toInt(), a[2].toInt()))}; }},
        {"shotbox.dropNotice", [](const Args& a) { return Answer{ShotboxRules::dropNotice(a[0].toInt(), a[1].toInt(), a[2].toInt())}; }},

        // CheckInTarget
        {"checkin.decide", [](const Args& a) {
            const auto d = CheckInTarget::decide(a[0] == "true", a[1], a[2], a[3], a[4]);
            return Answer{yes(d.send), d.url, d.token, d.reason};
        }},
        {"checkin.reportFor", [](const Args& a) {
            static const char* names[] = {"Nothing", "Changed", "Heartbeat"};
            return Answer{names[int(CheckInTarget::reportFor(a[0], a[1], a[2].toLongLong(), a[3].toInt()))]};
        }},
        {"checkin.endpointFor", [](const Args& a) { return Answer{CheckInTarget::endpointFor(a[0])}; }},
    };
    return all;
}

int main(int argc, char* argv[])
{
    if (argc != 2)
    {
        std::fprintf(stderr, "usage: rules_oracle cases.txt > golden.txt\n");
        return 2;
    }

    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::ReadOnly))
        return 2;

    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    out << "# Written by oracle/common_rules/rules_oracle.cpp against Qt " << qVersion() << ". Do not edit.\n";

    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n');
    for (const QString& line : lines)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;

        QStringList fields = line.split('\t');
        const QString name = fields.takeFirst();
        const auto function = functions().find(name);
        if (function == functions().end())
        {
            std::fprintf(stderr, "unknown function: %s\n", qPrintable(name));
            return 1;
        }

        Args args;
        for (const QString& field : fields)
            args << unescape(field);

        QStringList written;
        written << name;
        for (const QString& arg : args)
            written << escape(arg);
        written << "=>";
        for (const QString& field : function->second(args))
            written << escape(field);
        out << written.join('\t') << "\n";
    }
    return 0;
}
