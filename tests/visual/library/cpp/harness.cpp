// Renders the original client's Library and Action panels from the fixture
// database, one PNG per state, for tests/visual/library/run.sh (item 183).
//
// Built by build-cpp.sh: it compiles this file and links it with every object
// and library of the client's own `shell` target except Main.cpp, which is
// included below with its main() renamed, so the stylesheet and font loading
// are the client's own code, not a copy.
//
//   FIXTURE=fixture.sql visual_harness <db> <theme> <out-dir> <width> <height> <shot>...
//
// Each shot is <name>:<state>, state one of: tools audio images templates
// videos data presets (open that tool box page), filter (Videos with "clip"
// in the filter, applied), filter-none (Videos, "zzz" matching nothing), device (Videos with only Backup in the device
// filter), selected (Videos with its 2nd row selected), action-empty,
// action-tiles (the Action panel, empty / with the original's commented-out
// sample of thirteen "123456789" tiles).
#define main original_shell_main
#include "Main.cpp"
#undef main

#include "Library/LibraryWidget.h"
#include "Action/ActionWidget.h"
#include "AppearanceSettings.h"

#include <QtSql/QSqlQuery>
#include <QtSql/QSqlError>
#include <QtWidgets/QToolBox>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QComboBox>

static void settle(int ms = 150)
{
    QElapsedTimer t;
    t.start();
    while (t.elapsed() < ms)
        QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
}

static int pageIndex(const QString& state)
{
    static const QStringList pages = {"tools", "audio", "images", "templates", "videos", "data", "presets"};
    return pages.indexOf(state);
}

int main(int argc, char* argv[])
{
    if (argc < 7)
    {
        fprintf(stderr, "usage: %s <db> <theme> <out-dir> <width> <height> <shot>...\n", argv[0]);
        return 2;
    }
    const QString dbPath = argv[1];
    const QString theme = argv[2];
    const QString outDir = argv[3];
    const int width = atoi(argv[4]);
    const int height = atoi(argv[5]);

    QApplication::setAttribute(Qt::AA_ShareOpenGLContexts);
    QApplication application(argc, argv);

    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(dbPath);
    if (!database.open())
        qFatal("cannot open %s", qPrintable(dbPath));
    DatabaseManager::getInstance().initialize();
    {
        QSqlQuery sql;
        sql.prepare("UPDATE Configuration SET Value = :v WHERE Name = 'Theme'");
        sql.bindValue(":v", theme);
        sql.exec();
    }
    // The fixture (FIXTURE=path), statement by statement.
    const QString fixturePath = qEnvironmentVariable("FIXTURE");
    if (!fixturePath.isEmpty())
    {
        QFile file(fixturePath);
        if (!file.open(QFile::ReadOnly))
            qFatal("cannot read %s", qPrintable(fixturePath));
        QString text;
        for (const QString& line : QString::fromUtf8(file.readAll()).split('\n'))
            if (!line.trimmed().startsWith("--"))
                text += line + '\n';
        for (const QString& statement : text.split(";\n"))
        {
            if (statement.trimmed().isEmpty())
                continue;
            QSqlQuery sql;
            if (!sql.exec(statement))
                qFatal("fixture: %s", qPrintable(sql.lastError().text()));
        }
    }

    loadStyleSheets(application);
    // The client's CMake build embeds the Curve and Flat stylesheets only
    // (Widgets/CMakeLists.txt), so Light comes up unstyled. With
    // STYLESHEETS=<client>/src/Widgets/Stylesheets the harness applies the
    // theme's files from the source tree instead, as loadStyleSheets would,
    // so the Light renders show what the stylesheets ask for.
    const QString sheets = qEnvironmentVariable("STYLESHEETS");
    if (!QFile::exists(QString(":/Appearances/Stylesheets/%1/Default.css").arg(theme)) && !sheets.isEmpty())
    {
        QString stylesheet;
        for (const char* part : {"Default", "Extended", "Linux"})
        {
            QFile file(QString("%1/%2/%3.css").arg(sheets, theme, part));
            if (file.open(QFile::ReadOnly))
                stylesheet += QString::fromUtf8(file.readAll());
        }
        stylesheet += QString("\nQWidget { font-size: %1px; }")
            .arg(DatabaseManager::getInstance().getConfigurationByName("FontSize").getValue().toInt());
        application.setStyleSheet(stylesheet);
    }
    if (qEnvironmentVariableIsSet("HARNESS_DEBUG"))
        fprintf(stderr, "theme %s, stylesheet %lld chars\n", qPrintable(theme),
                (long long)application.styleSheet().size());
    loadFonts(application);
    EventManager::getInstance().initialize();
    AppearanceSettings::load();

    LibraryWidget library;
    library.setObjectName("widgetLibrary");
    library.resize(width, height);
    DeviceManager::getInstance().initialize();
    library.show();
    settle(400);

    ActionWidget action;
    action.setObjectName("widgetAction");
    action.resize(width, height);

    QToolBox* toolBox = library.findChild<QToolBox*>("toolBoxLibrary");
    QLineEdit* filter = library.findChild<QLineEdit*>("lineEditFilter");
    QComboBox* devices = library.findChild<QComboBox*>("comboBoxDeviceFilter");
    QListWidget* deviceList = qobject_cast<QListWidget*>(devices->view());

    for (int i = 6; i < argc; i++)
    {
        const QString shot = argv[i];
        const QString name = shot.section(':', 0, 0);
        const QString state = shot.section(':', 1);

        QWidget* target = &library;
        if (state.startsWith("action"))
        {
            QListWidget* list = action.findChild<QListWidget*>("listWidgetAction");
            list->clear();
            if (state == "action-tiles")
                for (int n = 0; n < 13; n++)
                    list->addItem("123456789");
            library.hide();
            action.show();
            target = &action;
        }
        else
        {
            action.hide();
            library.show();
            // Back to the start state: no filter, "All" devices, nothing selected.
            if (!filter->text().isEmpty())
            {
                filter->setText("");
                emit filter->returnPressed();
            }
            if (deviceList->item(0)->checkState() != Qt::Checked)
                emit deviceList->itemPressed(deviceList->item(0));
            settle();

            int page = pageIndex(state);
            if (page < 0)
                page = pageIndex("videos");
            toolBox->setCurrentIndex(page);

            if (state == "filter" || state == "filter-none")
            {
                filter->setText(state == "filter" ? "clip" : "zzz");
                emit filter->returnPressed();
            }
            else if (state == "device")
            {
                for (int d = 1; d < deviceList->count(); d++)
                    if (deviceList->item(d)->text() == "Backup")
                        emit deviceList->itemPressed(deviceList->item(d));
            }
            settle();
            if (state == "selected")
            {
                QTreeWidget* tree = library.findChild<QTreeWidget*>("treeWidgetVideo");
                tree->setCurrentItem(tree->topLevelItem(1));
            }
        }
        settle(250);
        const QString path = QString("%1/%2.png").arg(outDir, name);
        if (!target->grab().save(path))
            qFatal("cannot write %s", qPrintable(path));
        printf("%s\n", qPrintable(path));
    }

    DeviceManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return 0;
}
