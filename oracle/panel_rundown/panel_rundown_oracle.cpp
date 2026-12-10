// The rundown view's formatting and colours, as the original computes them.
// RundownWidgetHelper's functions are cut out of the header by build.sh and
// included here unmodified; the three settings they read from the database are
// supplied by the stubs below. Each line is
//
//   function <TAB> arguments <TAB> [result]
//
// and crates/caspar-panel-rundown/tests/golden.rs computes the same cases.

#include <QtCore/QRegularExpression>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>
#include <QtCore/QTime>
#include <QtGui/QColor>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLabel>

#include "Global.h"
#include "Timecode.h"

#define private public
#include "ActiveAnimation.h"
#undef private

namespace RundownWidgetHelper
{
    static QString delayUnit, durationUnit, durationFormat;
    inline QString getDelayUnit() { return delayUnit; }
    inline QString getDurationUnit() { return durationUnit; }
    inline QString getDurationFormat() { return durationFormat; }
#include "helper_functions.inc"
}

static QTextStream out(stdout);

static void line(const QString& fn, const QString& args, const QString& result)
{
    out << fn << '\t' << args << "\t[" << result << "]\n";
}

static QString rgba(const QColor& c)
{
    return QString("%1,%2,%3,%4").arg(c.red()).arg(c.green()).arg(c.blue()).arg(c.alpha());
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    using namespace RundownWidgetHelper;

    // Channel colours under the default settings and two others.
    const QList<QList<double>> settings = { { 137.508, 120.0, 0.65, 0.30 },
                                            { 90.0, 0.0, 1.0, 0.5 },
                                            { 222.5, 33.3, 0.2, 0.75 } };
    for (const QList<double>& s : settings)
    {
        ChannelColor::setAngle(s[0]);
        ChannelColor::setOffset(s[1]);
        ChannelColor::setSaturation(s[2]);
        ChannelColor::setLightness(s[3]);
        const QString prefix = QString("%1 %2 %3 %4 ").arg(s[0]).arg(s[1]).arg(s[2]).arg(s[3]);
        for (int channel = -2; channel <= 40; channel++)
        {
            line("channelColor", prefix + QString::number(channel), channelColor(channel).name());
            line("activeColor", prefix + QString::number(channel), rgba(activeColor(channel)));
        }
    }
    ChannelColor::setAngle(ChannelColor::DEFAULT_ANGLE);
    ChannelColor::setOffset(ChannelColor::DEFAULT_OFFSET);
    ChannelColor::setSaturation(ChannelColor::DEFAULT_SATURATION);
    ChannelColor::setLightness(ChannelColor::DEFAULT_LIGHTNESS);

    for (const QString& custom : QStringList{ "#ff8800", "#00ff8800", "#80112233", "#abc", "nonsense", "transparent" })
    {
        ColorCache::setActiveIndicator(custom);
        line("activeColorCustom", custom + " 3", rgba(activeColor(3)));
    }
    ColorCache::setActiveIndicator(QString());

    for (int channel : { 0, 1, 12 })
        for (int layer : { -1, 0, 1, 10, 999 })
            line("badgeText", QString("%1 %2").arg(channel).arg(layer), badgeText(channel, layer));

    const QList<double> seconds = { -1, 0, 0.04, 0.05, 0.25, 0.95, 0.96, 0.999, 1, 1.5, 59.9, 60, 61,
                                    599.5, 3599.99, 3600, 3661, 86399, 86400 * 2 + 5 };
    for (double s : seconds)
    {
        line("formatTimecode", QString::number(s, 'g', 17), formatTimecode(s));
        line("humanReadableDuration", QString::number(s, 'g', 17), humanReadableDuration(s));
    }

    const QStringList units = { "Milliseconds", "Frames" };
    const QStringList formats = { "Timecode", "Readable" };
    const QList<int> values = { -5, 0, 1, 20, 40, 999, 1000, 1500, 25000, 90000, 3600000 };
    const QList<double> rates = { 0, 25, 29.97, 50 };
    for (const QString& unit : units)
        for (const QString& format : formats)
        {
            delayUnit = unit;
            durationUnit = unit;
            durationFormat = format;
            for (int value : values)
                for (double fps : rates)
                {
                    const QString args = QString("%1 %2 %3 %4").arg(unit, format).arg(value).arg(fps);
                    line("formatDelay", args, formatDelay(value, unit, fps));
                    line("formatDuration", args, formatDuration(value, fps));
                }
        }

    for (const QString& tc : QStringList{ "", "12", "00:00", "00:00:10", "00:01:30:12", "01:00:00.00",
                                          "00;00;05;10", "1:2:3", "aa:bb:cc", "00:00:1.5:00", " 00:00:10" })
        line("timecodeToSeconds", tc, QString::number(timecodeToSeconds(tc), 'g', 17));

    // RundownGroupWidget::durationChanged, its expression as written.
    for (bool useDropFrameNotation : { false, true })
        for (int duration : { 0, 1500, 61010, 3600000 })
        {
            QTime time = QTime::fromString(QString("00:00:00").append((useDropFrameNotation == true) ? ".00" : ":00"));
            line("groupDuration", QString("%1 %2").arg(duration).arg(useDropFrameNotation),
                 QString("Duration: %1").arg(Timecode::fromTime(time.addMSecs(duration), useDropFrameNotation)));
        }

    // ActiveAnimation::setColor writes the flash colour into its target.
    QLabel target;
    ActiveAnimation animation(&target);
    for (int channel : { 1, 2, 7 })
    {
        animation.setChannel(channel);
        for (int value = 255; value >= 0; value -= 15)
        {
            animation.setColor(value);
            line("flash", QString("%1 %2").arg(channel).arg(value), target.styleSheet());
        }
    }

    out.flush();
    return 0;
}
