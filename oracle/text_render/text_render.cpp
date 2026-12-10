// Draws sample lines with Qt's own text rendering (Open Sans, the faces the
// client's loadFonts registers) so the Rust text rendering can be measured
// against it pixel by pixel. See build.sh.
//
//   text_render <fonts-dir> <samples.txt> <out.png> <bg #rrggbb> <fg #rrggbb> [scale]
//
// scale (default 1) draws as a window on a screen at that device pixel ratio
// does: the picture is scale times larger and painted in logical pixels, as
// Qt paints a backing store. On Windows, also set QT_SCALE_FACTOR to the same
// value, so Qt's font database sees high DPI scaling active and picks the
// engine it picks on a 250 % screen (DirectWrite instead of GDI).
//
// samples.txt: one `pixel-size|face|text` per line (face: Regular, Bold,
// Semibold, Light, Italic). Each line is drawn left/top aligned at x = 4 in a
// band ROW(px) high, as a QLabel with that font draws it. Prints one
// `advance<TAB>int-advance<TAB>ascent<TAB>height<TAB>descent<TAB>ascentF<TAB>
// descentF<TAB>elided` line per sample on stdout (logical pixels; elided is
// QFontMetrics::elidedText(text, Qt::ElideRight, ELIDE_AT(advance)), as a
// label or list cell cuts text that does not fit), and the Qt version, the
// platform, the device pixel ratio and (Windows) the system's font smoothing
// settings on stderr.
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QFontMetrics>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>
#include <QtGui/QPainter>

#include <cstdio>
#include <cstdlib>

#ifdef Q_OS_WIN
#include <windows.h>
#endif

static int row(int px) { return px * 2 + 4; }

// Where the elision column cuts: 60 % of the full width, whole pixels.
static int elide_at(qreal advance) { return int(advance * 0.6); }

int main(int argc, char** argv)
{
    QGuiApplication app(argc, argv);
    if (argc != 6 && argc != 7) {
        std::fprintf(stderr, "usage: text_render <fonts-dir> <samples> <out.png> <bg> <fg> [scale]\n");
        return 2;
    }
    const qreal scale = argc == 7 ? std::atof(argv[6]) : 1.0;
    {
        QTextStream err(stderr);
        err << "qt " << qVersion() << " platform " << QGuiApplication::platformName()
            << " app-dpr " << qApp->devicePixelRatio() << " scale " << scale << '\n';
#ifdef Q_OS_WIN
        BOOL smoothing = FALSE;
        UINT type = 0, contrast = 0, orientation = 0;
        SystemParametersInfoW(SPI_GETFONTSMOOTHING, 0, &smoothing, 0);
        SystemParametersInfoW(SPI_GETFONTSMOOTHINGTYPE, 0, &type, 0);
        SystemParametersInfoW(SPI_GETFONTSMOOTHINGCONTRAST, 0, &contrast, 0);
        SystemParametersInfoW(SPI_GETFONTSMOOTHINGORIENTATION, 0, &orientation, 0);
        err << "smoothing " << smoothing << " type " << type << " (2 = ClearType) contrast "
            << contrast << " orientation " << orientation << " (1 = RGB)\n";
#endif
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

    QImage image(qRound(640 * scale), qRound(height * scale), QImage::Format_RGB32);
    image.setDevicePixelRatio(scale);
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
        // Measured as the widgets measure: on the paint device (the screen's
        // logical DPI), not the picture.
        out << m.horizontalAdvance(s.text) << '\t' << mi.horizontalAdvance(s.text) << '\t'
            << mi.ascent() << '\t' << mi.height() << '\t' << mi.descent() << '\t'
            << m.ascent() << '\t' << m.descent() << '\t'
            << mi.elidedText(s.text, Qt::ElideRight, elide_at(m.horizontalAdvance(s.text)))
            << '\n';
        y += row(s.px);
    }
    p.end();
    return image.save(QString::fromLocal8Bit(argv[3])) ? 0 : 1;
}
