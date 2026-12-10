// Items 287-289: the C++ client's own search, Find and Replace and Library
// filter on the stress show (caspar_perf::stress, `stress_show --serve`),
// timed and listed so that `stress_show --probe` can be compared with it
// line by line (tools/perf/stress-probe-compare.py). Built into the client
// from its own Main.cpp by patch_client.py; does nothing unless
// CASPAR_PROBE_DIR is set.
//
//   CASPAR_PROBE_DIR   the --serve directory (its ten *.xml rundowns)
//   CASPAR_PROBE_OUT   the text file to write
//
// The window is driven through the same slots the widgets' signals reach:
// the search field's text, Find All / Replace All, the Library filter's
// Return. Each is timed from the call to the end of the paint that follows
// (processEvents), as the Rust probe times its frame.
#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QRadioButton>
#include <QtWidgets/QTabWidget>
#include <QtWidgets/QTreeWidget>

#include <functional>

#define private public
#define protected public
#include "../Widgets/MainWindow.h"
#include "../Widgets/FindReplaceDialog.h"
#include "../Widgets/Library/LibraryWidget.h"
#include "../Widgets/Rundown/RundownWidget.h"
#include "../Widgets/Rundown/RundownTreeWidget.h"
#include "../Widgets/Rundown/AbstractRundownWidget.h"
#undef private
#undef protected

#include "EventManager.h"
#include "Events/Rundown/OpenRundownEvent.h"
#include "Models/LibraryModel.h"

namespace {

QStringList files;
QFile* outFile = nullptr;
QTextStream* out = nullptr;

double settle(QElapsedTimer& timer)
{
    QApplication::processEvents();
    return timer.nsecsElapsed() / 1e6;
}

QString labelOf(RundownTreeWidget* tab, QTreeWidgetItem* item)
{
    auto* widget = dynamic_cast<AbstractRundownWidget*>(tab->treeWidget()->itemWidget(item, 0));
    return widget != nullptr && widget->getLibraryModel() != nullptr ? widget->getLibraryModel()->getLabel() : QString();
}

// The designer-made children are inherited privately: by object name.
QTabWidget* primary(RundownWidget* area)
{
    return area->findChild<QTabWidget*>("tabWidgetRundown");
}

QString nameOf(RundownWidget* area, RundownTreeWidget* tab)
{
    for (QTabWidget* pane : {primary(area), area->tabWidgetRundownSecondary})
        if (pane != nullptr && pane->indexOf(tab) >= 0)
            return pane->tabText(pane->indexOf(tab)).remove('*').trimmed();
    return QString();
}

int tabCount(RundownWidget* area)
{
    return primary(area)->count();
}

void search(RundownWidget* area, const QString& word)
{
    // Typed a character at a time, as the operator does.
    QList<double> keys;
    for (int i = 1; i <= word.size(); i++)
    {
        QElapsedTimer timer;
        timer.start();
        area->searchLineEdit->setText(word.left(i));
        keys.append(settle(timer));
    }
    std::sort(keys.begin(), keys.end());
    *out << "search " << word << ": " << area->searchResults.size() << " hits, key median "
         << QString::number(keys.at(keys.size() / 2), 'f', 1) << " ms, max "
         << QString::number(keys.last(), 'f', 1) << " ms\n";
    for (const auto& hit : area->searchResults)
        *out << "  " << nameOf(area, hit.tab) << "\t" << labelOf(hit.tab, hit.item) << "\n";
    area->searchLineEdit->clear();
    QApplication::processEvents();
}

void findReplace(RundownWidget* area, const QString& find, const QString& with, bool replace)
{
    FindReplaceDialog::open(area, area->window());
    QApplication::processEvents();
    FindReplaceDialog* dialog = nullptr;
    for (QWidget* w : QApplication::topLevelWidgets())
        if (auto* d = qobject_cast<FindReplaceDialog*>(w))
            dialog = d;
    if (dialog == nullptr)
        qFatal("probe: no Find and Replace window");
    dialog->editFind->setText(find);
    dialog->editReplace->setText(with);
    dialog->radioAll->setChecked(true);
    QElapsedTimer timer;
    timer.start();
    dialog->buttonFind->click();
    const double found = settle(timer);
    *out << "find " << find << ": " << dialog->summaryLabel->text() << " (Find All "
         << QString::number(found, 'f', 0) << " ms)\n";
    for (int i = 0; i < dialog->list->topLevelItemCount(); i++)
    {
        QTreeWidgetItem* row = dialog->list->topLevelItem(i);
        *out << "  " << row->text(0) << "\t" << row->text(1) << "\t" << row->text(2) << "\t" << row->text(3) << "\n";
    }
    if (replace)
    {
        timer.restart();
        dialog->buttonReplace->click();
        const double replaced = settle(timer);
        *out << "replace " << find << " -> " << with << ": " << dialog->summaryLabel->text() << " (Replace All "
             << QString::number(replaced, 'f', 0) << " ms)\n";
    }
    dialog->close();
    QApplication::processEvents();
}

void filter(LibraryWidget* library, const QString& text)
{
    library->findChild<QLineEdit*>("lineEditFilter")->setText(text);
    QElapsedTimer timer;
    timer.start();
    library->filterLibrary();
    const double took = settle(timer);
    *out << "filter " << text << ": " << library->findChild<QTreeWidget*>("treeWidgetVideo")->topLevelItemCount() << " clips ("
         << QString::number(took, 'f', 0) << " ms)\n";
}

// RundownWidget::autoSaveTick on the GUI thread: every tab serialised to
// compare its hash, then the changed ones written. Timed with nothing
// changed (the stall every tick costs) and with every tab changed.
void autoSave(RundownWidget* area)
{
    QElapsedTimer timer;
    timer.start();
    area->autoSaveTick();
    const double unchanged = timer.nsecsElapsed() / 1e6;
    QTabWidget* pane = primary(area);
    for (int i = 0; i < pane->count(); i++)
        if (auto* tab = dynamic_cast<RundownTreeWidget*>(pane->widget(i)))
            tab->hexHash = "changed";
    timer.restart();
    area->autoSaveTick();
    const double changed = timer.nsecsElapsed() / 1e6;
    *out << "autosave tick: " << QString::number(unchanged, 'f', 0) << " ms with nothing changed, "
         << QString::number(changed, 'f', 0) << " ms writing all " << pane->count() << " tabs\n";
}

void run(MainWindow* window)
{
    auto* area = window->findChild<RundownWidget*>();
    auto* library = window->findChild<LibraryWidget*>();
    if (area == nullptr || library == nullptr)
        qFatal("probe: no rundown area or library");
    *out << "tabs " << tabCount(area) << "\n";
    for (const QString& word : {QString("opener 3.00"), QString("Café"), QString("über"), QString("ロッ"),
                                QString("final v2 7"), QString("0042")})
        search(area, word);
    findReplace(area, "lower third", "", false);
    findReplace(area, "OPENER", "OPENR", true);
    findReplace(area, "OPENR", "OPENER", true);
    filter(library, "OPENER");
    filter(library, "");
    autoSave(area);
    out->flush();
    outFile->close();
    QApplication::exit(0);
}

}

void probeSchedule(MainWindow* window)
{
    const QString dir = qEnvironmentVariable("CASPAR_PROBE_DIR");
    if (dir.isEmpty())
        return;
    outFile = new QFile(qEnvironmentVariable("CASPAR_PROBE_OUT"));
    if (!outFile->open(QIODevice::WriteOnly | QIODevice::Truncate))
        qFatal("probe: cannot write the output");
    out = new QTextStream(outFile);
    for (const QString& name : QDir(dir).entryList({"*.xml"}, QDir::Files, QDir::Name))
        files.append(QDir(dir).filePath(name));
    // Opened one at a time, a second apart: the first takes the empty tab's
    // place once the empty tab is gone.
    QTimer::singleShot(3000, window, [window]() {
        auto* area = window->findChild<RundownWidget*>();
        auto step = std::make_shared<std::function<void(int)>>();
        *step = [window, area, step](int i) {
            if (i == 1 && tabCount(area) > 1)
                area->deleteTabFromPane(primary(area), 0);
            if (i == files.size())
            {
                // The Library fills on its own thread of events; give it time.
                QTimer::singleShot(8000, window, [window]() { run(window); });
                return;
            }
            EventManager::getInstance().fireOpenRundownEvent(OpenRundownEvent(files.at(i)));
            QTimer::singleShot(1000, window, [step, i]() { (*step)(i + 1); });
        };
        (*step)(0);
    });
}
