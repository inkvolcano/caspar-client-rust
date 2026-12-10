// The C++ half of tests/visual/dialogs: the original client's own dialogs,
// message boxes and input boxes, built from its libraries unchanged and
// started the way Shell/Main.cpp starts the client (Main.cpp is included
// with its main() renamed, so the database, stylesheets and fonts are set up
// by the original's own code). One PNG per dialog: QWidget::grab() of the
// dialog, which is its client area (the title bar is the window manager's).
//
//   HOME=<fixture home> visual_dialogs <out-dir> [name...]
//
// build.sh adds this to a checkout of the original and builds it. The theme
// is the fixture database's; the scale is QT_SCALE_FACTOR (capture.sh).

#define main casparcg_client_main
#include "Main.cpp"
#undef main

#include "../Widgets/AboutDialog.h"
#include "../Widgets/HelpDialog.h"
#include "../Widgets/WhatsNewDialog.h"
#include "../Widgets/UpdateDialog.h"
#include "../Widgets/LogViewerDialog.h"
#include "../Widgets/PresetDialog.h"
#include "../Widgets/PresenterOutputDialog.h"
#include "../Widgets/ImportDeviceDialog.h"
#include "../Widgets/Inspector/KeyValueDialog.h"
#include "../Widgets/Rundown/OpenRundownFromUrlDialog.h"
#include "../Widgets/ServerDownloadDialog.h"
#include "../Widgets/FindReplaceDialog.h"
#include "../Widgets/ReadinessDialog.h"

#include "qt_geometry.h"

#include <QtCore/QThread>
#include <QtWidgets/QInputDialog>
#include <QtWidgets/QMessageBox>

static QString outDir;
static QStringList only;

static void settle()
{
    for (int i = 0; i < 15; i++)
    {
        QCoreApplication::processEvents();
        QThread::msleep(20);
    }
}

static bool wanted(const QString& name)
{
    return only.isEmpty() || only.contains(name);
}

static void save(QWidget* widget, const QString& name)
{
    widget->show();
    settle();
    const QString path = QDir(outDir).filePath(name + ".png");
    geometryDump(widget, name);
    const QPixmap pixmap = widget->grab();
    pixmap.save(path);
    printf("%s %dx%d %s\n", qPrintable(path), pixmap.width(), pixmap.height(), qPrintable(widget->windowTitle()));
    fflush(stdout);
    widget->hide();
}

int main(int argc, char* argv[])
{
    Application application(argc, argv);
    application.setApplicationName("CasparCG Client");
    application.setApplicationVersion(QString("%1.%2.%3.%4").arg(MAJOR_VERSION).arg(MINOR_VERSION).arg(REVISION_VERSION).arg(BUILD_VERSION));
    outDir = argc > 1 ? QString::fromLocal8Bit(argv[1]) : QString("visual-dialogs");
    for (int i = 2; i < argc; i++)
        only << QString::fromLocal8Bit(argv[i]);
    QDir().mkpath(outDir);

    CommandLineArgs args;
    loadDatabase(&args);
    DatabaseManager::getInstance().initialize();
    if (qEnvironmentVariableIsSet("VISUAL_INIT_ONLY"))
        return 0;
    loadStyleSheets(application);
    // Qt's Linux platform theme puts icons on standard dialog buttons;
    // Windows does not. Without them the geometry tool compares every
    // button's x and width too (item 408 review); VISUAL_BUTTON_ICONS=1
    // keeps them.
    if (!qEnvironmentVariableIsSet("VISUAL_BUTTON_ICONS"))
        application.setStyleSheet(application.styleSheet() + "\nQDialogButtonBox { dialogbuttonbox-buttons-have-icons: 0; }\n");
    loadFonts(application);
    EventManager::getInstance().initialize();
    LibraryManager::getInstance().initialize();
    DeviceManager::getInstance().initialize();

    if (wanted("about")) { AboutDialog d; save(&d, "about"); }
    if (wanted("help")) { HelpDialog d; save(&d, "help"); }
    if (wanted("whats-new")) { WhatsNewDialog d; save(&d, "whats-new"); }
    if (wanted("update")) { UpdateDialog d; save(&d, "update"); }
    if (wanted("log-viewer")) { LogViewerDialog d; save(&d, "log-viewer"); }
    if (wanted("preset")) { PresetDialog d; save(&d, "preset"); }
    if (wanted("presenter-output")) { PresenterOutputDialog d; save(&d, "presenter-output"); }
    if (wanted("import-servers"))
    {
        ImportDeviceDialog d;
        d.setImportFile(qEnvironmentVariable("VISUAL_IMPORT_FILE"));
        save(&d, "import-servers");
    }
    if (wanted("key-value"))
    {
        KeyValueDialog d;
        d.setTitle("New HTTP GET Data");
        save(&d, "key-value");
    }
    if (wanted("open-from-repository")) { OpenRundownFromUrlDialog d; save(&d, "open-from-repository"); }
    if (wanted("server-download"))
    {
        const QList<DeviceModel> devices = DatabaseManager::getInstance().getDevice();
        ServerDownloadDialog d(devices.first().getName());
        save(&d, "server-download");
    }

    // Edit > Find and Replace and Rundown > Check Before Going Live, with
    // no rundown open.
    if (wanted("find-replace")) { FindReplaceDialog d(nullptr); save(&d, "find-replace"); }
    if (wanted("readiness")) { ReadinessDialog d(nullptr); save(&d, "readiness"); }

    // QInputDialog::getInt / getText / getItem, as the client calls them.
    if (wanted("input-auto-loop-delay"))
    {
        QInputDialog d;
        d.setWindowTitle("Auto-Loop Delay");
        d.setLabelText("Seconds between fires:");
        d.setInputMode(QInputDialog::IntInput);
        d.setIntRange(1, 3600);
        d.setIntStep(1);
        d.setIntValue(10);
        save(&d, "input-auto-loop-delay");
    }
    if (wanted("input-timed-lock"))
    {
        QInputDialog d;
        d.setWindowTitle("Timed Channel Lock");
        d.setLabelText("Lock Ch1 for how many minutes?");
        d.setInputMode(QInputDialog::IntInput);
        d.setIntRange(1, 120);
        d.setIntStep(1);
        d.setIntValue(5);
        save(&d, "input-timed-lock");
    }
    if (wanted("input-save-layout"))
    {
        QInputDialog d;
        d.setWindowTitle("Save Layout");
        d.setLabelText("Name this layout:");
        d.setInputMode(QInputDialog::TextInput);
        d.setTextValue("");
        save(&d, "input-save-layout");
    }
    if (wanted("input-as-run-day"))
    {
        QInputDialog d;
        d.setWindowTitle("Export As-Run Log");
        d.setLabelText("Day to export:");
        d.setComboBoxItems(QStringList() << "2026-12-10" << "2026-12-09");
        d.setComboBoxEditable(false);
        d.setTextValue("2026-12-10");
        save(&d, "input-as-run-day");
    }

    // QMessageBox::information / warning / question, as the client calls them.
    if (wanted("box-information"))
    {
        QMessageBox b(QMessageBox::Information, "Rundown Versions", "This rundown has not been saved yet, so it has no versions.", QMessageBox::Ok);
        save(&b, "box-information");
    }
    if (wanted("box-warning"))
    {
        QMessageBox b(QMessageBox::Warning, "Put Back", "That version could not be read.", QMessageBox::Ok);
        save(&b, "box-warning");
    }
    if (wanted("box-question"))
    {
        QMessageBox b(QMessageBox::Question, "Stop Download", "Stop the download? What has arrived so far is thrown away.", QMessageBox::Yes | QMessageBox::No);
        save(&b, "box-question");
    }
    if (wanted("box-question-three"))
    {
        QMessageBox b(QMessageBox::Question, "Server Config", "Save the changes to casparcg.config?", QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel);
        b.setDefaultButton(QMessageBox::Save);
        save(&b, "box-question-three");
    }

    // BugReport::show after a collection that worked.
    if (wanted("box-bug-report"))
    {
        QMessageBox box;
        box.setWindowTitle("Bug Report");
        box.setIcon(QMessageBox::Information);
        box.setText("Collected to\n/tmp/CasparCG Bug Report/bug-report.zip");
        box.setInformativeText("Send that file with a line on what you were doing when it happened.\n\n"
                               "Tokens, API keys and passwords were removed from the database copy.\n\n"
                               "zipped");
        box.addButton("Open Folder", QMessageBox::ActionRole);
        box.addButton(QMessageBox::Close);
        save(&box, "box-bug-report");
    }

    DeviceManager::getInstance().uninitialize();
    LibraryManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return 0;
}
