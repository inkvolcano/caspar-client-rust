// Oracle for crates/caspar-repository: drives the original
// src/Repository/RrupDevice.cpp and RepositoryDevice.cpp (compiled
// unmodified) against a scripted repository server in the same process.
//
// The client side does what RundownTreeWidget does: connectDevice(), and on
// every connectionStateChanged subscribe(rundown, profile). The server sends
// the chunks of crates/caspar-repository/tests/data/rrup_script.txt, closes
// the connection, and on the reconnect five seconds later sends the C2
// chunks. Printed: every signal, and what the server received.
#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QTimer>
#include <QtNetwork/QTcpServer>
#include <QtNetwork/QTcpSocket>
#include <cstdio>
#include <functional>

#include "RepositoryDevice.h"

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    QFile file(argv[1]);
    file.open(QIODevice::ReadOnly);
    QList<QByteArray> c1, c2, resolve;
    for (const QByteArray& line : file.readAll().split('\n')) {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        QList<QByteArray> f = line.split('\t');
        QByteArray value = QByteArray::fromHex(f.value(1));
        if (f[0] == "C1") c1 << value;
        else if (f[0] == "C2") c2 << value;
        else resolve << value;
    }

    for (const QByteArray& a : resolve) {
        RepositoryDevice d(QString::fromUtf8(a));
        printf("resolve %s %s\n", a.toHex().constData(), d.resolveIpAddress().toUtf8().toHex().constData());
    }

    QTcpServer server;
    server.listen(QHostAddress::LocalHost);
    int connection = 0;
    QObject::connect(&server, &QTcpServer::newConnection, [&]() {
        QTcpSocket* s = server.nextPendingConnection();
        const int number = ++connection;
        auto received = new QByteArray;
        QObject::connect(s, &QTcpSocket::readyRead, [=, &app]() {
            *received += s->readAll();
            if (!received->endsWith("\r\n"))
                return;
            printf("server%d received %s\n", number, received->toHex().constData());
            fflush(stdout);
            received->clear();
            const QList<QByteArray> chunks = number == 1 ? c1 : c2;
            int delay = 0;
            for (const QByteArray& chunk : chunks) {
                delay += 30;
                QTimer::singleShot(delay, s, [s, chunk]() { s->write(chunk); s->flush(); });
            }
            QTimer::singleShot(delay + 200, s, [s, number, &app]() {
                if (number == 1)
                    s->disconnectFromHost();
                else
                    app.quit();
            });
        });
    });

    RepositoryDevice device("127.0.0.1", server.serverPort());
    QObject::connect(&device, &RepositoryDevice::connectionStateChanged, [](RepositoryDevice& d) {
        printf("state %d\n", d.isConnected());
        fflush(stdout);
        d.subscribe("news 18:00", "web");
    });
    QObject::connect(&device, &RepositoryDevice::repositoryChanged, [](const RepositoryChangeModel& m, RepositoryDevice&) {
        printf("change %s %s %s\n", qPrintable(m.getType()), m.getStoryId().toUtf8().toHex().constData(),
               m.getData().toUtf8().toHex().constData());
        fflush(stdout);
    });
    device.connectDevice();
    const int result = app.exec();
    device.disconnectDevice();
    return result;
}
