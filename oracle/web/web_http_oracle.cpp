// Oracle for crates/caspar-web: drives the original src/Web/HttpRequest.cpp
// and HttpResponseLog.cpp (compiled unmodified) against a scripted HTTP
// server in the same process, and prints, for each scenario, the raw bytes
// the server received and what HttpResponseLog was told.
//
// Scenarios: crates/caspar-web/tests/data/http_scenarios.txt
//   R <path> <hex response>      response for a request path ("AUTH": 401
//                                until a Basic Authorization header arrives;
//                                "AUTH <realm> <base64>": 401 for <realm> until
//                                "Basic <base64>" arrives)
//   S <name> <method> <hex url> [<hex key> <hex value>]...
//   N                            a new HttpRequest (and QNetworkAccessManager)
// "PORT" in URLs and responses is the server's port; in the output it is
// written back as PORT so runs compare.
//
// Accept-Encoding is printed as "gzip, deflate", what the release builds
// (official Qt binaries, zlib only) send; a distribution Qt adds br/zstd.
#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtCore/QTimer>
#include <QtCore/QUrlQuery>
#include <QtNetwork/QTcpServer>
#include <QtNetwork/QTcpSocket>
#include <cstdio>

#include "HttpRequest.h"
#include "HttpResponseLog.h"

static QMap<QByteArray, QByteArray> routes;
static QByteArray received;
static QByteArray portText;

static QByteArray respond(const QByteArray& head)
{
    QByteArray target = head.split(' ').value(1);
    QByteArray path = target.split('?').value(0);
    QByteArray resp = routes.value(path, "HTTP/1.1 404 Not Found\r\nContent-Length: 7\r\n\r\nmissing");
    if (resp.startsWith("AUTH ")) {
        // "AUTH <realm> <base64>": 401 for realm <realm> unless the client
        // sends exactly "Basic <base64>" (added by mutation testing, item 364)
        QList<QByteArray> f = resp.split(' ');
        int at = head.indexOf("\r\nAuthorization: ");
        QByteArray value = at < 0 ? QByteArray() : head.mid(at + 17, head.indexOf("\r\n", at + 2) - at - 17);
        if (value != "Basic " + f.value(2))
            return "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"" + f.value(1) + "\"\r\nContent-Length: 6\r\n\r\ndenied";
        return "HTTP/1.1 200 OK\r\nContent-Length: " + QByteArray::number(value.size()) + "\r\n\r\n" + value;
    }
    if (resp == "AUTH") {
        int at = head.indexOf("\r\nAuthorization: ");
        if (at < 0)
            return "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 6\r\n\r\ndenied";
        QByteArray value = head.mid(at + 17, head.indexOf("\r\n", at + 2) - at - 17);
        return "HTTP/1.1 200 OK\r\nContent-Length: " + QByteArray::number(value.size()) + "\r\n\r\n" + value;
    }
    return resp.replace("PORT", portText);
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    QFile file(argv[1]);
    file.open(QIODevice::ReadOnly);
    QList<QList<QByteArray>> scenarios;
    for (const QByteArray& line : file.readAll().split('\n')) {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        QList<QByteArray> f = line.split('\t');
        if (f[0] == "R")
            routes[f[1]] = QByteArray::fromHex(f[2]);
        else
            scenarios << f;
    }

    QTcpServer server;
    server.listen(QHostAddress::LocalHost);
    portText = QByteArray::number(server.serverPort());
    QObject::connect(&server, &QTcpServer::newConnection, [&]() {
        while (QTcpSocket* s = server.nextPendingConnection()) {
            auto buffer = new QByteArray;
            QObject::connect(s, &QTcpSocket::readyRead, [s, buffer]() {
                *buffer += s->readAll();
                for (;;) {
                    int end = buffer->indexOf("\r\n\r\n");
                    if (end < 0)
                        return;
                    QByteArray head = buffer->left(end + 4);
                    int length = 0;
                    int cl = head.indexOf("Content-Length: ");
                    if (cl >= 0)
                        length = head.mid(cl + 16, head.indexOf("\r\n", cl) - cl - 16).toInt();
                    if (buffer->size() < end + 4 + length)
                        return;
                    received += buffer->left(end + 4 + length);
                    received += "\n--\n";
                    buffer->remove(0, end + 4 + length);
                    QByteArray resp = respond(head);
                    s->write(resp);
                    if (resp.contains("Connection: close") || resp.startsWith("HTTP/1.0"))
                        s->disconnectFromHost();
                }
            });
        }
    });

    HttpRequest* request = new HttpRequest;
    int index = 0;
    std::function<void()> next = [&]() {
        while (index < scenarios.size() && scenarios[index][0] == "N") {
            request->deleteLater();
            request = new HttpRequest;
            ++index;
        }
        if (index == scenarios.size()) {
            app.quit();
            return;
        }
        const QList<QByteArray> f = scenarios[index++];
        received.clear();
        QUrlQuery query;
        for (int i = 4; i + 1 < f.size(); i += 2)
            query.addQueryItem(QString::fromUtf8(QByteArray::fromHex(f[i])), QString::fromUtf8(QByteArray::fromHex(f[i + 1])));
        // `fe80::1%eth0` fails at once on a machine without eth0, but where
        // eth0 has a link-local route (GitHub's runners, 2026-12-22) the SYN
        // goes out, nothing answers and the run never ends. An interface
        // that is nowhere keeps the case and its quick failure, as the Rust
        // replay in crates/caspar-web/tests/differential.rs does; the log
        // names eth0 again. Likewise `localhost.` (trailing dot): not found
        // where the golden files were made, but systemd-resolved (GitHub's
        // runners) answers it, so it goes to a name that is nowhere.
        QString url = QString::fromUtf8(QByteArray::fromHex(f[3])).replace("PORT", portText)
                          .replace("%25eth0]", "%25nosuchif0]")
                          .replace("localhost.:", "localhost.invalid.:");
        printf("== %s\n", f[1].constData());
        if (f[2] == "GET")
            request->sendGet(url, query);
        else
            request->sendPost(url, query);
    };

    // WEB_ORACLE_SETTLE_MS: wait that long after a reply before reading what
    // the server received, so a request Qt sends after finishing the reply
    // (the one past the redirect limit) is counted where it belongs.
    const int settle = qEnvironmentVariableIntValue("WEB_ORACLE_SETTLE_MS");
    QObject::connect(&HttpResponseLog::getInstance(), &HttpResponseLog::responseReceived,
                     [&](const QString& method, const QString& url, int status, const QString& body) {
        QTimer::singleShot(settle, [&, method, url, status, body]() {
        QByteArray wire = received;
        wire.replace("zstd, br, gzip, deflate", "gzip, deflate");
        wire.replace(portText, "PORT");
        printf("wire %s\n", wire.toHex().constData());
        printf("log %s %s %d %s\n", qPrintable(method), QString(url).replace(portText, "PORT").replace("%25nosuchif0]", "%25eth0]").replace("localhost.invalid.:", "localhost.:").toUtf8().toHex().constData(),
               status, body.toUtf8().toHex().constData());
        fflush(stdout);
        QTimer::singleShot(0, next);
        });
    });

    QTimer::singleShot(0, next);
    return app.exec();
}
