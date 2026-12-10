// For every UTF-16 unit from U+0080: does QXmlStreamReader take it as the
// first character of a name part, and later in one? Prints "hex first later".
#include <QXmlStreamReader>
#include <cstdio>

static bool reads(const QString &xml)
{
    QXmlStreamReader reader(xml);
    while (!reader.atEnd())
        reader.readNext();
    return !reader.hasError();
}

int main()
{
    for (int c = 0x80; c < 0x10000; ++c) {
        if ((c >= 0xD800 && c < 0xE000) || c == 0xFFFE || c == 0xFFFF)
            continue;
        const QChar ch{char16_t(c)};
        const bool later = reads(QString("<a") + ch + "b/>");
        const bool first = reads(QString("<a:") + ch + "b xmlns:a=\"u\"/>");
        printf("%04x %d %d\n", c, first, later);
    }
    // Outside the BMP (a surrogate pair): an emoji.
    printf("1f600 %d %d\n",
           reads(QString::fromUtf8("<a:\xF0\x9F\x98\x80" "b xmlns:a=\"u\"/>")),
           reads(QString::fromUtf8("<a\xF0\x9F\x98\x80" "b/>")));
}
