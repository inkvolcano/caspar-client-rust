// The Qt side of the LCD digit comparison (work item 429): draws each case
// of cases.txt with a real QLCDNumber in Flat style, as the Clock and
// Duration panels set it up (no frame, a transparent background, the colour
// from the palette's WindowText), and writes the picture's coverage (alpha)
// as an 8-bit grey PNG: <out>/<index>.png.
//
//   lcd_oracle <cases.txt> <out-dir>
//
// A case line is "width height digits scale text" (text to the end of the
// line, spaces included). The widget is width x height device-independent
// pixels, drawn at devicePixelRatio scale, the way QT_SCALE_FACTOR draws it.
#include <QApplication>
#include <QFile>
#include <QImage>
#include <QLCDNumber>
#include <QPainter>
#include <QTextStream>

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    if (argc != 3) {
        qWarning("usage: lcd_oracle <cases.txt> <out-dir>");
        return 2;
    }
    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
        return 1;
    QTextStream in(&file);
    int index = 0;
    while (!in.atEnd()) {
        QString line = in.readLine();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        QStringList parts = line.split(' ');
        int width = parts.value(0).toInt();
        int height = parts.value(1).toInt();
        int digits = parts.value(2).toInt();
        double scale = parts.value(3).toDouble();
        QString text = parts.mid(4).join(' ');

        QLCDNumber lcd(digits);
        lcd.setSegmentStyle(QLCDNumber::Flat);
        lcd.setFrameShape(QFrame::NoFrame);
        lcd.setAutoFillBackground(false);
        QPalette palette = lcd.palette();
        palette.setColor(QPalette::WindowText, Qt::white);
        lcd.setPalette(palette);
        lcd.resize(width, height);
        lcd.display(text);

        QImage image(qRound(width * scale), qRound(height * scale),
                     QImage::Format_ARGB32_Premultiplied);
        image.setDevicePixelRatio(scale);
        image.fill(Qt::transparent);
        lcd.render(&image, QPoint(), QRegion(), QWidget::DrawChildren);

        QImage alpha(image.width(), image.height(), QImage::Format_Grayscale8);
        for (int y = 0; y < image.height(); ++y)
            for (int x = 0; x < image.width(); ++x)
                alpha.setPixel(x, y, qRgb(qAlpha(image.pixel(x, y)), qAlpha(image.pixel(x, y)),
                                          qAlpha(image.pixel(x, y))));
        alpha.save(QString::fromLocal8Bit(argv[2]) + QString("/%1.png").arg(index, 3, 10, QChar('0')));
        ++index;
    }
    return 0;
}
