// Which emoji Qt draws in colour, and in how many glyphs, for
// crates/caspar-ui/tests/emoji_fonts.rs (item 421).
//
//   emoji_fonts_oracle <assets/fonts> <labels.txt>
//
// Run with FONTCONFIG_FILE=oracle/emoji_fonts/fonts.conf (build.sh does).
// The client's Open Sans is the application font, as in the C++ client;
// every other character comes from Qt's fontconfig fallback.
//
// Per label line:
//   label <text>
//   g <code points, hex, +-joined> colour=<0|1> glyphs=<n>   per grapheme, laid out alone:
//                                       colour=1 when a glyph comes from a font with
//                                       colour glyphs (CBDT, COLR or sbix)
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QTextBoundaryFinder>
#include <QtGui/QFontDatabase>
#include <QtGui/QGlyphRun>
#include <QtGui/QGuiApplication>
#include <QtGui/QRawFont>
#include <QtGui/QTextLayout>

#include <cstdio>

static bool colour(const QRawFont& font)
{
    for (const char* tag : {"CBDT", "COLR", "sbix"})
        if (!font.fontTable(tag).isEmpty())
            return true;
    return false;
}

int main(int argc, char** argv)
{
    QGuiApplication app(argc, argv);
    QDir fonts(QString::fromLocal8Bit(argv[1]));
    for (const QString& f : fonts.entryList({"OpenSans-*.ttf"}))
        QFontDatabase::addApplicationFont(fonts.filePath(f));
    QFont font("Open Sans");
    font.setPixelSize(12);

    QFile file(QString::fromLocal8Bit(argv[2]));
    file.open(QIODevice::ReadOnly | QIODevice::Text);
    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        if (line.startsWith('#'))
            continue;
        std::printf("label %s\n", qPrintable(line));
        QTextBoundaryFinder finder(QTextBoundaryFinder::Grapheme, line);
        int start = 0;
        while (finder.toNextBoundary() != -1) {
            const QString g = line.mid(start, finder.position() - start);
            start = finder.position();
            if (g.trimmed().isEmpty())
                continue;
            QString points;
            for (char32_t c : g.toUcs4())
                points += QString::asprintf("%s%X", points.isEmpty() ? "" : "+", unsigned(c));
            QTextLayout layout(g, font);
            layout.beginLayout();
            layout.createLine();
            layout.endLayout();
            bool any_colour = false;
            qsizetype glyphs = 0;
            for (const QGlyphRun& run : layout.glyphRuns()) {
                any_colour = any_colour || colour(run.rawFont());
                glyphs += run.glyphIndexes().size();
            }
            std::printf("g %s colour=%d glyphs=%lld\n", qPrintable(points), any_colour,
                        (long long)glyphs);
        }
    }
    return 0;
}
