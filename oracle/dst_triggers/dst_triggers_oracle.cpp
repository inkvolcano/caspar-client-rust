// Replays oracle/dst_triggers/cases.txt (random, seeded) through the original
// client's time trigger, as-run and rundown version rules in the process's own
// time zone (TZ= from build.sh). Only lines for the zone in argv[1] are run.
//
// `look` does what TimeTriggers::tick does with triggers armed from the first
// look: the badge text of every row, and which rows fire. It is a copy of the
// tick loop with the widgets taken out; the rules are the original header.
#include "AsRunLog.h"
#include "RundownVersions.h"
#include "TimeTriggerRules.h"

#include <QtCore/QFile>
#include <QtCore/QTextStream>

#include <cstdio>

static void out(const QString& line)
{
    std::fputs(line.toUtf8().constData(), stdout);
    std::fputc('\n', stdout);
}

static QList<qint64> numbers(const QString& list)
{
    QList<qint64> values;
    for (const QString& text : list.split(','))
        values << text.toLongLong();
    return values;
}

int main(int argc, char** argv)
{
    const QString zone = QString::fromLatin1(argv[1]);
    QFile file(QString::fromLatin1(argv[2]));
    file.open(QIODevice::ReadOnly);
    QTextStream in(&file);
    int caseNumber = 0;
    while (!in.atEnd())
    {
        const QStringList f = in.readLine().split(' ');
        if (f.size() < 3)
            continue;
        caseNumber++;
        if (f[1] != zone)
            continue;
        out(QString("> %1 %2 %3").arg(caseNumber).arg(f[0], f[1]));
        if (f[0] == "look")
        {
            QList<QTime> times;
            for (const QString& text : f[2].split(','))
                times << TimeTriggerRules::parse(text);
            qint64 t = f[3].toLongLong();
            const QList<qint64> steps = numbers(f[4]);
            // setArmed(true): lastLook = now, then a tick.
            QDateTime lastLook = QDateTime::fromMSecsSinceEpoch(t);
            for (int look = 0; look <= steps.size(); look++)
            {
                if (look > 0)
                    t += steps[look - 1];
                const QDateTime now = QDateTime::fromMSecsSinceEpoch(t);
                const QDateTime previous = lastLook;
                lastLook = now;
                const bool odd = look > 0 && (steps[look - 1] <= 0 || steps[look - 1] > 1100);
                const bool badges = look % 97 == 0 || odd;
                for (int i = 0; i < times.size(); i++)
                {
                    const QTime& at = times[i];
                    if (badges)
                        out(QString("badge %1 %2 %3").arg(look).arg(i).arg(
                            at.toString("HH:mm:ss") + "  " + TimeTriggerRules::countdown(at, now)));
                    if (TimeTriggerRules::due(at, previous, now))
                        out(QString("fire %1 %2 %3 %4").arg(look).arg(i).arg(at.toString("HH:mm:ss"), now.toString("HH:mm:ss.zzz")));
                }
            }
        }
        else if (f[0] == "asrun")
        {
            qint64 t = f[2].toLongLong();
            const QList<qint64> steps = numbers(f[3]);
            AsRun::Entry entry;
            AsRun::fromCommand("PLAY 1-10 AMB", entry);
            QDate fileDate;
            bool open = false;
            for (int i = 0; i <= steps.size(); i++)
            {
                if (i > 0)
                    t += steps[i - 1];
                const QDateTime now = QDateTime::fromMSecsSinceEpoch(t);
                // AsRunLogWriter::write
                const QDate today = now.date();
                if (!open || today != fileDate)
                {
                    out("open " + AsRun::fileName(today));
                    open = true;
                    fileDate = today;
                }
                out("line " + AsRun::csvLine(now, "Main", entry, "PLAY 1-10 AMB"));
            }
        }
        else if (f[0] == "versions")
        {
            const int keep = f[2].toInt();
            QStringList names;
            for (int i = 3; i < f.size(); i++)
                names << QString(f[i]).replace('_', ' ');
            const QString rundown = "/shows/Show.xml";
            for (const QString& name : names)
            {
                const QDateTime when = RundownVersions::versionTime(rundown, name);
                out("time " + name + " = " + (when.isValid() ? QString::number(when.toSecsSinceEpoch()) : QString("invalid")));
            }
            out("among " + RundownVersions::versionsAmong(rundown, names).join('|'));
            out("beyond " + RundownVersions::beyondKept(rundown, names, keep).join('|'));
        }
    }
    return 0;
}
