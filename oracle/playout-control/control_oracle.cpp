// What the mixer and control rundown items of the C++ client send, printed
// for the Rust port's golden test (crates/caspar-playout/tests/control_golden.rs).
//
//   control_oracle <cases>
//
// The rundown widgets themselves cannot be built without the whole GUI, the
// database and the device manager, so this program compiles the original's
// CasparDevice unmodified and, for each item, makes exactly the CasparDevice
// calls the widget's executeCommand makes for one action on one device. Each
// call below is copied from the widget named above it, with
// `this->command.getX()` replaced by a local `X` read from the case line and
// the preview channel fixed at 5. Overload resolution, default arguments and
// float formatting are therefore the original's own.
//
// It also runs QProcess::splitCommand (the shell command item) and the
// QString conversions the OSC output item applies to its message.
//
// Private members are opened up with the preprocessor so the device can be
// marked connected without a socket, as in oracle/amcp_oracle.cpp.

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QProcess>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>

#include <functional>

#define private public
#define protected public
#include "CasparDevice.h"
#undef private
#undef protected

static QTextStream out(stdout);

static QString show(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else shown += c;
    }
    return "[" + shown + "]";
}

struct Recorder
{
    CasparDevice device{"127.0.0.1"};
    QStringList written;

    Recorder()
    {
        device.connected = true;
        QObject::connect(&device, &AmcpDevice::messageWritten, [this](const QString& m) { written << m; });
    }

    // One action: run it, print what was written under its name.
    void action(const char* name, const std::function<void(CasparDevice*)>& run)
    {
        written.clear();
        run(&device);
        QStringList shown;
        for (const QString& m : written) shown << show(m);
        out << "  " << name << (shown.isEmpty() ? "" : " ") << shown.join(" ") << "\n";
    }
};

static const int previewChannel = 5;

static int cases(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) return 2;

    while (!file.atEnd())
    {
        const QString line = QString::fromUtf8(file.readLine()).chopped(1);
        if (line.isEmpty() || line.startsWith('#')) continue;
        out << line << "\n";

        if (line.startsWith("Split "))
        {
            const QStringList parts = QProcess::splitCommand(line.mid(6));
            QStringList shown;
            for (const QString& p : parts) shown << show(p);
            out << "  split" << (shown.isEmpty() ? "" : " ") << shown.join(" ") << "\n";
            continue;
        }

        const QStringList f = line.split(' ', Qt::SkipEmptyParts);
        const QString item = f[0];
        const int channel = f[1].toInt();
        const int videolayer = f[2].toInt();
        const int duration = f[3].toInt();
        auto F = [&](int i) { return f[4 + i].toFloat(); };
        auto I = [&](int i) { return f[4 + i].toInt(); };
        auto S = [&](int i) { return f[4 + i]; };
        auto B = [&](int i) { return f[4 + i] == "1"; };

        Recorder r;
        auto clearVideolayer = [&](CasparDevice* device) { device->clearMixerVideolayer(channel, videolayer); };
        auto clearChannel = [&](CasparDevice* device) { device->clearChannel(channel); device->clearMixerChannel(channel); };
        auto nothing = [](CasparDevice*) {};

        // The single-value tweened items: Brightness, Contrast, Saturation,
        // Opacity, Rotation, Volume. Fields: value transitionDuration tween defer.
#define SINGLE(Name, method, neutral, hasPreview)                                                                   \
        if (item == Name)                                                                                           \
        {                                                                                                           \
            const float value = F(0); const int transitionDuration = I(1); const QString tween = S(2);             \
            const bool defer = B(3);                                                                                \
            r.action("PlayNow", [&](CasparDevice* device) {                                                         \
                device->method(channel, videolayer, value, transitionDuration, tween, defer); });                   \
            r.action("Shadow", [&](CasparDevice* deviceShadow) {                                                    \
                deviceShadow->method(channel, videolayer, value, transitionDuration, tween, defer); });             \
            if (hasPreview) r.action("Preview", [&](CasparDevice* device) {                                         \
                device->method(previewChannel, videolayer, value, transitionDuration, tween, defer); });            \
            else r.action("Preview", nothing); /* no executePlayPreview */                                          \
            r.action("Stop", [&](CasparDevice* device) { device->method(channel, videolayer, neutral); });          \
            r.action("ClearVideoLayer", clearVideolayer);                                                           \
            r.action("ClearChannel", clearChannel);                                                                 \
            continue;                                                                                               \
        }
        // RundownBrightnessWidget.cpp etc.: executeStop sends the 3-argument
        // overload with the neutral value.
        SINGLE("Brightness", setBrightness, 1, true)
        SINGLE("Contrast", setContrast, 1, true)
        SINGLE("Saturation", setSaturation, 1, true)
        SINGLE("Opacity", setOpacity, 1, true)
        SINGLE("Rotation", setRotation, 0, true)
        SINGLE("Volume", setVolume, 1, false)

        if (item == "Anchor") // RundownAnchorWidget.cpp
        {
            const float positionX = F(0), positionY = F(1); const int transitionDuration = I(2);
            const QString tween = S(3); const bool defer = B(4);
            r.action("PlayNow", [&](CasparDevice* device) {
                device->setAnchor(channel, videolayer, positionX, positionY, transitionDuration, tween, defer); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) {
                deviceShadow->setAnchor(channel, videolayer, positionX, positionY, transitionDuration, tween, defer); });
            r.action("Preview", [&](CasparDevice* device) {
                device->setAnchor(previewChannel, videolayer, positionX, positionY, transitionDuration, tween, defer); });
            r.action("Stop", [&](CasparDevice* device) { device->setAnchor(channel, videolayer, 0, 0); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "BlendMode") // RundownBlendModeWidget.cpp
        {
            const QString blendMode = S(0);
            r.action("PlayNow", [&](CasparDevice* device) { device->setBlendMode(channel, videolayer, blendMode); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setBlendMode(channel, videolayer, blendMode); });
            r.action("Preview", [&](CasparDevice* device) { device->setBlendMode(previewChannel, videolayer, blendMode); });
            r.action("Stop", [&](CasparDevice* device) { device->setBlendMode(channel, videolayer, "Normal"); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Chroma") // RundownChromaWidget.cpp
        {
            const QString key = S(0); const float threshold = F(1), spread = F(2), spill = F(3);
            r.action("PlayNow", [&](CasparDevice* device) { device->setChroma(channel, videolayer, key, threshold, spread, spill); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setChroma(channel, videolayer, key, threshold, spread, spill); });
            r.action("Preview", [&](CasparDevice* device) { device->setChroma(previewChannel, videolayer, key, threshold, spread, spill); });
            r.action("Stop", [&](CasparDevice* device) { device->setChroma(channel, videolayer, "None", 0.0, 0.0, 0.0); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Clip" || item == "Crop") // RundownClipWidget.cpp, RundownCropWidget.cpp
        {
            const bool clip = item == "Clip";
            const float left = F(0), top = F(1), c = F(2), d = F(3); const int transitionDuration = I(4);
            const QString tween = S(5); const bool defer = B(6);
            auto call = [&](CasparDevice* device, int ch, int dur) {
                if (clip) device->setClipping(ch, videolayer, left, top, c, d, dur, tween, defer);
                else device->setCrop(ch, videolayer, left, top, c, d, dur, tween, defer);
            };
            r.action("PlayNow", [&](CasparDevice* device) { call(device, channel, transitionDuration); });
            // The shadow loop passes this->command.getTransitionDuration()
            // since nick's decision Q4a (oracle/decided_fixes; the original
            // passed getDuration(), known issue 17).
            r.action("Shadow", [&](CasparDevice* deviceShadow) { call(deviceShadow, channel, transitionDuration); });
            r.action("Preview", [&](CasparDevice* device) { call(device, previewChannel, transitionDuration); });
            r.action("Stop", [&](CasparDevice* device) {
                if (clip) device->setClipping(channel, videolayer, 0, 0, 1, 1);
                else device->setCrop(channel, videolayer, 0, 0, 1, 1); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Commit") // RundownCommitWidget.cpp: stop and clears only cancel
        {
            r.action("PlayNow", [&](CasparDevice* device) { device->setCommit(channel); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setCommit(channel); });
            r.action("Preview", [&](CasparDevice* device) { device->setCommit(previewChannel); });
            r.action("Stop", nothing);
            r.action("ClearVideoLayer", nothing);
            r.action("ClearChannel", nothing);
        }
        else if (item == "Fill") // RundownFillWidget.cpp
        {
            const float positionX = F(0), positionY = F(1), scaleX = F(2), scaleY = F(3);
            const int transitionDuration = I(4); const QString tween = S(5); const bool defer = B(6), useMipmap = B(7);
            r.action("PlayNow", [&](CasparDevice* device) {
                device->setFill(channel, videolayer, positionX, positionY, scaleX, scaleY, transitionDuration, tween, defer, useMipmap); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) {
                deviceShadow->setFill(channel, videolayer, positionX, positionY, scaleX, scaleY, transitionDuration, tween, defer, useMipmap); });
            r.action("Preview", [&](CasparDevice* device) {
                device->setFill(previewChannel, videolayer, positionX, positionY, scaleX, scaleY, transitionDuration, tween, defer, useMipmap); });
            r.action("Stop", [&](CasparDevice* device) { device->setFill(channel, videolayer, 0, 0, 1, 1); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Grid") // RundownGridWidget.cpp: Stop clears the grid's layers
        {
            const int grid = I(0), transitionDuration = I(1); const QString tween = S(2); const bool defer = B(3);
            auto clearGrid = [&](CasparDevice* device) {
                for (int i = 1; i <= grid * grid; i++)
                    device->clearMixerVideolayer(channel, i);
            };
            r.action("PlayNow", [&](CasparDevice* device) { device->setGrid(channel, grid, transitionDuration, tween, defer); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setGrid(channel, grid, transitionDuration, tween, defer); });
            r.action("Preview", [&](CasparDevice* device) { device->setGrid(previewChannel, grid, transitionDuration, tween, defer); });
            r.action("Stop", clearGrid);
            r.action("ClearVideoLayer", clearGrid);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Keyer") // RundownKeyerWidget.cpp
        {
            const bool defer = B(0);
            r.action("PlayNow", [&](CasparDevice* device) { device->setKeyer(channel, videolayer, 1, defer); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setKeyer(channel, videolayer, 1, defer); });
            r.action("Preview", [&](CasparDevice* device) { device->setKeyer(previewChannel, videolayer, 1, defer); });
            r.action("Stop", [&](CasparDevice* device) { device->setKeyer(channel, videolayer, 0); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Levels") // RundownLevelsWidget.cpp
        {
            const float minIn = F(0), maxIn = F(1), gamma = F(2), minOut = F(3), maxOut = F(4);
            const int transitionDuration = I(5); const QString tween = S(6); const bool defer = B(7);
            r.action("PlayNow", [&](CasparDevice* device) {
                device->setLevels(channel, videolayer, minIn, maxIn, gamma, minOut, maxOut, transitionDuration, tween, defer); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) {
                deviceShadow->setLevels(channel, videolayer, minIn, maxIn, gamma, minOut, maxOut, transitionDuration, tween, defer); });
            r.action("Preview", [&](CasparDevice* device) {
                device->setLevels(previewChannel, videolayer, minIn, maxIn, gamma, minOut, maxOut, transitionDuration, tween, defer); });
            r.action("Stop", [&](CasparDevice* device) { device->setLevels(channel, videolayer, 0, 1, 1, 0, 1); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Perspective") // RundownPerspectiveWidget.cpp
        {
            const float ulx = F(0), uly = F(1), urx = F(2), ury = F(3), lrx = F(4), lry = F(5), llx = F(6), lly = F(7);
            const int transitionDuration = I(8); const QString tween = S(9); const bool defer = B(10), useMipmap = B(11);
            auto call = [&](CasparDevice* device, int ch) {
                device->setPerspective(ch, videolayer, ulx, uly, urx, ury, lrx, lry, llx, lly, transitionDuration, tween, defer, useMipmap);
            };
            r.action("PlayNow", [&](CasparDevice* device) { call(device, channel); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { call(deviceShadow, channel); });
            r.action("Preview", [&](CasparDevice* device) { call(device, previewChannel); });
            r.action("Stop", [&](CasparDevice* device) { device->setPerspective(channel, videolayer, 0, 0, 1, 0, 1, 1, 0, 1); });
            r.action("ClearVideoLayer", clearVideolayer);
            r.action("ClearChannel", clearChannel);
        }
        else if (item == "Reset") // RundownResetWidget.cpp: no preview; stop and clears only cancel
        {
            r.action("PlayNow", [&](CasparDevice* device) { device->setReset(channel, videolayer); });
            r.action("Shadow", [&](CasparDevice* deviceShadow) { deviceShadow->setReset(channel, videolayer); });
            r.action("Preview", nothing);
            r.action("Stop", nothing);
            r.action("ClearVideoLayer", nothing);
            r.action("ClearChannel", nothing);
        }
        else if (item == "Custom") // RundownCustomCommandWidget.cpp: the rest of the line is the play command
        {
            const QString playCommand = line.section(' ', 4);
            r.action("PlayNow", [&](CasparDevice* device) { if (!playCommand.isEmpty()) device->sendCommand(playCommand); });
        }
        else if (item == "Osc") // RundownOscOutputWidget.cpp: f[4] is the type, the rest the message
        {
            const QString type = S(0);
            const QString message = line.section(' ', 5);
            if (type == "Boolean") out << "  value bool " << ((message == "true") ? true : false) << "\n";
            else if (type == "Double") out << "  value double " << QString::number(message.toDouble(), 'g', 17) << "\n";
            else if (type == "Float") out << "  value float " << QString::number(message.toFloat(), 'g', 9) << "\n";
            else if (type == "Integer") out << "  value int " << message.toInt() << "\n";
            else if (type == "String") out << "  value string " << show(message) << "\n";
            else out << "  value none\n";
        }
        else
        {
            out << "  unknown item\n";
        }
    }
    return 0;
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    if (argc != 2)
    {
        fprintf(stderr, "usage: control_oracle <cases>\n");
        return 2;
    }
    const int status = cases(QString::fromLocal8Bit(argv[1]));
    out.flush();
    return status;
}
