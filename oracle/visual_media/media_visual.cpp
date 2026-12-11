// Renders one scene of tests/visual/media/fixture.txt with the original's
// widgets: LiveWidget, PreviewWidget, AudioLevelsWidget, NdiPanelWidget,
// NdiViewerWidget and PresenterOutputDialog.
//
//   media_visual <fixture.txt> <scene> <out.png> [theme]
//
// Built with the original's own CMake (see build.sh): the widgets and the
// stylesheets are the original's, unchanged. What this file does is what
// Shell/Main.cpp does before the main window exists - open a fresh database,
// load the theme's stylesheets and the fonts, start the device manager - then
// put the scene's rows in the database, build the one widget, show it, do what
// the scene says (a selection, an OSC reading, Collapse) and grab it.
//
// One scene per process: the original's managers are process-wide singletons.

#include <QtCore/QDateTime>
#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QThread>
#include <QtCore/QFile>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QPixmap>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlQuery>
#include <QtWidgets/QApplication>
#include <QtWidgets/QTabWidget>

#include <cstdlib>

#include "AppearanceSettings.h"
#include "DatabaseManager.h"
#include "DeviceManager.h"
#include "EventManager.h"
#include "Events/Library/LibraryItemSelectedEvent.h"
#include "GpiManager.h"
#include "Global.h"
#include "Models/LibraryModel.h"
#include "AudioLevelsWidget.h"
#include "AudioMeterWidget.h"
#include "LiveWidget.h"
#include "PresenterOutputDialog.h"
#include "PreviewWidget.h"
#include "SafeStart.h"

// NdiPanelWidget loads the NDI runtime on Windows only. To draw its grid on
// Linux the harness marks NDI as loaded and builds the grid itself, with the
// panel's own restoreConfig() and rebuildGrid().
#define private public
#include "NdiPanelWidget.h"
#include "NdiViewerWidget.h"
#include "LoudnessMonitor.h"
#undef private
#include "OscSubscription.h"

namespace {

QString readFile(const QString& path)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        return QString();
    QTextStream stream(&file);
    return stream.readAll();
}

// Shell/Main.cpp loadStyleSheets, for one theme, on Linux.
void loadStyleSheets(QApplication& application, const QString& theme)
{
    QString stylesheet;
    // The original's CMake build embeds the Curve and Flat stylesheets only
    // (known issue 51), so Light would come up unstyled. With
    // STYLESHEETS=<client>/src/Widgets/Stylesheets the theme's files are read
    // from the source tree instead, as the library harness does.
    QString base = ":/Appearances/Stylesheets";
    if (!QFile::exists(QString("%1/%2/Default.css").arg(base, theme)) && qEnvironmentVariableIsSet("STYLESHEETS"))
        base = qEnvironmentVariable("STYLESHEETS");
    stylesheet += readFile(QString("%1/%2/Default.css").arg(base, theme));
    stylesheet += readFile(QString("%1/%2/Extended.css").arg(base, theme));
    stylesheet += readFile(QString("%1/%2/Linux.css").arg(base, theme));

    QMap<QString, QString> cfg = DatabaseManager::getInstance().getAllConfigurations();
    auto cfgVal = [&cfg](const QString& key) -> QString { return cfg.value(key, QString()); };
    ColorCache::setHeaderLineMaster(cfgVal("HeaderLineMaster"));
    ColorCache::setHeaderBlockMaster(cfgVal("HeaderBlockMaster"));
    ColorCache::setHeaderTextMaster(cfgVal("HeaderTextMaster"));
    ColorCache::setCustomizeHeaders(cfgVal("CustomizeWidgetHeaders") == "true");
    QString headerCSS = WidgetHeaderCSS::generate();
    if (!headerCSS.isEmpty())
        stylesheet += headerCSS;
    QString fontSize = cfgVal("FontSize");
    if (!fontSize.isEmpty())
        stylesheet += QString("\nQWidget { font-size: %1px; }").arg(fontSize.toInt());

    application.setStyleSheet(stylesheet);
}

// Shell/Main.cpp loadFonts.
void loadFonts(QApplication& application)
{
    for (const QString& name : QDir(":/Appearances/Fonts").entryList())
        QFontDatabase::addApplicationFont(":/Appearances/Fonts/" + name);
    application.setFont(QFont("Open Sans"));
}

void settle()
{
    for (int i = 0; i < 8; i++)
        QApplication::processEvents();
}

// Runs the event loop (timers included) for ms milliseconds.
void wait(int ms)
{
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < ms)
    {
        QApplication::processEvents(QEventLoop::AllEvents, 5);
        QThread::msleep(2);
    }
}

struct Scene
{
    QString panel;
    int width = 300;
    int height = 188;
    QList<QPair<QString, QString>> config;
    QList<QStringList> devices;
    QList<QStringList> media;
    QStringList select;
    // OSC readings, each with the milliseconds to wait before it.
    QList<QPair<int, QList<int>>> levels;
    // NDI tiles: index, source name, state (connecting, frame, lost).
    QList<QStringList> ndiTiles;
    bool safeStart = false;
    bool ndiAvailable = false;
    bool collapse = false;
    // Milliseconds to run the event loop before the picture (a movie's
    // first frame).
    int waitMs = 0;
};

bool readScene(const QString& path, const QString& name, Scene& scene)
{
    QStringList lines = readFile(path).split('\n');
    bool in = false;
    for (QString line : lines)
    {
        line = line.trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QString key = line.section(' ', 0, 0);
        const QString rest = line.section(' ', 1);
        if (key == "scene")
        {
            if (in)
                break;
            in = (rest == name);
            continue;
        }
        if (!in)
            continue;
        if (key == "panel")
            scene.panel = rest;
        else if (key == "size")
        {
            scene.width = rest.section(' ', 0, 0).toInt();
            scene.height = rest.section(' ', 1, 1).toInt();
        }
        else if (key == "config")
            scene.config.append(qMakePair(rest.section(' ', 0, 0), rest.section(' ', 1)));
        else if (key == "device")
            scene.devices.append(rest.split('|'));
        else if (key == "media")
            scene.media.append(rest.split('|'));
        else if (key == "select")
            scene.select = rest.split('|');
        else if (key == "levels" || key == "levels-after")
        {
            QStringList values = rest.split(' ', Qt::SkipEmptyParts);
            const int after = key == "levels-after" ? values.takeFirst().toInt() : 0;
            QList<int> reading;
            for (const QString& v : values)
                reading.append(v.toInt());
            scene.levels.append(qMakePair(after, reading));
        }
        else if (key == "media-path")
        {
            if (!scene.devices.isEmpty())
                scene.devices.last().append(rest);
        }
        else if (key == "ndi-tile")
            scene.ndiTiles.append(rest.split('|'));
        else if (key == "safe-start")
            scene.safeStart = true;
        else if (key == "ndi-available")
            scene.ndiAvailable = true;
        else if (key == "collapse")
            scene.collapse = true;
        else if (key == "wait")
            scene.waitMs = rest.toInt();
    }
    return in;
}

void exec(QSqlQuery& sql)
{
    if (!sql.exec())
        fprintf(stderr, "sql: %s\n", qPrintable(sql.lastQuery()));
}

// The scene's servers, library rows and thumbnails, straight into the tables
// the original reads them from.
void putRows(const Scene& scene, const QString& thumbnailPath, const QString& fixtureDir)
{
    for (const QStringList& d : scene.devices)
    {
        QSqlQuery sql;
        sql.prepare("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
                    "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                    "VALUES(:Name, '127.0.0.1', 1, '', '', '', '', 'No', :Channels, '', 0, 0, '', :MediaPath, '')");
        sql.bindValue(":Name", d.value(0));
        sql.bindValue(":Channels", d.value(1).toInt());
        // A media folder relative to the fixture.
        sql.bindValue(":MediaPath", d.size() > 2 ? QDir(fixtureDir).absoluteFilePath(d.value(2)) : QString(""));
        exec(sql);
    }

    QFile file(thumbnailPath);
    file.open(QFile::ReadOnly);
    const QString data = QString::fromLatin1(file.readAll().toBase64());
    for (const QStringList& m : scene.media)
    {
        QSqlQuery thumbnail;
        thumbnail.prepare("INSERT INTO Thumbnail (Data, Timestamp, Size) VALUES(:Data, '', '')");
        thumbnail.bindValue(":Data", data);
        exec(thumbnail);
        const int thumbnailId = thumbnail.lastInsertId().toInt();

        QSqlQuery type;
        type.prepare("SELECT Id FROM Type WHERE Value = :Value");
        type.bindValue(":Value", m.value(2));
        exec(type);
        type.first();

        QSqlQuery library;
        library.prepare("INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) "
                        "VALUES(:Name, (SELECT Id FROM Device WHERE Name = :Device), :Type, :Thumbnail, '', -1, '')");
        library.bindValue(":Name", m.value(0));
        library.bindValue(":Device", m.value(1));
        library.bindValue(":Type", type.value(0).toInt());
        library.bindValue(":Thumbnail", thumbnailId);
        exec(library);
    }
}

} // namespace

int main(int argc, char* argv[])
{
    if (argc < 4)
    {
        fprintf(stderr, "usage: media_visual <fixture.txt> <scene> <out.png> [theme]\n");
        return 2;
    }

    QApplication application(argc, argv);
    const QString fixture = QString::fromLocal8Bit(argv[1]);
    const QString sceneName = QString::fromLocal8Bit(argv[2]);
    const QString out = QString::fromLocal8Bit(argv[3]);
    const QString theme = argc > 4 ? QString::fromLocal8Bit(argv[4]) : QString("Flat");

    Scene scene;
    if (!readScene(fixture, sceneName, scene))
    {
        fprintf(stderr, "no scene %s\n", qPrintable(sceneName));
        return 2;
    }

    QTemporaryDir home;
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(home.filePath("Database.s3db"));
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "Theme", theme));
    for (const auto& row : scene.config)
        DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, row.first, row.second));
    putRows(scene, QFileInfo(fixture).dir().filePath("thumbnail.png"), QFileInfo(fixture).absolutePath());
    SafeStart::setActive(scene.safeStart);

    loadStyleSheets(application, theme);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    DeviceManager::getInstance().initialize();
    AppearanceSettings::load();

    QWidget* widget = nullptr;
    if (scene.panel == "live")
        widget = new LiveWidget();
    else if (scene.panel == "preview")
        widget = new PreviewWidget();
    else if (scene.panel == "levels")
        widget = new AudioLevelsWidget();
    else if (scene.panel == "ndi")
        widget = new NdiPanelWidget();
    else if (scene.panel == "ndi-viewer")
        widget = new NdiViewerWidget();
    else if (scene.panel == "presenter")
        widget = new PresenterOutputDialog();
    if (widget == nullptr)
    {
        fprintf(stderr, "unknown panel %s\n", qPrintable(scene.panel));
        return 2;
    }

    NdiPanelWidget* ndi = qobject_cast<NdiPanelWidget*>(widget);
    if (ndi != nullptr && scene.ndiAvailable)
    {
        // startNdi() with NdiManager::initialize() answering true and no
        // sources found yet.
        ndi->ndiStarted = true;
        ndi->ndiAvailable = true;
        ndi->restoreConfig();
        ndi->rebuildGrid();
    }

    widget->resize(scene.width, scene.height);
    widget->show();
    settle();

    if (!scene.select.isEmpty())
    {
        LibraryModel* model = new LibraryModel(0, scene.select.value(0), scene.select.value(0), scene.select.value(1),
                                               scene.select.value(2), 0, "");
        EventManager::getInstance().fireLibraryItemSelectedEvent(LibraryItemSelectedEvent(nullptr, model));
        settle();
    }

    if (!scene.levels.isEmpty())
    {
        // The first tab's meters, as the OSC subscription would call them.
        QTabWidget* tabs = widget->findChild<QTabWidget*>("tabWidgetAudioLevels");
        for (const auto& reading : scene.levels)
        {
            if (reading.first > 0)
                wait(reading.first);
            QList<QVariant> arguments;
            for (int v : reading.second)
                arguments.append(v);
            for (AudioMeterWidget* meter : tabs->widget(0)->findChildren<AudioMeterWidget*>())
                QMetaObject::invokeMethod(meter, "audioSubscriptionReceived", Qt::DirectConnection,
                                          Q_ARG(QString, QString("/channel/1/mixer/audio/volume")),
                                          Q_ARG(QList<QVariant>, arguments));
            // The tab's loudness readout listens to the same OSC address
            // (LoudnessMonitor::subscribeOsc), as the Rust stand-in delivers it.
            if (!scene.devices.isEmpty())
            {
                QStringList names;
                for (const QStringList& d : scene.devices)
                    names << d.value(0);
                names.sort(); // DeviceManager's QMap order: the first tab's server
                LoudnessMonitor* monitor = LoudnessMonitor::forChannel(names.first(), 1);
                if (monitor != nullptr && monitor->subscription != nullptr)
                    emit monitor->subscription->subscriptionReceived(QString("/channel/1/mixer/audio/volume"), arguments);
            }
            settle();
        }
    }

    if (scene.collapse)
    {
        QMetaObject::invokeMethod(widget, "toggleExpandCollapse", Qt::DirectConnection);
        settle();
    }

    if (ndi != nullptr)
    {
        // A tile given a source (connectToSource: no receiver starts without
        // the runtime), then its first frame (the fixture's thumbnail) or a
        // lost signal, as the receiver would report them.
        const QImage frame(QFileInfo(fixture).dir().filePath("thumbnail.png"));
        for (const QStringList& tile : scene.ndiTiles)
        {
            NdiViewerWidget* viewer = ndi->viewers.value(tile.value(0).toInt());
            if (viewer == nullptr)
                continue;
            NdiSourceInfo source;
            source.name = tile.value(1);
            viewer->connectToSource(source);
            settle();
            if (tile.value(2) == "frame" || tile.value(2) == "lost")
            {
                viewer->onVideoFrame(frame.convertToFormat(QImage::Format_RGB32));
                settle();
            }
            if (tile.value(2) == "lost")
                viewer->onConnectionStateChanged(false);
            settle();
        }
        ndi->updateGridSize();
    }
    settle();

    if (scene.waitMs > 0)
        wait(scene.waitMs);

    if (qEnvironmentVariableIsSet("VISUAL_GEOMETRY"))
        for (QWidget* child : widget->findChildren<QWidget*>())
            if (child->isVisible())
                fprintf(stderr, "%s %s %d,%d %dx%d\n", child->metaObject()->className(), qPrintable(child->objectName()),
                        child->mapTo(widget, QPoint(0, 0)).x(), child->mapTo(widget, QPoint(0, 0)).y(), child->width(), child->height());

    QPixmap picture = widget->grab();
    QDir().mkpath(QFileInfo(out).absolutePath());
    picture.save(out);
    printf("%s %dx%d\n", qPrintable(out), picture.width(), picture.height());
    fflush(stdout);

    // Tearing the singletons down after the widgets that listen to them
    // crashes in the original's destructors, which the client never meets.
    std::_Exit(0);
}
