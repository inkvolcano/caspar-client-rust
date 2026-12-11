// Runs one command in one state inside the original client and writes down
// what it did (item 387). Built by build.sh: this file is compiled and linked
// with every object and library of the client's own `shell` target except
// Main.cpp, which is included below with its main() renamed, so the client
// starts exactly as it does for an operator: database, managers, the window,
// the rundown given with --rundown.
//
//   CELL_STATE=one CELL_COMMAND="Rundown>Lock Rundown" CELL_OUT=out.txt \
//   CELL_AMCP=server.log command_states_harness --sqlitepath db --rundown x.xml
//
// CELL_STATE: none (nothing selected), one (row 2), many (rows 2-4),
// onair (row 1 played with F2), locked (Rundown > Lock Rundown, row 2),
// noservers (same as one; the driver gives the client a database with no
// server). CELL_COMMAND is a menu path ("File>Save As...") or keys
// ("keys:Ctrl+1", "keys:Esc Esc").
//
// CELL_OUT gets one "key<TAB>value" line per finding; compare.py turns the
// file into the transcript block the Rust test writes too.
#define main original_shell_main
#include "Main.cpp"
#undef main

#include "Rundown/RundownTreeWidget.h"
#include "Rundown/RundownTreeBaseWidget.h"

#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtCore/QPointer>
#include <QtSql/QSqlQuery>
#include <QtSql/QSqlRecord>
#include <QtTest/QTest>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QDialog>
#include <QtWidgets/QFileDialog>
#include <QtWidgets/QMenu>
#include <QtWidgets/QMenuBar>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QTabWidget>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QTreeWidgetItemIterator>
#include <QtWidgets/QGraphicsOpacityEffect>

namespace
{
    QStringList out;
    QStringList statusMessages;
    QStringList modalSeen;
    bool recording = false;
    bool written = false;

    void line(const QString& key, const QString& value) { out << key + "\t" + value; }

    void writeOut()
    {
        if (written)
            return;
        written = true;
        QFile file(qEnvironmentVariable("CELL_OUT"));
        file.open(QFile::WriteOnly | QFile::Truncate);
        QTextStream stream(&file);
        stream.setEncoding(QStringConverter::Utf8);
        for (const QString& l : out)
            stream << QString(l).replace('\n', "\\n") << "\n";
        stream.flush();
        file.close();
    }

    void settle(int ms)
    {
        QElapsedTimer t;
        t.start();
        while (t.elapsed() < ms)
            QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
    }

    QMainWindow* mainWindow()
    {
        for (QWidget* w : QApplication::topLevelWidgets())
            if (QString(w->metaObject()->className()) == "MainWindow" && w->isVisible())
                return qobject_cast<QMainWindow*>(w);
        return nullptr;
    }

    // Every rundown tab, pane by pane: (pane, index, tab text, widget).
    struct Tab
    {
        QTabWidget* pane;
        int index;
        QString name;
        RundownTreeWidget* rundown;
    };

    QList<Tab> tabs(QMainWindow* window)
    {
        QList<Tab> list;
        for (const char* name : {"tabWidgetRundown", "tabWidgetRundownSecondary"})
        {
            QTabWidget* pane = window->findChild<QTabWidget*>(name);
            if (pane == nullptr || (QString(name) != "tabWidgetRundown" && !pane->isVisible()))
                continue;
            for (int i = 0; i < pane->count(); i++)
            {
                RundownTreeWidget* rundown = qobject_cast<RundownTreeWidget*>(pane->widget(i));
                if (rundown == nullptr)
                    rundown = pane->widget(i)->findChild<RundownTreeWidget*>();
                list << Tab{pane, i, pane->tabText(i), rundown};
            }
        }
        return list;
    }

    RundownTreeWidget* currentRundown(QMainWindow* window)
    {
        QTabWidget* pane = window->findChild<QTabWidget*>("tabWidgetRundown");
        QWidget* w = pane->currentWidget();
        RundownTreeWidget* r = qobject_cast<RundownTreeWidget*>(w);
        return r ? r : w->findChild<RundownTreeWidget*>();
    }

    QTreeWidget* tree(QMainWindow* window) { return currentRundown(window)->findChild<QTreeWidget*>("treeWidgetRundown"); }

    void clickRow(QMainWindow* window, int row, Qt::KeyboardModifiers modifiers = Qt::NoModifier)
    {
        QTreeWidget* t = tree(window);
        QRect rect = t->visualItemRect(t->topLevelItem(row));
        QTest::mouseClick(t->viewport(), Qt::LeftButton, modifiers, rect.center());
        settle(200);
    }

    QString focusText()
    {
        QWidget* f = QApplication::focusWidget();
        if (f == nullptr)
            return "-";
        QString panel = "-";
        for (QWidget* p = f; p != nullptr; p = p->parentWidget())
        {
            if (p->objectName().startsWith("widget") && p->objectName() != "widgetRundown")
            {
                panel = p->objectName();
                break;
            }
            if (p->objectName() == "widgetRundown")
            {
                panel = "widgetRundown";
                break;
            }
        }
        QWidget* top = f->window();
        return QString("%1|%2|%3|%4")
            .arg(QString(top->metaObject()->className()) == "MainWindow" ? "main" : top->windowTitle(), panel,
                 f->metaObject()->className(), f->objectName());
    }

    QStringList dbDump()
    {
        QStringList rows;
        QSqlQuery tables("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name");
        QStringList names;
        while (tables.next())
            names << tables.value(0).toString();
        for (const QString& table : names)
        {
            QSqlQuery q(QString("SELECT * FROM %1 ORDER BY 1").arg(table));
            while (q.next())
            {
                QStringList values;
                for (int c = 0; c < q.record().count(); c++)
                    values << q.record().fieldName(c) + "=" + q.value(c).toString();
                rows << table + ": " + values.join(" ");
            }
        }
        return rows;
    }

    QStringList windowsShown()
    {
        QStringList list;
        for (QWidget* w : QApplication::topLevelWidgets())
        {
            if (!w->isVisible() || QString(w->metaObject()->className()) == "MainWindow")
                continue;
            if (qobject_cast<QMenu*>(w) != nullptr || QString(w->metaObject()->className()).startsWith("QTipLabel"))
                continue;
            list << QString("%1 (%2)").arg(w->windowTitle(), w->metaObject()->className());
        }
        list.sort();
        return list;
    }

    int amcpLines()
    {
        QFile file(qEnvironmentVariable("CELL_AMCP"));
        if (!file.open(QFile::ReadOnly))
            return 0;
        return file.readAll().count('\n');
    }

    QStringList amcpSince(int mark)
    {
        QFile file(qEnvironmentVariable("CELL_AMCP"));
        file.open(QFile::ReadOnly);
        QStringList lines = QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
        return lines.mid(mark);
    }

    void snapshot(const QString& when, QMainWindow* window)
    {
        const QList<Tab> list = tabs(window);
        QTabWidget* primary = window->findChild<QTabWidget*>("tabWidgetRundown");
        for (const Tab& tab : list)
        {
            const bool current = tab.pane == primary && tab.index == primary->currentIndex();
            line(when + ".tab", QString("%1%2").arg(tab.name, current ? " *" : ""));
            if (tab.rundown != nullptr)
            {
                line(when + ".xml", QString::fromUtf8(tab.rundown->serialiseRundown()));
                QTreeWidget* t = tab.rundown->findChild<QTreeWidget*>("treeWidgetRundown");
                QStringList selected;
                for (QTreeWidgetItem* item : t->selectedItems())
                {
                    QTreeWidgetItem* parent = item->parent();
                    selected << (parent ? QString("%1.%2").arg(t->indexOfTopLevelItem(parent)).arg(parent->indexOfChild(item))
                                        : QString::number(t->indexOfTopLevelItem(item)));
                }
                line(when + ".selected", selected.join(","));
                // Rows marked as used (the item's QGraphicsOpacityEffect at
                // 0.25) and the row height (36, or 21 in Compact View).
                QStringList used;
                int height = 0;
                QTreeWidgetItemIterator it(t);
                int top = -1, child = 0;
                for (; *it; ++it)
                {
                    QTreeWidgetItem* item = *it;
                    QString index;
                    if (item->parent() == nullptr)
                    {
                        top++;
                        child = 0;
                        index = QString::number(top);
                        if (height == 0)
                            height = t->visualItemRect(item).height();
                    }
                    else
                        index = QString("%1.%2").arg(top).arg(child++);
                    QWidget* widget = t->itemWidget(item, 0);
                    if (widget == nullptr)
                        continue;
                    for (QWidget* w : widget->findChildren<QWidget*>())
                    {
                        QGraphicsOpacityEffect* e = qobject_cast<QGraphicsOpacityEffect*>(w->graphicsEffect());
                        if (e != nullptr && e->opacity() < 0.5)
                        {
                            used << index;
                            break;
                        }
                    }
                }
                line(when + ".used", used.join(","));
                line(when + ".compact", height > 0 && height < Rundown::DEFAULT_ITEM_HEIGHT ? "yes" : "no");
            }
        }
        for (const QString& row : dbDump())
            line(when + ".db", row);
        for (const QString& w : windowsShown())
            line(when + ".window", w);
        line(when + ".focus", focusText());
        line(when + ".title", window->windowTitle());
        line(when + ".fullscreen", window->isFullScreen() ? "yes" : "no");
    }

    QAction* findAction(QMenu* menu, const QStringList& path)
    {
        for (QAction* action : menu->actions())
        {
            if (action->isSeparator())
                continue;
            const QString want = path.first();
            if (want.endsWith('*') ? !action->text().startsWith(want.chopped(1)) : action->text() != want)
                continue;
            if (path.size() == 1)
                return action;
            if (action->menu() != nullptr)
            {
                // What the pointer resting on the submenu does (File > Open
                // Recent Rundown fills itself on hovered) and its opening
                // (aboutToShow), as the operator's hand would.
                action->hover();
                emit action->menu()->aboutToShow();
                return findAction(action->menu(), path.mid(1));
            }
        }
        return nullptr;
    }

    QAction* menuAction(QMainWindow* window, const QStringList& path)
    {
        for (QAction* top : window->menuBar()->actions())
            if (top->text() == path.first() && top->menu() != nullptr)
            {
                // The menu opening: the Other menu reads the sheet cache's
                // state then (aboutToShow), the Edit menu commits the
                // Inspector's edit.
                emit top->menu()->aboutToShow();
                return findAction(top->menu(), path.mid(1));
            }
        return nullptr;
    }

    // Records and dismisses a modal window that the command opened (message
    // boxes, file dialogs, Settings...): Esc as the operator would.
    void watchModals()
    {
        QTimer* timer = new QTimer(qApp);
        QObject::connect(timer, &QTimer::timeout, [timer]() {
            QWidget* modal = QApplication::activeModalWidget();
            static QPointer<QWidget> handled;
            if (modal == nullptr || !modal->isVisible() || !recording || modal == handled)
                return;
            handled = modal;
            QString text;
            if (QMessageBox* box = qobject_cast<QMessageBox*>(modal))
                text = " | " + box->text();
            if (modalSeen.size() > 6)
                return;
            modalSeen << QString("%1 (%2)%3").arg(modal->windowTitle(), modal->metaObject()->className(), text);
            line("modal.focus", focusText());
            // Esc, as the operator closes it; whatever does not close on
            // Esc is rejected.
            QTest::keyClick(QApplication::focusWidget() && QApplication::focusWidget()->window() == modal
                                ? QApplication::focusWidget() : modal,
                            Qt::Key_Escape);
            QTimer::singleShot(200, modal, [modal]() {
                if (!modal->isVisible())
                    return;
                if (QDialog* dialog = qobject_cast<QDialog*>(modal))
                    dialog->reject();
                else
                    modal->close();
            });
        });
        timer->start(300);
    }

    void pressKeys(QMainWindow* window, const QString& keys)
    {
        for (const QString& k : keys.split(' ', Qt::SkipEmptyParts))
        {
            QKeySequence sequence(k);
            QKeyCombination combination = sequence[0];
            QWidget* target = QApplication::focusWidget() ? QApplication::focusWidget() : window;
            QTest::keyClick(target, combination.key(), combination.keyboardModifiers());
            settle(150);
        }
    }

    void run()
    {
        QMainWindow* window = mainWindow();
        const QString state = qEnvironmentVariable("CELL_STATE");
        const QString command = qEnvironmentVariable("CELL_COMMAND");
        if (state == "init")
        {
            // The driver's first start: the database is written, nothing else.
            line("init", "yes");
            writeOut();
            std::_Exit(0);
        }
        window->activateWindow();
        settle(300);

        QObject::connect(&EventManager::getInstance(), &EventManager::statusbar, [](const StatusbarEvent& event) {
            if (recording)
                statusMessages << event.getMessage();
        });
        QObject::connect(qApp, &QCoreApplication::aboutToQuit, []() {
            line("quit", "yes");
            writeOut();
        });

        // The state.
        if (state == "none")
        {
            QTreeWidget* t = tree(window);
            QTreeWidgetItem* last = t->topLevelItem(t->topLevelItemCount() - 1);
            QRect rect = t->visualItemRect(last);
            QTest::mouseClick(t->viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(rect.center().x(), rect.bottom() + 40));
            settle(200);
        }
        else if (state == "one" || state == "noservers")
            clickRow(window, 1);
        else if (state == "many")
        {
            clickRow(window, 1);
            clickRow(window, 3, Qt::ShiftModifier);
        }
        else if (state == "onair")
        {
            clickRow(window, 0);
            pressKeys(window, "F2");
            settle(800);
        }
        else if (state == "locked")
        {
            menuAction(window, {"Rundown", "Lock Rundown"})->trigger();
            settle(300);
            clickRow(window, 1);
        }
        settle(500);

        QAction* action = nullptr;
        if (!command.startsWith("keys:"))
        {
            action = menuAction(window, command.split('>'));
            if (action == nullptr)
            {
                line("error", "no such menu entry");
                writeOut();
                std::_Exit(0);
            }
            line("enabled", action->isEnabled() ? "yes" : "no");
            if (action->isCheckable())
                line("checked.before", action->isChecked() ? "yes" : "no");
        }
        snapshot("before", window);
        statusMessages.clear();
        const int mark = amcpLines();
        recording = true;
        watchModals();
        if (action != nullptr)
            action->trigger();
        else
            pressKeys(window, command.mid(5));
        settle(1500);
        recording = false;
        if (action != nullptr && action->isCheckable())
            line("checked.after", action->isChecked() ? "yes" : "no");
        for (const QString& m : modalSeen)
            line("modal", m);
        for (const QString& m : statusMessages)
            line("status", m);
        for (const QString& l : amcpSince(mark))
            line("amcp", l);
        snapshot("after", window);
        writeOut();
        std::_Exit(0);
    }

    void startHarness()
    {
        QTimer* poll = new QTimer(qApp);
        QObject::connect(poll, &QTimer::timeout, [poll]() {
            static QElapsedTimer since;
            if (mainWindow() == nullptr)
                return;
            if (!since.isValid())
                since.start();
            // The library's first listing and the server connection.
            if (since.elapsed() < 3000)
                return;
            poll->stop();
            run();
        });
        poll->start(100);
    }
}

Q_COREAPP_STARTUP_FUNCTION(startHarness)

int main(int argc, char* argv[])
{
    return original_shell_main(argc, argv);
}
