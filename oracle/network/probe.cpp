// Prints QNetworkReply::errorString() for each case, as the original's
// updater and Template Push read it (default QNetworkAccessManager, a
// transfer timeout, no sslErrors handler).
//
//   probe <trusted-ca.crt> <name> <url> [<name> <url> ...]
#include <QCoreApplication>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QSslConfiguration>
#include <QTextStream>
#include <map>

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    // The test CA stands in for one the system trusts.
    QSslConfiguration ssl = QSslConfiguration::defaultConfiguration();
    ssl.addCaCertificates(args.at(1));
    QSslConfiguration::setDefaultConfiguration(ssl);

    QNetworkAccessManager network;
    network.setTransferTimeout(5000);
    std::map<QString, QString> results;
    int pending = (args.size() - 2) / 2;
    for (int i = 2; i + 1 < args.size(); i += 2) {
        const QString name = args.at(i);
        QNetworkReply* reply = network.get(QNetworkRequest(QUrl(args.at(i + 1))));
        QObject::connect(reply, &QNetworkReply::finished, [&, reply, name]() {
            results[name] = QString("%1\t%2").arg(reply->error() == QNetworkReply::NoError ? QString("ok") : reply->errorString())
                                .arg(reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt());
            if (--pending == 0)
                app.quit();
        });
    }
    app.exec();
    QTextStream out(stdout);
    for (const auto& [name, line] : results)
        out << name << "\t" << line << "\n";
    return 0;
}
