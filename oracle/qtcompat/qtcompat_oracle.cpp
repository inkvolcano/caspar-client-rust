// Prints what Qt itself does for every helper in crates/qtcompat that is not a
// number format, over a fixed corpus plus seeded random cases. Each line is
// self-contained: an operation, its inputs in hex, and Qt's answer, so
// crates/qtcompat/tests/oracle.rs can replay it without Qt.
//
// Run by oracle/qtcompat/build.sh.

#include <QtCore/QByteArray>
#include <QtCore/QCryptographicHash>
#include <QtCore/QDir>
#include <QtCore/QFileInfo>
#include <QtCore/QLocale>
#include <QtCore/QSize>
#include <QtCore/QString>
#include <QtCore/QStringDecoder>
#include <QtCore/QStringList>
#include <QtGui/QColor>
#include <QtGui/QPalette>
#include <QtGui/private/qcssparser_p.h>

#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <cstdio>
#include <vector>

static std::uint32_t seed = 12345;
static std::uint32_t next()
{
    seed = seed * 1103515245u + 12345u;
    return seed >> 8;
}

static QByteArray hex(const QByteArray &bytes) { return bytes.isEmpty() ? QByteArray("-") : bytes.toHex(); }
static QByteArray hex(const QString &text) { return hex(text.toUtf8()); }

static void line(const char *op, const QByteArray &a, const QByteArray &b, const QByteArray &result)
{
    std::printf("%s\t%s\t%s\t%s\n", op, a.constData(), b.constData(), result.constData());
}

static int sign(int v) { return v < 0 ? -1 : v > 0 ? 1 : 0; }

// A style-sheet colour as the client's rules use one: "* { color: V; }",
// read with QCss::Declaration::colorValue, as QStyleSheetStyle reads
// color, background-color and border-*-color.
static QByteArray cssColor(const QString &value)
{
    QCss::Parser parser(QString("* { color: %1; }").arg(value));
    QCss::StyleSheet sheet;
    if (!parser.parse(&sheet) || sheet.styleRules.size() != 1)
        return "invalid";
    for (const QCss::Declaration &d : sheet.styleRules.at(0).declarations)
    {
        if (d.d->property != QLatin1String("color"))
            continue;
        const QColor c = d.colorValue(QPalette());
        return c.isValid() ? c.name(QColor::HexArgb).toUtf8() : QByteArray("invalid");
    }
    return "invalid";
}

static QString cssPick(const std::vector<const char *> &from) { return QString::fromLatin1(from[next() % from.size()]); }

// A random colour value: mostly rgb()/rgba()/hsv()/hsl() with numbers in the
// forms Qt's CSS scanner tells apart, plus names, hex and junk.
static QString cssRandom()
{
    const std::vector<const char *> names = {"rgb", "rgba", "hsv", "hsva", "hsl", "hsla", "RGB", "Rgba", "rgbx", "rgbaa", "rg", "hsb"};
    const std::vector<const char *> numbers = {"0", "1", "2", "255", "256", "-1", "+5", "-0", "0.5", ".5", "1.", "1.5", "0.25", "2.5", "3.5",
        "0.999", "1.0", "1.4", "100", "359", "360", "300", "50%", "100%", "0%", "-10%", "12.5%", "1e2", "5px", "99999999999",
        "128", "70", "115", "195", "200", "-.5", "+.5", "1.6"};
    const std::vector<const char *> separators = {",", ", ", " ,", " , ", " ", "/", "  ,  ", ",/*c*/", ",,"};
    const std::vector<const char *> whole = {"red", "Red", "transparent", "TRANSPARENT", "none", "#fff", "#dce6c828", "#zzz", "#-12", "\"red\"",
        "'#102030'", "dark blue", "darkblue", "red !important", "red!important", "red blue", "red,", "#fff #000", "5", "50%", "10px",
        "rgb (1,2,3)", "url(x)", "", " ", "/* x */ red", "red /* x */", "-red", "\\72 ed", "r\\65 d", "!important"};
    if (next() % 6 == 0)
        return cssPick(whole);
    // Mostly well formed, so the number rules are reached: the right count
    // for the name, commas, and plain integers in range.
    const QString name = next() % 4 ? cssPick({"rgb", "rgba", "hsv", "hsva", "hsl", "hsla"}) : cssPick(names);
    QString text = name + "(";
    if (next() % 8 == 0)
        text += " ";
    const int count = next() % 4 ? (name.endsWith(QLatin1Char('a')) ? 4 : 3) : 2 + next() % 4;
    for (int i = 0; i < count; i++)
    {
        if (i)
            text += next() % 3 ? QString(", ") : cssPick(separators);
        text += next() % 2 ? QString::number(next() % (i == 3 && next() % 2 ? 2 : 300)) : cssPick(numbers);
    }
    if (next() % 8 == 0)
        text += " ";
    if (next() % 15)
        text += ")";
    if (next() % 10 == 0)
        text += cssPick({" ", " !important", " x", ")", ",1"});
    if (next() % 12 == 0)
        text = " " + text;
    return text;
}

int main()
{
    // Strings for the QString operations. Only valid UTF-16 here: a Rust
    // String cannot hold a lone surrogate.
    QStringList texts = {
        "", "a", "A", "abc", "ABC", "Mike", "mike", "alpha", "SEVILLE/l3rd", "seville",
        QString::fromUtf8("Ångström"), QString::fromUtf8("åNG"), QString::fromUtf8("ΣΟΦΟΣ"),
        QString::fromUtf8("σοφος"), QString::fromUtf8("ς"), QString::fromUtf8("STRASSE"),
        QString::fromUtf8("straße"), QString::fromUtf8("ß"), QString::fromUtf8("ſ"), "s", "S",
        QString::fromUtf8("\u212A"), "k", QString::fromUtf8("İstanbul"), "istanbul",
        QString::fromUtf8("ﬁle"), "file", QString::fromUtf8("a\U0001F600b"),
        QString::fromUtf8("\U00010400x"), QString::fromUtf8("\U00010428X"),
        QString::fromUtf8("\u13A0\uAB70"), QString::fromUtf8("\uAB70"), QString::fromUtf8("\u13A0"),
        QString::fromUtf8("\uFF5E"), QString::fromUtf8("\U0001F600"), QString::fromUtf8("\uFF21"),
        QString::fromUtf8("\u3000 x \u0085"), QString::fromUtf8("\u200Bx\u200B"), "\t\n x\r\v\f",
        QString::fromUtf8("\u00A0nbsp\u00A0"), QString::fromUtf8("\u1680\u2000\u2028y\u2029\u202F\u205F"),
        "DCI-4K", "dci", "Show.XML", ".xml", "xml", "Dark Blue",
    };
    const char16_t alphabet[] = u"aAbBsSkK \t.\u00DF\u017F\u212A\u03A3\u03C2\u03C3\u0130\u0131\u00C5\u00E5\u3000\u0085\uFF5E";
    const int alphabetSize = sizeof(alphabet) / sizeof(alphabet[0]) - 1;
    for (int i = 0; i < 200; i++)
    {
        QString s;
        const int len = next() % 7;
        for (int j = 0; j < len; j++)
        {
            if (next() % 10 == 0)
                s += QString::fromUtf8("\U00010400\U0001F600").mid((next() % 2) * 2, 2);
            else
                s += QChar(alphabet[next() % alphabetSize]);
        }
        texts << s;
    }

    for (const QString &a : texts)
    {
        line("size", hex(a), "-", QByteArray::number(a.size()));
        line("trimmed", hex(a), "-", hex(a.trimmed()));
        for (int n : {0, 1, 2, 3, 5})
            if (!(n > 0 && n <= a.size() && a.at(n - 1).isHighSurrogate()))
                line("left", hex(a), QByteArray::number(n), hex(a.left(n)));
    }
    for (int i = 0; i < texts.size(); i++)
    {
        for (int j = 0; j < texts.size(); j++)
        {
            // Every pair of the fixed texts, a sample of the random ones.
            if ((i >= 48 || j >= 48) && next() % 25 != 0)
                continue;
            const QString &a = texts[i];
            const QString &b = texts[j];
            line("contains_ci", hex(a), hex(b), a.contains(b, Qt::CaseInsensitive) ? "1" : "0");
            line("index_of_ci", hex(a), hex(b), QByteArray::number(a.indexOf(b, 0, Qt::CaseInsensitive)));
            line("starts_with_ci", hex(a), hex(b), a.startsWith(b, Qt::CaseInsensitive) ? "1" : "0");
            line("ends_with_ci", hex(a), hex(b), a.endsWith(b, Qt::CaseInsensitive) ? "1" : "0");
            line("compare_ci", hex(a), hex(b), QByteArray::number(sign(a.compare(b, Qt::CaseInsensitive))));
            line("compare", hex(a), hex(b), QByteArray::number(sign(a.compare(b, Qt::CaseSensitive))));
        }
    }

    // Byte strings for fromUtf8, the stream decoder and percent encoding.
    std::vector<QByteArray> bytes = {
        "", "abc", "\xE2\x82", "a\xE2\x82", "\xED\xA0\x80", "\xF0\x9F\x8Ex\xC3\xA9", "\xEF\xBB\xBF" "bom",
        "a\xEF\xBB\xBF", "\xC0\x80" "A", "\xE2" "A", "\xF0\x9F\x98", "\xF4\x90\x80\x80", "\xFF\xFE",
        "C%3A%2Fx%4", "%41%zz%", "%%%", "%4", "a b/\xC3\xA9", "A-z_0.9~", "abc 1&2",
    };
    const unsigned char pieces[] = {'a', '%', '4', 'F', 'z', 0x80, 0xBF, 0xC2, 0xC3, 0xA9, 0xE2, 0x82, 0xAC,
                                    0xED, 0xA0, 0xEF, 0xBB, 0xF0, 0x9F, 0x98, 0x80, 0xF4, 0x90, 0xFF};
    for (int i = 0; i < 300; i++)
    {
        QByteArray b;
        const int len = next() % 9;
        for (int j = 0; j < len; j++)
            b += char(pieces[next() % sizeof(pieces)]);
        bytes.push_back(b);
    }
    for (const QByteArray &b : bytes)
    {
        line("from_utf8", hex(b), "-", hex(QString::fromUtf8(b)));
        line("from_percent", hex(b), "-", hex(QByteArray::fromPercentEncoding(b)));
        line("to_percent", hex(b), "-", hex(b.toPercentEncoding()));
        // The same bytes fed to one decoder in two or three reads.
        for (int cut = 0; cut <= b.size(); cut++)
        {
            QStringDecoder decoder(QStringDecoder::Utf8);
            QString out = decoder.decode(b.left(cut));
            out += decoder.decode(b.mid(cut));
            line("decoder", hex(b.left(cut)) + "|" + hex(b.mid(cut)), "-", hex(out));
        }
        if (b.size() >= 3)
        {
            const int c1 = 1 + next() % (b.size() - 1);
            const int c2 = c1 + next() % (b.size() - c1 + 1);
            QStringDecoder decoder(QStringDecoder::Utf8);
            QString out = decoder.decode(b.left(c1));
            out += decoder.decode(b.mid(c1, c2 - c1));
            out += decoder.decode(b.mid(c2));
            line("decoder", hex(b.left(c1)) + "|" + hex(b.mid(c1, c2 - c1)) + "|" + hex(b.mid(c2)), "-", hex(out));
        }
    }

    // Paths.
    const QStringList paths = {
        "", ".", "..", "/", "/tmp/", "/tmp/../tmp/./x", "//tmp", "/tmp//a/", "C:/x/../y", "/a/b/..",
        "a/../../b", "../a", "./a/./b/", "a//b", "/..", "/../a", "a/..", "//server/share/../x",
        "c:/../x", "a\\b", "C:/shows/Tonight.xml", "archive.tar.gz", "C:/shows/", "/tmp/Opening.v2.xml",
        "Preset.xml", "/tmp/.xml", "noext", ".hidden", "dir.d/file", "dir.d/", "a.b.c.", "x/.",
        QString::fromUtf8("/médias/clip ✓.mov"),
    };
    for (const QString &p : paths)
    {
        const QFileInfo info(p);
        line("file_name", hex(p), "-", hex(info.fileName()));
        line("base_name", hex(p), "-", hex(info.baseName()));
        line("complete_base_name", hex(p), "-", hex(info.completeBaseName()));
        line("suffix", hex(p), "-", hex(info.suffix()));
        line("complete_suffix", hex(p), "-", hex(info.completeSuffix()));
        line("clean_path", hex(p), "-", hex(QDir::cleanPath(p)));
    }

    // Colours from text.
    QStringList colors = {
        "", "#", "#f", "#fff", "#FfF", "#12", "#1234", "#102030", "#80ff0000", "#dce6c828", "#fff000000",
        "#123456789", "#abcdefabcdef", "#123412341234", "#00ff00ff00ff", "#zzzzzz", "#12345g",
        "transparent", "Transparent", "TRANSPARENT", "Dark Blue", "dark blue", "darkblue", "dark\tblue",
        " red", "red ", "red", "Red", "grey", "gray", "firebrick", "rebeccapurple", "not a colour",
        "rgb(1,2,3)", "rgba(1,2,3,4)", "#-12", "#+1234567",
    };
    for (const QString &name : QColor::colorNames())
        colors << name.toUpper();
    for (const QString &c : colors)
    {
        const QColor color = QColor::fromString(c);
        line("color", hex(c), "-", color.isValid() ? color.name(QColor::HexArgb).toUtf8() : QByteArray("invalid"));
    }

    // QColor::fromHslF over a grid, as the channel badges use it.
    for (int h = 0; h <= 72; h++)
        for (int s : {0, 25, 50, 75, 80, 100})
            for (int l : {0, 10, 25, 40, 50, 55, 60, 75, 90, 100})
            {
                const double hf = h == 72 ? -1.0 : h / 72.0;
                const QColor c = QColor::fromHslF(hf, s / 100.0, l / 100.0).toRgb();
                line("hsl", QByteArray::number(hf, 'g', 17), QByteArray::number(s) + "," + QByteArray::number(l),
                     c.name(QColor::HexArgb).toUtf8());
            }
    for (int i = 0; i < 400; i++)
    {
        const double hf = (next() % 100000) / 100000.0;
        const double sf = (next() % 1001) / 1000.0;
        const double lf = (next() % 1001) / 1000.0;
        const QColor c = QColor::fromHslF(hf, sf, lf).toRgb();
        line("hslf", QByteArray::number(hf, 'g', 17), QByteArray::number(sf, 'g', 17) + "," + QByteArray::number(lf, 'g', 17),
             c.name(QColor::HexArgb).toUtf8());
    }

    // qRound.
    for (double d : {0.0, 0.5, 1.5, 2.5, -0.5, -1.5, -2.5, 2.49999, 3599.5, -3599.5, 0.49999999999999994, 1e9 + 0.5})
        line("q_round", QByteArray::number(d, 'g', 17), "-", QByteArray::number(qRound(d)) + "," + QByteArray::number(qRound64(d)));
    // QString::number(d, 'g', QLocale::FloatingPointShortest), keyed by the
    // double's bits.
    std::vector<double> doubles = {0.0, -0.0, 1.0, -2.5, 100.0, 1e5, 12345.0, 123000.0, 1230000.0, 12300000.0,
                                   1e100, 1.5e-7, 5e-324, std::numeric_limits<double>::max(), 0.001, 0.0001,
                                   0.00012, 0.1, 1.0 / 3.0, 29.97, 59.94, 1e15, 1e16, 1e17, 1e21, 123456789012.0,
                                   std::numeric_limits<double>::infinity(), -std::numeric_limits<double>::infinity(),
                                   std::nan("")};
    for (int i = 0; i < 2000; i++)
    {
        std::uint64_t bits = (std::uint64_t(next()) << 40) ^ (std::uint64_t(next()) << 16) ^ next();
        double d;
        std::memcpy(&d, &bits, 8);
        if (i % 2)
            d = double(next() % 100000) / double(1u << (next() % 20)) * ((next() % 2) ? 1 : -1);
        doubles.push_back(d);
    }
    for (double d : doubles)
    {
        std::uint64_t bits;
        std::memcpy(&bits, &d, 8);
        line("shortest", QByteArray::number(qulonglong(bits), 16), "-",
             QString::number(d, 'g', QLocale::FloatingPointShortest).toUtf8());
    }

    // QSize::scaled(Qt::KeepAspectRatio).
    const int sizes[] = {0, 1, 2, 3, 7, 100, 121, 216, 384, 480, 720, 1080, 1920, 3840, 4096};
    for (int w : sizes)
        for (int h : sizes)
            for (int tw : {0, 1, 384, 480, 1920})
                for (int th : {0, 1, 216, 480, 1080})
                {
                    const QSize r = QSize(w, h).scaled(tw, th, Qt::KeepAspectRatio);
                    line("scaled", QByteArray::number(w) + "," + QByteArray::number(h), QByteArray::number(tw) + "," + QByteArray::number(th),
                         QByteArray::number(r.width()) + "," + QByteArray::number(r.height()));
                }
    // The helpers folded in from crate-local qt.rs files (items 308, 309).
    // Appended last so the random streams above are unchanged. Fixed
    // corpora only, plus the texts above.
    for (const QString &a : texts)
    {
        line("simplified", hex(a), "-", hex(a.simplified()));
        line("upper", hex(a), "-", hex(a.toUpper()));
        for (int n : {0, 1, 3, 5})
            line("right_justified", hex(a), QByteArray::number(n), hex(a.rightJustified(n, QChar('0'))));
        // mid() on whole characters: the Rust side cannot hold half a pair.
        for (int pos : {0, 1, 2, 7})
            for (int n : {-1, 0, 1, 2})
            {
                const bool cutsPair = (pos > 0 && pos < a.size() && a.at(pos).isLowSurrogate())
                    || (n >= 0 && pos + n > 0 && pos + n < a.size() && a.at(pos + n).isLowSurrogate());
                if (!cutsPair)
                    line("mid", hex(a), QByteArray::number(pos) + "," + QByteArray::number(n), hex(a.mid(pos, n)));
            }
        for (const char *sep : {"::", ".", "/"})
            line("section_first", hex(a), hex(QString::fromUtf8(sep)), hex(a.section(QString::fromUtf8(sep), 0, 0)));
        line("section_last", hex(a), hex(QString("/")), hex(a.section(QChar('/'), -1)));
    }
    const QStringList sectioned = {"a::b::c", "::b", "abc", "a.b.c", ".x", "x.", "SEVILLE/l3rd", "/a/", "a//b"};
    for (const QString &a : sectioned)
    {
        for (const char *sep : {"::", ".", "/"})
            line("section_first", hex(a), hex(QString::fromUtf8(sep)), hex(a.section(QString::fromUtf8(sep), 0, 0)));
        line("section_last", hex(a), hex(QString("/")), hex(a.section(QChar('/'), -1)));
    }
    const QStringList hexTexts = {
        "", " F", "f", "FF", "0x1f", "0X1F", "-0x10", "+f", " ff ", "\t1a\n", "g", "0x", "-", "+", "0x-1",
        "7fffffff", "80000000", "-80000000", "-80000001", "ffffffffffffffff", "7fffffffffffffff",
        "-8000000000000000", QString::fromUtf8(" f"), "1 2", "0", "-0", "00ff", "x1", "1f\x01",
    };
    for (const QString &t : hexTexts)
    {
        bool ok = false;
        const int v = t.toInt(&ok, 16);
        bool okLong = false;
        const qlonglong vl = t.toLongLong(&okLong, 16);
        line("to_int16", hex(t), "-", (ok ? QByteArray::number(v) : QByteArray("none")) + "," + (okLong ? QByteArray::number(vl) : QByteArray("none")));
    }
    for (qlonglong v : {0LL, 1LL, 5LL, 15LL, 16LL, 255LL, 4096LL, -1LL, -5LL, -255LL, -4096LL, 2147483647LL, -2147483648LL})
        for (int width : {0, 2, 4})
            for (int base : {10, 16})
                for (const char fill : {'0', ' '})
                    line("arg_int", QByteArray::number(v), QByteArray::number(width) + "," + QByteArray::number(base) + "," + fill,
                         hex(QString("%1").arg(v, width, base, QChar(fill))));
    const QStringList absolutes = {"/shows/deep/../Show.xml", "/Show.xml", "/shows//er/./Show.xml", "/a/b/", "/", "/a/./b/../../c.xml", "/x",
                                   "/a/b/..", "/a/b/.", "/a/b//", "/a/../b/", "/a/b/../", "//a", "/a//", "/.", "/..", "/a/b/./"};
    for (const QString &p : absolutes)
        line("absolute_path", hex(p), "-", hex(QFileInfo(p).absolutePath()));
    for (const QByteArray &b : bytes)
        line("md5", hex(b), "-", QCryptographicHash::hash(b, QCryptographicHash::Md5).toHex());
    // Style-sheet colours (QCss parseColorValue), as theme rules, Global.h
    // and the header/clock colour settings reach Qt.
    QStringList cssColors = {
        "rgba(70, 115, 195, 255)", "rgba(70,150,210,112)", "rgb(1,2,3)", "rgba(1,2,3)", "rgb(1,2,3,4)", "rgba(1,2,3,0.5)",
        "rgba(1,2,3,1)", "rgba(1,2,3,1.0)", "rgba(1,2,3,0)", "rgba(1,2,3,2)", "rgba(1,2,3,50%)", "rgb(50%,0%,100%)",
        "rgb(1.5,2.5,3.4)", "rgb(256,0,0)", "rgb(-1,0,0)", "hsv(120,255,255)", "hsva(120,255,255,128)", "hsl(120,255,128)",
        "hsla(0,0,0,0)", "hsv(360,1,1)", "hsv(-1,0,200)", "hsl(50%,50%,50%)", "RGB(1,2,3)", "rgb(1 2 3)", "rgb(1/2/3)",
        "rgb(1,2,3", "palette(highlight)", "#fff", "#80ff0000", "red", "Transparent", "\"red\"", "red !important", "red blue",
        "Dark Blue", "darkblue", "#zzz", "5", "", "rgba(220, 220, 220, 230)", "rgba(55, 55, 55, 255)", "hsv(359, 255, 255)",
    };
    for (int i = 0; i < 1500; i++)
        cssColors << cssRandom();
    for (const QString &c : cssColors)
        line("css", hex(c), "-", cssColor(c));

    return 0;
}
