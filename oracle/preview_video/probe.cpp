// Item 393: what the C++ client's Preview panel is given for a clip.
//
// Plays a clip with QMediaPlayer into a QVideoSink, as PreviewWidget does, and
// prints for every frame the sink delivers: its start time (microseconds), the
// size of frame.toImage() (what PreviewContentWidget::setImage gets) and a
// 16x9 grid of averaged RGB values, the same grid
// crates/caspar-preview/tests/video_drawing.rs compares.
//
// Colours: toImage() converts on the GPU (QRhi) where there is one, with the
// matrix qvideotexturehelper.cpp picks, and on the CPU otherwise. A headless
// Linux container has no RHI backend, so its colours are Qt's CPU path, not
// what a Windows or macOS client shows; the Rust test copies the GPU matrices
// instead. Sizes, frame counts and times are the same on both paths.
#include <QtCore/QCoreApplication>
#include <QtCore/QTimer>
#include <QtCore/QUrl>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>
#include <QtMultimedia/QMediaPlayer>
#include <QtMultimedia/QVideoFrame>
#include <QtMultimedia/QVideoSink>
#include <cstdio>

static void thumb(const QImage& src) {
    QImage img = src.convertToFormat(QImage::Format_RGB888);
    const int W = 16, H = 9;
    for (int ty = 0; ty < H; ++ty)
        for (int tx = 0; tx < W; ++tx) {
            int x0 = tx * img.width() / W, x1 = (tx + 1) * img.width() / W;
            int y0 = ty * img.height() / H, y1 = (ty + 1) * img.height() / H;
            long r = 0, g = 0, b = 0, n = 0;
            for (int y = y0; y < y1; ++y) {
                const uchar* line = img.constScanLine(y);
                for (int x = x0; x < x1; ++x) { r += line[3*x]; g += line[3*x+1]; b += line[3*x+2]; ++n; }
            }
            std::printf(" %02x%02x%02x", int(r / n), int(g / n), int(b / n));
        }
}

int main(int argc, char** argv) {
    QGuiApplication app(argc, argv);
    QMediaPlayer player;
    QVideoSink sink;
    player.setVideoSink(&sink);
    QObject::connect(&sink, &QVideoSink::videoFrameChanged, [&](const QVideoFrame& frame) {
        if (!frame.isValid()) return;
        QImage image = frame.toImage();
        std::printf("frame %lld %dx%d", (long long)frame.startTime(), image.width(), image.height());
        thumb(image);
        std::printf("\n");
        std::fflush(stdout);
    });
    QObject::connect(&player, &QMediaPlayer::mediaStatusChanged, [&](QMediaPlayer::MediaStatus s) {
        if (s == QMediaPlayer::EndOfMedia) QTimer::singleShot(300, &app, &QCoreApplication::quit);
    });
    QObject::connect(&player, &QMediaPlayer::errorOccurred, [&](QMediaPlayer::Error, const QString& t) {
        std::printf("error %s\n", qPrintable(t)); app.quit(); });
    player.setSource(QUrl::fromLocalFile(QString::fromLocal8Bit(argv[1])));
    player.play();
    QTimer::singleShot(10000, &app, &QCoreApplication::quit);
    return app.exec();
}
