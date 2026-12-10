// Oracle for crates/caspar-web: runs every case in a corpus through the
// Qt 6 code paths that HttpRequest (src/Web/HttpRequest.cpp) and
// QNetworkAccessManager use, and prints what Qt produced. The Rust tests
// compare against the output (crates/caspar-web/tests/data/url_golden.txt).
//
// Input, one case per line, fields separated by TAB, each field hex-encoded
// UTF-8:  kind  url  [key value]...   (kind "q" = query case, "r" = resolve
// case: url is the base, the next field the Location header value)
//
// Build: g++ -std=c++17 -fPIC web_url_oracle.cpp -o web_url_oracle \
//          $(pkg-config --cflags --libs Qt6Core)
#include <QtCore/QCoreApplication>
#include <QtCore/QTextStream>
#include <QtCore/QUrl>
#include <QtCore/QUrlQuery>
#include <cstdio>

static QString unhex(const QString& s) { return QString::fromUtf8(QByteArray::fromHex(s.toLatin1())); }
static QByteArray hex(const QString& s) { return s.toUtf8().toHex(); }
static QByteArray hexb(const QByteArray& s) { return s.toHex(); }

// QHttpNetworkRequestPrivate::uri(false), Qt 6.5
static QByteArray requestUri(const QUrl& url)
{
    QUrl::FormattingOptions format(QUrl::RemoveFragment | QUrl::RemoveUserInfo | QUrl::FullyEncoded);
    format |= QUrl::RemoveScheme | QUrl::RemoveAuthority;
    QUrl copy = url;
    if (copy.path().isEmpty())
        copy.setPath(QStringLiteral("/"));
    else
        format |= QUrl::NormalizePathSegments;
    return copy.toEncoded(format);
}

static void describe(const char* tag, const QUrl& u)
{
    printf(" %s=%d,%s,%s,%s,%s,%d,%s,%s", tag, u.isValid(), hex(u.toString()).constData(),
           hexb(u.toEncoded()).constData(),
           // only http(s) URLs reach the request line; for others Qt's path
           // normalisation can read past its buffer, so they are not compared
           (u.scheme() == "http" || u.scheme() == "https") ? hexb(requestUri(u)).constData() : "-",
           hex(u.host()).constData(), u.port(), hex(u.scheme()).constData(),
           hexb(QUrl::toAce(u.host())).constData());
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    QTextStream in(stdin);
    while (!in.atEnd()) {
        const QString line = in.readLine();
        if (line.isEmpty())
            continue;
        const QStringList f = line.split('\t');
        printf("%s", qPrintable(line));
        if (f[0] == "q") {
            QUrlQuery query;
            for (int i = 2; i + 1 < f.size(); i += 2)
                query.addQueryItem(unhex(f[i]), unhex(f[i + 1]));
            // HttpRequest::sendGet
            QUrl get(unhex(f[1]));
            get.setQuery(query);
            describe("get", get);
            // HttpRequest::sendPost
            QUrl post(unhex(f[1]));
            describe("post", post);
            printf(" body=%s", hexb(query.toString(QUrl::FullyEncoded).toUtf8()).constData());
        } else {
            QUrl base(unhex(f[1]));
            QUrl location = QUrl::fromEncoded(QByteArray::fromHex(f[2].toLatin1()));
            printf(" locvalid=%d rel=%d", location.isValid(), location.isRelative());
            describe("res", location.isRelative() ? base.resolved(location) : location);
        }
        printf("\n");
    }
    return 0;
}
