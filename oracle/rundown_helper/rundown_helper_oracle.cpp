// Runs the pure helpers of the original src/Widgets/Rundown/RundownWidgetHelper.h
// over a cases file and prints one result per case, for caspar-common's
// rundown_helper tests.
//
// The header is included unchanged. DatabaseManager's settings, device and
// format lookups are replaced at link time by an in-memory table that the
// cases file fills, so the helpers' own code is what runs.
//
// Cases file: one case per line, fields separated by tabs.
//   set     <name> <value>             a setting (DelayType, DurationUnit, DurationFormat)
//   device  <name> <ChannelFormats>    a device row
//   format  <name> <FramesPerSecond>   a format row
//   tc      <seconds>                  formatTimecode
//   hr      <seconds>                  humanReadableDuration
//   secs    <seconds>                  formatSeconds
//   delay   <value> <fps>              formatDelay
//   dur     <value> <fps>              formatDuration
//   tcs     <text>                     timecodeToSeconds
//   fps     <device> <channel>         getChannelFps
// Lines starting with # and empty lines are skipped. set/device/format print
// nothing; every other case prints one line. Numbers come out as
// QString::number(d, 'g', 17).

#include "RundownWidgetHelper.h"

#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtCore/QTextStream>

#include <cstdio>
#include <cstdlib>

namespace
{
    QMap<QString, QString> stubSettings;
    QMap<QString, QString> stubDeviceFormats;
    QMap<QString, QString> stubFormatFps;
}

DatabaseManager::DatabaseManager() {}

DatabaseManager& DatabaseManager::getInstance()
{
    static DatabaseManager* instance = new DatabaseManager();
    return *instance;
}

ConfigurationModel DatabaseManager::getConfigurationByName(const QString& name)
{
    if (!stubSettings.contains(name))
        return ConfigurationModel(0, QString(), QString());
    return ConfigurationModel(1, name, stubSettings.value(name));
}

DeviceModel DatabaseManager::getDeviceByName(const QString& name)
{
    // An unknown name is what the C++ gets from a query with no row: every
    // column null, so an empty ChannelFormats.
    const QString formats = stubDeviceFormats.value(name);
    return DeviceModel(0, stubDeviceFormats.contains(name) ? name : QString(), "", 0, "", "", "", "", "", 0,
                       formats, 0, 0, "", "", "");
}

FormatModel DatabaseManager::getFormat(const QString& name)
{
    return FormatModel(0, stubFormatFps.contains(name) ? name : QString(), 0, 0, stubFormatFps.value(name));
}

static QString num(double d)
{
    return QString::number(d, 'g', 17);
}

static double toDouble(const QString& text)
{
    return std::strtod(text.toUtf8().constData(), nullptr);
}

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        std::fprintf(stderr, "usage: rundown_helper_oracle <cases>\n");
        return 2;
    }

    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::ReadOnly))
    {
        std::fprintf(stderr, "cannot open %s\n", argv[1]);
        return 2;
    }

    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);

    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n');
    for (const QString& line : lines)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;

        const QStringList f = line.split('\t');
        const QString& op = f[0];
        const QString a = f.value(1);
        const QString b = f.value(2);

        if (op == "set") stubSettings.insert(a, b);
        else if (op == "device") stubDeviceFormats.insert(a, b);
        else if (op == "format") stubFormatFps.insert(a, b);
        else if (op == "tc") out << RundownWidgetHelper::formatTimecode(toDouble(a)) << '\n';
        else if (op == "hr") out << RundownWidgetHelper::humanReadableDuration(toDouble(a)) << '\n';
        else if (op == "secs") out << RundownWidgetHelper::formatSeconds(toDouble(a)) << '\n';
        else if (op == "delay") out << RundownWidgetHelper::formatDelay(a.toInt(), "ignored", toDouble(b)) << '\n';
        else if (op == "dur") out << RundownWidgetHelper::formatDuration(a.toInt(), toDouble(b)) << '\n';
        else if (op == "tcs") out << num(RundownWidgetHelper::timecodeToSeconds(a)) << '\n';
        else if (op == "fps") out << num(RundownWidgetHelper::getChannelFps(a, b.toInt())) << '\n';
        else
        {
            std::fprintf(stderr, "unknown case: %s\n", qPrintable(line));
            return 2;
        }
    }
    return 0;
}
