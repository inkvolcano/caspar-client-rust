// The autoplay timeline oracle: the original rundown (Widgets/Rundown's
// RundownTreeWidget and its item widgets, unchanged) plays rundowns against
// servers that live in this process, on a clock this program moves, and every
// AMCP command a server reads is written down with the millisecond it
// arrived.
//
//   autoplay_oracle <cases file>      the transcript goes to stdout
//
// Built with the original's own CMake (see build.sh, hook.cmake). The case
// file and the transcript are described in oracle/autoplay/README.md.
//
// How the time is faked. Qt's timers and QElapsedTimer read
// clock_gettime(CLOCK_MONOTONIC), and the Unix event dispatcher waits in
// ppoll(). Both are defined below, in the executable, so they take the place
// of the C library's for every library the program loads. The clock stands
// still while anything is ready to run; when the dispatcher would wait, the
// wait is not slept but jumped over: the clock moves straight to the next
// timer that is due (or to the moment of the next step of the case), exactly
// to the nanosecond. Sockets are real (loopback), so a command is read by
// its server in the same millisecond it was written. Everything else -
// which timer fires first, a zero timer waiting for the next pass, a slot
// starting a timer - is Qt's own code doing what it does.
//
// One thing is changed on purpose: every coarse timer is made precise when
// it is started (QTimer::start below; makeTimersPrecise catches Qt's own),
// so it takes its place among timers due at the same moment as a precise
// timer would (Qt lets a coarse timer run up to 5% off to share wake-ups;
// the Auto-Loop's 1 Hz timer is one). The port ticks exactly, a deliberate
// difference listed in crates/caspar-onair/DIFFERENCES.md and checked on
// its own by oracle/caspar-onair. Here the C++ is held to the exact tick so
// that everything else can be compared to the millisecond.
//
// What a server does. Both servers ("Studio A", and "Backup", a shadow)
// accept the client, answer what it asks on connect and acknowledge the
// rest. Studio A also plays: a clip whose name ends in _<frames> is a movie
// of that many frames at 25 fps (anything else is a still), PLAY starts it,
// LOADBG ... AUTO queues it behind the one playing (it takes over when that
// one is <transition> frames from its end, as CasparCG's auto play does),
// LOOP loops, STOP and CLEAR end it. Every 200 ms - the client's own
// OscMonitorListener batch - what it plays is reported over OSC the way that
// listener hands it on: one message per address, the last value of each, in
// the order of a QMap of the addresses, through OscSubscriptionRegistry.

#include "CasparDevice.h"
#include "DatabaseManager.h"
#include "DeviceManager.h"
#include "OscDeviceManager.h"
#include "EventManager.h"
#include "GpiManager.h"
#include "OscSubscriptionRegistry.h"
#include "Global.h"
#include "Playout.h"
#include "Models/ConfigurationModel.h"
#include "Models/DeviceModel.h"
#include "Commands/GroupCommand.h"
#include "Commands/MovieCommand.h"
#include "Commands/StillCommand.h"
#include "Commands/TemplateCommand.h"
#include "Rundown/AbstractRundownWidget.h"
#include "Rundown/RundownTreeWidget.h"
#include "Rundown/RundownTreeBaseWidget.h"
#include "Rundown/RundownWidgetHelper.h"
#include "Events/Inspector/TargetChangedEvent.h"

#include <QtGui/QUndoStack>

#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtCore/QRegularExpression>
#include <QtCore/QSet>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtCore/private/qeventdispatcher_unix_p.h>
#include <QtCore/private/qobject_p.h>
#include <QtNetwork/QHostAddress>
#include <QtNetwork/QTcpServer>
#include <QtNetwork/QTcpSocket>
#include <QtSql/QSqlDatabase>
#include <QtWidgets/QApplication>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QLabel>
#include <QtWidgets/QTreeWidget>

#include <dlfcn.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <time.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <memory>

// ---------------------------------------------------------------------------
// The clock
// ---------------------------------------------------------------------------

namespace vclock {

constexpr int64_t MS = 1000000;
constexpr int64_t NEVER = std::numeric_limits<int64_t>::max();

bool on = false;
pthread_t mainThread;
// Starts on a whole second, so every deadline is a whole millisecond.
int64_t now = int64_t(100000) * 1000 * MS;
// The clock is not moved past this; reaching it with nothing to do sets idle.
int64_t limit = 0;
bool idle = false;

bool monotonic(clockid_t id)
{
    return id == CLOCK_MONOTONIC || id == CLOCK_MONOTONIC_RAW || id == CLOCK_MONOTONIC_COARSE || id == CLOCK_BOOTTIME;
}

int64_t ns(const timespec& t)
{
    return int64_t(t.tv_sec) * 1000 * MS + t.tv_nsec;
}

// Every coarse (and very coarse) timer of the main thread's dispatcher made
// precise, due its interval after now. Time only moves inside ppoll, so a
// timer seen here for the first time was started at `now`.
void makeTimersPrecise()
{
    QAbstractEventDispatcher* dispatcher = QAbstractEventDispatcher::instance(QCoreApplication::instance() ? QCoreApplication::instance()->thread() : nullptr);
    if (dispatcher == nullptr)
        return;
    auto* d = static_cast<QEventDispatcherUNIXPrivate*>(QObjectPrivate::get(dispatcher));
    QTimerInfoList& list = d->timerList;
    QList<QTimerInfo*> changed;
    for (int i = 0; i < list.size();)
    {
        QTimerInfo* t = list.at(i);
        if (t->timerType != Qt::PreciseTimer)
        {
            list.removeAt(i);
            // Qt keeps a very coarse timer's interval in whole seconds
            // (QTimerInfoList::registerTimer); a precise one's is in ms.
            if (t->timerType == Qt::VeryCoarseTimer)
                t->interval *= 1000;
            t->timerType = Qt::PreciseTimer;
            const int64_t due = now + t->interval * MS;
            t->timeout.tv_sec = due / (1000 * MS);
            t->timeout.tv_nsec = due % (1000 * MS);
            changed.append(t);
        }
        else
            i++;
    }
    for (QTimerInfo* t : changed)
        list.timerInsert(t);
}

// How long until the first timer is due (NEVER if there is none).
int64_t nextTimer()
{
    QAbstractEventDispatcher* dispatcher = QAbstractEventDispatcher::instance(QCoreApplication::instance()->thread());
    auto* d = static_cast<QEventDispatcherUNIXPrivate*>(QObjectPrivate::get(dispatcher));
    timespec wait;
    if (!d->timerList.timerWait(wait))
        return NEVER;
    return ns(wait);
}

} // namespace vclock

using ClockGettime = int (*)(clockid_t, timespec*);
using Ppoll = int (*)(pollfd*, nfds_t, const timespec*, const sigset_t*);

extern "C" int clock_gettime(clockid_t id, timespec* ts)
{
    static ClockGettime real = reinterpret_cast<ClockGettime>(dlsym(RTLD_NEXT, "clock_gettime"));
    if (vclock::on && vclock::monotonic(id))
    {
        ts->tv_sec = vclock::now / (1000 * vclock::MS);
        ts->tv_nsec = vclock::now % (1000 * vclock::MS);
        return 0;
    }
    return real(id, ts);
}

extern "C" int ppoll(pollfd* fds, nfds_t count, const timespec* timeout, const sigset_t* mask)
{
    static Ppoll real = reinterpret_cast<Ppoll>(dlsym(RTLD_NEXT, "ppoll"));
    if (!vclock::on || !pthread_equal(pthread_self(), vclock::mainThread))
        return real(fds, count, timeout, mask);

    // Anything ready (a socket, a wake-up) is served first, at this moment.
    const timespec zero = {0, 0};
    int ready = real(fds, count, &zero, mask);
    if (ready != 0 || (timeout != nullptr && timeout->tv_sec == 0 && timeout->tv_nsec == 0))
        return ready;
    // Loopback data a moment from arriving is still this moment's.
    const timespec brief = {0, 300000};
    ready = real(fds, count, &brief, mask);
    if (ready != 0)
        return ready;

    vclock::makeTimersPrecise();
    const int64_t wait = vclock::nextTimer();
    const int64_t due = wait == vclock::NEVER ? vclock::NEVER : vclock::now + wait;
    if (due <= vclock::limit)
        vclock::now = due;
    else if (vclock::now < vclock::limit)
        vclock::now = vclock::limit;
    else
        vclock::idle = true;
    return 0;
}

extern "C" int poll(pollfd* fds, nfds_t count, int timeoutMs)
{
    if (timeoutMs < 0)
        return ppoll(fds, count, nullptr, nullptr);
    const timespec timeout = {timeoutMs / 1000, (timeoutMs % 1000) * 1000000L};
    return ppoll(fds, count, &timeout, nullptr);
}

// The client's QTimers made precise at the moment they are started, which
// is where a timer's place among those due at the same moment is decided.
// makeTimersPrecise alone does it only when the pass of the event loop is
// over: a 1 Hz Auto-Loop timer restarted by a slot then went behind every
// repeating timer that Qt re-armed later in the same pass for the same
// millisecond, an order no precise QTimer has (seen as two Auto-Loop rows
// due together firing the other way round). The client is linked into this
// executable, so its calls land here; Qt's own come out the same.
namespace vclock {

template <typename F>
F realQt(const char* symbol)
{
    void* real = dlvsym(RTLD_NEXT, symbol, "Qt_6");
    if (real == nullptr)
        real = dlsym(RTLD_NEXT, symbol); // a Qt built without symbol versions
    if (real == nullptr)
    {
        fprintf(stderr, "autoplay_oracle: Qt's %s not found: %s\n", symbol, dlerror());
        abort();
    }
    return reinterpret_cast<F>(real);
}

void precise(QTimer* timer)
{
    if (on && timer->timerType() != Qt::PreciseTimer)
        timer->setTimerType(Qt::PreciseTimer);
}

} // namespace vclock

void QTimer::start()
{
    static auto real = vclock::realQt<void (*)(QTimer*)>("_ZN6QTimer5startEv");
    vclock::precise(this);
    real(this);
}

void QTimer::start(int msec)
{
    static auto real = vclock::realQt<void (*)(QTimer*, int)>("_ZN6QTimer5startEi");
    vclock::precise(this);
    real(this, msec);
}

namespace {

QTextStream out(stdout);

// Where the current case started, on the clock.
int64_t caseStart = 0;
bool inCase = false;

qint64 caseMs()
{
    return (vclock::now - caseStart) / vclock::MS;
}

// Runs the event loop until `at` (case milliseconds) with nothing left to do
// at that moment: every timer due by then has fired.
void runUntil(qint64 at)
{
    vclock::limit = caseStart + at * vclock::MS;
    for (;;)
    {
        vclock::idle = false;
        QCoreApplication::processEvents(QEventLoop::AllEvents | QEventLoop::WaitForMoreEvents);
        QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
        if (vclock::idle)
            break;
    }
}

// Runs the loop for `ms` milliseconds of the clock, outside a case.
void settle(qint64 ms)
{
    const int64_t until = vclock::now + ms * vclock::MS;
    vclock::limit = until;
    while (true)
    {
        vclock::idle = false;
        QCoreApplication::processEvents(QEventLoop::AllEvents | QEventLoop::WaitForMoreEvents);
        QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
        if (vclock::idle && vclock::now >= until)
            break;
    }
}

// ---------------------------------------------------------------------------
// The servers
// ---------------------------------------------------------------------------

const int64_t FRAME_NS = 40 * vclock::MS; // 25 fps

struct Clip
{
    QString name;
    int frames = 0; // 0: a still
    bool loop = false;
    int transition = 0;
};

struct Layer
{
    bool hasForeground = false;
    Clip foreground;
    int64_t started = 0;
    bool paused = false;
    int64_t pausedAt = 0;

    bool hasBackground = false;
    Clip background;
    bool autoPlay = false;
};

Clip parseClip(const QString& name, const QStringList& words)
{
    Clip clip;
    clip.name = name;
    static const QRegularExpression length("_(\\d+)$");
    const QRegularExpressionMatch match = length.match(name);
    if (match.hasMatch())
        clip.frames = match.captured(1).toInt();
    clip.loop = words.contains("LOOP");
    static const QStringList transitions = {"CUT", "MIX", "PUSH", "SLIDE", "WIPE"};
    for (int i = 0; i + 1 < words.count(); i++)
        if (transitions.contains(words.at(i)))
        {
            clip.transition = words.at(i + 1).toInt();
            break;
        }
    return clip;
}

class Server : public QObject
{
    public:
        Server(const QString& name, bool plays) : name(name), plays(plays)
        {
            this->listener.listen(QHostAddress::LocalHost, 0);
            QObject::connect(&this->listener, &QTcpServer::newConnection, [this]() {
                while (QTcpSocket* socket = this->listener.nextPendingConnection())
                {
                    this->sockets.append(socket);
                    QObject::connect(socket, &QTcpSocket::readyRead, [this, socket]() { read(socket); });
                }
            });
        }

        quint16 port() const { return this->listener.serverPort(); }

        bool connected() const { return !this->sockets.isEmpty(); }

        // The server process ends: every connection closes, the port stops
        // listening (a connection attempt is refused) and what played is gone.
        void down()
        {
            // A second `down` before `up` keeps the port of the first.
            if (this->listener.isListening())
                this->savedPort = this->listener.serverPort();
            this->listener.close();
            for (QTcpSocket* socket : this->sockets)
            {
                socket->abort();
                socket->deleteLater();
            }
            this->sockets.clear();
            this->layers.clear();
        }

        // It starts again on the same port, with nothing playing.
        void up()
        {
            if (!this->listener.isListening())
                this->listener.listen(QHostAddress::LocalHost, this->savedPort);
        }

        void reset() { this->layers.clear(); }

        // Brings every layer up to now: a queued clip with AUTO takes over.
        void advance()
        {
            for (auto it = this->layers.begin(); it != this->layers.end(); ++it)
            {
                Layer& layer = it.value();
                while (layer.hasForeground && layer.hasBackground && layer.autoPlay && !layer.paused &&
                       layer.foreground.frames > 0 && !layer.foreground.loop)
                {
                    const int lead = qMin(layer.background.transition, layer.foreground.frames);
                    const int64_t switchAt = layer.started + int64_t(layer.foreground.frames - lead) * FRAME_NS;
                    if (vclock::now < switchAt)
                        break;
                    layer.foreground = layer.background;
                    layer.started = switchAt;
                    layer.hasBackground = false;
                    layer.autoPlay = false;
                }
            }
        }

        // What OscMonitorListener would hold at the end of a batch.
        void report(QMap<QString, QList<QVariant>>& events)
        {
            advance();
            QSet<int> channels;
            for (auto it = this->layers.begin(); it != this->layers.end(); ++it)
            {
                const int channel = it.key().first;
                const int videolayer = it.key().second;
                const Layer& layer = it.value();
                channels.insert(channel);
                if (!layer.hasForeground || layer.foreground.frames == 0)
                    continue;
                const int64_t played = (layer.paused ? layer.pausedAt : vclock::now) - layer.started;
                int64_t frame = played / FRAME_NS;
                if (layer.foreground.loop)
                    frame %= layer.foreground.frames;
                else
                    frame = qMin<int64_t>(frame, layer.foreground.frames);
                const float time = float(double(frame) / 25.0);
                const float total = float(double(layer.foreground.frames) / 25.0);
                const QString base = QString("127.0.0.1/channel/%1/stage/layer/%2/foreground/").arg(channel).arg(videolayer);
                events[base + "file/clip"] = QList<QVariant>() << QVariant(0.0f) << QVariant(total);
                events[base + "file/name"] = QList<QVariant>() << QVariant(layer.foreground.name + ".mov");
                events[base + "file/time"] = QList<QVariant>() << QVariant(time) << QVariant(total);
            }
            for (int channel : channels)
                events[QString("127.0.0.1/channel/%1/framerate").arg(channel)] = QList<QVariant>() << QVariant(25.0f) << QVariant(1.0f);
        }

    private:
        QString name;
        bool plays;
        quint16 savedPort = 0;
        QTcpServer listener;
        QList<QTcpSocket*> sockets;
        QMap<QPair<int, int>, Layer> layers;

        void read(QTcpSocket* socket)
        {
            while (socket->canReadLine())
            {
                const QString line = QString::fromUtf8(socket->readLine()).trimmed();
                const QString verb = line.section(' ', 0, 0);
                QString reply;
                if (verb == "VERSION")
                    reply = "201 VERSION OK\r\n2.4.0 Stable\r\n";
                else if (verb == "INFO")
                    reply = "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n";
                else if (verb == "CLS" || verb == "TLS" || verb == "DATA" || verb == "THUMBNAIL")
                    reply = QString("200 %1 OK\r\n\r\n").arg(line);
                else
                    reply = QString("202 %1 OK\r\n").arg(verb);
                socket->write(reply.toUtf8());

                if (verb == "VERSION" || verb == "INFO" || verb == "CLS" || verb == "TLS" || verb == "DATA" || verb == "THUMBNAIL")
                    continue;
                if (inCase)
                    out << "amcp " << caseMs() << " " << this->name << " " << line << "\n";
                else
                    out << "pre " << this->name << " " << line << "\n";
                if (this->plays)
                    play(line);
            }
        }

        void play(const QString& line)
        {
            advance();
            const QStringList words = line.split(' ', Qt::SkipEmptyParts);
            if (words.count() < 2)
                return;
            const QString verb = words.at(0);
            const QStringList address = words.at(1).split('-');
            const int channel = address.at(0).toInt();
            const bool wholeChannel = address.count() < 2;
            const int videolayer = wholeChannel ? 0 : address.at(1).toInt();
            const QPair<int, int> key(channel, videolayer);

            QString clipName;
            const int open = line.indexOf('"');
            if (open >= 0)
                clipName = line.mid(open + 1, line.indexOf('"', open + 1) - open - 1);

            if (verb == "CLEAR")
            {
                if (wholeChannel)
                {
                    for (auto it = this->layers.begin(); it != this->layers.end();)
                        it = it.key().first == channel ? this->layers.erase(it) : it + 1;
                }
                else
                    this->layers.remove(key);
                return;
            }
            if (wholeChannel)
                return;
            Layer& layer = this->layers[key];
            if (verb == "PLAY")
            {
                if (!clipName.isEmpty())
                {
                    layer.foreground = parseClip(clipName, words);
                    layer.hasForeground = true;
                    layer.started = vclock::now;
                    layer.paused = false;
                    layer.hasBackground = false;
                    layer.autoPlay = false;
                }
                else if (layer.hasBackground)
                {
                    layer.foreground = layer.background;
                    layer.hasForeground = true;
                    layer.started = vclock::now;
                    layer.paused = false;
                    layer.hasBackground = false;
                    layer.autoPlay = false;
                }
                else if (layer.hasForeground && layer.paused)
                {
                    layer.started += vclock::now - layer.pausedAt;
                    layer.paused = false;
                }
            }
            else if (verb == "LOADBG" && !clipName.isEmpty())
            {
                layer.background = parseClip(clipName, words);
                layer.hasBackground = true;
                layer.autoPlay = words.contains("AUTO");
                if (!layer.hasForeground && layer.autoPlay)
                {
                    layer.foreground = layer.background;
                    layer.hasForeground = true;
                    layer.started = vclock::now;
                    layer.paused = false;
                    layer.hasBackground = false;
                    layer.autoPlay = false;
                }
            }
            else if (verb == "LOAD" && !clipName.isEmpty())
            {
                layer.foreground = parseClip(clipName, words);
                layer.hasForeground = true;
                layer.started = vclock::now;
                layer.paused = true;
                layer.pausedAt = vclock::now;
            }
            else if (verb == "PAUSE" && layer.hasForeground && !layer.paused)
            {
                layer.paused = true;
                layer.pausedAt = vclock::now;
            }
            else if (verb == "RESUME" && layer.hasForeground && layer.paused)
            {
                layer.started += vclock::now - layer.pausedAt;
                layer.paused = false;
            }
            else if (verb == "STOP")
            {
                layer.hasForeground = false;
            }
        }
};

QString format(const QVariant& value)
{
    if (value.typeId() == QMetaType::Float)
        return "f:" + QString::asprintf("%.9g", double(value.toFloat()));
    return "s:" + value.toString();
}

// One OscMonitorListener batch, from the server that plays.
void sendOscBatch(Server& server)
{
    QMap<QString, QList<QVariant>> events;
    server.report(events);
    for (auto it = events.constBegin(); it != events.constEnd(); ++it)
    {
        out << "osc " << caseMs() << " " << it.key();
        for (const QVariant& argument : it.value())
            out << " " << format(argument);
        out << "\n";
        OscSubscriptionRegistry::getInstance().dispatch(it.key(), it.value());
    }
}

// ---------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------

struct Step
{
    qint64 at = 0;
    QString action;
    QString row;
    // What follows the row: an edit's property and value (edits below).
    QString args;
};

struct Case
{
    QString name;
    QString delayType = "Frames";
    QString durationUnit = "Frames";
    QString xml;
    // `config <name> <value>` lines: Configuration rows set before the
    // rundown opens (the row text cases, work item 411).
    QList<QPair<QString, QString>> config;
    QList<Step> steps;
    qint64 end = 0;
};

QTreeWidgetItem* findRow(QTreeWidget* tree, const QString& path)
{
    QTreeWidgetItem* item = tree->invisibleRootItem();
    for (const QString& index : path.split('.'))
    {
        const int i = index.toInt();
        if (item == nullptr || i < 0 || i >= item->childCount())
            return nullptr;
        item = item->child(i);
    }
    return item;
}

Playout::PlayoutType playoutType(const QString& action)
{
    if (action == "stop") return Playout::PlayoutType::Stop;
    if (action == "playnow") return Playout::PlayoutType::PlayNow;
    if (action == "next") return Playout::PlayoutType::Next;
    if (action == "load") return Playout::PlayoutType::Load;
    if (action == "pause") return Playout::PlayoutType::PauseResume;
    if (action == "clear") return Playout::PlayoutType::Clear;
    if (action == "clearvideolayer") return Playout::PlayoutType::ClearVideoLayer;
    if (action == "clearchannel") return Playout::PlayoutType::ClearChannel;
    if (action == "update") return Playout::PlayoutType::Update;
    return Playout::PlayoutType::Play;
}

void setAutoLoop(QTreeWidget* tree, QTreeWidgetItem* item, bool enable)
{
    auto* row = dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(item, 0));
    if (row == nullptr)
        return;
    AbstractCommand* command = row->getCommand();
    if (auto* c = dynamic_cast<MovieCommand*>(command)) c->setAutoLoop(enable);
    else if (auto* c = dynamic_cast<StillCommand*>(command)) c->setAutoLoop(enable);
    else if (auto* c = dynamic_cast<TemplateCommand*>(command)) c->setAutoLoop(enable);
    else if (auto* c = dynamic_cast<GroupCommand*>(command)) c->setAutoLoop(enable);
}

// ---------------------------------------------------------------------------
// Editing rows while they are on air (work item 324)
// ---------------------------------------------------------------------------

// The tree as the operator selects in it: `rows` is one path or several
// joined by commas; the first is current.
bool selectRows(QTreeWidget* tree, const QString& rows)
{
    tree->clearSelection();
    bool first = true;
    for (const QString& path : rows.split(','))
    {
        QTreeWidgetItem* item = findRow(tree, path);
        if (item == nullptr)
            return false;
        if (first)
            tree->setCurrentItem(item);
        item->setSelected(true);
        first = false;
    }
    return true;
}

// An Inspector edit: the field's setter on the row's command, as the
// Inspector's editors call it. The Target (clip) goes through
// TargetChangedEvent to the selected row, as the Inspector sends it.
void setProperty(AbstractRundownWidget* row, const QString& property, const QString& value)
{
    AbstractCommand* command = row->getCommand();
    if (property == "channel") command->setChannel(value.toInt());
    else if (property == "videolayer") command->setVideolayer(value.toInt());
    else if (property == "delay") command->setDelay(value.toInt());
    else if (property == "duration") command->setDuration(value.toInt());
    else if (property == "target") EventManager::getInstance().fireTargetChangedEvent(TargetChangedEvent(value));
    else if (property == "loop")
    {
        if (auto* c = dynamic_cast<MovieCommand*>(command)) c->setLoop(value == "true");
        else if (auto* c = dynamic_cast<GroupCommand*>(command)) c->setLoop(value == "true");
    }
    else if (property == "autoPlay")
    {
        if (auto* c = dynamic_cast<MovieCommand*>(command)) c->setAutoPlay(value == "true");
        else if (auto* c = dynamic_cast<StillCommand*>(command)) c->setAutoPlay(value == "true");
        else if (auto* c = dynamic_cast<TemplateCommand*>(command)) c->setAutoPlay(value == "true");
        else if (auto* c = dynamic_cast<GroupCommand*>(command)) c->setAutoPlay(value == "true");
    }
}

// The rundown's base tree (undo stack, group/move operations).
RundownTreeBaseWidget* baseTree(QTreeWidget* tree)
{
    return dynamic_cast<RundownTreeBaseWidget*>(tree);
}

// An edit step. Returns false when the step is not an edit.
//   set <row> <property> <value>   an Inspector field
//   delete <rows>                  Delete
//   group <rows>                   Ctrl+G
//   ungroup <row>                  Ctrl+U
//   into <row>                     Ctrl+Right (into the group above)
//   outof <row>                    Ctrl+Left
//   copy <rows>                    Ctrl+C
//   paste <row>                    Ctrl+V (after that row)
//   pasteprops <rows>              Paste Item Properties onto those rows
//   undo / redo                    Ctrl+Z / Ctrl+Y
//   reload                         Reload Rundown
//   close                          the tab closes (no unsaved changes)
bool runEdit(RundownTreeWidget*& widget, QTreeWidget*& tree, const Step& step)
{
    const QString& a = step.action;
    if (a == "close")
    {
        // RundownWidget::deleteTabFromPane: the tab's widget is deleted.
        delete widget;
        widget = nullptr;
        tree = nullptr;
        return true;
    }
    if (a != "set" && a != "delete" && a != "group" && a != "ungroup" && a != "into" && a != "outof" && a != "copy"
        && a != "paste" && a != "pasteprops" && a != "undo" && a != "redo" && a != "reload")
        return false;
    if (widget == nullptr)
        return true;
    RundownTreeBaseWidget* base = baseTree(tree);
    if (a == "undo") { base->undoStack()->undo(); return true; }
    if (a == "redo") { base->undoStack()->redo(); return true; }
    if (a == "reload") { widget->reloadRundown(); return true; }
    if (!selectRows(tree, step.row))
        return true;
    if (a == "set")
    {
        auto* row = dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(tree->currentItem(), 0));
        if (row != nullptr)
            setProperty(row, step.args.section(' ', 0, 0), step.args.section(' ', 1));
    }
    else if (a == "delete") base->removeSelectedItems();
    else if (a == "group") base->groupItems();
    else if (a == "ungroup") base->ungroupItems();
    else if (a == "into") base->moveItemIntoGroup();
    else if (a == "outof") base->moveItemOutOfGroup();
    else if (a == "copy") base->copySelectedItems();
    else if (a == "paste") base->pasteSelectedItems(false);
    else if (a == "pasteprops") base->pasteItemProperties();
    return true;
}

// ---------------------------------------------------------------------------
// What the rows show (work item 411)
// ---------------------------------------------------------------------------

// Escapes a text for one transcript line.
QString escaped(const QString& text)
{
    QString result = text;
    result.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
    return result;
}

// `texts`: every row that is on screen (its groups open), top to bottom,
// with each text its item widget shows: the labels and buttons that are
// visible and say something, and the tooltips, left to right (then top to
// bottom), as `text <path> <x> <y> <kind> <objectName> <text>`.
void dumpTexts(QTreeWidget* tree)
{
    QList<QPair<QString, QTreeWidgetItem*>> pending;
    for (int i = tree->topLevelItemCount() - 1; i >= 0; i--)
        pending.prepend({QString::number(i), tree->topLevelItem(i)});
    QList<QPair<QString, QTreeWidgetItem*>> rows;
    while (!pending.isEmpty())
    {
        const auto next = pending.takeFirst();
        rows.append(next);
        if (next.second->isExpanded())
            for (int c = next.second->childCount() - 1; c >= 0; c--)
                pending.prepend({next.first + "." + QString::number(c), next.second->child(c)});
    }
    for (const auto& row : rows)
    {
        QWidget* widget = tree->itemWidget(row.second, 0);
        auto* item = dynamic_cast<AbstractRundownWidget*>(widget);
        if (item == nullptr)
            continue;
        out << "row " << caseMs() << " " << row.first << "\n";
        struct Shown { int x; int y; QString kind; QString name; QString text; };
        QList<Shown> shown;
        for (QWidget* child : widget->findChildren<QWidget*>())
        {
            if (!child->isVisibleTo(widget))
                continue;
            // A label laid out at no size (the group's labelDuration) is
            // never seen.
            bool empty = false;
            for (QWidget* w = child; w != nullptr && w != widget; w = w->parentWidget())
                empty = empty || w->width() <= 0 || w->height() <= 0;
            if (empty && qEnvironmentVariableIsSet("ROW_TEXT_DEBUG"))
                for (QWidget* w = child; w != nullptr && w != widget; w = w->parentWidget())
                    out << "debug " << w->objectName() << " " << w->width() << "x" << w->height() << "\n";
            if (empty)
                continue;
            const QPoint at = child->mapTo(widget, QPoint(0, 0));
            if (auto* label = qobject_cast<QLabel*>(child); label != nullptr && !label->text().isEmpty())
                shown.append({at.x(), at.y(), "label", label->objectName(), label->text()});
            else if (auto* button = qobject_cast<QAbstractButton*>(child); button != nullptr && !button->text().isEmpty())
                shown.append({at.x(), at.y(), "button", button->objectName(), button->text()});
            if (!child->toolTip().isEmpty())
                shown.append({at.x(), at.y(), "tip", child->objectName(), child->toolTip()});
        }
        std::stable_sort(shown.begin(), shown.end(), [](const Shown& a, const Shown& b) {
            return a.x != b.x ? a.x < b.x : a.y < b.y;
        });
        for (const Shown& s : shown)
            out << "text " << row.first << " " << s.x << " " << s.y << " " << s.kind << " "
                << (s.name.isEmpty() ? QString("-") : s.name) << " " << escaped(s.text) << "\n";
    }
}

void runCase(const Case& c, Server& main, Server& backup, const QString& folder)
{
    main.reset();
    backup.reset();
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "DelayType", c.delayType));
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "DurationUnit", c.durationUnit));
    for (const auto& setting : c.config)
        DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, setting.first, setting.second));
    // The rows read some settings once per process (ReverseOscTime, ...).
    RundownWidgetHelper::invalidateConfigCache();

    const QString path = QDir(folder).filePath("case.xml");
    {
        QFile file(path);
        file.open(QFile::WriteOnly | QFile::Truncate);
        file.write(c.xml.toUtf8());
    }

    out << "case " << c.name << "\n";

    auto* widget = new RundownTreeWidget();
    // A case that looks at the rows (`texts`) has the rundown on screen, so
    // its rows are laid out and shown as in the window.
    bool looks = false;
    for (const Step& step : c.steps)
        looks = looks || step.action == "texts";
    if (looks)
    {
        widget->resize(1600, 3000);
        widget->show();
    }
    widget->openRundown(path);
    widget->setActive(true);
    // The rows subscribe their OSC addresses from zero timers.
    settle(1000);

    QTreeWidget* tree = widget->findChild<QTreeWidget*>("treeWidgetRundown");

    // AUTOPLAY_ORACLE_TRACE=1: each autoplay event as a `trace` line (the
    // test ignores them), for looking into a difference.
    QMetaObject::Connection trace;
    if (qEnvironmentVariableIsSet("AUTOPLAY_ORACLE_TRACE"))
        trace = QObject::connect(&EventManager::getInstance(), &EventManager::autoPlayRundownItem,
                                 [](const AutoPlayRundownItemEvent& event) {
                                     auto* row = dynamic_cast<AbstractRundownWidget*>(event.getSource());
                                     out << "trace " << caseMs() << " autoplay-event "
                                         << (row != nullptr ? row->getLibraryModel()->getLabel() : QString("?")) << "\n";
                                 });

    // Every OSC batch and every step, in time order; a batch first when both
    // fall on the same millisecond.
    QMap<qint64, QList<Step>> timeline;
    for (qint64 t = 200; t < c.end; t += 200)
        timeline[t].append(Step{t, "osc", QString()});
    for (const Step& step : c.steps)
        timeline[step.at].append(step);

    caseStart = vclock::now;
    inCase = true;
    for (auto it = timeline.constBegin(); it != timeline.constEnd(); ++it)
    {
        runUntil(it.key());
        for (const Step& step : it.value())
        {
            if (step.action == "osc")
            {
                sendOscBatch(main);
                continue;
            }
            out << "do " << caseMs() << " " << step.action << " " << step.row;
            if (!step.args.isEmpty())
                out << " " << step.args;
            out << "\n";
            if (step.action == "down" || step.action == "up")
            {
                // A server restart (the row names the server: main or backup).
                Server& server = step.row == "backup" ? backup : main;
                if (step.action == "down")
                    server.down();
                else
                    server.up();
                continue;
            }
            if (step.action == "texts")
            {
                if (tree != nullptr)
                    dumpTexts(tree);
                continue;
            }
            if (runEdit(widget, tree, step))
                continue;
            if (tree == nullptr)
                continue;
            QTreeWidgetItem* item = findRow(tree, step.row);
            if (item == nullptr)
                continue;
            if (step.action == "autoloop" || step.action == "autoloopoff")
            {
                // The row's context menu, Auto-Loop > Enabled
                // (RundownTreeWidget::autoLoopEnableTriggered on that row).
                setAutoLoop(tree, item, step.action == "autoloop");
                continue;
            }
            widget->executeCommand(playoutType(step.action), Action::ActionType::KeyPress, item);
        }
    }
    runUntil(c.end);
    inCase = false;
    out << "end " << c.name << "\n";
    out.flush();

    QObject::disconnect(trace);
    if (widget != nullptr)
    {
        widget->setActive(false);
        delete widget;
    }
    settle(1000);
}

} // namespace

int main(int argc, char* argv[])
{
    if (argc < 2)
    {
        fprintf(stderr, "usage: autoplay_oracle <cases file>\n");
        return 2;
    }

    // The Unix event dispatcher (not glib's): its ppoll and timer list are
    // what the clock above works with.
    qputenv("QT_NO_GLIB", "1");
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");

    vclock::mainThread = pthread_self();
    vclock::on = true;

    QApplication application(argc, argv);
    if (dynamic_cast<QEventDispatcherUNIX*>(QAbstractEventDispatcher::instance()) == nullptr)
    {
        fprintf(stderr, "autoplay_oracle: not the Unix event dispatcher (set QT_NO_GLIB=1)\n");
        return 2;
    }

    QTemporaryDir home;
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(home.filePath("Database.s3db"));
    database.open();
    DatabaseManager::getInstance().initialize();

    Server main("Studio A", true);
    Server backup("Backup", false);
    for (const DeviceModel& existing : DatabaseManager::getInstance().getDevice())
        DatabaseManager::getInstance().deleteDevice(existing.getId());
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Studio A", "127.0.0.1", main.port(), "", "", "", "", "No", 1, "1080i5000", 0, 0));
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Backup", "127.0.0.1", backup.port(), "", "", "", "", "Yes", 1, "1080i5000", 0, 0));

    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    DeviceManager::getInstance().initialize();
    // As Main.cpp does next: rows in a trigger bank wait for its control
    // listener (configureBankOscSubscriptions retries on a zero timer until
    // it is there).
    OscDeviceManager::getInstance().initialize();

    // What the rows see of each server's connection (CasparDevice::isConnected,
    // which every executePlay checks): a `state` line when it changes in a case.
    static QMap<QString, bool> lastState;
    const QList<QPair<QString, QString>> servers = {{"Studio A", "main"}, {"Backup", "backup"}};
    for (const auto& server : servers)
    {
        const QSharedPointer<CasparDevice> device = DeviceManager::getInstance().getDeviceByName(server.first);
        const QString tag = server.second;
        QObject::connect(device.data(), &CasparDevice::connectionStateChanged, [tag](CasparDevice& device) {
            const bool connected = device.isConnected();
            if (inCase && lastState.value(tag, true) != connected)
                out << "state " << caseMs() << " " << tag << " " << (connected ? "up" : "down") << "\n";
            lastState[tag] = connected;
        });
    }

    // Connected, and done asking what a client asks on connect; and the
    // reconnect timer started with the first attempt has run out (it fires
    // 5 s after it and does nothing while connected), so a case begins with
    // none pending.
    settle(6000);
    if (!main.connected() || !backup.connected())
    {
        fprintf(stderr, "autoplay_oracle: the client did not connect to the servers\n");
        return 1;
    }

    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
    {
        fprintf(stderr, "autoplay_oracle: cannot read %s\n", argv[1]);
        return 2;
    }

    Case current;
    QTextStream in(&file);
    in.setEncoding(QStringConverter::Utf8);
    while (!in.atEnd())
    {
        const QString line = in.readLine();
        if (line.trimmed().isEmpty() || line.startsWith('#'))
            continue;
        const QString word = line.section(' ', 0, 0);
        if (word == "case")
        {
            current = Case();
            current.name = line.mid(5).trimmed();
        }
        else if (word == "units")
        {
            current.delayType = line.section(' ', 1, 1);
            current.durationUnit = line.section(' ', 2, 2);
        }
        else if (word == "config")
            current.config.append({line.section(' ', 1, 1), line.section(' ', 2)});
        else if (word == "xml")
            current.xml = line.mid(4);
        else if (word == "at")
            current.steps.append(Step{line.section(' ', 1, 1).toLongLong(), line.section(' ', 2, 2), line.section(' ', 3, 3),
                                      line.section(' ', 4)});
        else if (word == "end")
        {
            current.end = line.section(' ', 1, 1).toLongLong();
            runCase(current, main, backup, home.path());
        }
    }

    // The transcript is written. Tearing the singletons down after the widgets
    // that listen to them crashes in the original's destructors, which the
    // client never meets (it quits through MainWindow), so leave without.
    out.flush();
    fflush(stdout);
    std::_Exit(0);
}
