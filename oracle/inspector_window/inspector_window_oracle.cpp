// The Inspector in the original's window: for every case in cases.txt, a
// rundown holding one item of the case's type is opened in a real
// RundownTreeWidget, its row is selected, the field is edited in the real
// InspectorWidget with QTest (mouse and keys, so InspectorUndo sees the press
// as it does in the window), and the rundown is saved with File > Save. Then
// Edit > Undo, and saved again.
//
//   inspector_window_oracle <cases.txt> <defaults.xml>
//
// Prints, per case, the saved item and what undo gave back. Built by build.sh
// against the client's own libraries (widgets, core, ...), nothing stubbed.

#include "DatabaseManager.h"
#include "EventManager.h"
#include "DeviceManager.h"
#include "GpiManager.h"
#include "Models/LibraryModel.h"
#include "Models/DeviceModel.h"

#include "Inspector/InspectorWidget.h"
#include "InspectorUndo.h"
#include "Rundown/RundownTreeBaseWidget.h"
#include "Rundown/RundownTreeWidget.h"

#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QRegularExpression>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtTest/QTest>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QAbstractItemView>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QDoubleSpinBox>
#include <QtWidgets/QSpinBox>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QFormLayout>
#include <QtWidgets/QGridLayout>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QTreeWidget>

static QTextStream out(stdout);

struct Edit
{
    QString section, label, action, value;
    int nth = 0;
};

struct Case
{
    QString type;
    QList<Edit> edits;
    QString line;
};

// "section | label[#n] | action | value"
static Edit readEdit(const QStringList& parts)
{
    Edit e;
    e.section = parts[0].trimmed();
    e.label = parts[1].trimmed();
    const int hash = e.label.lastIndexOf('#');
    if (hash > 0)
    {
        e.nth = e.label.mid(hash + 1).toInt();
        e.label = e.label.left(hash);
    }
    e.action = parts[2].trimmed();
    e.value = parts[3].trimmed();
    e.value.replace("\\n", "\n");
    return e;
}

static QList<Case> readCases(const QString& path)
{
    QList<Case> cases;
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", qPrintable(path));
    for (const QString& raw : QString::fromUtf8(file.readAll()).split('\n'))
    {
        const QString line = raw.trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        // A line starting with + is one more edit in the case above.
        if (line.startsWith('+'))
        {
            const QStringList parts = line.mid(1).split('|');
            if (parts.count() != 4 || cases.isEmpty())
                qFatal("bad edit: %s", qPrintable(line));
            cases.last().edits << readEdit(parts);
            cases.last().line += "\n" + line;
            continue;
        }
        QStringList parts = line.split('|');
        if (parts.count() != 5)
            qFatal("bad case: %s", qPrintable(line));
        Case c;
        c.type = parts.takeFirst().trimmed();
        c.edits << readEdit(parts);
        c.line = line;
        cases << c;
    }
    return cases;
}

// The <item> of the type in defaults.xml (every type at its defaults, as the
// original's File > Save writes it), on the test's server.
static QMap<QString, QString> readDefaults(const QString& path)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", qPrintable(path));
    const QString text = QString::fromUtf8(file.readAll());
    QMap<QString, QString> items;
    QRegularExpression item("\n    <item>\n.*?\n    </item>", QRegularExpression::DotMatchesEverythingOption);
    auto it = item.globalMatch(text);
    while (it.hasNext())
    {
        QString xml = it.next().captured(0);
        const QString type = QRegularExpression("<type>([^<]*)</type>").match(xml).captured(1);
        xml.replace("<devicename></devicename>", "<devicename>Studio A</devicename>");
        if (!items.contains(type))
            items.insert(type, xml);
    }
    return items;
}

static void settle()
{
    for (int i = 0; i < 5; i++)
    {
        QApplication::processEvents();
        QTest::qWait(1);
    }
}

// The section's body: the visible top-level row of the Inspector's tree with
// that title, and the widget in its child row.
static QWidget* sectionWidget(InspectorWidget& inspector, const QString& title)
{
    QTreeWidget* tree = inspector.findChild<QTreeWidget*>("treeWidgetInspector");
    for (int i = 0; i < tree->topLevelItemCount(); i++)
    {
        QTreeWidgetItem* top = tree->topLevelItem(i);
        if (top->isHidden() || top->text(0) != title || top->childCount() == 0)
            continue;
        // A collapsed section is opened the way the operator opens it: a
        // click on its header.
        if (!top->isExpanded())
        {
            // Two header clicks closer than the double-click interval are a
            // double click, which expands and collapses again: the operator
            // does not click that fast (item 349 found this flaking).
            static QElapsedTimer lastHeaderClick;
            if (lastHeaderClick.isValid() && lastHeaderClick.elapsed() <= QApplication::doubleClickInterval())
                QTest::qWait(QApplication::doubleClickInterval() + 20 - int(lastHeaderClick.elapsed()));
            lastHeaderClick.start();
            tree->scrollToItem(top);
            QTest::mouseClick(tree->viewport(), Qt::LeftButton, Qt::NoModifier, tree->visualItemRect(top).center());
            settle();
            if (!top->isExpanded())
                out << "note: the header click left \"" << title << "\" collapsed\n";
        }
        return tree->itemWidget(top->child(0), 0);
    }
    return nullptr;
}

static QString visibleSections(InspectorWidget& inspector)
{
    QStringList titles;
    QTreeWidget* tree = inspector.findChild<QTreeWidget*>("treeWidgetInspector");
    for (int i = 0; i < tree->topLevelItemCount(); i++)
        if (!tree->topLevelItem(i)->isHidden())
            titles << tree->topLevelItem(i)->text(0);
    return titles.join(", ");
}

static bool isInput(QWidget* w)
{
    return qobject_cast<QAbstractSpinBox*>(w) || qobject_cast<QComboBox*>(w) || qobject_cast<QLineEdit*>(w)
        || qobject_cast<QAbstractButton*>(w) || qobject_cast<QPlainTextEdit*>(w);
}

static void inputsIn(QLayoutItem* item, QList<QWidget*>& found)
{
    if (item == nullptr)
        return;
    if (QWidget* w = item->widget())
    {
        if (isInput(w))
            found << w;
        else if (w->layout() != nullptr)
            inputsIn(w->layout(), found);
        else
        {
            // A plain container: its inputs in creation order.
            for (QWidget* child : w->findChildren<QWidget*>(Qt::FindDirectChildrenOnly))
                if (isInput(child))
                    found << child;
        }
    }
    else if (QLayout* layout = item->layout())
    {
        for (int i = 0; i < layout->count(); i++)
            inputsIn(layout->itemAt(i), found);
    }
}

static QString labelText(QLabel* label)
{
    QString text = label->text();
    text.remove('&');
    return text.trimmed();
}

// The inputs on the label's row, left to right: in a grid the cells to its
// right, in a form the field, in a box the widgets after it.
static QList<QWidget*> rowInputs(QWidget* section, const QString& wanted)
{
    QList<QWidget*> found;
    QList<QWidget*> anchors;
    for (QLabel* label : section->findChildren<QLabel*>())
        if (labelText(label) == wanted)
            anchors << label;
    // A tick box that carries its own text is its row's first field.
    for (QAbstractButton* button : section->findChildren<QAbstractButton*>())
        if (QString(button->text()).remove('&').trimmed() == wanted)
            anchors << button;
    for (QWidget* label : anchors)
    {
        if (qobject_cast<QAbstractButton*>(label))
            found << label;
        for (QLayout* layout : section->findChildren<QLayout*>())
        {
            const int index = layout->indexOf(label);
            if (index < 0)
                continue;
            if (QGridLayout* grid = qobject_cast<QGridLayout*>(layout))
            {
                int row, column, rowSpan, columnSpan;
                grid->getItemPosition(index, &row, &column, &rowSpan, &columnSpan);
                for (int c = column + columnSpan; c < grid->columnCount(); c++)
                    inputsIn(grid->itemAtPosition(row, c), found);
            }
            else if (QFormLayout* form = qobject_cast<QFormLayout*>(layout))
            {
                int row;
                QFormLayout::ItemRole role;
                form->getItemPosition(index, &row, &role);
                inputsIn(form->itemAt(row, QFormLayout::FieldRole), found);
            }
            else
            {
                for (int i = index + 1; i < layout->count(); i++)
                    inputsIn(layout->itemAt(i), found);
            }
        }
        if (!found.isEmpty())
            return found;
    }
    return found;
}

static void selectAllAndType(QWidget* field, const QString& text)
{
    QTest::keyClick(field, Qt::Key_A, Qt::ControlModifier);
    if (text.isEmpty())
        QTest::keyClick(field, Qt::Key_Delete);
    else
    {
        const QStringList lines = text.split('\n');
        for (int i = 0; i < lines.count(); i++)
        {
            if (i > 0)
                QTest::keyClick(field, Qt::Key_Return);
            QTest::keyClicks(field, lines[i]);
        }
    }
}

// One edit, the way an operator makes it.
static QString edit(QWidget* field, const Edit& c)
{
    field->window()->activateWindow();
    if (c.action == "spin" || c.action == "text")
    {
        QWidget* target = field;
        if (QAbstractSpinBox* spin = qobject_cast<QAbstractSpinBox*>(field))
            target = spin->findChild<QLineEdit*>();
        if (QComboBox* combo = qobject_cast<QComboBox*>(field))
            target = combo->lineEdit();
        if (target == nullptr)
            return "not a text field";
        QTest::mouseClick(target, Qt::LeftButton, Qt::NoModifier, QPoint(4, target->height() / 2));
        // The keys go where the keyboard sends them: the focus widget. A spin
        // box's or an editable list's text box has its box as focus proxy, so
        // the press is on the text box and the keys on the box, and
        // InspectorUndo sees two fields (item 349).
        QWidget* keys = QApplication::focusWidget() != nullptr ? QApplication::focusWidget() : target;
        selectAllAndType(keys, c.value);
        QTest::keyClick(keys, Qt::Key_Return);
        return QString();
    }
    if (c.action == "plain")
    {
        QPlainTextEdit* text = qobject_cast<QPlainTextEdit*>(field);
        if (text == nullptr)
            return "not a text box";
        QTest::mouseClick(text->viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(4, 4));
        selectAllAndType(text->viewport(), c.value);
        return QString();
    }
    if (c.action == "check")
    {
        QAbstractButton* button = qobject_cast<QAbstractButton*>(field);
        if (button == nullptr)
            return "not a tick box";
        if (c.value != "flip" && button->isChecked() == (c.value == "on"))
            return "already " + c.value;
        button->setFocus();
        QTest::keyClick(button, Qt::Key_Space);
        return QString();
    }
    if (c.action == "click")
    {
        QAbstractButton* button = qobject_cast<QAbstractButton*>(field);
        if (button == nullptr)
            return "not a button";
        QTest::mouseClick(button, Qt::LeftButton);
        return QString();
    }
    if (c.action == "combo")
    {
        QComboBox* combo = qobject_cast<QComboBox*>(field);
        if (combo == nullptr)
            return "not a combo box";
        const int wanted = combo->findText(c.value);
        // A click opens the list and a click on the entry picks it. The
        // operator opens the list before finding the entry is not there (the
        // press counts: TargetComboBaseWidget keeps the text on it), and
        // closes it again with Escape.
        QTest::mouseClick(combo, Qt::LeftButton, Qt::NoModifier, QPoint(combo->width() - 6, combo->height() / 2));
        settle();
        QAbstractItemView* view = combo->view();
        if (!view->isVisible())
            combo->showPopup();
        settle();
        if (wanted < 0)
        {
            QStringList items;
            for (int i = 0; i < combo->count(); i++)
                items << combo->itemText(i);
            QTest::keyClick(view, Qt::Key_Escape);
            settle();
            if (view->isVisible())
                combo->hidePopup();
            return "no entry \"" + c.value + "\" in [" + items.join(", ") + "]";
        }
        const QModelIndex index = combo->model()->index(wanted, combo->modelColumn(), combo->rootModelIndex());
        view->scrollTo(index);
        view->setCurrentIndex(index);
        // Return on the highlighted entry is QComboBox's own "item chosen".
        QTest::keyClick(view, Qt::Key_Return);
        settle();
        return combo->currentIndex() == wanted ? QString() : "could not reach the entry";
    }
    return "unknown action " + c.action;
}

static QString itemOf(const QByteArray& saved)
{
    const QString text = QString::fromUtf8(saved);
    const int start = text.indexOf("    <item>");
    const int end = text.lastIndexOf("</item>");
    if (start < 0 || end < 0)
        return text;
    return text.mid(start, end + 7 - start);
}

static QString shown(QString text)
{
    text.replace("\r", "\\r");
    return text;
}

// Item 278: every spin box of every item type's Inspector, with its row label
// and settings, written for oracle/number_fields (SPIN_FIELDS=1).
static QString spinConfig(QAbstractSpinBox* box)
{
    auto e = [](QString t) { return t.replace("\\", "\\\\").replace(" ", "\\u0020").replace("|", "\\u007c"); };
    QString config;
    if (QSpinBox* s = qobject_cast<QSpinBox*>(box))
        config = QString("int %1 %2 %3 | %4 | %5 | %6 | %7")
                     .arg(s->minimum()).arg(s->maximum()).arg(s->singleStep())
                     .arg(e(s->prefix()), e(s->suffix()), e(s->specialValueText())).arg(s->value());
    else if (QDoubleSpinBox* d = qobject_cast<QDoubleSpinBox*>(box))
        config = QString("double %1 %2 %3 %4 | %5 | %6 | %7 | %8")
                     .arg(QString::number(d->minimum(), 'g', 17), QString::number(d->maximum(), 'g', 17),
                          QString::number(d->singleStep(), 'g', 17)).arg(d->decimals())
                     .arg(e(d->prefix()), e(d->suffix()), e(d->specialValueText()), QString::number(d->value(), 'g', 17));
    const bool other = box->wrapping() || !box->keyboardTracking() || box->correctionMode() != QAbstractSpinBox::CorrectToPreviousValue
        || box->isGroupSeparatorShown() || box->isAccelerated();
    return config + (other ? " | not the defaults" : "") + " | " + e(box->text());
}

static int spinFields(QWidget& window, InspectorWidget* inspector, RundownTreeWidget*& rundown,
                      RundownTreeWidget*& rundownPointer, const QMap<QString, QString>& defaults, const QString& home)
{
    out << "# context | label | config | prefix | suffix | special | value | shown\n";
    int n = 0;
    for (auto it = defaults.begin(); it != defaults.end(); ++it)
    {
        const QString base = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n"
                             "    <allowremotetriggering>false</allowremotetriggering>" + it.value() + "\n</items>\n";
        const QString path = QDir(home).filePath(QString("spin-%1.xml").arg(n++));
        {
            QFile file(path);
            file.open(QFile::WriteOnly);
            file.write(base.toUtf8());
        }
        RundownTreeWidget* previous = rundown;
        rundown = new RundownTreeWidget(&window);
        rundown->setGeometry(450, 0, 450, 1400);
        rundown->show();
        rundown->setActive(true);
        rundownPointer = rundown;
        rundown->openRundown(path);
        settle();
        RundownTreeBaseWidget* tree = rundown->treeWidget();
        tree->setFocus();
        tree->setCurrentItem(tree->topLevelItem(0));
        settle();
        delete previous;
        QTreeWidget* sections = inspector->findChild<QTreeWidget*>("treeWidgetInspector");
        for (int i = 0; i < sections->topLevelItemCount(); i++)
        {
            QTreeWidgetItem* top = sections->topLevelItem(i);
            if (top->isHidden())
                continue;
            const QString title = top->text(0);
            QWidget* section = sectionWidget(*inspector, title);
            if (section == nullptr)
                continue;
            QMap<QAbstractSpinBox*, QString> labels;
            for (QLabel* label : section->findChildren<QLabel*>())
            {
                const QString text = labelText(label);
                if (text.isEmpty())
                    continue;
                const QList<QWidget*> inputs = rowInputs(section, text);
                for (int k = 0; k < inputs.count(); k++)
                    if (QAbstractSpinBox* box = qobject_cast<QAbstractSpinBox*>(inputs[k]))
                        if (!labels.contains(box))
                            labels.insert(box, k == 0 ? text : QString("%1#%2").arg(text).arg(k));
            }
            for (QAbstractSpinBox* box : section->findChildren<QAbstractSpinBox*>())
            {
                if (!box->isVisibleTo(section))
                    continue;
                out << "Inspector " << it.key() << " > " << title << " | " << labels.value(box, "?") << " | "
                    << spinConfig(box) << "\n";
            }
        }
    }
    out.flush();
    return 0;
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: %s cases.txt defaults.xml\n", argv[0]);
        return 2;
    }

    QTemporaryDir home;
    qputenv("HOME", home.path().toUtf8());

    QApplication app(argc, argv);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(":memory:");
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Studio A", "127.0.0.1", 5250, "", "", "", "2.4.0",
                                                            "No", 2, "1080i5000,1080i5000", 0, 0));
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Studio B", "127.0.0.2", 5250, "", "", "", "2.4.0",
                                                            "No", 4, "720p5000,720p5000,720p5000,720p5000", 0, 0));
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "HideWhatsNew", "true"));
    // What the Output section's target box offers on Studio A.
    {
        QSqlQuery sql;
        const char* rows[][2] = { { "AMB", "MOVIE" }, { "CG1080I50", "MOVIE" }, { "GO1080P25", "MOVIE" },
                                  { "LOGO", "STILL" }, { "LOWER-THIRD", "TEMPLATE" } };
        for (const auto& row : rows)
        {
            sql.prepare("INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode) "
                        "SELECT :Name, d.Id, t.Id, 0, '' FROM Device d, Type t WHERE d.Name = 'Studio A' AND t.Value = :Type");
            sql.bindValue(":Name", row[0]);
            sql.bindValue(":Type", row[1]);
            if (!sql.exec())
                qFatal("library row: %s", qPrintable(sql.lastError().text()));
        }
    }
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    const QList<Case> cases = readCases(argv[1]);
    const QMap<QString, QString> defaults = readDefaults(argv[2]);

    QWidget window;
    window.resize(900, 1400);
    InspectorWidget* inspector = new InspectorWidget(&window);
    inspector->setGeometry(0, 0, 450, 1400);
    RundownTreeWidget* rundown = nullptr;
    RundownTreeWidget* rundownPointer = nullptr;
    InspectorUndo undo(QList<QWidget*>() << inspector, [&rundownPointer]() -> RundownTreeBaseWidget* {
        return rundownPointer != nullptr ? rundownPointer->treeWidget() : nullptr;
    }, nullptr);
    window.show();
    // As in the window: the servers are added once the Inspector listens.
    DeviceManager::getInstance().initialize();
    settle();

    if (qEnvironmentVariableIsSet("SPIN_FIELDS"))
        return spinFields(window, inspector, rundown, rundownPointer, defaults, home.path());

    out << "# The original's Inspector, edited in its window and saved. Generated by\n"
        << "# oracle/inspector_window/build.sh; do not edit.\n";

    int problems = 0;
    int n = 0;
    for (const Case& c : cases)
    {
        n++;
        out << "\n== " << c.line << "\n";
        if (!defaults.contains(c.type))
        {
            out << "error: no item of type " << c.type << " in defaults.xml\n";
            problems++;
            continue;
        }

        const QString base = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n"
                             "    <allowremotetriggering>false</allowremotetriggering>"
                           + defaults.value(c.type) + "\n</items>\n";
        const QString path = QDir(home.path()).filePath(QString("case-%1.xml").arg(n));
        {
            QFile file(path);
            file.open(QFile::WriteOnly);
            file.write(base.toUtf8());
        }

        RundownTreeWidget* previous = rundown;
        rundown = new RundownTreeWidget(&window);
        rundown->setGeometry(450, 0, 450, 1400);
        rundown->show();
        rundown->setActive(true);
        rundownPointer = rundown;
        rundown->openRundown(path);
        settle();
        RundownTreeBaseWidget* tree = rundown->treeWidget();
        tree->setFocus();
        tree->setCurrentItem(tree->topLevelItem(0));
        settle();
        if (previous != nullptr)
            delete previous;

        // What File > Save writes before anything is edited.
        rundown->saveRundown(false);
        QFile before(path);
        before.open(QFile::ReadOnly);
        const QByteArray original = before.readAll();
        before.close();

        QString problem;
        for (const Edit& e : c.edits)
        {
            QWidget* section = sectionWidget(*inspector, e.section);
            if (section == nullptr)
            {
                problem = "no section \"" + e.section + "\" (shown: " + visibleSections(*inspector) + ")";
                break;
            }
            const QList<QWidget*> inputs = rowInputs(section, e.label);
            if (e.nth >= inputs.count())
            {
                problem = QString("no field %1 on the row \"%2\" (%3 found)").arg(e.nth).arg(e.label).arg(inputs.count());
                break;
            }
            QWidget* field = inputs[e.nth];
            if (!field->isVisibleTo(section))
            {
                problem = "the field on the row \"" + e.label + "\" is hidden";
                break;
            }
            if (!field->isEnabled())
                out << "note: " << e.label << " is disabled\n";
            problem = edit(field, e);
            settle();
            if (!problem.isEmpty())
                break;
        }
        if (!problem.isEmpty())
        {
            out << "error: " << problem << "\n";
            problems++;
            continue;
        }
        // The edit ends where the operator moves on (the Edit menu opening
        // does the same).
        undo.commit();

        rundown->saveRundown(false);
        QFile after(path);
        after.open(QFile::ReadOnly);
        const QByteArray edited = after.readAll();
        after.close();
        if (edited == original)
            out << "unchanged\n";
        else
            out << shown(itemOf(edited)) << "\n";

        const QString undoText = tree->undoStack()->undoText();
        tree->undoStack()->undo();
        settle();
        rundown->saveRundown(false);
        QFile undone(path);
        undone.open(QFile::ReadOnly);
        const QByteArray restored = undone.readAll();
        undone.close();
        if (edited == original)
            out << "undo: " << (undoText.isEmpty() ? QString("nothing to undo") : "\"" + undoText + "\"") << "\n";
        else if (restored == original)
            out << "undo: \"" << undoText << "\" gives back the original\n";
        else
            out << "undo: \"" << undoText << "\" leaves\n" << shown(itemOf(restored)) << "\n";
    }

    out.flush();
    if (rundown != nullptr)
        delete rundown;
    return problems == 0 ? 0 : 1;
}
