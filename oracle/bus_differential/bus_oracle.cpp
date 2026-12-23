// The bus differential oracle (work item 350): the original's EventManager,
// DeviceManager and LibraryManager, unchanged, driven through one random case
// of bus events and server replies, against servers that live in this
// process, on a clock this program moves.
//
//   bus_oracle <cases file> <case name>      the transcript goes to stdout
//
// Built with the original's own CMake (see build.sh, hook.cmake). The case
// and transcript formats are described in oracle/bus_differential/README.md;
// crates/caspar-core/tests/bus_differential.rs writes the cases and runs the
// same ones through caspar-core.
//
// The clock is oracle/autoplay's: clock_gettime and ppoll are defined below,
// so every QTimer and QElapsedTimer of the program reads a clock that stands
// still while anything is ready to run and jumps straight to the next timer
// when the event loop would wait. Coarse timers are made precise when they
// start (the port's timers are exact). Sockets are real (loopback), so a
// command is read by its server in the moment it was written.
//
// The only liberty: `#define private public` around LibraryManager.h and
// DeviceManager.h, to read the refresh timer, the thumbnail workers and the
// locks for the state lines. Nothing is called that the client does not call.

#define private public
#include "LibraryManager.h"
#include "DeviceManager.h"
#undef private

#include "DatabaseManager.h"
#include "EventManager.h"
#include "Models/ConfigurationModel.h"
#include "Models/DeviceModel.h"

#include <QtCore/QFile>
#include <QtCore/QMap>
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
#include <QtSql/QSqlQuery>
#include <QtSql/QSqlRecord>
#include <QtWidgets/QApplication>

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

// ---------------------------------------------------------------------------
// The clock (oracle/autoplay/autoplay_oracle.cpp, plus very coarse timers)
// ---------------------------------------------------------------------------

namespace vclock {

constexpr int64_t MS = 1000000;
constexpr int64_t NEVER = std::numeric_limits<int64_t>::max();

bool on = false;
pthread_t mainThread;
int64_t now = int64_t(100000) * 1000 * MS;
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
            // A very coarse timer (Qt makes every coarse timer of 20 s or
            // more one) keeps its interval in whole seconds.
            if (t->timerType == Qt::VeryCoarseTimer)
                t->interval *= 1000;
            list.removeAt(i);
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

    const timespec zero = {0, 0};
    int ready = real(fds, count, &zero, mask);
    if (ready != 0 || (timeout != nullptr && timeout->tv_sec == 0 && timeout->tv_nsec == 0))
        return ready;
    // Loopback data a moment from arriving is still this moment's.
    const timespec brief = {0, 2000000};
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

namespace {

QTextStream out(stdout);

// Runs the event loop until `ms` milliseconds from now, with nothing left to
// do at that moment. 0 settles the present moment.
void runFor(qint64 ms)
{
    vclock::limit = vclock::now + ms * vclock::MS;
    for (;;)
    {
        vclock::idle = false;
        QCoreApplication::processEvents(QEventLoop::AllEvents | QEventLoop::WaitForMoreEvents);
        QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
        if (vclock::idle && vclock::now >= vclock::limit)
            break;
    }
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

QString unescape(const QString& field)
{
    QString o;
    for (int i = 0; i < field.size(); i++)
    {
        const QChar c = field.at(i);
        if (c != '\\' || i + 1 == field.size())
        {
            o += c;
            continue;
        }
        const QChar n = field.at(++i);
        if (n == 't') o += '\t';
        else if (n == 'n') o += '\n';
        else if (n == 'r') o += '\r';
        else o += n;
    }
    return o;
}

// One value on one line: \ CR LF and tab written as escapes.
QString esc(const QString& value)
{
    QString o;
    for (const QChar c : value)
    {
        if (c == '\\') o += "\\\\";
        else if (c == '\n') o += "\\n";
        else if (c == '\r') o += "\\r";
        else if (c == '\t') o += "\\t";
        else o += c;
    }
    return o;
}

// ---------------------------------------------------------------------------
// The servers
// ---------------------------------------------------------------------------

int portBase = 0;

int logicalPort(int port)
{
    return port - portBase;
}

class Server : public QObject
{
    public:
        QString address;
        int port = 0; // logical
        bool listening = false;
        QMap<QString, QStringList> content; // kind -> lines
        QStringList log;

        Server(const QString& address, int port) : address(address), port(port)
        {
            QObject::connect(&this->listener, &QTcpServer::newConnection, [this]() {
                while (QTcpSocket* socket = this->listener.nextPendingConnection())
                {
                    this->sockets.append(socket);
                    this->log.append("accept");
                    QObject::connect(socket, &QTcpSocket::readyRead, [this, socket]() { read(socket); });
                    QObject::connect(socket, &QTcpSocket::disconnected, [this, socket]() {
                        if (this->sockets.removeOne(socket))
                            this->log.append("closed");
                        socket->deleteLater();
                    });
                }
            });
        }

        void up()
        {
            if (!this->listening)
                this->listening = this->listener.listen(QHostAddress(this->address), quint16(portBase + this->port));
            if (!this->listening)
            {
                fprintf(stderr, "bus_oracle: cannot listen on %s:%d\n", qPrintable(this->address), portBase + this->port);
                exit(3);
            }
        }

        // Closes every connection; the client sees each go.
        void drop()
        {
            const QList<QTcpSocket*> open = this->sockets;
            this->sockets.clear();
            for (QTcpSocket* socket : open)
            {
                socket->disconnect(this);
                socket->abort();
                socket->deleteLater();
            }
        }

        void down()
        {
            this->listener.close();
            this->listening = false;
            drop();
        }

    private:
        QTcpServer listener;
        QList<QTcpSocket*> sockets;

        QString listing(const QString& header, const QString& kind)
        {
            QString reply = header + "\r\n";
            for (const QString& line : this->content.value(kind))
                reply += line + "\r\n";
            return reply + "\r\n";
        }

        void read(QTcpSocket* socket)
        {
            while (socket->canReadLine())
            {
                const QString line = QString::fromUtf8(socket->readLine()).chopped(2);
                this->log.append("> " + line);
                QString reply;
                if (line == "VERSION SERVER")
                    reply = "201 VERSION OK\r\n" + this->content.value("version").value(0) + "\r\n";
                else if (line == "INFO")
                    reply = listing("200 INFO OK", "info");
                else if (line == "CLS")
                    reply = listing("200 CLS OK", "media");
                else if (line == "TLS")
                    reply = listing("200 TLS OK", "templates");
                else if (line == "DATA LIST")
                    reply = listing("200 DATA LIST OK", "data");
                else if (line == "THUMBNAIL LIST")
                    reply = listing("200 THUMBNAIL LIST OK", "thumbs");
                else if (line.startsWith("THUMBNAIL RETRIEVE "))
                    reply = "201 THUMBNAIL RETRIEVE OK\r\n" + QString::fromLatin1(line.mid(19).toUtf8().toHex()) + "\r\n";
                else
                    reply = "400 ERROR\r\n";
                socket->write(reply.toUtf8());
            }
        }
};

QList<Server*> servers;

// ---------------------------------------------------------------------------
// What the managers say
// ---------------------------------------------------------------------------

QStringList dmLines;
QStringList evLines;

QString deviceText(CasparDevice& device)
{
    return QString("%1:%2").arg(device.getAddress()).arg(logicalPort(device.getPort()));
}

void listen()
{
    EventManager& events = EventManager::getInstance();
    QObject::connect(&events, &EventManager::statusbar, [](const StatusbarEvent& e) {
        evLines.append(QString("statusbar %1 %2 %3").arg(e.getTimeout()).arg(e.getIsError() ? 1 : 0).arg(esc(e.getMessage())));
    });
    QObject::connect(&events, &EventManager::mediaChanged, [](const MediaChangedEvent&) { evLines.append("media"); });
    QObject::connect(&events, &EventManager::templateChanged, [](const TemplateChangedEvent&) { evLines.append("template"); });
    QObject::connect(&events, &EventManager::dataChanged, [](const DataChangedEvent&) { evLines.append("data"); });
    QObject::connect(&events, &EventManager::refreshLibrary, [](const RefreshLibraryEvent& e) { evLines.append(QString("refresh %1").arg(e.getDelay())); });
    QObject::connect(&events, &EventManager::autoRefreshLibrary, [](const AutoRefreshLibraryEvent& e) {
        evLines.append(QString("autorefresh %1 %2").arg(e.getAutoRefresh() ? 1 : 0).arg(e.getInterval()));
    });

    DeviceManager& devices = DeviceManager::getInstance();
    QObject::connect(&devices, &DeviceManager::deviceAdded, [](CasparDevice& device) { dmLines.append("added " + deviceText(device)); });
    QObject::connect(&devices, &DeviceManager::deviceRemoved, []() { dmLines.append("removed"); });
    QObject::connect(&devices, &DeviceManager::channelLockChanged, [](const QString& name, int channel, bool locked) {
        dmLines.append(QString("lock %1 %2 %3").arg(esc(name)).arg(channel).arg(locked ? 1 : 0));
    });
    QObject::connect(&devices, &DeviceManager::timedLockTick, [](const QString& name, int channel, int remaining) {
        dmLines.append(QString("tick %1 %2 %3").arg(esc(name)).arg(channel).arg(remaining));
    });
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

QStringList names; // every server name the case uses, for the lock lines

QString joinInts(QList<int> values)
{
    std::sort(values.begin(), values.end());
    QStringList parts;
    for (int v : values)
        parts.append(QString::number(v));
    return parts.join(",");
}

QStringList stateLines()
{
    QStringList lines;
    DeviceManager& devices = DeviceManager::getInstance();
    for (const DeviceModel& model : devices.getDeviceModels())
    {
        const QSharedPointer<CasparDevice> device = devices.getDeviceByName(model.getName());
        lines.append(QString("device %1 %2:%3 %4 %5")
                         .arg(esc(model.getName()), model.getAddress())
                         .arg(logicalPort(model.getPort()))
                         .arg(esc(model.getShadow()))
                         .arg(device != nullptr && device->isConnected() ? "up" : "down"));
    }
    QStringList sorted = names;
    std::sort(sorted.begin(), sorted.end());
    for (const QString& name : sorted)
    {
        const QSet<int> locked = devices.getLockedChannels(name);
        if (locked.isEmpty())
            continue;
        QStringList parts;
        QList<int> channels = locked.values();
        std::sort(channels.begin(), channels.end());
        for (int channel : channels)
        {
            if (devices.isTimedLock(name, channel))
                parts.append(QString("%1/%2s").arg(channel).arg(devices.getRemainingLockSeconds(name, channel)));
            else
                parts.append(QString::number(channel));
        }
        lines.append(QString("locked %1 %2").arg(esc(name), parts.join(",")));
    }
    const QSet<int> global = devices.getGlobalLockedChannels();
    if (!global.isEmpty())
        lines.append("global " + joinInts(global.values()));

    LibraryManager& library = LibraryManager::getInstance();
    lines.append(QString("timer %1 %2 workers %3")
                     .arg(library.refreshTimer.isActive() ? "on" : "off")
                     .arg(library.refreshTimer.interval())
                     .arg(library.thumbnailWorkers.count()));
    return lines;
}

QString quoted(QSqlQuery& query)
{
    QStringList fields;
    for (int i = 0; i < query.record().count(); i++)
        fields.append(query.value(i).toString());
    return esc(fields.join(" | "));
}

QStringList dbLines()
{
    QStringList lines;
    QSqlQuery query;
    query.exec("SELECT Port, quote(Name), quote(Address), quote(Shadow), quote(Version), quote(Channels), quote(coalesce(ChannelFormats, '')) FROM Device ORDER BY Id");
    while (query.next())
    {
        QStringList fields;
        fields.append(QString::number(logicalPort(query.value(0).toInt())));
        for (int i = 1; i < 7; i++)
            fields.append(query.value(i).toString());
        lines.append("device " + esc(fields.join(" | ")));
    }
    query.exec("SELECT quote(d.Name), quote(l.Name), quote(t.Value), quote(coalesce(l.Timecode, '')), quote(l.Size), quote(l.Timestamp), "
               "quote(th.Timestamp), quote(th.Size), quote(th.Data) "
               "FROM Library l LEFT JOIN Device d ON d.Id = l.DeviceId LEFT JOIN Type t ON t.Id = l.TypeId "
               "LEFT JOIN Thumbnail th ON th.Id = l.ThumbnailId ORDER BY l.DeviceId, l.Id");
    while (query.next())
        lines.append("library " + quoted(query));
    query.exec("SELECT count(*) FROM Thumbnail");
    query.next();
    lines.append("thumbnails " + query.value(0).toString());
    return lines;
}

// ---------------------------------------------------------------------------
// The case
// ---------------------------------------------------------------------------

Server* server(const QString& index)
{
    return servers.value(index.toInt());
}

DeviceModel deviceModel(const QStringList& f, int id)
{
    return DeviceModel(id, f.value(1), f.value(2), portBase + f.value(3).toInt(), "", "", "", "", f.value(4), 0, "", 0, 0);
}

void run(const QStringList& steps)
{
    DatabaseManager& database = DatabaseManager::getInstance();
    QString lastDb;
    int number = 0;
    for (const QString& step : steps)
    {
        QStringList f = step.split('\t');
        for (QString& field : f)
            field = unescape(field);
        const QString op = f.value(0);

        for (Server* s : servers)
            s->log.clear();
        dmLines.clear();
        evLines.clear();

        bool timed = false;
        if (op == "config")
            database.updateConfiguration(ConfigurationModel(0, f.value(1), f.value(2)));
        else if (op == "server")
        {
            Server* s = new Server(f.value(1), f.value(2).toInt());
            servers.append(s);
            s->up();
        }
        else if (op == "content")
            server(f.value(1))->content[f.value(2)] = f.value(3).isEmpty() ? QStringList() : f.value(3).split('\n');
        else if (op == "add")
            database.insertDevice(deviceModel(f, 0));
        else if (op == "remove")
            database.deleteDevice(database.getDeviceByName(f.value(1)).getId());
        else if (op == "edit")
            database.updateDevice(deviceModel(f, database.getDeviceByName(f.value(1)).getId()));
        else if (op == "shadow")
        {
            const DeviceModel m = database.getDeviceByName(f.value(1));
            database.updateDevice(DeviceModel(m.getId(), m.getName(), m.getAddress(), m.getPort(), m.getUsername(), m.getPassword(),
                                              m.getDescription(), m.getVersion(), f.value(2), m.getChannels(), m.getChannelFormats(),
                                              m.getPreviewChannel(), m.getLockedChannel(), m.getTemplatePath(), m.getMediaPath(),
                                              m.getServerPath()));
        }
        else if (op == "start")
        {
            // Main.cpp's order.
            EventManager::getInstance().initialize();
            LibraryManager::getInstance().initialize();
            DeviceManager::getInstance().initialize();
        }
        else if (op == "refresh")
            EventManager::getInstance().fireRefreshLibraryEvent(RefreshLibraryEvent(f.value(1).toInt()));
        else if (op == "auto")
            EventManager::getInstance().fireAutoRefreshLibraryEvent(AutoRefreshLibraryEvent(f.value(1) == "1", f.value(2).toInt()));
        else if (op == "lock")
            DeviceManager::getInstance().toggleChannelLock(f.value(1), f.value(2).toInt());
        else if (op == "glock")
            DeviceManager::getInstance().toggleGlobalChannelLock(f.value(1).toInt());
        else if (op == "timed")
            DeviceManager::getInstance().setTimedChannelLock(f.value(1), f.value(2).toInt(), f.value(3).toInt());
        else if (op == "up")
            server(f.value(1))->up();
        else if (op == "down")
        {
            server(f.value(1))->down();
            server(f.value(1))->log.append("down");
        }
        else if (op == "drop")
        {
            server(f.value(1))->drop();
            server(f.value(1))->log.append("drop");
        }
        else if (op == "wait")
            timed = true;
        else
        {
            fprintf(stderr, "bus_oracle: unknown step %s\n", qPrintable(op));
            exit(2);
        }

        runFor(timed ? f.value(1).toLongLong() : 0);

        out << "[" << number++ << "] " << esc(step) << "\n";
        for (int i = 0; i < servers.count(); i++)
            for (const QString& line : servers.at(i)->log)
                out << "io " << i << " " << esc(line) << "\n";
        // What happens at one moment from timers of different owners can come
        // in either order, so what a wait set off is compared as a set.
        if (timed)
            std::sort(dmLines.begin(), dmLines.end());
        for (const QString& line : dmLines)
            out << "dm " << line << "\n";
        std::sort(evLines.begin(), evLines.end());
        for (const QString& line : evLines)
            out << "ev " << line << "\n";
        for (const QString& line : stateLines())
            out << "st " << line << "\n";
        const QString db = dbLines().join("\n");
        if (db == lastDb)
            out << "db same\n";
        else
            for (const QString& line : dbLines())
                out << "db " << line << "\n";
        lastDb = db;
        out.flush();
    }
}

} // namespace

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: bus_oracle <cases file> <case name>\n");
        return 2;
    }

    qputenv("QT_NO_GLIB", "1");
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");
    // The managers' own qDebug/qWarning lines are not compared.
    qputenv("QT_LOGGING_RULES", "*=false");

    vclock::mainThread = pthread_self();
    vclock::on = true;

    QApplication application(argc, argv);
    if (dynamic_cast<QEventDispatcherUNIX*>(QAbstractEventDispatcher::instance()) == nullptr)
    {
        fprintf(stderr, "bus_oracle: not the Unix event dispatcher (set QT_NO_GLIB=1)\n");
        return 2;
    }

    // Four ports in a row that nothing on 127.0.0.1-6 listens on, below
    // Linux's ephemeral range (32768 and up): a port found free there could
    // be taken by an outgoing connection before the case listened on it
    // ("cannot listen on 127.0.0.1:49758", Oracle nightly 2026-12-23).
    for (int attempt = 0; attempt < 50 && portBase == 0; attempt++)
    {
        const int base = 20000 + (int(getpid()) * 7 + attempt * 97) % 12000;
        bool free = true;
        for (int a = 1; a <= 6 && free; a++)
            for (int p = 0; p < 4 && free; p++)
            {
                QTcpServer probe;
                free = probe.listen(QHostAddress(QString("127.0.0.%1").arg(a)), quint16(base + p));
            }
        if (free)
            portBase = base;
    }

    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
    {
        fprintf(stderr, "bus_oracle: cannot read %s\n", argv[1]);
        return 2;
    }
    const QString wanted = QString::fromLocal8Bit(argv[2]);
    QStringList steps;
    bool found = false;
    bool inCase = false;
    QTextStream in(&file);
    in.setEncoding(QStringConverter::Utf8);
    while (!in.atEnd())
    {
        const QString line = in.readLine();
        if (line.startsWith("case "))
        {
            inCase = line.mid(5) == wanted;
            found = found || inCase;
        }
        else if (line == "end")
            inCase = false;
        else if (inCase && line.startsWith("names\t"))
        {
            for (const QString& name : line.mid(6).split('\t'))
                names.append(unescape(name));
        }
        else if (inCase && !line.isEmpty())
            steps.append(line);
    }
    if (!found)
    {
        fprintf(stderr, "bus_oracle: no case %s\n", argv[2]);
        return 2;
    }

    QTemporaryDir home;
    QSqlDatabase sql = QSqlDatabase::addDatabase("QSQLITE");
    sql.setDatabaseName(home.filePath("Database.s3db"));
    sql.open();
    DatabaseManager::getInstance().initialize();
    for (const DeviceModel& existing : DatabaseManager::getInstance().getDevice())
        DatabaseManager::getInstance().deleteDevice(existing.getId());

    // Built now, as Main.cpp builds them before anything is initialized, so
    // the library is connected to the device manager's signals first.
    LibraryManager::getInstance();
    DeviceManager::getInstance();
    listen();

    run(steps);
    out.flush();
    fflush(stdout);
    // The managers are process-wide singletons with sockets and timers; one
    // process per case, ended here without their destructors.
    _exit(0);
}
