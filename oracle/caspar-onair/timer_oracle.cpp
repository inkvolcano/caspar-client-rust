// Runs the original ItemScheduler and AutoLoopController on real QTimers
// and writes down what fires, in order, with the time rounded to 50 ms.
//
// The cases file is a list of scenarios. Each is a `case <name>` line, then
// steps `at <ms> <what> <item> [numbers]`, all steps of one time running
// inside one slot, the way one executeCommand on a group schedules several
// items before the event loop turns again:
//
//   units <delay unit> <duration unit>    the DelayType / DurationUnit settings
//   at T play N delay duration fps        schedulePlayAndStop on scheduler N
//   at T update N delay fps               scheduleUpdate
//   at T cancel N                         cancel
//   at T loop N seconds                   setDelaySeconds + restartCountdown on
//                                         loop N; when it fires it is restarted,
//                                         as executePlay does
//   at T loopstop N                       stop
//   end T                                 the scenario is over at T ms
//
// Output per scenario: `case <name>`, then `<ms> <event> <item> [remaining]`.

#include "Utils/AutoLoopController.h"
#include "Utils/ItemScheduler.h"

#include "DatabaseManager.h"
#include "EventManager.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>

#include <memory>

static QTextStream out(stdout);
static QElapsedTimer clock_;

static qint64 nominal()
{
    return ((clock_.elapsed() + 25) / 50) * 50;
}

struct Step
{
    QString what;
    int item = 0;
    QList<int> numbers;
};

static void runCase(QCoreApplication& app, const QString& name, const QMap<int, QList<Step>>& steps, int end)
{
    out << "case " << name << "\n";

    std::map<int, std::unique_ptr<ItemScheduler>> schedulers;
    std::map<int, std::unique_ptr<AutoLoopController>> loops;
    int currentLoop = 0;

    auto scheduler = [&](int n) -> ItemScheduler& {
        auto& slot = schedulers[n];
        if (!slot)
        {
            slot.reset(new ItemScheduler());
            QObject::connect(slot.get(), &ItemScheduler::executePlay, [n]() { out << nominal() << " play " << n << "\n"; });
            QObject::connect(slot.get(), &ItemScheduler::executeStop, [n]() { out << nominal() << " stop " << n << "\n"; });
            QObject::connect(slot.get(), &ItemScheduler::executeUpdate, [n]() { out << nominal() << " update " << n << "\n"; });
        }
        return *slot;
    };
    auto loop = [&](int n) -> AutoLoopController& {
        auto& slot = loops[n];
        if (!slot)
        {
            slot.reset(new AutoLoopController());
            slot->setContext(1, n, QString("loop %1").arg(n), "MOVIE");
            AutoLoopController* controller = slot.get();
            QObject::connect(controller, &AutoLoopController::firePlay, [n, controller]() {
                out << nominal() << " loopfire " << n << "\n";
                controller->restartCountdown();
            });
        }
        return *slot;
    };

    EventManager::getInstance().onCountdown = [](const AutoLoopCountdownEvent& event) {
        out << nominal() << (event.getActive() ? " countdown " : " loopend ") << event.getVideolayer();
        if (event.getActive())
            out << " " << event.getRemainingSeconds();
        out << "\n";
    };

    clock_.start();
    for (auto it = steps.constBegin(); it != steps.constEnd(); ++it)
    {
        const QList<Step> batch = it.value();
        QTimer::singleShot(it.key(), Qt::PreciseTimer, &app, [batch, &scheduler, &loop]() {
            for (const Step& step : batch)
            {
                if (step.what == "play")
                    scheduler(step.item).schedulePlayAndStop(step.numbers.at(0), step.numbers.at(1), "", step.numbers.at(2));
                else if (step.what == "update")
                    scheduler(step.item).scheduleUpdate(step.numbers.at(0), "", step.numbers.at(1));
                else if (step.what == "cancel")
                    scheduler(step.item).cancel();
                else if (step.what == "loop")
                {
                    loop(step.item).setDelaySeconds(step.numbers.at(0));
                    loop(step.item).restartCountdown();
                }
                else if (step.what == "loopstop")
                    loop(step.item).stop();
            }
        });
    }
    QTimer::singleShot(end, Qt::PreciseTimer, &app, &QCoreApplication::quit);
    app.exec();

    EventManager::getInstance().onCountdown = nullptr;
    Q_UNUSED(currentLoop);
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    if (argc < 2)
    {
        qCritical("usage: timer_oracle <cases file>");
        return 2;
    }

    QFile file(argv[1]);
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
    {
        qCritical("cannot read %s", argv[1]);
        return 2;
    }

    QString name;
    QMap<int, QList<Step>> steps;
    QTextStream in(&file);
    while (!in.atEnd())
    {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QStringList words = line.split(' ', Qt::SkipEmptyParts);
        if (words.at(0) == "case")
        {
            name = line.mid(5);
            steps.clear();
        }
        else if (words.at(0) == "units")
        {
            DatabaseManager::getInstance().values["DelayType"] = words.at(1);
            DatabaseManager::getInstance().values["DurationUnit"] = words.at(2);
        }
        else if (words.at(0) == "at")
        {
            Step step;
            step.what = words.at(2);
            step.item = words.at(3).toInt();
            for (int i = 4; i < words.count(); i++)
                step.numbers.append(words.at(i).toInt());
            steps[words.at(1).toInt()].append(step);
        }
        else if (words.at(0) == "end")
        {
            runCase(app, name, steps, words.at(1).toInt());
            out.flush();
        }
    }
    return 0;
}
