// Differential oracle for caspar-preview (work item 179).
//
// Reads random cases from stdin, one a line:
//
//     function <TAB> JSON array of arguments
//
// and prints each back with what the original C++ headers answer:
//
//     function <TAB> JSON array of arguments <TAB> JSON string of the result
//
// The cases come from crates/caspar-preview/tests/differential.rs (an ignored
// test writes them), which runs the same cases through the Rust port and
// compares. Built and run by oracle/preview/differential.sh.
//
// Numbers that are not plain integers travel as integers in thousandths, or
// as the strings "nan", "inf" and "-inf", so neither side parses a decimal.
// Audio is not sent at all: both sides draw it from the same splitmix64
// stream (see sampleFor), so seconds of random audio cost a few bytes here.
// Doubles come back as the hex of their IEEE bits (any NaN as "nan"), so a
// difference in the last bit of a LUFS reading is a difference.

#include "LoudnessMeter.h"
#include "MeterBallistics.h"
#include "NdiInputRules.h"
#include "PresenterOutputRules.h"
#include "ReferenceCaptureRules.h"
#include "StreamCommand.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

static QTextStream out(stdout);

static QString bits(double value)
{
    if (std::isnan(value))
        return "nan";
    quint64 raw;
    std::memcpy(&raw, &value, sizeof raw);
    return QString::number(raw, 16);
}

static double number(const QJsonValue& value)
{
    if (value.isString())
    {
        const QString s = value.toString();
        if (s == "nan")
            return std::nan("");
        if (s == "inf")
            return std::numeric_limits<double>::infinity();
        if (s == "-inf")
            return -std::numeric_limits<double>::infinity();
        return s.toLongLong() / 1000.0;
    }
    return value.toInteger() / 1000.0;
}

static qint64 big(const QJsonValue& value)
{
    return value.isString() ? value.toString().toLongLong() : value.toInteger();
}

static QStringList strings(const QJsonValue& value)
{
    QStringList list;
    for (const QJsonValue& v : value.toArray())
        list << v.toString();
    return list;
}

static QString flag(bool value)
{
    return value ? "true" : "false";
}

// ---- The shared random audio -------------------------------------------------

struct SplitMix
{
    quint64 state;
    quint64 next()
    {
        quint64 z = (state += 0x9E3779B97F4A7C15ull);
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EBull;
        return z ^ (z >> 31);
    }
};

// One sample of kind `kind` at position `index` of the chunk, amplitude `amp`.
// Every arithmetic step is float, so both languages land on the same bits.
static float sampleFor(SplitMix& rng, int kind, int index, int period, float amp)
{
    const quint64 x = rng.next();
    switch (kind)
    {
        case 0: { // white noise
            const float u = float(x >> 40) / 16777216.0f;
            return (u * 2.0f - 1.0f) * amp;
        }
        case 1: // silence
            return 0.0f;
        case 2: // square wave
            return ((index / period) % 2 == 0) ? amp : -amp;
        case 3: // sparse impulses
            return (x % 997 == 0) ? amp : 0.0f;
        case 4: // DC
            return amp;
        case 5: { // awkward values
            static const float specials[] = { 0.0f, -0.0f, 1.0f, -1.0f, 1e-40f, -1e-38f, 2.0f, -8.0f, 1e18f, 0.5f };
            return specials[x % 10];
        }
        default: { // non-finite now and then
            static const float specials[] = { 0.25f, -0.25f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f };
            const int pick = int(x % 64);
            if (pick == 0)
                return std::numeric_limits<float>::infinity();
            if (pick == 1)
                return std::nanf("");
            return specials[pick % 8];
        }
    }
}

static QString meterState(const Loudness::Meter& meter)
{
    return QString("%1,%2,%3,%4,%5")
        .arg(bits(meter.momentary()), bits(meter.shortTerm()), bits(meter.integrated()), bits(meter.seconds()),
             Loudness::text(meter.shortTerm()));
}

// [seed, [op, ...]] where op is
//   ["cfg", rate, channels] | ["reset"]
//   ["planar", samples, kind, ampMilli, period, pad] | ["inter", samples, kind, ampMilli, period]
static QString loudness(const QJsonArray& a)
{
    SplitMix rng{ quint64(big(a[0])) };
    Loudness::Meter meter;
    int channels = 0;
    QStringList states;
    for (const QJsonValue& opValue : a[1].toArray())
    {
        const QJsonArray op = opValue.toArray();
        const QString name = op[0].toString();
        if (name == "cfg")
        {
            meter.configure(op[1].toInt(), op[2].toInt());
            channels = op[2].toInt();
        }
        else if (name == "reset")
            meter.reset();
        else
        {
            const int samples = op[1].toInt();
            const int kind = op[2].toInt();
            const float amp = float(op[3].toInt()) / 1000.0f;
            const int period = op[4].toInt();
            const int ch = qMax(0, channels);
            if (name == "planar")
            {
                const int stride = samples + op[5].toInt();
                std::vector<float> data(size_t(ch) * size_t(stride), 7.0f);
                for (int i = 0; i < samples; i++)
                    for (int c = 0; c < ch; c++)
                        data[size_t(c) * stride + i] = sampleFor(rng, kind, i, period, amp);
                meter.addPlanar(data.empty() ? nullptr : data.data(), stride, samples);
            }
            else
            {
                std::vector<float> data(size_t(ch) * size_t(samples));
                for (int i = 0; i < samples; i++)
                    for (int c = 0; c < ch; c++)
                        data[size_t(i) * ch + c] = sampleFor(rng, kind, i, period, amp);
                meter.addInterleaved(data.empty() ? nullptr : data.data(), samples);
            }
        }
        states << meterState(meter);
    }
    return states.join(";");
}

// [[op, ...]] where op is ["add", [peak, ...], nowMs] | ["st", nowMs] | ["reset"]
static QString peakEstimate(const QJsonArray& a)
{
    Loudness::PeakEstimate estimate;
    QStringList states;
    for (const QJsonValue& opValue : a[0].toArray())
    {
        const QJsonArray op = opValue.toArray();
        const QString name = op[0].toString();
        if (name == "add")
        {
            QList<double> peaks;
            for (const QJsonValue& p : op[1].toArray())
                peaks << number(p);
            estimate.add(peaks, big(op[2]));
            states << bits(estimate.integrated());
        }
        else if (name == "st")
        {
            const double st = estimate.shortTerm(big(op[1]));
            states << bits(st) + "," + Loudness::text(st);
        }
        else
        {
            estimate.reset();
            states << bits(estimate.integrated());
        }
    }
    return states.join(";");
}

// [clipDb, [op, ...]] where op is ["read", db, nowMs] | ["adv", nowMs] | ["clear"] | ["reset"] | ["clip", db]
static QString ballistics(const QJsonArray& a)
{
    MeterBallistics::setClipDb(number(a[0]));
    MeterBallistics::Meter meter;
    QStringList states;
    for (const QJsonValue& opValue : a[1].toArray())
    {
        const QJsonArray op = opValue.toArray();
        const QString name = op[0].toString();
        if (name == "read")
            meter.addReading(number(op[1]), big(op[2]));
        else if (name == "adv")
            meter.advanceTo(big(op[1]));
        else if (name == "clear")
            meter.clearClip();
        else if (name == "reset")
            meter.reset();
        else if (name == "clip")
            MeterBallistics::setClipDb(number(op[1]));
        states << QString("%1,%2,%3,%4,%5")
                      .arg(bits(meter.level()), bits(meter.peak()), flag(meter.hasPeak()), flag(meter.clipped()),
                           bits(MeterBallistics::clipDb()));
    }
    return states.join(";");
}

static QString run(const QString& function, const QJsonArray& a)
{
    if (function == "stream")
    {
        const QString custom = a[0].toString();
        const int quality = a[1].toInt(), width = a[3].toInt(), height = a[4].toInt();
        const bool key = a[2].toBool();
        const QString parameters = StreamCommand::parametersFor(custom, quality, key, width, height);
        return QStringList{ StreamCommand::buildAdd(a[5].toInt(), a[6].toInt(), parameters),
                            StreamCommand::buildRemove(a[5].toInt(), a[6].toInt()),
                            StreamCommand::expand(custom, quality, key, width, height),
                            StreamCommand::originalParameters(quality, key, width, height),
                            StreamCommand::defaultParameters(quality, key, width, height) }
            .join("\n");
    }
    if (function == "presets")
    {
        QStringList lines;
        for (const StreamCommand::Preset& p : StreamCommand::presets())
            lines << p.name << p.note
                  << StreamCommand::parametersFor(p.parameters, a[0].toInt(), a[1].toBool(), a[2].toInt(), a[3].toInt());
        return lines.join("\n");
    }
    if (function == "presenter")
    {
        const QString url = PresenterOutputRules::pageUrl(a[0].toString(), a[1].toInt(), a[2].toString());
        return QStringList{ PresenterOutputRules::hostForUrl(a[0].toString()), url,
                            flag(PresenterOutputRules::validPlace(a[3].toInt(), a[4].toInt(), a[5].toInt())),
                            PresenterOutputRules::playCommand(a[3].toInt(), a[4].toInt(), url),
                            PresenterOutputRules::playCommand(a[3].toInt(), a[4].toInt(), a[0].toString()),
                            PresenterOutputRules::clearCommand(a[3].toInt(), a[4].toInt()) }
            .join("\n");
    }
    if (function == "setting")
        return ReferenceCaptureRules::settingText(ReferenceCaptureRules::settingFrom(a[0].toString()));
    if (function == "plan")
    {
        ReferenceCaptureRules::Situation s;
        s.channel = a[1].toInt();
        s.server = a[2].toString();
        s.configRead = a[3].toBool();
        s.ndiDeclared = a[4].toBool();
        s.ndiName = a[5].toString();
        s.ndiAvailable = a[6].toBool();
        s.ndiSource = a[7].toString();
        s.mediaFolderSet = a[8].toBool();
        const ReferenceCaptureRules::Plan plan
            = ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting(a[0].toInt()), s);
        return QString("%1|%2\n%3\n%4")
            .arg(int(plan.route))
            .arg(plan.why, ReferenceCaptureRules::ndiProblem(s), ReferenceCaptureRules::serverProblem(s));
    }
    if (function == "findSource")
        return ReferenceCaptureRules::findSource(strings(a[0]), a[1].toString());
    if (function == "still")
    {
        const QString name = ReferenceCaptureRules::stillName(big(a[1]));
        return name + "\n" + ReferenceCaptureRules::stillCommand(a[0].toInt(), name);
    }
    if (function == "ndiList")
        return NdiInputRules::parseList(a[0].toString()).join("|") + "\n" + flag(NdiInputRules::replyComplete(a[0].toString()));
    if (function == "ndiCommand")
        return NdiInputRules::command(a[0].toString(), a[1].toInt(), a[2].toInt(), a[3].toString(), a[4].toString(),
                                      a[5].toInt(), a[6].toString(), a[7].toString(), a[8].toBool())
            + "\n" + NdiInputRules::quoted(a[3].toString());
    if (function == "loudness")
        return loudness(a);
    if (function == "peakEstimate")
        return peakEstimate(a);
    if (function == "ballistics")
        return ballistics(a);
    if (function == "lufsText")
        return Loudness::text(number(a[0])) + "\n" + bits(Loudness::toLufs(number(a[1]))) + "\n"
            + bits(Loudness::toEnergy(number(a[0])));
    return "unknown function " + function;
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    out.setEncoding(QStringConverter::Utf8);

    std::string raw;
    while (std::getline(std::cin, raw))
    {
        const QString line = QString::fromUtf8(raw.data(), qsizetype(raw.size()));
        if (line.isEmpty())
            continue;
        const int tab = line.indexOf('\t');
        const QString function = line.left(tab);
        const QString arguments = line.mid(tab + 1);
        const QJsonArray a = QJsonDocument::fromJson(arguments.toUtf8()).array();
        const QString result = run(function, a);
        out << function << "\t" << arguments << "\t"
            << QString::fromUtf8(QJsonDocument(QJsonArray{ result }).toJson(QJsonDocument::Compact)).mid(1).chopped(1)
            << "\n";
    }
    out.flush();
    return 0;
}
