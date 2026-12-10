// Draws sample lines with Qt's own text rendering (Open Sans, the faces the
// client's loadFonts registers) so the Rust text rendering can be measured
// against it pixel by pixel. See build.sh.
//
//   text_render <fonts-dir> <samples.txt> <out.png> <bg #rrggbb> <fg #rrggbb>
//
// samples.txt: one `pixel-size|face|text` per line (face: Regular, Bold,
// Semibold, Light, Italic). Each line is drawn left/top aligned at x = 4 in a
// band ROW(px) high, as a QLabel with that font draws it. Prints one
// `advance<TAB>int-advance<TAB>ascent<TAB>height` line per sample on stdout.
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QFontMetrics>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>
#include <QtGui/QPainter>

#include <cstdio>

static int row(int px) { return px * 2 + 4; }

int main(int argc, char** argv)
{
    QGuiApplication app(argc, argv);
    if (argc != 6) {
        std::fprintf(stderr, "usage: text_render <fonts-dir> <samples> <out.png> <bg> <fg>\n");
        return 2;
    }
    QDir fonts(QString::fromLocal8Bit(argv[1]));
    for (const QString& f : fonts.entryList({"OpenSans-*.ttf"}))
        QFontDatabase::addApplicationFont(fonts.filePath(f));

    QFile file(QString::fromLocal8Bit(argv[2]));
    file.open(QIODevice::ReadOnly | QIODevice::Text);
    QStringList lines = QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);

    struct Sample { int px; QFont font; QString text; };
    QList<Sample> samples;
    int height = 0;
    for (const QString& line : lines) {
        QStringList f = line.split('|');
        if (f.size() < 3 || line.startsWith('#'))
            continue;
        int px = f[0].toInt();
        QString face = f[1];
        QString text = f.mid(2).join('|');
        // As the stylesheets and widgets ask: the family plus weight/italic.
        QFont font(face == "Semibold" ? "Open Sans Semibold"
                   : face == "Light"  ? "Open Sans Light"
                                      : "Open Sans");
        font.setPixelSize(px);
        if (face == "Bold")
            font.setBold(true);
        if (face == "Italic")
            font.setItalic(true);
        samples.append({px, font, text});
        height += row(px);
    }

    QImage image(640, height, QImage::Format_RGB32);
    image.fill(QColor(QString::fromLatin1(argv[4])));
    QPainter p(&image);
    p.setPen(QColor(QString::fromLatin1(argv[5])));
    int y = 0;
    QTextStream out(stdout);
    for (const Sample& s : samples) {
        p.setFont(s.font);
        p.drawText(QRect(4, y, 636, row(s.px)), Qt::AlignLeft | Qt::AlignTop, s.text);
        QFontMetricsF m(s.font);
        QFontMetrics mi(s.font);
        out << m.horizontalAdvance(s.text) << '\t' << mi.horizontalAdvance(s.text) << '\t'
            << mi.ascent() << '\t' << mi.height() << '\n';
        y += row(s.px);
    }
    p.end();
    return image.save(QString::fromLocal8Bit(argv[3])) ? 0 : 1;
}
