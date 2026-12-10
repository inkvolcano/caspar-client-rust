// Runs the original OpenRundownFromUrlDialog (compiled unmodified) and the
// download steps of RundownTreeWidget::openRundownFromUrl/doOpenRundownFromUrl
// (copied line for line below) against a local HTTP server, for every case in
// crates/caspar-panel-rundown/tests/open_from_url/corpus.txt.
#include "OpenRundownFromUrlDialog.h"
#include "DatabaseManager.h"

#include <QtCore/QCryptographicHash>
#include <QtCore/QEventLoop>
#include <QtCore/QFile>
#include <QtCore/QTimer>
#include <QtNetwork/QTcpServer>
#include <QtNetwork/QTcpSocket>
#include <QtWidgets/QApplication>

#include <cstdio>

static QByteArray unescape(const QByteArray& in)
{
    QByteArray out;
    for (int i = 0; i < in.size(); ++i) {
        char c = in[i];
        if (c != '\\' || i + 1 >= in.size()) { out += c; continue; }
        char n = in[++i];
        if (n == 'n') out += '\n';
        else if (n == 'r') out += '\r';
        else if (n == 't') out += '\t';
        else if (n == '\\') out += '\\';
        else if (n == 'x') { out += char(in.mid(i + 1, 2).toInt(nullptr, 16)); i += 2; }
        else { out += '\\'; out += n; }
    }
    return out;
}

static QByteArray esc(const QString& s)
{
    QByteArray out;
    for (char32_t c : s.toUcs4()) {
        if (c == '\\') out += "\\\\";
        else if (c == '\n') out += "\\n";
        else if (c == '\r') out += "\\r";
        else if (c == '\t') out += "\\t";
        else if (c < 0x20 || c == 0x7f) out += QByteArray("\\x") + QByteArray::number(uint(c), 16).rightJustified(2, '0');
        else out += QString::fromUcs4(&c, 1).toUtf8();
    }
    return out;
}

struct Served { int status; QByteArray body; };
static QList<Served> served;

static void serve(QTcpServer& server)
{
    QObject::connect(&server, &QTcpServer::newConnection, [&server]() {
        while (QTcpSocket* socket = server.nextPendingConnection()) {
            QObject::connect(socket, &QTcpSocket::readyRead, [socket]() {
                QByteArray request = socket->peek(65536);
                if (!request.contains("\r\n\r\n")) return;
                socket->readAll();
                QByteArray path = request.split(' ').value(1);
                int index = path.mid(path.lastIndexOf('/') + 1).toInt();
                const Served& s = served.at(index);
                QByteArray reason = s.status == 200 ? "OK" : "Error";
                socket->write("HTTP/1.1 " + QByteArray::number(s.status) + " " + reason + "\r\n"
                              "Content-Type: text/plain\r\nContent-Length: " + QByteArray::number(s.body.size()) +
                              "\r\nConnection: close\r\n\r\n" + s.body);
                socket->disconnectFromHost();
            });
            QObject::connect(socket, &QTcpSocket::disconnected, socket, &QObject::deleteLater);
        }
    });
}

static void runDialog(const QString& url)
{
    DatabaseManager::getInstance().repositoryUrl = url;
    OpenRundownFromUrlDialog* dialog = new OpenRundownFromUrlDialog();
    QNetworkAccessManager* manager = dialog->findChild<QNetworkAccessManager*>();
    QEventLoop loop;
    // connected after the dialog's own slot, so it runs once the rows are in
    QObject::connect(manager, &QNetworkAccessManager::finished, &loop, &QEventLoop::quit);
    QTimer::singleShot(10000, &loop, &QEventLoop::quit);
    loop.exec();

    QTreeWidget* tree = dialog->findChild<QTreeWidget*>("treeWidgetRundowns");
    printf("rows %d\n", tree->topLevelItemCount());
    for (int i = 0; i < tree->topLevelItemCount(); ++i)
        printf("row %s\t%s\n", esc(tree->topLevelItem(i)->text(1)).constData(), esc(tree->topLevelItem(i)->text(3)).constData());
    printf("path none %s\n", esc(dialog->getPath()).constData());
    if (tree->topLevelItemCount() > 0) {
        tree->topLevelItem(tree->topLevelItemCount() - 1)->setSelected(true);
        printf("path last %s\n", esc(dialog->getPath()).constData());
    }
    qApp->removeEventFilter(dialog);
    delete dialog;
}

static void runRundown(const QString& url)
{
    // RundownTreeWidget::openRundownFromUrl / doOpenRundownFromUrl
    QNetworkAccessManager* networkManager = new QNetworkAccessManager();
    QNetworkReply* reply = networkManager->get(QNetworkRequest(QUrl(url)));
    QEventLoop loop;
    QObject::connect(reply, &QNetworkReply::finished, &loop, &QEventLoop::quit);
    loop.exec();

    QString data = QString::fromUtf8(reply->readAll());
    QString hexHash = QString(QCryptographicHash::hash(data.toUtf8(), QCryptographicHash::Md5).toHex());
    printf("data %s\nhash %s\n", esc(data).constData(), qPrintable(hexHash));
    reply->deleteLater();
    networkManager->deleteLater();
}

static void runUrl(const QString& activeRundown)
{
    printf("host %s\n", esc(QUrl(activeRundown).host()).constData());
    // RundownTreeWidget::repositoryConnectionStateChanged
    QStringList repositoryUrl = activeRundown.split("/");
    if (repositoryUrl.size() < 2) {
        printf("subscribe none\n");
        return;
    }
    QString rundown = repositoryUrl.takeLast();
    QString profile = repositoryUrl.takeLast();
    printf("subscribe %s\t%s\n", esc(rundown).constData(), esc(profile).constData());
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QTcpServer server;
    serve(server);
    server.listen(QHostAddress::LocalHost);
    QByteArray base = "http://127.0.0.1:" + QByteArray::number(server.serverPort());

    QFile corpus(argv[1]);
    corpus.open(QIODevice::ReadOnly);
    for (QByteArray line : corpus.readAll().split('\n')) {
        if (line.isEmpty() || line.startsWith('#')) continue;
        printf("case %s\n", line.constData());
        int sp = line.indexOf(' ');
        QByteArray kind = line.left(sp), rest = line.mid(sp + 1);
        if (kind == "listing" || kind == "rundown") {
            int sp2 = rest.indexOf(' ');
            served.append({rest.left(sp2).toInt(), unescape(rest.mid(sp2 + 1).replace("SERVER", base))});
            QString url = QString::fromLatin1(base + "/case/" + QByteArray::number(served.size() - 1));
            if (kind == "listing") runDialog(url); else runRundown(url);
        } else if (kind == "listing_url") {
            runDialog(QString::fromUtf8(rest));
        } else if (kind == "url") {
            runUrl(QString::fromUtf8(rest));
        }
    }
    return 0;
}
