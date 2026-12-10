// Differential oracle for caspar-osc (work item 167).
//
// Reads cases on stdin, one per line, and writes one result line per case on
// stdout. crates/caspar-osc/tests/differential.rs generates the cases at random
// and compares each result with what caspar-osc does on the same input.
//
//   D <hex datagram>     oscpack (at the commit the client pins) parsing it,
//                        walked as OscPacketListener::ProcessPacket walks it,
//                        printing every argument with oscpack's own accessor,
//                        then " || " and what OscMonitorListener /
//                        OscControlListener::ProcessMessage turn it into
//                        (the same conversion as osc_oracle.cpp, verbatim).
//   E <capacity> <ops>   an osc::OutboundPacketStream of that capacity fed
//                        the ops in order: per op "." or the exception, then
//                        the stream's size, readiness and (when ready) bytes.
//   S <bundle> <type> <hex path> <value>
//                        the real src/Osc/OscSender.cpp sending one value to
//                        a local UDP socket; the datagram as received.
//
// Every case runs in a child process: one input hangs oscpack for good (a
// bundle element size of 0xFFFFFFFC, see DIFFERENCES.md) and is reported as
// HANG; a crash is reported as CRASH <signal>.
//
// Built and run by oracle/osc/differential.sh.

#include "OscSender.h"

#include <osc/OscOutboundPacketStream.h>
// The blob check below needs the argument's position, which oscpack keeps private.
#define private public
#include <osc/OscReceivedElements.h>
#undef private
#include <ip/IpEndpointName.h>

#include <QtCore/QByteArray>
#include <QtCore/QList>
#include <QtCore/QString>
#include <QtCore/QStringDecoder>
#include <QtCore/QStringList>
#include <QtCore/QVariant>

#include <arpa/inet.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

static QString hex(const QByteArray& bytes)
{
    return bytes.isEmpty() ? QString("-") : QString::fromLatin1(bytes.toHex());
}

static QByteArray unhex(const QString& h)
{
    return h == "-" ? QByteArray() : QByteArray::fromHex(h.toLatin1());
}

static QString hexBits(const void* p, int n)
{
    QByteArray b(static_cast<const char*>(p), n);
    std::reverse(b.begin(), b.end());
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

// ---------------------------------------------------------------- decode

struct Walker
{
    QStringList raw;
    QStringList listened;
    IpEndpointName endpoint{"10.0.0.7", 6250};

    // OscPacketListener::ProcessPacket / ProcessBundle, with the element's
    // bounds kept so a blob that runs past the end is not read.
    void packet(const char* data, int size)
    {
        osc::ReceivedPacket p(data, size);
        if (p.IsBundle())
            bundle(osc::ReceivedBundle(p));
        else
            message(osc::ReceivedMessage(p), data + size);
    }

    void bundle(const osc::ReceivedBundle& b)
    {
        for (osc::ReceivedBundle::const_iterator i = b.ElementsBegin(); i != b.ElementsEnd(); ++i)
        {
            if (i->IsBundle())
                bundle(osc::ReceivedBundle(*i));
            else
                message(osc::ReceivedMessage(*i), i->Contents() + i->Size());
        }
    }

    void message(const osc::ReceivedMessage& m, const char* end)
    {
        QStringList args;
        for (osc::ReceivedMessage::const_iterator a = m.ArgumentsBegin(); a != m.ArgumentsEnd(); ++a)
        {
            switch (a->TypeTag())
            {
                case 'T': case 'F': case 'N': case 'I': case '[': case ']':
                    args.append(QString(QChar(a->TypeTag())));
                    break;
                case 'i': args.append(QString("i:%1").arg(a->AsInt32())); break;
                case 'f': { float f = a->AsFloat(); args.append("f:" + hexBits(&f, 4)); break; }
                case 'c': args.append(QString("c:%1").arg(uint(static_cast<unsigned char>(a->AsChar())))); break;
                case 'r': args.append(QString("r:%1").arg(a->AsRgbaColor(), 8, 16, QChar('0'))); break;
                case 'm': args.append(QString("m:%1").arg(a->AsMidiMessage(), 8, 16, QChar('0'))); break;
                case 'h': args.append(QString("h:%1").arg(qint64(a->AsInt64()))); break;
                case 't': args.append(QString("t:%1").arg(quint64(a->AsTimeTag()), 16, 16, QChar('0'))); break;
                case 'd': { double d = a->AsDouble(); args.append("d:" + hexBits(&d, 8)); break; }
                case 's': args.append("s:" + hex(QByteArray(a->AsString()))); break;
                case 'S': args.append("S:" + hex(QByteArray(a->AsSymbol()))); break;
                case 'b':
                {
                    // Where the blob's size field and its bytes would be. The
                    // iterator does not bound them; Init built the exception for
                    // a blob past the end and never threw it.
                    const char* at = a->argumentPtr_;
                    if (at + 4 <= end)
                    {
                        const unsigned char* u = reinterpret_cast<const unsigned char*>(at);
                        quint64 n = (quint64(u[0]) << 24) | (u[1] << 16) | (u[2] << 8) | u[3];
                        if (quint64(end - at) >= 4 + n)
                        {
                            args.append("b:" + hex(QByteArray(at + 4, int(n))));
                            break;
                        }
                    }
                    args.append("b:?");
                    break;
                }
                default: args.append(QString("?%1").arg(QChar(a->TypeTag()))); break;
            }
        }
        raw.append(QString("A %1 %2").arg(hex(QByteArray(m.AddressPattern())), args.isEmpty() ? QString("-") : args.join(',')));

        // ---- verbatim from OscMonitorListener::ProcessMessage ----
        char addressBuffer[256];

        endpoint.AddressAsString(addressBuffer);

        QList<QVariant> arguments;
        for (osc::ReceivedMessage::const_iterator iterator = m.ArgumentsBegin(); iterator != m.ArgumentsEnd(); ++iterator)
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

        QString eventMessage = QString("%1").arg(m.AddressPattern());
        QString eventPath = QString("%1%2").arg(addressBuffer).arg(m.AddressPattern());
        // ---- end verbatim ----

        QStringList described;
        for (const QVariant& v : arguments)
            described.append(describe(v));
        listened.append(QString("M %1 %2 %3").arg(hex(eventMessage.toUtf8()), hex(eventPath.toUtf8()),
                                                 described.isEmpty() ? QString("-") : described.join(',')));
    }
};

static QString runDecode(const QStringList& f)
{
    QByteArray packet = unhex(f.value(1, "-"));
    // Room past the end: oscpack reads a blob size it never bounds-checked.
    std::vector<char> buffer(packet.size() + 64, '\0');
    std::memcpy(buffer.data(), packet.constData(), packet.size());

    Walker walker;
    QString end;
    try
    {
        walker.packet(buffer.data(), packet.size());
        end = "OK";
    }
    catch (const osc::Exception& e)
    {
        end = QString("E %1").arg(e.what());
    }
    walker.raw.append(end);
    walker.listened.append(end);
    return walker.raw.join(" ; ") + " || " + walker.listened.join(" ; ");
}

// ---------------------------------------------------------------- encode

static QString runEncode(const QStringList& f)
{
    std::size_t capacity = f.value(1).toULong();
    std::vector<char> buffer(capacity + 1);
    osc::OutboundPacketStream stream(buffer.data(), capacity);

    QStringList results;
    std::vector<QByteArray> keep; // strings must outlive the op
    for (int i = 2; i < f.size(); ++i)
    {
        const QString op = f[i];
        const QString arg = op.mid(2);
        try
        {
            if (op == "}") stream << osc::EndBundle;
            else if (op == ".") stream << osc::EndMessage;
            else if (op == "T") stream << true;
            else if (op == "F") stream << false;
            else if (op == "N") stream << osc::OscNil;
            else if (op == "I") stream << osc::Infinitum;
            else if (op == "[") stream << osc::BeginArray;
            else if (op == "]") stream << osc::EndArray;
            else if (op.startsWith("{:")) stream << osc::BeginBundle(osc::uint64(arg.toULongLong(nullptr, 16)));
            else if (op.startsWith("M:")) { keep.push_back(unhex(arg)); stream << osc::BeginMessage(keep.back().constData()); }
            else if (op.startsWith("i:")) stream << osc::int32(arg.toInt());
            else if (op.startsWith("f:")) { quint32 b = arg.toUInt(nullptr, 16); float v; std::memcpy(&v, &b, 4); stream << v; }
            else if (op.startsWith("c:")) stream << char(arg.toInt());
            else if (op.startsWith("r:")) stream << osc::RgbaColor(osc::uint32(arg.toUInt(nullptr, 16)));
            else if (op.startsWith("m:")) stream << osc::MidiMessage(osc::uint32(arg.toUInt(nullptr, 16)));
            else if (op.startsWith("h:")) stream << osc::int64(arg.toLongLong());
            else if (op.startsWith("t:")) stream << osc::TimeTag(osc::uint64(arg.toULongLong(nullptr, 16)));
            else if (op.startsWith("d:")) { quint64 b = arg.toULongLong(nullptr, 16); double v; std::memcpy(&v, &b, 8); stream << v; }
            else if (op.startsWith("s:")) { keep.push_back(unhex(arg)); stream << keep.back().constData(); }
            else if (op.startsWith("S:")) { keep.push_back(unhex(arg)); stream << osc::Symbol(keep.back().constData()); }
            else if (op.startsWith("b:")) { keep.push_back(unhex(arg)); stream << osc::Blob(keep.back().constData(), osc::osc_bundle_element_size_t(keep.back().size())); }
            else { results.append("?" + op); continue; }
            results.append(".");
        }
        catch (const osc::Exception& e)
        {
            results.append(QString("X %1").arg(e.what()));
        }
    }
    QString state = QString("%1 %2").arg(stream.Size()).arg(stream.IsReady() ? 1 : 0);
    if (stream.IsReady())
        state += " " + hex(QByteArray(stream.Data(), int(stream.Size())));
    return results.join('|') + " => " + state;
}

// ---------------------------------------------------------------- send

static QString runSend(const QStringList& f)
{
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    sockaddr_in addr{};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (bind(fd, (sockaddr*)&addr, sizeof(addr)) < 0)
        return "NOSOCKET";
    socklen_t len = sizeof(addr);
    getsockname(fd, (sockaddr*)&addr, &len);
    timeval tv{0, 200000};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));

    bool useBundle = f[1] == "1";
    QString type = f[2];
    // Not QString::fromUtf8: it drops a leading BOM, which a QString the
    // client sends from a rundown or setting can hold.
    auto keepBom = [](const QByteArray& utf8) {
        QStringDecoder decode(QStringDecoder::Utf8, QStringConverter::Flag::Stateless | QStringConverter::Flag::ConvertInitialBom);
        return QString(decode(utf8));
    };
    QString path = keepBom(unhex(f[3]));
    QString text = f.value(4);

    QVariant value;
    if (type == "b") value = QVariant(text == "1");
    else if (type == "d") { quint64 b = text.toULongLong(nullptr, 16); double v; std::memcpy(&v, &b, 8); value = QVariant(v); }
    else if (type == "f") { quint32 b = text.toUInt(nullptr, 16); float v; std::memcpy(&v, &b, 4); value = QVariant(v); }
    else if (type == "i") value = QVariant(text.toInt());
    else if (type == "s") value = QVariant(keepBom(unhex(text)));
    else if (type == "l") value = QVariant(text.toLongLong());

    OscSender sender;
    try
    {
        sender.send("127.0.0.1", ntohs(addr.sin_port), path, value, useBundle);
    }
    catch (const std::exception& e)
    {
        close(fd);
        return QString("THROW %1").arg(e.what());
    }
    static char datagram[70000];
    ssize_t n = recv(fd, datagram, sizeof(datagram), 0);
    close(fd);
    return n < 0 ? QString("NOTHING") : QString("SENT %1").arg(hex(QByteArray(datagram, int(n))));
}

// ---------------------------------------------------------------- driver

static QString runCase(const QStringList& f)
{
    if (f[0] == "D") return runDecode(f);
    if (f[0] == "E") return runEncode(f);
    if (f[0] == "S") return runSend(f);
    return "?";
}

static QString inChild(const QStringList& f, int limitMs)
{
    int fds[2];
    if (pipe(fds) != 0)
        return "NOPIPE";
    pid_t child = fork();
    if (child == 0)
    {
        close(fds[0]);
        QByteArray result = runCase(f).toUtf8();
        const char* p = result.constData();
        ssize_t left = result.size();
        while (left > 0)
        {
            ssize_t n = write(fds[1], p, size_t(left));
            if (n <= 0) _exit(1);
            p += n;
            left -= n;
        }
        _exit(0);
    }
    close(fds[1]);
    QByteArray result;
    int status = 0;
    bool hung = false;
    const auto started = std::chrono::steady_clock::now();
    for (;;)
    {
        pollfd pfd{fds[0], POLLIN, 0};
        if (poll(&pfd, 1, 10) > 0)
        {
            char chunk[65536];
            ssize_t n = read(fds[0], chunk, sizeof(chunk));
            if (n > 0) { result.append(chunk, int(n)); continue; }
        }
        if (waitpid(child, &status, WNOHANG) == child)
            break;
        if (std::chrono::steady_clock::now() - started > std::chrono::milliseconds(limitMs))
        {
            kill(child, SIGKILL);
            waitpid(child, &status, 0);
            hung = true;
            break;
        }
    }
    for (;;)
    {
        char chunk[65536];
        ssize_t n = read(fds[0], chunk, sizeof(chunk));
        if (n <= 0) break;
        result.append(chunk, int(n));
    }
    close(fds[0]);
    if (hung) return "HANG";
    if (WIFSIGNALED(status)) return QString("CRASH %1").arg(WTERMSIG(status));
    return QString::fromUtf8(result);
}

#ifdef NOFORK
#define inChild(f, limit) runCase(f)
#endif
int main()
{
    std::string line;
    while (std::getline(std::cin, line))
    {
        if (line.empty() || line[0] == '#')
            continue;
        QStringList f = QString::fromStdString(line).split(' ', Qt::SkipEmptyParts);
        // A real hang is rare; a slow machine is not. Confirm with a longer wait.
        QString result = inChild(f, 2000);
        if (result == "HANG")
            result = inChild(f, 15000);
        std::cout << result.toStdString() << '\n' << std::flush;
    }
    return 0;
}
