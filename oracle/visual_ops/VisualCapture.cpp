// Item 187: grabs one of the show-operation panels or dialogs of the real C++
// client, built from its own Main.cpp (see build.sh), after a fixture has been
// written into its database. One panel per run:
//
//   CASPAR_VISUAL_SQL     SQL run on the client's database after initialize()
//   CASPAR_VISUAL_TARGET  shotbox | trigger-banks | simple-mode | sheets |
//                         find-replace | readiness | rundown-versions | as-run
//   CASPAR_VISUAL_PLAY    Shotbox rows (space separated) whose Play is pressed
//                         before the grab (item 391's playing state)
//   CASPAR_VISUAL_SIZE    WxH of the grab (panels; dialogs keep their own size)
//   CASPAR_VISUAL_FIND    the text typed into Find and Replace before Find
//   CASPAR_VISUAL_OUT     the PNG to write
#include "../Widgets/MainWindow.h"
#include "../Widgets/ShotboxPanelWidget.h"
#include "../Widgets/TriggerBanksPanelWidget.h"
#include "../Widgets/SimpleModeWidget.h"
#include "../Widgets/SheetsPanelWidget.h"
#include "../Widgets/FindReplaceDialog.h"
#include "../Widgets/ReadinessDialog.h"
#include "../Widgets/RundownVersionsDialog.h"
#include "../Widgets/Rundown/RundownWidget.h"
#include "../Widgets/Rundown/RundownTreeWidget.h"

#include <QtCore/QFile>
#include <QtCore/QMetaObject>
#include <QtCore/QTimer>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QPushButton>

#include <cstdio>
#include <cstdlib>

void visualApplyFixture()
{
    const QString path = qEnvironmentVariable("CASPAR_VISUAL_SQL");
    if (path.isEmpty())
        return;
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        qFatal("visual: cannot read %s", qPrintable(path));
    // One statement per line ending in ';' (lines may continue).
    QString statement;
    for (const QString& line : QString::fromUtf8(file.readAll()).split('\n'))
    {
        if (line.trimmed().startsWith("--") || line.trimmed().isEmpty())
            continue;
        statement += line + "\n";
        if (!line.trimmed().endsWith(';'))
            continue;
        QSqlQuery query;
        if (!query.exec(statement))
            qFatal("visual: %s: %s", qPrintable(statement), qPrintable(query.lastError().text()));
        statement.clear();
    }
}

static void grabAndQuit(QWidget* widget)
{
    QTimer::singleShot(800, widget, [widget]() {
        const QString out = qEnvironmentVariable("CASPAR_VISUAL_OUT");
        if (!widget->grab().save(out))
            qFatal("visual: cannot write %s", qPrintable(out));
        std::fprintf(stderr, "visual: wrote %s (%dx%d)\n", qPrintable(out), widget->width(), widget->height());
        QApplication::exit(0);
    });
}

static QPushButton* buttonNamed(QWidget* parent, const QString& text)
{
    for (QPushButton* button : parent->findChildren<QPushButton*>())
        if (button->text() == text)
            return button;
    return nullptr;
}

static void capture(MainWindow* window)
{
    const QString target = qEnvironmentVariable("CASPAR_VISUAL_TARGET");
    std::fprintf(stderr, "visual: stylesheet %lld chars, Flat/Default.css %s\n",
                 static_cast<long long>(qApp->styleSheet().length()),
                 QFile::exists(":/Appearances/Stylesheets/Flat/Default.css") ? "found" : "missing");
    const QStringList size = qEnvironmentVariable("CASPAR_VISUAL_SIZE", "320x400").split('x');
    const int w = size.value(0).toInt(), h = size.value(1).toInt();
    RundownWidget* rundown = window->findChild<RundownWidget*>();

    QWidget* widget = nullptr;
    bool panel = true;
    if (target == "window")
    {
        // The whole window as it opens, to check a panel in place.
        grabAndQuit(window);
        return;
    }
    if (target == "as-run")
    {
        // File > Export As-Run Log: a message box with no logs, the day
        // picker with some. Both are modal, so the grab is set up first and
        // takes whichever modal window is up by then.
        QTimer::singleShot(1500, window, []() {
            QWidget* modal = QApplication::activeModalWidget();
            if (modal == nullptr)
                qFatal("visual: no As-Run window came up");
            const QString out = qEnvironmentVariable("CASPAR_VISUAL_OUT");
            if (!modal->grab().save(out))
                qFatal("visual: cannot write %s", qPrintable(out));
            std::fprintf(stderr, "visual: wrote %s (%dx%d)\n", qPrintable(out), modal->width(), modal->height());
            std::_Exit(0);
        });
        QMetaObject::invokeMethod(window, "exportAsRunLog", Qt::QueuedConnection);
        return;
    }
    if (target == "shotbox")
    {
        ShotboxPanelWidget* shotbox = window->findChild<ShotboxPanelWidget*>();
        // The playing state: press Play on the listed rows (the row turns
        // green whether or not the server is there).
        int row = 0;
        QList<QPushButton*> plays;
        for (QPushButton* button : shotbox->findChildren<QPushButton*>())
            if (button->toolTip() == "Play")
                plays.append(button);
        for (const QString& index : qEnvironmentVariable("CASPAR_VISUAL_PLAY").split(' ', Qt::SkipEmptyParts))
        {
            row = index.toInt();
            if (row >= 0 && row < plays.count())
                plays[row]->click();
        }
        widget = shotbox;
    }
    else if (target == "trigger-banks")
        widget = window->findChild<TriggerBanksPanelWidget*>()->tabWidget();
    else if (target == "simple-mode")
    {
        SimpleModeWidget* simple = window->findChild<SimpleModeWidget*>();
        simple->refresh();
        widget = simple;
    }
    else if (target == "sheets")
        widget = window->findChild<SheetsPanelWidget*>();
    else
    {
        panel = false;
        if (target == "find-replace")
        {
            FindReplaceDialog* dialog = new FindReplaceDialog(rundown, window);
            widget = dialog;
            dialog->show();
            const QList<QLineEdit*> edits = dialog->findChildren<QLineEdit*>();
            if (!edits.isEmpty())
                edits.first()->setText(qEnvironmentVariable("CASPAR_VISUAL_FIND"));
            if (QPushButton* find = buttonNamed(dialog, "Find All"))
                find->click();
        }
        else if (target == "readiness")
            widget = new ReadinessDialog(rundown->activeTreeWidget()->treeWidget(), window);
        else if (target == "rundown-versions")
            widget = new RundownVersionsDialog(rundown->activeTreeWidget(), window);
    }
    if (widget == nullptr)
        qFatal("visual: no widget for target '%s'", qPrintable(target));

    if (panel)
    {
        widget->setParent(nullptr);
        if (widget->minimumHeight() == widget->maximumHeight())
            widget->setFixedWidth(w); // the Shotbox keeps its fixed height
        else
            widget->setFixedSize(w, h);
    }
    widget->show();
    widget->raise();
    grabAndQuit(widget);
}

void visualSchedule(MainWindow* window)
{
    if (qEnvironmentVariable("CASPAR_VISUAL_TARGET").isEmpty())
        return;
    // Let the rundown from -r open and the panels settle first.
    QTimer::singleShot(2500, window, [window]() { capture(window); });
}
