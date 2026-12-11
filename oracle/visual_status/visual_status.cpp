// Renders the original client's status panels from a fixture file and saves a
// PNG of each, for the side-by-side comparison in docs/visual/status/.
//
//   visual_status <fixture> <out.png> [<out.txt>]
//
// Built and run by oracle/visual_status/build.sh, which links this against the
// original client's own libraries (the real widgets, style sheets, fonts and
// database), freezes the wall clock with libfaketime and points the one live
// server at oracle/smoke/fake_server.py.
//
// The fixture format is shared with the Rust renderer
// (crates/caspar-ui/examples/visual_status.rs): one `verb | field | ...` line
// each, `#` comments. <out.txt> gets every visible text and its rectangle in
// panel pixels (`text<TAB>x<TAB>y<TAB>w<TAB>h`), for the text-layout test.

#include "ActivityPanelWidget.h"
#include "AppearanceSettings.h"
#include "ClockWidget.h"
#include "DatabaseManager.h"
#include "DeviceManager.h"
#include "DurationWidget.h"
#include "EventManager.h"
#include "Global.h"
#include "HttpResponseLog.h"
#include "HttpResponsePanelWidget.h"
#include "LogViewerDialog.h"
#include "OscTimeWidget.h"
#include "PerformancePanelWidget.h"
#include "ServerStatusPanelWidget.h"
#include "FrozenOutputs.h"
#include "StatusBarWidget.h"

#include "Events/StatusbarEvent.h"

#include "Events/DurationChangedEvent.h"
#include "Events/Rundown/ChannelActivityEvent.h"
#include "Events/Rundown/PlaybackProgressEvent.h"
#include "Models/ConfigurationModel.h"
#include "Models/DeviceModel.h"

#include <QtCore/QDate>
#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtSql/QSqlDatabase>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QApplication>
#include <QtWidgets/QGridLayout>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLCDNumber>
#include <QtWidgets/QLayout>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QTabBar>
#include <QtWidgets/QTabWidget>
#include <QtWidgets/QToolButton>

#include <cstdio>

namespace {

struct Line
{
    QString verb;
    QStringList fields;
};

QList<Line> readFixture(const QString& path)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        qFatal("cannot read %s", qPrintable(path));
    QList<Line> lines;
    for (const QString& raw : QString::fromUtf8(file.readAll()).split('\n'))
    {
        const QString text = raw.trimmed();
        if (text.isEmpty() || text.startsWith('#'))
            continue;
        QStringList parts = text.split('|');
        for (QString& part : parts)
            part = part.trimmed();
        Line line;
        line.verb = parts.takeFirst();
        line.fields = parts;
        lines.append(line);
    }
    return lines;
}

// Main.cpp's loadStyleSheets and loadFonts, for the configured theme.
void loadAppearance(QApplication& application)
{
    QMap<QString, QString> cfg = DatabaseManager::getInstance().getAllConfigurations();
    auto cfgVal = [&cfg](const QString& key) -> QString { return cfg.value(key, QString()); };
    const QString theme = cfgVal("Theme");

    QString stylesheet;
    // The client's CMake build leaves the Light style sheets out of its
    // resources (known issue 54): STYLESHEETS=<client>/src/Widgets/Stylesheets
    // reads all three themes from the source instead.
    const QString sheets = qEnvironmentVariable("STYLESHEETS");
    for (const char* part : {"Default", "Extended", "Linux"})
    {
        QFile file(sheets.isEmpty() ? QString(":/Appearances/Stylesheets/%1/%2.css").arg(theme, part)
                                    : QString("%1/%2/%3.css").arg(sheets, theme, part));
        if (file.open(QFile::ReadOnly))
            stylesheet += QTextStream(&file).readAll();
    }

    ColorCache::setPvwButton(cfgVal("PVWButtonColor"));
    ColorCache::setStepButton(cfgVal("STEPButtonColor"));
    ColorCache::setPreviewBorder(cfgVal("PreviewBorderColor"));
    ColorCache::setAutostepHighlight(cfgVal("AutostepHighlightColor"));
    ColorCache::setActiveIndicator(cfgVal("ActiveIndicatorColor"));
    ColorCache::setLibrarySectionLine(cfgVal("LibrarySectionLineColor"));
    ColorCache::setHeaderLineMaster(cfgVal("HeaderLineMaster"));
    ColorCache::setHeaderBlockMaster(cfgVal("HeaderBlockMaster"));
    ColorCache::setHeaderTextMaster(cfgVal("HeaderTextMaster"));
    ColorCache::setHeaderLineRundown(cfgVal("HeaderLineRundown"));
    ColorCache::setHeaderBlockRundown(cfgVal("HeaderBlockRundown"));
    ColorCache::setHeaderTextRundown(cfgVal("HeaderTextRundown"));
    ColorCache::setCustomizeHeaders(cfgVal("CustomizeWidgetHeaders") == "true");
    ColorCache::setClockColor1(cfgVal("ClockColor1"));
    ColorCache::setClockColor2(cfgVal("ClockColor2"));
    ColorCache::setClockShadow(cfgVal("ClockShadowColor"));
    const QString headerCSS = WidgetHeaderCSS::generate();
    if (!headerCSS.isEmpty())
        stylesheet += headerCSS;
    const QString fontSize = cfgVal("FontSize");
    if (!fontSize.isEmpty())
        stylesheet += QString("\nQWidget { font-size: %1px; }").arg(fontSize.toInt());
    application.setStyleSheet(stylesheet);

    for (const char* face : {"Bold", "BoldItalic", "ExtraBold", "ExtraBoldItalic", "Italic", "Light", "LightItalic",
                             "Regular", "Semibold", "SemiboldItalic"})
        QFontDatabase::addApplicationFont(QString(":/Appearances/Fonts/OpenSans-%1.ttf").arg(face));
    application.setFont(QFont("Open Sans"));

    // MainWindow's constructor: the Widgets library's own colour copies.
    AppearanceSettings::load();
}

void settle(int ms)
{
    QElapsedTimer clock;
    clock.start();
    while (clock.elapsed() < ms)
        QApplication::processEvents(QEventLoop::AllEvents, 20);
}

QString thresholdColor(double percent)
{
    if (percent >= 75.0)
        return "rgba(239, 83, 80, 230)";
    if (percent >= 50.0)
        return "rgba(255, 202, 40, 230)";
    return "rgba(102, 187, 106, 230)";
}

// The Performance panel reads the machine; the fixture's numbers go in its
// cells the way updateStats writes them.
void setPerformance(QWidget* panel, const QList<Line>& lines)
{
    QWidget* content = panel->findChild<QWidget*>("contentWidget");
    QGridLayout* grid = content ? qobject_cast<QGridLayout*>(content->layout()) : nullptr;
    if (!grid)
        qFatal("Performance panel has no grid");
    const QMap<QString, int> rows{{"client", 1}, {"server", 2}, {"system", 3}};
    for (const Line& line : lines)
    {
        if (line.verb != "stat")
            continue;
        const int row = rows.value(line.fields[0]);
        for (int column : {1, 2})
        {
            QLabel* label = qobject_cast<QLabel*>(grid->itemAtPosition(row, column)->widget());
            const QString value = line.fields[column];
            if (value == "--")
            {
                label->setText("--");
                label->setStyleSheet("");
            }
            else
            {
                label->setText(QString("%1%").arg(value.toDouble(), 0, 'f', 1));
                label->setStyleSheet(QString("color: %1;").arg(thresholdColor(value.toDouble())));
            }
        }
    }
}

void dumpTexts(QWidget* root, QTextStream& out)
{
    auto visibleIn = [root](QWidget* w) { return w->isVisibleTo(root) && w->width() > 0 && w->height() > 0; };
    auto put = [&out, root](const QString& text, QWidget* w, const QRect& local) {
        if (text.trimmed().isEmpty())
            return;
        const QRect r(w->mapTo(root, local.topLeft()), local.size());
        out << QString(text).replace('\n', "\\n") << '\t' << r.x() << '\t' << r.y() << '\t' << r.width() << '\t'
            << r.height() << '\n';
    };
    for (QWidget* w : root->findChildren<QWidget*>())
    {
        if (!visibleIn(w))
            continue;
        if (auto* label = qobject_cast<QLabel*>(w))
            put(label->text(), w, w->rect());
        else if (auto* button = qobject_cast<QAbstractButton*>(w))
            put(button->text(), w, w->rect());
        else if (auto* lcd = qobject_cast<QLCDNumber*>(w))
            put(QString("[lcd]"), w, w->rect());
        else if (auto* bar = qobject_cast<QTabBar*>(w))
        {
            for (int i = 0; i < bar->count(); ++i)
                put(bar->tabText(i), w, bar->tabRect(i));
        }
        else if (auto* edit = qobject_cast<QPlainTextEdit*>(w))
        {
            int i = 0;
            for (const QString& text : edit->toPlainText().split('\n'))
                put(QString("%1").arg(text), w, QRect(0, i++, 0, 0));
        }
    }
}

} // namespace

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        std::fprintf(stderr, "usage: visual_status <fixture> <out.png> [<out.txt>]\n");
        return 2;
    }
    QApplication application(argc, argv);
    application.setApplicationName("CasparCG Client");

    const QList<Line> lines = readFixture(QString::fromLocal8Bit(argv[1]));
    QString panelName;
    QSize size(300, 200);
    bool fitHeight = false;
    int fakePort = 0;
    for (const Line& line : lines)
    {
        if (line.verb == "panel")
            panelName = line.fields[0];
        else if (line.verb == "size")
        {
            // `size | <w> | hint`: as high as the panel asks (its size hint),
            // as the main window's column makes it.
            fitHeight = line.fields[1] == "hint";
            size = QSize(line.fields[0].toInt(), fitHeight ? 600 : line.fields[1].toInt());
        }
    }
    fakePort = qEnvironmentVariableIntValue("FAKE_SERVER_PORT");

    // A fresh database in memory, as `--dbmemory` makes.
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(":memory:");
    if (!database.open())
        qFatal("cannot open the database");
    DatabaseManager::getInstance().initialize();
    for (const DeviceModel& device : DatabaseManager::getInstance().getDevice())
        DatabaseManager::getInstance().deleteDevice(device.getId());
    // VISUAL_THEME (Flat, Curve or Light) is Settings > Appearance > Theme,
    // for the sweep over the three themes.
    if (!qEnvironmentVariable("VISUAL_THEME").isEmpty())
        DatabaseManager::getInstance().updateConfiguration(
            ConfigurationModel(0, "Theme", qEnvironmentVariable("VISUAL_THEME")));
    for (const Line& line : lines)
    {
        if (line.verb == "config")
            DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, line.fields[0], line.fields[1]));
        else if (line.verb == "server")
        {
            const bool live = line.fields[1] == "live";
            // A server that is not answering: a port nothing listens on.
            const int port = live ? fakePort : 1;
            DatabaseManager::getInstance().insertDevice(DeviceModel(
                0, line.fields[0], "127.0.0.1", port, "", "", "", "", "No", line.fields[2].toInt(), "", 0, 0));
        }
    }

    loadAppearance(application);
    EventManager::getInstance().initialize();

    QWidget* panel = nullptr;
    OscTimeWidget* osc = nullptr;
    if (panelName == "ServerStatus")
        panel = new ServerStatusPanelWidget();
    else if (panelName == "Activity")
        panel = new ActivityPanelWidget();
    else if (panelName == "Performance")
        panel = new PerformancePanelWidget();
    else if (panelName == "HttpLog")
        panel = new HttpResponsePanelWidget();
    else if (panelName == "Clock")
        panel = new ClockWidget();
    else if (panelName == "Duration")
        panel = new DurationWidget();
    else if (panelName == "OscTime")
        panel = osc = new OscTimeWidget();
    else if (panelName == "StatusBar")
        panel = new StatusBarWidget();
    else if (panelName == "LogViewer")
    {
        // Help > Show Log...: today's log, written from the fixture's `log`
        // lines first. The dialog is its own window: it is grabbed alone.
        QDir().mkpath(LogViewerDialog::logFolder());
        QFile log(QString("%1/Client_%2.log").arg(LogViewerDialog::logFolder(),
                                                  QDate::currentDate().toString("yyyy-MM-dd")));
        if (!log.open(QFile::WriteOnly | QFile::Truncate))
            qFatal("cannot write the log");
        for (const Line& line : lines)
            if (line.verb == "log")
                log.write((line.fields.join(" | ") + "\n").toUtf8());
        log.close();
        panel = new LogViewerDialog(nullptr);
    }
    else
        qFatal("unknown panel %s", qPrintable(panelName));

    // The main window lays panels out in a column of the window's colour.
    QWidget frame;
    frame.setObjectName("visualFrame");
    frame.setAttribute(Qt::WA_StyledBackground, true);
    frame.setFixedSize(size);
    panel->setParent(&frame);
    if (panelName == "OscTime" || panelName == "Duration" || panelName == "StatusBar")
        panel->setGeometry(0, 0, size.width(), size.height());
    else
    {
        // Fixed-height panels keep their height; the rest take the frame's.
        panel->move(0, 0);
        panel->setFixedWidth(size.width());
        if (panel->minimumHeight() != panel->maximumHeight())
            panel->setFixedHeight(size.height());
    }
    if (panelName == "LogViewer")
    {
        panel->setParent(nullptr, Qt::Dialog);
        panel->resize(size);
        panel->show();
    }
    else
        frame.show();

    if (panelName == "ServerStatus")
        DeviceManager::getInstance().initialize();
    settle(panelName == "ServerStatus" ? 2500 : 300);

    for (const Line& line : lines)
    {
        const QStringList& f = line.fields;
        if (panelName == "Activity" && line.verb == "progress")
            EventManager::getInstance().firePlaybackProgressEvent(PlaybackProgressEvent(
                f[0].toInt(), f[1].toInt(), f[2], f[3], f[4].toDouble(), f[5].toDouble(), f[6].toDouble(),
                f[7].toDouble(), f[8].toDouble(), f[9] == "true", f[10] == "true"));
        else if (panelName == "Activity" && line.verb == "activity")
            EventManager::getInstance().fireChannelActivityEvent(
                ChannelActivityEvent(f[0].toInt(), f[1].toInt(), f[2], f[3], f[4] == "true"));
        else if (line.verb == "http")
            HttpResponseLog::getInstance().logResponse(f[0], f[1], f[2].toInt(), f[3]);
        else if (line.verb == "playout")
            emit EventManager::getInstance().playoutAction(f[0], f[1], f[2], f[3].toInt(), f[4].toInt());
        else if (line.verb == "duration")
            EventManager::getInstance().fireDurationChangedEvent(DurationChangedEvent(f[0].toInt()));
        else if (osc && line.verb == "fps")
            osc->setFramesPerSecond(f[0].toDouble());
        else if (osc && line.verb == "inout")
            osc->setInOutTime(f[0].toDouble(), f[1].toDouble());
        else if (osc && line.verb == "time")
            osc->setTime(f[0].toDouble());
        else if (osc && line.verb == "oscprogress")
            osc->setProgress(f[0].toDouble());
        // Server Status: channel locks (as the lock buttons set them), timed
        // locks, locks on every server and frozen outputs.
        else if (line.verb == "lock")
            DeviceManager::getInstance().toggleChannelLock(f[0], f[1].toInt());
        else if (line.verb == "timedlock")
            DeviceManager::getInstance().setTimedChannelLock(f[0], f[1].toInt(), f[2].toInt());
        else if (line.verb == "globallock")
            DeviceManager::getInstance().toggleGlobalChannelLock(f[0].toInt());
        else if (line.verb == "frozen")
            FrozenOutputs::getInstance().report(new QObject(&frame), f[0], f[1].toInt(), true);
        // Status bar: `status | message | timeout | error`, then `expand`.
        else if (line.verb == "status")
            EventManager::getInstance().fireStatusbarEvent(
                StatusbarEvent(f[0], f.value(1, "3000").toInt(), f.value(2) == "true"));
        else if (line.verb == "expand")
        {
            if (QToolButton* button = panel->findChild<QToolButton*>())
                button->click();
        }
    }
    if (panelName == "Performance")
        setPerformance(panel, lines);
    // One second on: the Duration counter has counted down by a second (to
    // within a 50 ms tick), and progress bars have finished animating.
    // A frozen channel's lock button flashes every 500 ms: grabbed 750 ms on,
    // in its first (bright) half.
    // A timed lock's countdown ticks once a second: grabbed half way between
    // the first and second tick, it reads one second down.
    bool frozen = false;
    bool timed = false;
    for (const Line& line : lines)
    {
        frozen = frozen || line.verb == "frozen";
        timed = timed || line.verb == "timedlock";
    }
    settle(frozen ? 750 : timed ? 1500 : 1000);
    // The status bar's column gives it its size hint's height (fixed policy).
    if (panelName == "StatusBar")
    {
        QLayout* layout = panel->layout();
        panel->resize(size.width(), layout && layout->hasHeightForWidth()
                                        ? layout->totalHeightForWidth(size.width())
                                        : panel->sizeHint().height());
        settle(50);
    }

    // The height the main window's column would give the panel: a fixture's
    // `size` should match it, or the layout spreads the spare height.
    std::fprintf(stderr, "sizeHint %d %d\n", panel->sizeHint().width(), panel->sizeHint().height());
    if (fitHeight)
    {
        const int height = panel->sizeHint().height();
        frame.setFixedHeight(height);
        panel->setFixedHeight(height);
        settle(100);
        // run.sh gives the Rust window the same height.
        const QString out = qEnvironmentVariable("VISUAL_HEIGHT_OUT");
        QFile file(out);
        if (!out.isEmpty() && file.open(QFile::WriteOnly | QFile::Truncate))
            file.write(QByteArray::number(height));
    }

    // Progress bars animate to their value; the grab is after they settle.
    const QPixmap pixmap = panelName == "LogViewer" ? panel->grab() : frame.grab();
    if (!pixmap.save(QString::fromLocal8Bit(argv[2])))
        qFatal("cannot write %s", argv[2]);
    if (argc > 3)
    {
        QFile file(QString::fromLocal8Bit(argv[3]));
        if (!file.open(QFile::WriteOnly | QFile::Truncate))
            qFatal("cannot write %s", argv[3]);
        QTextStream out(&file);
        dumpTexts(panelName == "LogViewer" ? panel : &frame, out);
    }
    return 0;
}
