// Tables oracle (work item 398): the original's tables, driven with the mouse
// and the keyboard as a person drives them, and what each step does recorded.
//
// The tables are the real widgets, built from the client's own sources:
//   servers   SettingsDialog::treeWidgetDevice (Settings > Servers)
//   osc       SettingsDialog::treeWidgetOscOutput (Settings > OSC)
//   template  InspectorTemplateWidget::treeWidgetTemplateData (Inspector)
// (The GPI tab is a grid of combo and spin boxes, not a table.)
//
//   tables_oracle <cases.txt> > tables.golden
//
// HOME must be an empty folder and QT_QPA_PLATFORM=offscreen. Built by
// oracle/tables/build.sh. crates/caspar-common/tests/qt_table.rs replays the
// same cases against caspar_common::qt_table and compares.
//
// After every step one line: the current cell, the selected rows, where the
// keyboard focus is, and what happened (signals, dialogs that opened and were
// closed, keys the table did not take, the clipboard, template data written,
// header changes).

#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QSet>
#include <QtCore/QTimer>
#include <QtGui/QClipboard>
#include <QtGui/QKeySequence>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlQuery>
#include <QtTest/QTest>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QApplication>
#include <QtWidgets/QDialog>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QTreeWidget>

#include <cstdio>

#define private public
#define protected public
#include "SettingsDialog.h"
#include "Inspector/InspectorTemplateWidget.h"
#undef private
#undef protected

#include "Commands/TemplateCommand.h"
#include "DatabaseManager.h"
#include "EventManager.h"
#include "Events/Rundown/RundownItemSelectedEvent.h"
#include "GpiManager.h"
#include "Models/DeviceModel.h"
#include "Models/KeyValueModel.h"
#include "Models/LibraryModel.h"
#include "Models/OscOutputModel.h"

static QStringList happened;

static void settle()
{
    for (int i = 0; i < 4; i++)
    {
        QApplication::processEvents();
        QTest::qWait(1);
    }
}

// Keys that reach the widget above the table: the table did not take them.
class KeyWatch : public QObject
{
public:
    QWidget* table = nullptr;
    QEvent* last = nullptr;
    int lastKey = 0;
    QSet<QEvent*> seen;

protected:
    bool eventFilter(QObject* target, QEvent* event) override
    {
        if (event->type() == QEvent::KeyPress && target != table)
        {
            // Once per key: every widget above the table sees it go by.
            if (last == event && lastKey == static_cast<QKeyEvent*>(event)->key() && seen.contains(event))
                return false;
            last = event;
            lastKey = static_cast<QKeyEvent*>(event)->key();
            seen.insert(event);
            QKeyEvent* key = static_cast<QKeyEvent*>(event);
            const int k = key->key();
            if (k == Qt::Key_Control || k == Qt::Key_Shift || k == Qt::Key_Alt || k == Qt::Key_Meta)
                return false;
            const QString name = QKeySequence(key->keyCombination()).toString();
            happened << "passed " + (name.isEmpty() ? key->text() : name);
        }
        return false;
    }
};

static QString cellText(QTreeWidget* tree, int row, int column)
{
    QTreeWidgetItem* item = tree->topLevelItem(row);
    return item == nullptr ? QString() : item->text(column);
}

static QString state(QTreeWidget* tree)
{
    const QModelIndex current = tree->currentIndex();
    QStringList selected;
    for (const QModelIndex& index : tree->selectionModel()->selectedRows())
        selected << QString::number(index.row());
    selected.sort();
    QString focus = "elsewhere";
    QWidget* f = QApplication::focusWidget();
    if (f == tree || f == tree->viewport())
        focus = "table";
    else if (f != nullptr && tree->isAncestorOf(f))
        focus = "editor";
    return QString("cur=%1,%2 sel=[%3] top=%4 left=%5 focus=%6")
        .arg(current.row())
        .arg(current.column())
        .arg(selected.join(","))
        .arg(tree->verticalScrollBar()->value())
        .arg(tree->horizontalScrollBar()->value())
        .arg(focus);
}

static QString widths(QTreeWidget* tree)
{
    QStringList w;
    for (int i = 0; i < tree->header()->count(); i++)
        w << (tree->header()->isSectionHidden(i) ? QString("-") : QString::number(tree->header()->sectionSize(i)));
    return "[" + w.join(",") + "]";
}

static QString order(QTreeWidget* tree)
{
    QStringList o;
    for (int v = 0; v < tree->header()->count(); v++)
        o << QString::number(tree->header()->logicalIndex(v));
    return "[" + o.join(",") + "]";
}

static QString rows(QTreeWidget* tree)
{
    QStringList r;
    for (int i = 0; i < tree->topLevelItemCount(); i++)
    {
        QTreeWidgetItem* item = tree->topLevelItem(i);
        if (tree->columnCount() == 3)
            r << item->text(0) + "=" + item->text(1);
        else
            r << item->text(2);
    }
    return "[" + r.join(",") + "]";
}

static QPoint cellCentre(QTreeWidget* tree, int row, int column)
{
    QTreeWidgetItem* item = tree->topLevelItem(row);
    return tree->visualItemRect(item).isValid()
               ? QPoint(tree->header()->sectionViewportPosition(column) + tree->header()->sectionSize(column) / 2,
                        tree->visualItemRect(item).center().y())
               : QPoint();
}

static bool parseKey(const QString& text, Qt::Key* key, Qt::KeyboardModifiers* mods)
{
    const QKeySequence sequence = QKeySequence::fromString(text);
    if (sequence.isEmpty())
        return false;
    const QKeyCombination combination = sequence[0];
    *key = combination.key();
    *mods = combination.keyboardModifiers();
    return true;
}

// One step. Returns false for a step it does not know.
static bool step(QTreeWidget* tree, QWidget* other, const QString& line)
{
    const QStringList p = line.split(' ', Qt::SkipEmptyParts);
    const QString verb = p.value(0);
    QHeaderView* header = tree->header();
    if (verb == "click" || verb == "dclick" || verb == "rclick" || verb == "ctrl-click" || verb == "shift-click")
    {
        QPoint at;
        if (p.value(1) == "empty")
            at = QPoint(tree->viewport()->width() / 2, tree->viewport()->height() - 3);
        else
            at = cellCentre(tree, p.value(1).toInt(), p.value(2).toInt());
        Qt::KeyboardModifiers mods = Qt::NoModifier;
        if (verb == "ctrl-click") mods = Qt::ControlModifier;
        if (verb == "shift-click") mods = Qt::ShiftModifier;
        if (verb == "dclick")
        {
            // A person's double click: press, release, then the double click.
            QTest::mouseClick(tree->viewport(), Qt::LeftButton, mods, at);
            QTest::mouseDClick(tree->viewport(), Qt::LeftButton, mods, at);
        }
        else if (verb == "rclick")
            QTest::mouseClick(tree->viewport(), Qt::RightButton, mods, at);
        else
            QTest::mouseClick(tree->viewport(), Qt::LeftButton, mods, at);
        // Far apart in time, so the next click is not a double click.
        QTest::qWait(QApplication::doubleClickInterval() + 50);
        return true;
    }
    if (verb == "key")
    {
        Qt::Key key;
        Qt::KeyboardModifiers mods;
        if (!parseKey(p.value(1), &key, &mods))
            return false;
        QWidget* target = QApplication::focusWidget() != nullptr ? QApplication::focusWidget() : tree;
        QTest::keyClick(target, key, mods);
        return true;
    }
    if (verb == "type")
    {
        QWidget* target = QApplication::focusWidget() != nullptr ? QApplication::focusWidget() : tree;
        QTest::keyClicks(target, p.value(1));
        return true;
    }
    if (verb == "wait")
    {
        QTest::qWait(p.value(1).toInt());
        return true;
    }
    if (verb == "focus")
    {
        tree->setFocus(Qt::OtherFocusReason);
        return true;
    }
    if (verb == "focus-out")
    {
        other->setFocus(Qt::OtherFocusReason);
        return true;
    }
    if (verb == "header-click")
    {
        const int c = p.value(1).toInt();
        QTest::mouseClick(header->viewport(), Qt::LeftButton, Qt::NoModifier,
                          QPoint(header->sectionViewportPosition(c) + header->sectionSize(c) / 2, header->height() / 2));
        QTest::qWait(QApplication::doubleClickInterval() + 50);
        return true;
    }
    if (verb == "header-resize" || verb == "header-move")
    {
        const int c = p.value(1).toInt();
        const int dx = p.value(2).toInt();
        const int y = header->height() / 2;
        const int x = verb == "header-resize" ? header->sectionViewportPosition(c) + header->sectionSize(c) - 1
                                              : header->sectionViewportPosition(c) + header->sectionSize(c) / 2;
        QWidget* v = header->viewport();
        QTest::mousePress(v, Qt::LeftButton, Qt::NoModifier, QPoint(x, y));
        // QTest::mouseMove does not carry the held button; send the moves.
        const int steps = 8;
        for (int i = 1; i <= steps; i++)
        {
            const QPoint at(x + dx * i / steps, y);
            QMouseEvent move(QEvent::MouseMove, at, v->mapToGlobal(at), Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
            QApplication::sendEvent(v, &move);
            // A person's drag lets the event loop run between moves, so the
            // header's delayed re-layout (the stretched last section) runs too.
            settle();
        }
        QTest::mouseRelease(v, Qt::LeftButton, Qt::NoModifier, QPoint(x + dx, y));
        QTest::qWait(QApplication::doubleClickInterval() + 50);
        return true;
    }
    if (verb == "viewport-width")
    {
        // The table's own width so the viewport is the given width.
        const int extra = tree->width() - tree->viewport()->width();
        tree->setFixedWidth(p.value(1).toInt() + extra);
        tree->resize(p.value(1).toInt() + extra, tree->height());
        settle();
        happened << QString("viewport %1").arg(tree->viewport()->width());
        return true;
    }
    return false;
}

struct Case
{
    QString name, table;
    int rows = 0;
    QStringList steps;
};

static QList<Case> readCases(const QString& path)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", qPrintable(path));
    QList<Case> cases;
    for (const QString& raw : QString::fromUtf8(file.readAll()).split('\n'))
    {
        const QString line = raw.trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("== "))
        {
            Case c;
            c.name = line.mid(3);
            cases << c;
        }
        else if (line.startsWith("table "))
            cases.last().table = line.mid(6);
        else if (line.startsWith("rows "))
            cases.last().rows = line.mid(5).toInt();
        else
            cases.last().steps << line;
    }
    return cases;
}

static const char* NAMES[] = { "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India",
                               "Juliett", "Kilo", "Lima", "Mike", "November", "Oscar", "Papa", "Quebec", "Romeo",
                               "Sierra", "Tango", "Uniform", "Victor", "Whiskey", "Xray", "Yankee", "Zulu",
                               "Amber", "Basil", "Cedar", "Daisy", "Ember", "Fern", "Garnet", "Hazel", "Iris",
                               "Jade", "Kale", "Lilac", "Maple", "Nutmeg" };

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        fprintf(stderr, "usage: %s cases.txt\n", argv[0]);
        return 2;
    }
    QApplication app(argc, argv);
    const QString folder = QDir::homePath() + "/.CasparCG/Client";
    QDir().mkpath(folder);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(folder + "/Database.s3db");
    database.open();
    DatabaseManager::getInstance().initialize();
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    // Every dialog a step opens is read and closed with Esc (Cancel).
    QTimer closer;
    QObject::connect(&closer, &QTimer::timeout, [&]() {
        QWidget* modal = QApplication::activeModalWidget();
        if (modal == nullptr || modal->property("oracleHost").toBool())
            return;
        QString text = "dialog \"" + modal->windowTitle() + "\"";
        if (QMessageBox* box = qobject_cast<QMessageBox*>(modal))
            text += " " + box->text();
        happened << text;
        if (QDialog* d = qobject_cast<QDialog*>(modal))
            d->reject();
        else
            modal->close();
    });
    closer.start(15);

    printf("# The original's tables driven by mouse and keys. Generated by\n"
           "# oracle/tables/build.sh from oracle/tables/cases.txt; do not edit.\n"
           "# Qt %s, keyboardInputInterval %d ms, doubleClickInterval %d ms\n",
           qVersion(), QApplication::keyboardInputInterval(), QApplication::doubleClickInterval());

    int unknown = 0;
    for (const Case& c : readCases(argv[1]))
    {
        happened.clear();
        QSqlQuery("DELETE FROM Device").exec();
        QSqlQuery("DELETE FROM OscOutput").exec();
        for (int i = 0; i < c.rows && c.table != "template"; i++)
        {
            if (c.table == "servers")
                DatabaseManager::getInstance().insertDevice(DeviceModel(0, NAMES[i], QString("10.0.0.%1").arg(i + 1), 5250, "",
                                                                        i == 1 ? "secret" : "", QString("Desk %1").arg(i + 1),
                                                                        "2.4.0", "No", 0, "", 0, 0));
            else
                DatabaseManager::getInstance().insertOscOutput(OscOutputModel(0, NAMES[i], QString("10.0.1.%1").arg(i + 1),
                                                                              6250 + i, QString("Out %1").arg(i + 1)));
        }

        QWidget* host = nullptr;
        QTreeWidget* tree = nullptr;
        QWidget* other = nullptr;
        QScopedPointer<TemplateCommand> command;
        QScopedPointer<LibraryModel> library;
        if (c.table == "template")
        {
            QWidget* window = new QWidget();
            window->resize(420, 900);
            InspectorTemplateWidget* widget = new InspectorTemplateWidget(window);
            widget->setGeometry(0, 0, 420, 700);
            other = new QLineEdit(window);
            other->setGeometry(0, 820, 100, 22);
            command.reset(new TemplateCommand());
            QList<KeyValueModel> models;
            for (int i = 0; i < c.rows; i++)
                models << KeyValueModel(QString("f%1").arg(i), QString::fromLatin1(NAMES[i]).toLower());
            command->setTemplateDataModels(models);
            library.reset(new LibraryModel(0, "Lower third", "LOWER-THIRD", "", "TEMPLATE", 0, ""));
            QObject::connect(command.data(), &TemplateCommand::templateDataChanged, [](const QList<KeyValueModel>& m) {
                QStringList r;
                for (const KeyValueModel& kv : m)
                    r << kv.getKey() + "=" + kv.getValue();
                happened << "write [" + r.join(",") + "]";
            });
            window->show();
            settle();
            EventManager::getInstance().fireRundownItemSelectedEvent(RundownItemSelectedEvent(command.data(), library.data()));
            settle();
            tree = widget->findChild<QTreeWidget*>("treeWidgetTemplateData");
            host = window;
        }
        else
        {
            SettingsDialog* dialog = new SettingsDialog(nullptr);
            dialog->setProperty("oracleHost", true);
            dialog->resize(900, 760);
            dialog->show();
            settle();
            dialog->showSection(c.table == "servers" ? "Servers" : "OSC");
            settle();
            tree = dialog->findChild<QTreeWidget*>(c.table == "servers" ? "treeWidgetDevice" : "treeWidgetOscOutput");
            if (c.table == "osc")
            {
                // The OSC outputs table is on the Output tab of the OSC section.
                for (QTabWidget* tabs : dialog->findChildren<QTabWidget*>())
                    for (int t = 0; t < tabs->count(); t++)
                        if (tabs->widget(t)->isAncestorOf(tree))
                            tabs->setCurrentIndex(t);
                settle();
            }
            for (QLineEdit* edit : dialog->findChildren<QLineEdit*>())
                if (edit->isVisible())
                {
                    other = edit;
                    break;
                }
            if (other == nullptr)
                other = dialog->findChild<QPushButton*>("pushButtonOk");
            QObject::connect(dialog, &QDialog::accepted, []() { happened << "settings accepted"; });
            QObject::connect(dialog, &QDialog::rejected, []() { happened << "settings rejected"; });
            host = dialog;
        }

        KeyWatch watch;
        watch.table = tree;
        for (QWidget* w = tree->parentWidget(); w != nullptr; w = w->parentWidget())
            w->installEventFilter(&watch);
        QObject::connect(tree, &QAbstractItemView::activated, [](const QModelIndex& i) {
            happened << QString("activated %1,%2").arg(i.row()).arg(i.column());
        });
        QObject::connect(tree, &QAbstractItemView::doubleClicked, [](const QModelIndex& i) {
            happened << QString("doubleClicked %1,%2").arg(i.row()).arg(i.column());
        });
        QObject::connect(tree->header(), &QHeaderView::sectionClicked, [](int s) {
            happened << QString("sectionClicked %1").arg(s);
        });
        QApplication::clipboard()->setText("clip#board");
        QString clip = QApplication::clipboard()->text();

        printf("\n== %s\n", qPrintable(c.name));
        printf("table %s rows=%s viewport=%dx%d rowh=%d header=%d widths=%s minsection=%d stretch=%s movable=%s clickable=%s "
               "hscroll=%s selection=%d behavior=%d editTriggers=%d tabKeys=%s alternating=%s\n",
               qPrintable(c.table), qPrintable(rows(tree)), tree->viewport()->width(), tree->viewport()->height(),
               tree->topLevelItemCount() > 0 ? tree->visualItemRect(tree->topLevelItem(0)).height() : 0,
               tree->header()->height(), qPrintable(widths(tree)), tree->header()->minimumSectionSize(),
               tree->header()->stretchLastSection() ? "yes" : "no",
               tree->header()->sectionsMovable() ? "yes" : "no", tree->header()->sectionsClickable() ? "yes" : "no",
               tree->horizontalScrollMode() == QAbstractItemView::ScrollPerPixel ? "pixel" : "item",
               int(tree->selectionMode()), int(tree->selectionBehavior()), int(tree->editTriggers()),
               tree->tabKeyNavigation() ? "yes" : "no", tree->alternatingRowColors() ? "yes" : "no");
        printf("start %s\n", qPrintable(state(tree)));

        QString w = widths(tree), o = order(tree), r = rows(tree);
        for (const QString& s : c.steps)
        {
            happened.clear();
            watch.seen.clear();
            if (!step(tree, other, s))
            {
                printf("%s -> unknown step\n", qPrintable(s));
                unknown++;
                continue;
            }
            settle();
            QStringList extra = happened;
            if (QApplication::clipboard()->text() != clip)
            {
                clip = QApplication::clipboard()->text();
                extra << "clipboard \"" + clip + "\"";
            }
            if (widths(tree) != w)
                extra << "widths " + (w = widths(tree));
            if (order(tree) != o)
                extra << "order " + (o = order(tree));
            if (rows(tree) != r)
                extra << "rows " + (r = rows(tree));
            printf("%s -> %s%s\n", qPrintable(s), qPrintable(state(tree)),
                   extra.isEmpty() ? "" : qPrintable(" | " + extra.join(" | ")));
            fflush(stdout);
        }
        if (QDialog* d = qobject_cast<QDialog*>(host))
            d->blockSignals(true);
        delete host;
        settle();
    }
    return unknown == 0 ? 0 : 1;
}
