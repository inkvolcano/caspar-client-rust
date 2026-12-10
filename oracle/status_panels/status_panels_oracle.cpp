// What the original's status and monitoring panels write, for the Rust port
// in crates/caspar-panel-status to compare against.
//
// Compiled unmodified from the original: Common/LogLines.h and
// Common/Timecode.cpp. The panels themselves need QtWidgets and the whole
// client to build, so their few format expressions are copied below verbatim,
// each marked with the file and function it comes from; what this checks for
// those is Qt's formatting of them (QString::arg, QTime, QTimeZone, QDate).
//
// Output: one "section|input|output" line per case, with \n written as \\n.

#include <QtCore/QDate>
#include <QtCore/QDateTime>
#include <QtCore/QTextStream>
#include <QtCore/QTime>
#include <QtCore/QTimeZone>

#include "Common/LogLines.h"
#include "Common/Timecode.h"

static QTextStream out(stdout);

static QString esc(QString text)
{
    return text.replace("\\", "\\\\").replace("\r", "\\r").replace("\n", "\\n");
}

static void line(const QString& section, const QString& input, const QString& output)
{
    out << section << "|" << esc(input) << "|" << esc(output) << "\n";
}

// Widgets/ClockWidget.cpp, gmtOffsetString (verbatim).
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

int main()
{
    const QDateTime summer(QDate(2026, 7, 1), QTime(12, 0, 5), QTimeZone::utc());

    // Common/LogLines.h, the log of tools/test-loglines.
    const QString log =
        "[2026-11-15 09:38:20.246] [8990] [D] Starting CasparCG Client 2.3.1.fc570e46a6\r\n"
        "[2026-11-15 09:38:23.785] [8990] [W] QObject::connect: No such slot RundownWidget::tabCloseRequested(int)\r\n"
        "text before nothing\r\n"
        "[2026-11-15 09:38:25.001] [8990] [C] Failed to execute sql query: SELECT 1\r\n"
        "    second line of the same message\r\n"
        "[2026-11-15 09:38:27.314] [8990] [X] not a level\n"
        "[2026-11-15 09:38:27.314] [8990] [F]no space";
    for (const LogLines::Entry& entry : LogLines::parse(log))
        line("loglines", entry.time + " " + QString(entry.level), LogLines::format(entry));

    // Widgets/DurationWidget.cpp durationChanged: the countdown's text.
    for (bool dropFrame : {true, false})
    {
        for (int ms : {0, 990, 2500, 65430, 3600000 + 61010, 86400000 + 1000})
        {
            const QTime time = QTime::fromString(QString("00:00:00").append(dropFrame ? ".00" : ":00")).addMSecs(ms);
            line(dropFrame ? "duration-df" : "duration", QString::number(ms), Timecode::fromTime(time, dropFrame));
        }
    }

    // Widgets/ClockWidget.cpp createTimezoneMenu (verbatim), with the offset
    // each stored id reads back as.
    for (int offset = -12; offset <= 14; offset++)
    {
        QString label = (offset == 0) ? "GMT 0"
                      : (offset > 0) ? QString("GMT +%1").arg(offset)
                      : QString("GMT %1").arg(offset);
        QByteArray tzId = QString("UTC%1%2:00")
            .arg(offset >= 0 ? "+" : "")
            .arg(offset, 2, 10, QChar('0')).toUtf8();
        QTimeZone tz(tzId);
        line("tzmenu", label, QString::fromUtf8(tzId) + " " + QString::number(tz.isValid() ? tz.offsetFromUtc(summer) : -1));
    }
    for (const char* id : {"UTC", "UTC+05:30", "Europe/Amsterdam", "America/New_York", "Asia/Kolkata", "Etc/GMT+5"})
        line("tzlabel", id, gmtOffsetString(QTimeZone(id), summer));

    // Widgets/LogViewerDialog.cpp fillDays: a day's label.
    for (const QDate& day : {QDate(2026, 12, 9), QDate(2026, 1, 1), QDate(2027, 5, 23)})
        line("daylabel", day.toString("yyyy-MM-dd"), day.toString("ddd d MMM yyyy"));

    // Widgets/HttpResponsePanelWidget.cpp onResponse and onPlayoutAction
    // (verbatim): chained arg() substitutes %N found in the url or label.
    for (const char* url : {"http://host/api", "http://host/a%3Ab", "http://host/%201"})
    {
        QString entry = QString("[%1] %2 %3 \xe2\x86\x92 %4")
            .arg("09:00:01").arg("GET").arg(url).arg(200);
        line("http", url, entry);
    }
    for (const char* label : {"Opener", "50%2 off"})
    {
        QString entry = QString("[%1] %2: %3 on %4 CH%5-L%6")
            .arg("09:00:01", "PLAY", label, "Main")
            .arg(1).arg(20);
        line("playout", label, entry);
    }

    // Widgets/PerformancePanelWidget.cpp: QString("%1%").arg(v, 0, 'f', 1).
    for (double v : {0.0, 3.24, 3.25, 12.345, 49.95, 99.99, 100.0})
        line("percent", QString::number(v, 'g', 17), QString("%1%").arg(v, 0, 'f', 1));

    // Widgets/ServerStatusPanelWidget.cpp updateLockButtonStyle: a timed lock.
    for (int secs : {1, 59, 60, 125, 7199})
        line("lock", QString::number(secs), QString("%1:%2").arg(secs / 60).arg(secs % 60, 2, 10, QChar('0')));

    return 0;
}
