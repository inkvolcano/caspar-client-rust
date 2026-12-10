// Replays oracle/locale_time/cases.txt through the original client's time
// rules in the process's own time zone and locale (TZ= and LANG= from
// build.sh), and prints what each produces. Lines are for the zone named in
// argv[1] only, so one run per zone covers that zone's cases.
#include "AsRunLog.h"
#include "BugReportRules.h"
#include "MediaListing.h"
#include "RundownVersions.h"
#include "ServerReleases.h"
#include "StartupGuard.h"
#include "TimeTriggerRules.h"

#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtCore/QTimeZone>

#include <cstdio>

static void out(const QString& line)
{
    std::fputs(line.toUtf8().constData(), stdout);
    std::fputc('\n', stdout);
}

// ClockWidget.cpp's gmtOffsetString, copied (it is file-static there).
static QString gmtOffsetString(const QTimeZone& tz, const QDateTime& utcNow)
{
    int secs = tz.offsetFromUtc(utcNow);
    if (secs == 0) return "UTC";
    QString sign = (secs > 0) ? "+" : "-";
    int absSecs = qAbs(secs);
    int h = absSecs / 3600;
    int m = (absSecs % 3600) / 60;
    if (m > 0)
        return QString("GMT%1%2:%3").arg(sign).arg(h).arg(m, 2, 10, QChar('0'));
    return QString("GMT%1%2").arg(sign).arg(h);
}

static QString instant(const QDateTime& when)
{
    return when.isValid() ? QString::number(when.toSecsSinceEpoch()) : QString("invalid");
}

int main(int argc, char** argv)
{
    const QString zone = QString::fromLatin1(argv[1]);
    QFile file(QString::fromLatin1(argv[2]));
    file.open(QIODevice::ReadOnly);
    QTextStream in(&file);
    while (!in.atEnd())
    {
        const QStringList f = in.readLine().split(' ');
        if (f.size() < 3 || f[1] != zone)
            continue;
        out("> " + f.join(' '));
        if (f[0] == "sim")
        {
            const qint64 start = f[2].toLongLong();
            const qint64 length = f[3].toLongLong();
            const qint64 stride = f[4].toLongLong();
            QList<QTime> times;
            for (const QString& text : f[5].split(','))
                times << TimeTriggerRules::parse(text);
            QDateTime lastLook = QDateTime::fromSecsSinceEpoch(start - 1);
            for (qint64 t = start; t <= start + length; t += stride)
            {
                const QDateTime now = QDateTime::fromSecsSinceEpoch(t);
                const bool sample = (t - start) % 900 < stride;
                for (const QTime& at : times)
                {
                    if (TimeTriggerRules::due(at, lastLook, now))
                        out(QString("fire %1 %2 %3").arg(at.toString("HH:mm:ss")).arg(t).arg(now.toString("HH:mm:ss")));
                    if (sample)
                        out(QString("countdown %1 %2 %3 %4").arg(at.toString("HH:mm:ss")).arg(t)
                                .arg(now.toString("HH:mm:ss"), TimeTriggerRules::countdown(at, now)));
                }
                lastLook = now;
            }
        }
        else if (f[0] == "fmt")
        {
            const QDateTime when = QDateTime::fromMSecsSinceEpoch(f[2].toLongLong() * 1000 + 42);
            AsRun::Entry entry;
            entry.channel = 1;
            entry.layer = 10;
            entry.action = "PLAY";
            entry.what = "AMB";
            out("asrun " + AsRun::csvLine(when, "Main", entry, "PLAY 1-10 AMB"));
            out("asrun-file " + AsRun::fileName(when.date()));
            out("version " + RundownVersions::versionName("/shows/Show.xml", when));
            out("bugreport " + BugReportRules::reportFolderName(when) + " " + BugReportRules::logFileNames(when.date()).join(' '));
            out("backup " + ServerReleases::configBackupName(when, [](const QString&) { return true; }));
            out("marker " + StartupGuard::markerText(42, when, "322").replace('\n', '|'));
            out("log " + when.toString("yyyy-MM-dd hh:mm:ss.zzz"));
            out("runsheet " + when.toString("ddd d MMM yyyy, HH:mm"));
            out("versions-dialog " + when.toString("ddd d MMM yyyy, HH:mm:ss"));
            out("log-viewer " + when.date().toString("ddd d MMM yyyy"));
            out("clock " + when.toString("HH:mm:ss") + " " + gmtOffsetString(QTimeZone::systemTimeZone(), when.toUTC()));
            out("timing-bar " + QString::number(when.time().msecsSinceStartOfDay() / 1000));
            out("utc " + when.toUTC().toString(Qt::ISODate));
        }
        else if (f[0] == "parse")
        {
            const QString stamp = f[2];
            const QString spaced = QString(stamp).replace('_', ' ');
            const QDateTime version = RundownVersions::versionTime("/shows/Show.xml", "Show " + spaced + ".xml");
            out("version-time " + instant(version) + " " + version.toString("yyyy-MM-dd HH:mm:ss"));
            const QString compact = QString(stamp).remove('-').remove('_');
            const QDateTime media = MediaListing::dateFrom(compact);
            out("media-date " + instant(media) + " " + media.toString("yyyy-MM-dd HH:mm"));
            const QString iso = spaced.left(10) + "T" + spaced.mid(11, 2) + ":" + spaced.mid(13, 2) + ":" + spaced.mid(15, 2);
            const StartupGuard::Marker marker = StartupGuard::parseMarker("pid=1\nwhen=" + iso + "\n");
            out("marker-when " + instant(marker.when) + " " + marker.when.toString(Qt::ISODate));
        }
    }
    return 0;
}
