// What Qt 6 does with the network setups of work items 297 and 298, in the
// calls the original client makes: QTcpSocket::connectToHost (AmcpDevice,
// RepositoryDevice), QHostInfo::fromName (CasparDevice::resolveIpAddress) and
// a default QNetworkAccessManager (web items, updater, What's New, bug report
// relay). The client never touches QNetworkProxy, so whatever proxy is used
// is Qt's default.
//
//   net_oracle connect <host> <port> [timeout ms]
//   net_oracle lookup <host>
//   net_oracle get <url>
//   net_oracle proxy <url>
//
// One line per call, on stdout.
#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QTimer>
#include <QtNetwork/QHostInfo>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkProxy>
#include <QtNetwork/QNetworkProxyFactory>
#include <QtNetwork/QNetworkReply>
#include <QtNetwork/QTcpSocket>

#include <cstdio>

static QString proxyType(const QNetworkProxy& proxy);

// "http host:port", with "user:password@" before the host when the proxy
// carries credentials (Qt answers a 407 / SOCKS auth request with them).
static QString proxyText(const QNetworkProxy& proxy)
{
    QString text = proxyType(proxy);
    if (!proxy.user().isEmpty() || !proxy.password().isEmpty())
    {
        const qsizetype space = text.indexOf(' ');
        if (space >= 0)
            text.insert(space + 1, QString("%1:%2@").arg(proxy.user(), proxy.password()));
    }
    return text;
}

static QString proxyType(const QNetworkProxy& proxy)
{
    switch (proxy.type())
    {
        case QNetworkProxy::NoProxy: return "none";
        case QNetworkProxy::DefaultProxy: return "default";
        case QNetworkProxy::HttpProxy: return QString("http %1:%2").arg(proxy.hostName()).arg(proxy.port());
        case QNetworkProxy::Socks5Proxy: return QString("socks5 %1:%2").arg(proxy.hostName()).arg(proxy.port());
        case QNetworkProxy::HttpCachingProxy: return QString("http-caching %1:%2").arg(proxy.hostName()).arg(proxy.port());
        case QNetworkProxy::FtpCachingProxy: return QString("ftp-caching %1:%2").arg(proxy.hostName()).arg(proxy.port());
    }
    return "?";
}

static void out(const QString& line)
{
    std::printf("%s\n", qPrintable(line));
    std::fflush(stdout);
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() < 3)
        return 2;
    const QString verb = args.at(1);

    if (verb == "lookup")
    {
        const QHostInfo info = QHostInfo::fromName(args.at(2));
        QStringList addresses;
        for (const QHostAddress& a : info.addresses())
            addresses << a.toString();
        out(QString("lookup %1 -> %2").arg(args.at(2), info.error() == QHostInfo::NoError ? addresses.join(" ") : QString("error")));
        return 0;
    }

    // The proxy Qt picks, as QNetworkAccessManager (a URL request) and
    // QTcpSocket::connectToHost (a TCP socket to host:port) ask for it.
    if (verb == "proxy")
    {
        const QUrl url(args.at(2));
        const QList<QNetworkProxy> forUrl = QNetworkProxyFactory::proxyForQuery(QNetworkProxyQuery(url));
        const QList<QNetworkProxy> forTcp = QNetworkProxyFactory::proxyForQuery(
            QNetworkProxyQuery(url.host(), url.port(5250), QString(), QNetworkProxyQuery::TcpSocket));
        out(QString("proxy %1 url=%2 tcp=%3").arg(args.at(2),
            forUrl.isEmpty() ? QString("none") : proxyText(forUrl.first()),
            forTcp.isEmpty() ? QString("none") : proxyText(forTcp.first())));
        return 0;
    }

    if (verb == "connect")
    {
        const QString host = args.at(2);
        const quint16 port = quint16(args.at(3).toUInt());
        const int limit = args.size() > 4 ? args.at(4).toInt() : 40000;
        QTcpSocket socket;
        QElapsedTimer clock;
        clock.start();
        QString result;
        QObject::connect(&socket, &QTcpSocket::connected, [&]() {
            result = QString("connected %1").arg(socket.peerAddress().toString());
            app.quit();
        });
        QObject::connect(&socket, &QTcpSocket::errorOccurred, [&](QAbstractSocket::SocketError e) {
            result = QString("error %1").arg(int(e));
            app.quit();
        });
        QTimer::singleShot(limit, [&]() {
            result = "still trying";
            app.quit();
        });
        socket.connectToHost(host, port);
        app.exec();
        // Seconds, rounded down, so timing noise does not show.
        out(QString("connect %1 %2 -> %3 after %4 s").arg(host).arg(port).arg(result).arg(clock.elapsed() / 1000));
        return 0;
    }

    if (verb == "get")
    {
        QNetworkAccessManager manager;
        QNetworkReply* reply = manager.get(QNetworkRequest(QUrl(args.at(2))));
        QString result;
        QObject::connect(reply, &QNetworkReply::finished, [&]() {
            const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
            const QByteArray body = reply->readAll().trimmed();
            result = reply->error() == QNetworkReply::NoError || status > 0
                ? QString("%1 %2").arg(status).arg(QString::fromUtf8(body))
                : QString("error %1").arg(int(reply->error()));
            app.quit();
        });
        QTimer::singleShot(20000, [&]() {
            result = "timeout";
            app.quit();
        });
        app.exec();
        out(QString("get %1 -> %2").arg(args.at(2), result));
        return 0;
    }
    return 2;
}
