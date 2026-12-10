// Golden output for caspar-osc, from the original code.
//
// Three parts, each reading one input file from crates/caspar-osc/tests/data/
// and writing its golden twin next to it:
//
//   packets.txt   -> packets.golden    oscpack (CasparCG/oscpack at the commit the
//                                      client pins) parsing each datagram, with the
//                                      argument conversion of OscMonitorListener /
//                                      OscControlListener::ProcessMessage, copied
//                                      verbatim below, and the exception the guard
//                                      in their ProcessPacket catches.
//   sends.txt     -> sends.golden      the real src/Osc/OscSender.cpp sending to a
//                                      local UDP socket; the datagram as received.
//   websocket.txt -> websocket.golden  the JSON handling of
//                                      OscWebSocketListener::textMessageReceived,
//                                      copied verbatim (QtWebSockets itself is not
//                                      needed to parse a frame).
//
// Build and run with oracle/osc/build.sh.

#include "OscSender.h"

#include <osc/OscPacketListener.h>
#include <osc/OscReceivedElements.h>
#include <ip/IpEndpointName.h>

#include <QtCore/QByteArray>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QJsonValue>
#include <QtCore/QList>
#include <QtCore/QString>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>
#include <QtCore/QVariant>

#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
#include <poll.h>
#include <signal.h>
#include <sys/wait.h>

#include <cstring>
#include <vector>

static QString hex(const QByteArray& bytes)
{
    return bytes.isEmpty() ? QString("-") : QString::fromLatin1(bytes.toHex());
}

static QString hexBits(const void* p, int n)
{
    QByteArray b(static_cast<const char*>(p), n);
    std::reverse(b.begin(), b.end()); // big endian, as on the wire
    return QString::fromLatin1(b.toHex());
}

static QString describe(const QVariant& v)
{
    switch (v.userType())
    {
        case QMetaType::Bool: return QString("b:%1").arg(v.toBool() ? 1 : 0);
        case QMetaType::Int: return QString("i:%1").arg(v.toInt());
        case QMetaType::LongLong: return QString("l:%1").arg(v.toLongLong());
        case QMetaType::Float: { float f = v.toFloat(); return "f:" + hexBits(&f, 4); }
        case QMetaType::Double: { double d = v.toDouble(); return "d:" + hexBits(&d, 8); }
        case QMetaType::QString: return "s:" + hex(v.toString().toUtf8());
        default: return QString("?:%1").arg(v.typeName());
    }
}

static QStringList readLines(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        qFatal("cannot read %s", qPrintable(path));
    QStringList lines;
    for (const QByteArray& line : file.readAll().split('\n'))
        if (!line.isEmpty() && !line.startsWith('#'))
            lines.append(QString::fromLatin1(line));
    return lines;
}

static QByteArray unhex(const QString& h)
{
    return h == "-" ? QByteArray() : QByteArray::fromHex(h.toLatin1());
}

static void writeLines(const QString& path, const QStringList& lines)
{
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        qFatal("cannot write %s", qPrintable(path));
    for (const QString& line : lines)
        file.write(line.toUtf8() + "\n");
}

// ---------------------------------------------------------------- packets

class RecordingListener : public osc::OscPacketListener
{
    public:
        QStringList out;

        void feed(const char* data, int size, const IpEndpointName& endpoint)
        {
            // The guard both listeners put around the base ProcessPacket.
            try
            {
                osc::OscPacketListener::ProcessPacket(data, size, endpoint);
                out.append("OK");
            }
            catch (const osc::Exception& e)
            {
                out.append(QString("E %1").arg(e.what()));
            }
        }

    protected:
        void ProcessMessage(const osc::ReceivedMessage& message, const IpEndpointName& endpoint) override
        {
            // ---- verbatim from OscMonitorListener::ProcessMessage ----
            char addressBuffer[256];

            endpoint.AddressAsString(addressBuffer);

            QList<QVariant> arguments;
            for (osc::ReceivedMessage::const_iterator iterator = message.ArgumentsBegin(); iterator != message.ArgumentsEnd(); ++iterator)
            {
                const osc::ReceivedMessageArgument& argument = *iterator;

                if (argument.IsBool())
                    arguments.append(argument.AsBool());
                else if (argument.IsInt32())
                    arguments.append(QVariant::fromValue<qint32>(argument.AsInt32()));
                else if (argument.IsInt64())
                    arguments.append(QVariant::fromValue<qint64>(argument.AsInt64()));
                else if (argument.IsFloat())
                    arguments.append(argument.AsFloat());
                else if (argument.IsDouble())
                    arguments.append(argument.AsDouble());
                else if (argument.IsString())
                    arguments.append(argument.AsString());
            }

            QString eventMessage = QString("%1").arg(message.AddressPattern());
            QString eventPath = QString("%1%2").arg(addressBuffer).arg(message.AddressPattern());
            // ---- end verbatim ----

            QStringList args;
            for (const QVariant& a : arguments)
                args.append(describe(a));
            out.append(QString("M %1 %2 %3").arg(hex(eventMessage.toUtf8()), hex(eventPath.toUtf8()), args.isEmpty() ? QString("-") : args.join(',')));
        }
};

static void runPackets(const QString& dir)
{
    QStringList golden;
    IpEndpointName from("10.0.0.7", 6250);
    for (const QString& line : readLines(dir + "packets.txt"))
    {
        QByteArray packet = unhex(line);
        // Room past the end: oscpack reads a blob size it never bounds-checked.
        std::vector<char> buffer(packet.size() + 64, '\0');
        std::memcpy(buffer.data(), packet.constData(), packet.size());

        // In a child, because one input hangs oscpack for good: a bundle element
        // size of 0xFFFFFFFC wraps `p += 4 + elementSize` to `p += 0` in
        // ReceivedBundle::Init. That is recorded as HANG.
        int fds[2];
        if (pipe(fds) != 0)
            qFatal("pipe");
        pid_t child = fork();
        if (child == 0)
        {
            close(fds[0]);
            RecordingListener listener;
            listener.feed(buffer.data(), packet.size(), from);
            QByteArray result = listener.out.join(" ; ").toUtf8();
            if (write(fds[1], result.constData(), result.size()) < 0)
                _exit(1);
            _exit(0);
        }
        close(fds[1]);
        QByteArray result;
        bool hung = false;
        for (int waited = 0;; waited += 10)
        {
            int status = 0;
            pollfd pfd{fds[0], POLLIN, 0};
            if (poll(&pfd, 1, 10) > 0)
            {
                char chunk[4096];
                ssize_t n = read(fds[0], chunk, sizeof(chunk));
                if (n > 0) { result.append(chunk, int(n)); continue; }
            }
            if (waitpid(child, &status, WNOHANG) == child)
                break;
            if (waited > 10000)
            {
                kill(child, SIGKILL);
                waitpid(child, &status, 0);
                hung = true;
                break;
            }
        }
        for (;;)
        {
            char chunk[4096];
            ssize_t n = read(fds[0], chunk, sizeof(chunk));
            if (n <= 0) break;
            result.append(chunk, int(n));
        }
        close(fds[0]);
        golden.append(hung ? QString("HANG") : QString::fromUtf8(result));
    }
    writeLines(dir + "packets.golden", golden);
}

// ---------------------------------------------------------------- sends

static void runSends(const QString& dir)
{
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    sockaddr_in addr{};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = 0;
    if (bind(fd, (sockaddr*)&addr, sizeof(addr)) < 0)
        qFatal("bind");
    socklen_t len = sizeof(addr);
    getsockname(fd, (sockaddr*)&addr, &len);
    int port = ntohs(addr.sin_port);
    timeval tv{0, 200000};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));

    OscSender sender;
    QStringList golden;
    for (const QString& line : readLines(dir + "sends.txt"))
    {
        QStringList f = line.split(' ');
        bool useBundle = f[0] == "1";
        QString type = f[1];
        QString path = QString::fromUtf8(unhex(f[2]));
        QString text = QString::fromUtf8(unhex(f[3]));

        QVariant value;
        if (type == "b") value = QVariant(text == "1");
        else if (type == "d") value = QVariant(text.toDouble());
        else if (type == "f") value = QVariant(text.toFloat());
        else if (type == "i") value = QVariant(text.toInt());
        else if (type == "s") value = QVariant(text);
        else if (type == "l") value = QVariant(text.toLongLong());

        try
        {
            sender.send("127.0.0.1", port, path, value, useBundle);
        }
        catch (const std::exception& e)
        {
            golden.append(QString("THROW %1").arg(e.what()));
            continue;
        }

        char buffer[70000];
        ssize_t n = recv(fd, buffer, sizeof(buffer), 0);
        if (n < 0)
            golden.append("NOTHING");
        else
            golden.append(QString("SENT %1").arg(hex(QByteArray(buffer, int(n)))));
    }
    close(fd);
    writeLines(dir + "sends.golden", golden);
}

// ---------------------------------------------------------------- websocket

static void runWebSocket(const QString& dir)
{
    QStringList golden;
    for (const QString& line : readLines(dir + "websocket.txt"))
    {
        QString message = QString::fromUtf8(unhex(line));

        // ---- verbatim from OscWebSocketListener::textMessageReceived ----
        QJsonDocument document = QJsonDocument::fromJson(message.toUtf8());
        QJsonObject object = document.object();

        QString path = object.value("path").toString();

        QList<QVariant> arguments;
        QJsonArray array = object.value("args").toArray();
        for (int i = 0; i < array.count(); i++)
        {
            if (array[i].isBool())
                arguments.append(array[i].toBool());
            else if (array[i].isDouble())
                arguments.append(array[i].toDouble());
            else if (array[i].isString())
                arguments.append(array[i].toString());
        }

        if (!path.isEmpty() && arguments.count() > 0)
        // ---- end verbatim (the dispatch) ----
        {
            QStringList args;
            for (const QVariant& a : arguments)
                args.append(describe(a));
            golden.append(QString("D %1 %2").arg(hex(path.toUtf8()), args.join(',')));
        }
        else
        {
            golden.append("NONE");
        }
    }
    writeLines(dir + "websocket.golden", golden);
}

int main(int argc, char* argv[])
{
    QString dir = argc > 1 ? QString(argv[1]) : QString("crates/caspar-osc/tests/data/");
    runPackets(dir);
    runSends(dir);
    runWebSocket(dir);
    return 0;
}
