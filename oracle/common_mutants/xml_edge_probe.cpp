// Prints how QXmlStreamReader reads each hex-encoded line of the input file.
#include <QXmlStreamReader>
#include <QFile>
#include <cstdio>
static QByteArray hx(const QString& s) { return s.toUtf8().toHex(); }
int main(int, char** argv) {
    QFile f(argv[1]); f.open(QIODevice::ReadOnly);
    for (const QByteArray& line : f.readAll().split('\n')) {
        if (line.isEmpty()) continue;
        QByteArray in = QByteArray::fromHex(line);
        QXmlStreamReader r(in);
        QByteArray out;
        while (!r.atEnd()) {
            r.readNext();
            switch (r.tokenType()) {
            case QXmlStreamReader::StartElement:
                out += "S(" + hx(r.qualifiedName().toString()) + ")";
                for (auto& a : r.attributes()) out += "[" + hx(a.qualifiedName().toString()) + "=" + hx(a.value().toString()) + "]";
                break;
            case QXmlStreamReader::EndElement: out += "E"; break;
            case QXmlStreamReader::Characters: out += "C(" + hx(r.text().toString()) + ")"; break;
            case QXmlStreamReader::Comment: out += "M(" + hx(r.text().toString()) + ")"; break;
            default: break;
            }
            out += " ";
        }
        printf("%s\t%s\t%s\t%lld\n", line.constData(), out.trimmed().constData(), hx(r.errorString()).constData(), r.hasError() ? (long long)r.lineNumber() : 0LL);
    }
}
