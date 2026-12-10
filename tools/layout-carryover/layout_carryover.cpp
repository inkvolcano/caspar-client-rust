// The C++ half of tools/layout-carryover: the original client's own main
// window, built from its libraries unchanged and started the way
// Shell/Main.cpp starts it (Main.cpp is included with main() renamed), on a
// database the Rust client wrote. It can first arrange the panels through
// the window as an operator would, then writes where every panel is.
//
//   layout_carryover <database> <out.txt> [action...]
//
// Actions, in order, each through the window's own widgets:
//   collapse:<id>  the panel's "Collapse"/"Expand" menu action
//   drag:<id>:<dy> the PanelResizeHandle under the panel, dragged dy pixels
//   simple         View > Simple Mode
//   preset:<name>  Settings > Layout > Saved Layouts: pick, Apply, OK
//
// Output (same as the Rust half, crates/caspar-ui/examples/layout_dump.rs):
//   column <index> <names>
//   panel <id> <column> <x> <y> <width> <height>
// with x, y relative to the column splitter, and "<rundown>" or
// "<simple-mode>" for the main column.

#include <QtWidgets/QtWidgets>

// Read the window's members the way the oracle reads DatabaseManager's.
#define private public
#define protected public
#include "../Widgets/MainWindow.h"
#include "../Widgets/PanelResizeHandle.h"
#include "../Widgets/LayoutPresetBar.h"
#undef private
#undef protected

#define main casparcg_client_main
#include "Main.cpp"
#undef main

#include "../Widgets/SettingsDialog.h"
#include "PanelRegistry.h"

#include <QtCore/QThread>
#include <QtTest/QTest>

static void settle()
{
    for (int i = 0; i < 20; i++)
    {
        QCoreApplication::processEvents();
        QThread::msleep(20);
    }
}

static QAction* actionWithText(QWidget* root, const QStringList& texts)
{
    for (QAction* action : root->findChildren<QAction*>())
    {
        if (texts.contains(action->text()))
            return action;
    }
    return nullptr;
}

static bool act(MainWindow& window, const QString& action)
{
    const QStringList parts = action.split(':');
    if (parts[0] == "collapse")
    {
        QWidget* panel = window.widgetById(parts.value(1));
        // A tab-widget panel is reached through its tab widget; its menu
        // belongs to the panel widget around it.
        QWidget* owner = panel;
        while (owner != nullptr && actionWithText(owner, {"Collapse", "Expand"}) == nullptr)
            owner = owner->parentWidget();
        QAction* toggle = owner == nullptr ? nullptr : actionWithText(owner, {"Collapse", "Expand"});
        if (toggle == nullptr)
            return false;
        toggle->trigger();
    }
    else if (parts[0] == "drag")
    {
        QWidget* panel = window.widgetById(parts.value(1));
        PanelResizeHandle* handle = nullptr;
        for (PanelResizeHandle* candidate : window.findChildren<PanelResizeHandle*>())
        {
            if (candidate->targetPanel == panel || (panel != nullptr && candidate->targetPanel->isAncestorOf(panel)))
                handle = candidate;
        }
        if (handle == nullptr)
            return false;
        const int dy = parts.value(2).toInt();
        const QPoint at = handle->rect().center();
        QTest::mousePress(handle, Qt::LeftButton, Qt::NoModifier, at);
        for (int step = 1; step <= 8; step++)
        {
            const QPoint to = at + QPoint(0, dy * step / 8);
            QMouseEvent move(QEvent::MouseMove, QPointF(to), handle->mapToGlobal(QPointF(to)),
                             Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
            QApplication::sendEvent(handle, &move);
            settle();
        }
        QTest::mouseRelease(handle, Qt::LeftButton, Qt::NoModifier, at + QPoint(0, dy));
    }
    else if (parts[0] == "simple")
    {
        QAction* simple = actionWithText(&window, {"Simple Mode"});
        if (simple == nullptr)
            return false;
        simple->trigger();
    }
    else if (parts[0] == "preset")
    {
        SettingsDialog dialog(&window);
        dialog.show();
        settle();
        LayoutPresetBar* bar = nullptr;
        for (LayoutPresetBar* candidate : dialog.findChildren<LayoutPresetBar*>())
        {
            if (candidate->scope == "panel")
                bar = candidate;
        }
        if (bar == nullptr)
            return false;
        const int index = bar->presetCombo->findText(parts.value(1));
        if (index < 0)
            return false;
        bar->presetCombo->setCurrentIndex(index);
        settle();
        bar->applyButton->click();
        settle();
        dialog.accept();
    }
    else
    {
        return false;
    }
    settle();
    return true;
}

static void dump(MainWindow& window, const QString& path)
{
    QFile file(path);
    file.open(QIODevice::WriteOnly | QIODevice::Truncate);
    QTextStream out(&file);
    QSplitter* columns = window.findChild<QSplitter*>("splitterVertical");
    for (int i = 0; i < columns->count(); i++)
    {
        QWidget* column = columns->widget(i);
        QStringList names;
        if (column == window.mainWindowContainer)
            names << "mainwindow";
        for (auto it = window.panelContainers.constBegin(); it != window.panelContainers.constEnd(); ++it)
        {
            if (it.value() == column)
                names << it.key();
        }
        names.sort();
        out << "column " << i << " " << names.join(",") << "\n";
    }

    auto place = [&](const QString& id, QWidget* widget) {
        if (widget == nullptr || !widget->isVisibleTo(&window) || widget->height() <= 0)
            return;
        int column = -1;
        for (int i = 0; i < columns->count(); i++)
        {
            if (columns->widget(i) == widget || columns->widget(i)->isAncestorOf(widget))
                column = i;
        }
        if (column < 0)
            return;
        const QPoint at = widget->mapTo(columns, QPoint(0, 0));
        out << "panel " << id << " " << column << " " << at.x() << " " << at.y() << " "
            << widget->width() << " " << widget->height() << "\n";
    };
    for (const QString& id : PanelRegistry::ids())
        place(id, window.widgetById(id));
    if (window.mainWindowContainer != nullptr)
    {
        const bool simple = DatabaseManager::getInstance().getConfigurationByName("SimpleMode").getValue() == "true";
        place(simple ? "<simple-mode>" : "<rundown>", window.mainWindowContainer);
    }
    out.flush();
}

int main(int argc, char* argv[])
{
    Application application(argc, argv);
    application.setApplicationName("CasparCG Client");
    if (argc < 3)
    {
        fprintf(stderr, "usage: layout_carryover <database> <out.txt> [action...]\n");
        return 2;
    }

    // Main.cpp's order, without the splash screen.
    CommandLineArgs args;
    args.sqlitepath = QString::fromLocal8Bit(argv[1]);
    loadDatabase(&args);
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "HideWhatsNew", "true"));
    loadStyleSheets(application);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    int failed = 0;
    {
        MainWindow window;
        loadConfiguration(window, &args);
        // MainWindow.ui's size; both clients start there.
        window.resize(1460, 950);
        window.show();
        settle();
        for (int i = 3; i < argc; i++)
        {
            const QString action = QString::fromLocal8Bit(argv[i]);
            if (!act(window, action))
            {
                fprintf(stderr, "could not do %s\n", argv[i]);
                failed++;
            }
        }
        settle();
        dump(window, QString::fromLocal8Bit(argv[2]));
        window.close();
        settle();
    }

    GpiManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return failed == 0 ? 0 : 1;
}
