// The C++ half of tests/visual/settings: the original client's own Settings
// dialog, DeviceDialog, OscOutputDialog, ServerConfigDialog and PresetDialog, built from
// its libraries unchanged and started the way Shell/Main.cpp starts the
// client (its loadDatabase, loadStyleSheets and loadFonts are this file's
// too: Main.cpp is included with its main() renamed). One PNG per view.
//
//   HOME=<fixture home> visual_settings <out-dir>
//
// build.sh adds this to a checkout of the original and builds it.

#define main casparcg_client_main
#include "Main.cpp"
#undef main

#include "../Widgets/SettingsDialog.h"
#include "../Widgets/DeviceDialog.h"
#include "../Widgets/OscOutputDialog.h"
#include "../Widgets/ServerConfigDialog.h"
#include "../Widgets/PresetDialog.h"

#include "qt_geometry.h"

#include <QtCore/QThread>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QStackedWidget>
#include <QtWidgets/QTabWidget>

static QString outDir;

static QString slug(QString text)
{
    return text.toLower().replace(' ', '-');
}

static void settle()
{
    for (int i = 0; i < 15; i++)
    {
        QCoreApplication::processEvents();
        QThread::msleep(20);
    }
}

static void save(QWidget* widget, const QString& name)
{
    settle();
    const QString path = QDir(outDir).filePath(name + ".png");
    geometryDump(widget, name);
    const QPixmap pixmap = widget->grab();
    pixmap.save(path);
    printf("%s %dx%d\n", qPrintable(path), pixmap.width(), pixmap.height());
    fflush(stdout);
}

int main(int argc, char* argv[])
{
    Application application(argc, argv);
    application.setApplicationName("CasparCG Client");
    application.setApplicationVersion(QString("%1.%2.%3.%4").arg(MAJOR_VERSION).arg(MINOR_VERSION).arg(REVISION_VERSION).arg(BUILD_VERSION));
    outDir = argc > 1 ? QString::fromLocal8Bit(argv[1]) : QString("visual-settings");
    QDir().mkpath(outDir);

    // Main.cpp's order, without the splash screen and the main window.
    CommandLineArgs args;
    loadDatabase(&args);
    DatabaseManager::getInstance().initialize();
    if (qEnvironmentVariableIsSet("VISUAL_INIT_ONLY"))
        return 0; // capture.sh makes the fixture database this way first.
    loadStyleSheets(application);
    // Qt's Linux platform theme puts icons on standard dialog buttons;
    // Windows does not. Without them the geometry tool compares every
    // button's x and width too (item 408 review); VISUAL_BUTTON_ICONS=1
    // keeps them.
    if (!qEnvironmentVariableIsSet("VISUAL_BUTTON_ICONS"))
        application.setStyleSheet(application.styleSheet() + "\nQDialogButtonBox { dialogbuttonbox-buttons-have-icons: 0; }\n");
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    LibraryManager::getInstance().initialize();
    DeviceManager::getInstance().initialize();
    OscDeviceManager::getInstance().initialize();

    {
        SettingsDialog dialog;
        dialog.show();
        settle();
        QListWidget* sections = dialog.findChild<QListWidget*>("listSettingsSections");
        QStackedWidget* stack = nullptr;
        for (QStackedWidget* candidate : dialog.findChildren<QStackedWidget*>())
        {
            if (candidate->count() == sections->count() && !candidate->isAncestorOf(sections))
                stack = candidate;
        }
        for (int row = 0; row < sections->count(); row++)
        {
            sections->setCurrentRow(row);
            const QString section = sections->item(row)->text();
            QTabWidget* parts = qobject_cast<QTabWidget*>(stack->currentWidget());
            if (parts == nullptr)
            {
                save(&dialog, "settings-" + slug(section));
                continue;
            }
            for (int tab = 0; tab < parts->count(); tab++)
            {
                parts->setCurrentIndex(tab);
                save(&dialog, "settings-" + slug(section) + "-" + slug(parts->tabText(tab)));
            }
        }
    }

    const QList<DeviceModel> devices = DatabaseManager::getInstance().getDevice();
    const QList<OscOutputModel> outputs = DatabaseManager::getInstance().getOscOutput();
    {
        DeviceDialog dialog;
        dialog.show();
        save(&dialog, "device-new");
    }
    {
        DeviceDialog dialog;
        dialog.setDeviceModel(devices.first());
        dialog.show();
        save(&dialog, "device-edit");
    }
    {
        OscOutputDialog dialog;
        dialog.show();
        save(&dialog, "osc-output-new");
    }
    {
        OscOutputDialog dialog;
        dialog.setDeviceModel(outputs.first());
        dialog.show();
        save(&dialog, "osc-output-edit");
    }
    {
        ServerConfigDialog dialog(devices.first().getName());
        dialog.show();
        save(&dialog, "server-config");
    }
    {
        PresetDialog dialog;
        dialog.show();
        save(&dialog, "preset");
    }

    OscDeviceManager::getInstance().uninitialize();
    DeviceManager::getInstance().uninitialize();
    LibraryManager::getInstance().uninitialize();
    GpiManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return 0;
}
