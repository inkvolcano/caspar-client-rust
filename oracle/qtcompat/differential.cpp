// Differential oracle for crates/qtcompat (item 170). Reads cases on stdin, one
// per line, and writes Qt's answer for each on its own line, in the same order.
// crates/qtcompat/tests/differential.rs generates random cases, runs this
// program on them and compares with the port; it also builds it (see that file).
//
// Input: op <TAB> arg [<TAB> arg]...  Strings and bytes are hex ("-" = empty).
// Output: fields joined by '|', strings in hex the same way.
//
//   num  <double bits, 16 hex>   arg(d), number(d), arg(float(d)), 'f' and 'g' at
//                                every precision in PRECISIONS, shortest
//   tod  <text>                  toDouble(&ok): ok, and the value bits (also when not ok)
//   toi  <text>                  toInt(&ok), toLongLong(&ok), toInt()
//   toi16 <text>                 toInt(&ok, 16), toLongLong(&ok, 16)
//   qstr <text> <pos> <n>        simplified(), toUpper(), rightJustified(n, '0'),
//                                mid(pos, n) ("*" when it cuts a surrogate pair),
//                                section("::", 0, 0), section('/', -1)
//   url  <text>                  QUrl(text) in TolerantMode, as describe() lists
//   urle <bytes>                 QUrl::fromEncoded(bytes)
//   res  <base> <relative>       QUrl(base).resolved(QUrl(relative))
//   qry  <key> <value> ...       QUrlQuery::addQueryItem, toString() and FullyEncoded
//   host <text>                  QHostAddress(text)
//   pct  <bytes>                 QByteArray::fromPercentEncoding, toPercentEncoding
//   ace  <text>                  QUrl::toAce(text)
//
// Build: g++ -std=c++17 -fPIC differential.cpp -o differential \
//          $(pkg-config --cflags --libs Qt6Network)

#include <QtCore/QByteArray>
#include <QtCore/QLocale>
#include <QtCore/QString>
#include <QtCore/QStringDecoder>
#include <QtCore/QUrl>
#include <QtCore/QUrlQuery>
#include <QtNetwork/QHostAddress>

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

static const int PRECISIONS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15, 16, 17, 18, 20, 25, 30};

static QByteArray hex(const QByteArray &b) { return b.isEmpty() ? QByteArray("-") : b.toHex(); }
static QByteArray hex(const QString &s) { return hex(s.toUtf8()); }
static QByteArray unhexBytes(const std::string &s) { return s == "-" ? QByteArray() : QByteArray::fromHex(QByteArray::fromStdString(s)); }
// Not QString::fromUtf8, which drops a leading BOM: the text is exactly what
// the Rust side holds. Never null, as the client's own strings are not.
static QString unhex(const std::string &s)
{
    QStringDecoder decoder(QStringDecoder::Utf8, QStringDecoder::Flag::ConvertInitialBom);
    QString text = decoder.decode(unhexBytes(s));
    return text.isNull() ? QString(u""_qs) : text;
}
static QByteArray num(qlonglong v) { return QByteArray::number(v); }

// QHttpNetworkRequestPrivate::uri(false), as oracle/web does it.
static QByteArray requestUri(const QUrl &url)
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

static QByteArray describe(const QUrl &u)
{
    QList<QByteArray> f;
    f << num(u.isValid()) << num(u.isEmpty()) << num(u.isRelative()) << num(u.hasQuery());
    f << hex(u.scheme()) << hex(u.host()) << hex(u.host(QUrl::FullyEncoded)) << num(u.port());
    f << hex(u.toString()) << hex(u.toEncoded()) << hex(u.query(QUrl::FullyEncoded));
    f << hex(u.userName(QUrl::FullyDecoded)) << hex(u.password(QUrl::FullyDecoded));
    f << hex(u.toString(QUrl::RemoveUserInfo | QUrl::RemovePort));
    f << hex(u.toString(QUrl::RemoveQuery | QUrl::RemoveFragment | QUrl::FullyEncoded));
    // Only http(s) reaches the request line; Qt's path normalisation can read
    // past its buffer for other URLs (oracle/web found this).
    f << ((u.scheme() == "http" || u.scheme() == "https") ? hex(requestUri(u)) : QByteArray("*"));
    f << hex(QUrl::toAce(u.host()));
    return f.join('|');
}

static QByteArray numbers(double d)
{
    QList<QByteArray> f;
    f << QString("%1").arg(d).toUtf8() << QString::number(d).toUtf8() << QString("%1").arg(float(d)).toUtf8();
    for (int p : PRECISIONS)
        f << QString::number(d, 'f', p).toUtf8() << QString::number(d, 'g', p).toUtf8();
    f << QString("%1").arg(d, 0, 'f', 3).toUtf8() << QString("%1").arg(d, 0, 'g', 3).toUtf8();
    f << QString::number(d, 'g', QLocale::FloatingPointShortest).toUtf8();
    return f.join('|');
}

static QByteArray bits(double d)
{
    std::uint64_t b;
    std::memcpy(&b, &d, 8);
    return QByteArray::number(qulonglong(b), 16);
}

int main()
{
    std::ios::sync_with_stdio(false);
    std::string line;
    while (std::getline(std::cin, line))
    {
        std::vector<std::string> a;
        size_t start = 0;
        for (;;)
        {
            const size_t tab = line.find('\t', start);
            a.push_back(line.substr(start, tab == std::string::npos ? std::string::npos : tab - start));
            if (tab == std::string::npos)
                break;
            start = tab + 1;
        }
        const std::string &op = a[0];
        QByteArray out;
        if (op == "num")
        {
            const std::uint64_t b = std::stoull(a[1], nullptr, 16);
            double d;
            std::memcpy(&d, &b, 8);
            out = numbers(d);
        }
        else if (op == "tod")
        {
            bool ok = false;
            const double d = unhex(a[1]).toDouble(&ok);
            // Qt's value when ok is false: 0, or the infinity an overflow gives.
            out = num(ok) + "|" + (!ok && d == 0 ? QByteArray("0") : bits(d));
        }
        else if (op == "toi")
        {
            const QString s = unhex(a[1]);
            bool ok1 = false, ok2 = false;
            const int i = s.toInt(&ok1);
            const qlonglong l = s.toLongLong(&ok2);
            out = num(ok1) + "|" + num(i) + "|" + num(ok2) + "|" + num(l) + "|" + num(s.toInt());
        }
        else if (op == "toi16")
        {
            const QString s = unhex(a[1]);
            bool ok1 = false, ok2 = false;
            const int i = s.toInt(&ok1, 16);
            const qlonglong l = s.toLongLong(&ok2, 16);
            out = num(ok1) + "|" + num(i) + "|" + num(ok2) + "|" + num(l);
        }
        else if (op == "qstr")
        {
            const QString s = unhex(a[1]);
            const int pos = std::stoi(a[2]);
            const int n = std::stoi(a[3]);
            auto cuts = [&](int i) { return i > 0 && i < s.size() && s.at(i).isLowSurrogate(); };
            out = hex(s.simplified()) + "|" + hex(s.toUpper()) + "|" + hex(s.rightJustified(n, QChar('0'))) + "|"
                + (cuts(pos) || cuts(pos + n) ? QByteArray("*") : hex(s.mid(pos, n))) + "|"
                + hex(s.section(QStringLiteral("::"), 0, 0)) + "|" + hex(s.section(QChar('/'), -1));
        }
        else if (op == "url")
            out = describe(QUrl(unhex(a[1])));
        else if (op == "urle")
            out = describe(QUrl::fromEncoded(unhexBytes(a[1])));
        else if (op == "res")
        {
            const QUrl r = QUrl(unhex(a[1])).resolved(QUrl(unhex(a[2])));
            out = num(r.isValid()) + "|" + hex(r.toString()) + "|" + hex(r.toEncoded());
        }
        else if (op == "qry")
        {
            QUrlQuery q;
            for (size_t i = 1; i + 1 < a.size(); i += 2)
                q.addQueryItem(unhex(a[i]), unhex(a[i + 1]));
            out = num(q.isEmpty()) + "|" + hex(q.toString()) + "|" + hex(q.toString(QUrl::FullyEncoded));
        }
        else if (op == "host")
        {
            const QHostAddress h(unhex(a[1]));
            if (h.isNull())
                out = "null";
            else
                out = QByteArray(h.protocol() == QAbstractSocket::IPv4Protocol ? "4" : "6") + "|" + hex(h.toString()) + "|" + hex(h.scopeId());
        }
        else if (op == "pct")
        {
            const QByteArray b = unhexBytes(a[1]);
            out = hex(QByteArray::fromPercentEncoding(b)) + "|" + hex(b.toPercentEncoding());
        }
        else if (op == "ace")
            out = hex(QUrl::toAce(unhex(a[1])));
        else
            out = "?";
        std::fwrite(out.constData(), 1, out.size(), stdout);
        std::fputc('\n', stdout);
    }
    return 0;
}
