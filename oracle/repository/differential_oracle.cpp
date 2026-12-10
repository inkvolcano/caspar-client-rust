// Differential oracle for crates/caspar-repository (item 177): runs the
// original src/Repository/RrupDevice.cpp and RepositoryDevice.cpp, compiled
// unmodified, over random RRUP streams and prints what they make of them.
//
// Input (crates/caspar-repository/tests/data/differential.cases, written by
// tests/differential.rs): blocks of
//
//   case <name>
//   S <hex rundown> <hex profile>   subscribe(rundown, profile)
//   D <hex>                         one read that returns exactly these bytes
//   B <total> <chunk> <hex pattern> the pattern repeated to <total> bytes,
//                                   delivered in reads of <chunk> bytes
//   R                               the connection drops and comes back
//   end
//
// Each case gets a fresh device. The socket is replaced by one that returns
// the scripted bytes read by read, so every chunk boundary is exactly where
// the case puts it (a real TCP connection would merge them). The device's own
// readMessage() and sendNotification() do the work.
//
// Output per case: "case <name>", then one line per thing the device does:
//
//   sent <bytes>                    what writeMessage put on the socket
//   change ADD <id> <data>          repositoryChanged, in order
//   change REMOVE <id>
//   ignored                         a message that is not ADD or REMOVE
//   malformed                       ADD with fewer than three lines, or
//                                   REMOVE with fewer than two: the original
//                                   reads past the end of the line list
//                                   (undefined behaviour), so the oracle
//                                   reports it instead of calling into it
//   reconnect clean|pending         whether the device held part of a
//                                   message (text or a cut UTF-8 sequence)
//
// Byte strings are hex, or "#<length>:<FNV-1a 64>" above 200 bytes.
//
// The only liberties: `#define private public` around the headers, so the
// socket and readMessage() can be reached without a network, and the
// malformed check above.
#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <cstdio>
#include <cstring>

#define private public
#define protected public
#include "RepositoryDevice.h"
#undef protected
#undef private

static QByteArray show(const QByteArray& b)
{
    if (b.size() <= 200)
        return b.toHex();
    quint64 h = 0xcbf29ce484222325ULL;
    for (unsigned char c : b) {
        h ^= c;
        h *= 0x100000001b3ULL;
    }
    return "#" + QByteArray::number(b.size()) + ":" + QByteArray::number(h, 16).rightJustified(16, '0');
}

// A QTcpSocket that reads from a script and records what is written.
class ScriptSocket : public QTcpSocket
{
public:
    QByteArray pending;
    QByteArray written;

    ScriptSocket() { QIODevice::open(QIODevice::ReadWrite | QIODevice::Unbuffered); }
    qint64 bytesAvailable() const override { return pending.size(); }
    bool isSequential() const override { return true; }

protected:
    qint64 readData(char* data, qint64 max) override
    {
        const qint64 n = qMin<qint64>(max, pending.size());
        memcpy(data, pending.constData(), n);
        pending.remove(0, n);
        return n;
    }
    qint64 writeData(const char* data, qint64 len) override
    {
        written.append(data, len);
        return len;
    }
};

class Device : public RepositoryDevice
{
public:
    Device() : RepositoryDevice("127.0.0.1") {}

    void sendNotification() override
    {
        const int lines = response.split("\r\n").size();
        if ((command == ADD && lines < 3) || (command == REMOVE && lines < 2)) {
            printf("malformed\n");
            resetDevice();
            return;
        }
        if (command == NONE)
            printf("ignored\n");
        RepositoryDevice::sendNotification();
    }
};

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    QFile file(argv[1]);
    if (!file.open(QIODevice::ReadOnly)) {
        fprintf(stderr, "cannot open %s\n", argv[1]);
        return 1;
    }

    Device* device = nullptr;
    ScriptSocket* socket = nullptr;
    auto deliver = [&](const QByteArray& bytes) {
        socket->pending = bytes;
        device->readMessage();
    };

    for (const QByteArray& raw : file.readAll().split('\n')) {
        const QList<QByteArray> f = raw.split(' ');
        const QByteArray& tag = f[0];
        if (raw.isEmpty() || raw.startsWith('#'))
            continue;
        if (tag == "case") {
            printf("case %s\n", f.value(1).constData());
            device = new Device;
            socket = new ScriptSocket;
            device->socket = socket;
            device->connected = true;
            QObject::connect(device, &RepositoryDevice::repositoryChanged,
                             [](const RepositoryChangeModel& m, RepositoryDevice&) {
                                 if (m.getType() == "ADD")
                                     printf("change ADD %s %s\n", show(m.getStoryId().toUtf8()).constData(),
                                            show(m.getData().toUtf8()).constData());
                                 else
                                     printf("change %s %s\n", qPrintable(m.getType()),
                                            show(m.getStoryId().toUtf8()).constData());
                             });
        } else if (tag == "S") {
            socket->written.clear();
            device->subscribe(QString::fromUtf8(QByteArray::fromHex(f.value(1))),
                              QString::fromUtf8(QByteArray::fromHex(f.value(2))));
            printf("sent %s\n", show(socket->written).constData());
        } else if (tag == "D") {
            deliver(QByteArray::fromHex(f.value(1)));
        } else if (tag == "B") {
            const int total = f.value(1).toInt();
            const int chunk = f.value(2).toInt();
            const QByteArray pattern = QByteArray::fromHex(f.value(3));
            QByteArray all;
            while (all.size() < total)
                all += pattern;
            all.truncate(total);
            for (int i = 0; i < total; i += chunk)
                deliver(all.mid(i, chunk));
        } else if (tag == "R") {
            const bool pending = !device->fragments.isEmpty() || device->decoder->needsMoreData();
            printf("reconnect %s\n", pending ? "pending" : "clean");
        } else if (tag == "end") {
            delete device; // owns the socket
            device = nullptr;
            fflush(stdout);
        }
    }
    return 0;
}
