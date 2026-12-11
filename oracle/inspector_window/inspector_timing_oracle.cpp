// When an Inspector edit takes effect in the original's window (item 399).
// For every case in timing.txt (gen_timing.py), a rundown of one item is
// opened in a real RundownTreeWidget, its row is made current, and the field
// is worked a key, a click or a drag at a time on the real InspectorWidget,
// the way inspector_window_oracle.cpp edits it. After every step the rundown
// is saved with File > Save and the properties that changed since the step
// before are written out, so the transcript says whether a value lands on
// each keystroke, on Return, when the field loses focus, or not at all.
// The gesture is then ended (InspectorUndo::commit, as selecting another row
// does) and the number of undo steps it made is written.
//
//   inspector_timing_oracle <timing.txt> <defaults.xml>
//
// Actions:
//   keys   value  click into the field, Ctrl+A, type the value one key at a
//                 time, Return, then focus leaves the field
//   leave  value  the same without the Return
//   plain  value  a text box: click, Ctrl+A, the keys, focus leaves
//   check  flip   a click on the tick box, then focus leaves
//   combo  entry  the list opens and the entry is picked, then focus leaves
//   arrows n      click into a spin box, Up n times, Down once, focus leaves
//   slider-click  a click on the slider's groove right of the handle
//   slider-drag   the handle dragged to 50, 60 and 70 % of the range, let go
//   slider-key    the slider focused, Right twice, Page Up, End
//
// Shares inspector_window_oracle.cpp's helpers (its main is renamed here).

#define main inspector_window_main
#include "inspector_window_oracle.cpp"
#undef main

#include <QtCore/QSet>
#include <QtGui/QMouseEvent>
#include <QtWidgets/QSlider>
#include <QtWidgets/QStyle>
#include <QtWidgets/QStyleOptionSlider>

// "tag: value" for every leaf line of an item as File > Save writes it, in order.
static QList<QPair<QString, QString>> leaves(const QString& item)
{
    QList<QPair<QString, QString>> found;
    static const QRegularExpression leaf("^\\s*<([A-Za-z0-9_]+)>(.*)</\\1>$");
    QMap<QString, int> seen;
    for (const QString& line : item.split('\n'))
    {
        const QRegularExpressionMatch m = leaf.match(line);
        if (!m.hasMatch())
            continue;
        // Repeated tags (template data rows, invokes) are told apart by number.
        QString tag = m.captured(1);
        const int count = seen[tag]++;
        if (count > 0)
            tag += QString("#%1").arg(count);
        found << qMakePair(tag, m.captured(2));
    }
    return found;
}

// What changed between two saves of the item: "tag old -> new", or "-".
static QString changes(const QString& before, const QString& after)
{
    const auto a = leaves(before);
    const auto b = leaves(after);
    QMap<QString, QString> old;
    for (const auto& p : a)
        old.insert(p.first, p.second);
    QStringList out;
    QSet<QString> present;
    for (const auto& p : b)
    {
        present.insert(p.first);
        if (!old.contains(p.first))
            out << p.first + " (new) " + p.second;
        else if (old.value(p.first) != p.second)
            out << p.first + " " + old.value(p.first) + " -> " + p.second;
    }
    for (const auto& p : a)
        if (!present.contains(p.first))
            out << p.first + " (gone)";
    return out.isEmpty() ? QString("-") : out.join("; ");
}

static QString saved(RundownTreeWidget* rundown, const QString& path)
{
    rundown->saveRundown(false);
    QFile file(path);
    file.open(QFile::ReadOnly);
    return itemOf(file.readAll());
}

static QString keyName(QChar c)
{
    if (c == ' ')
        return "\"space\"";
    return "\"" + QString(c) + "\"";
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: %s timing.txt defaults.xml\n", argv[0]);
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
    DeviceManager::getInstance().initialize();
    settle();

    out << "# When the original's Inspector edits take effect: what File > Save writes\n"
        << "# after every key, click or drag. Generated by oracle/inspector_window/build.sh;\n"
        << "# do not edit.\n";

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
        const QString path = QDir(home.path()).filePath(QString("timing-%1.xml").arg(n));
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

        QString last = saved(rundown, path);
        auto step = [&](const QString& what) {
            settle();
            const QString now = saved(rundown, path);
            out << what << ": " << changes(last, now) << "\n";
            last = now;
        };
        // Focus leaves the field for the rundown, as a click on a row gives it.
        auto leave = [&]() {
            tree->setFocus(Qt::MouseFocusReason);
            step("leave");
        };

        // A case's earlier edits (+ lines) set the field up, as the window
        // test edits; the timing is of the last one.
        QString setup;
        for (int i = 0; i + 1 < c.edits.count() && setup.isEmpty(); i++)
        {
            const Edit& before = c.edits[i];
            QWidget* where = sectionWidget(*inspector, before.section);
            const QList<QWidget*> fields = where != nullptr ? rowInputs(where, before.label) : QList<QWidget*>();
            if (before.nth >= fields.count())
                setup = "no field to set up on the row \"" + before.label + "\"";
            else
                setup = edit(fields[before.nth], before);
            settle();
        }
        if (!setup.isEmpty())
        {
            out << "error: " << setup << "\n";
            problems++;
            continue;
        }
        if (c.edits.count() > 1)
        {
            undo.commit();
            last = saved(rundown, path);
        }
        const int stepsBefore = tree->undoStack()->count();

        const Edit& e = c.edits.last();
        QWidget* section = sectionWidget(*inspector, e.section);
        if (section == nullptr)
        {
            out << "error: no section \"" << e.section << "\" (shown: " << visibleSections(*inspector) << ")\n";
            problems++;
            continue;
        }
        // Sliders are not inputs for the shared row search: look for one on the row.
        QList<QWidget*> inputs = rowInputs(section, e.label);
        if (e.action.startsWith("slider"))
        {
            inputs.clear();
            for (QLabel* label : section->findChildren<QLabel*>())
            {
                if (labelText(label) != e.label)
                    continue;
                for (QSlider* slider : section->findChildren<QSlider*>())
                    if (qAbs(slider->mapTo(section, QPoint(0, slider->height() / 2)).y()
                             - label->mapTo(section, QPoint(0, label->height() / 2)).y()) < 6)
                        inputs << slider;
            }
        }
        if (e.nth >= inputs.count())
        {
            out << "error: " << QString("no field %1 on the row \"%2\" (%3 found)").arg(e.nth).arg(e.label).arg(inputs.count()) << "\n";
            problems++;
            continue;
        }
        QWidget* field = inputs[e.nth];
        if (!field->isVisibleTo(section))
        {
            out << "error: the field on the row \"" << e.label << "\" is hidden\n";
            problems++;
            continue;
        }
        field->window()->activateWindow();
        QString problem;

        if (e.action == "keys" || e.action == "leave" || e.action == "plain" || e.action == "arrows")
        {
            QWidget* target = field;
            if (QAbstractSpinBox* spin = qobject_cast<QAbstractSpinBox*>(field))
                target = spin->findChild<QLineEdit*>();
            if (QComboBox* combo = qobject_cast<QComboBox*>(field))
                target = combo->lineEdit();
            QWidget* keysTo = target;
            if (QPlainTextEdit* text = qobject_cast<QPlainTextEdit*>(field))
            {
                target = text->viewport();
                keysTo = text->viewport();
            }
            if (target == nullptr)
                problem = "not a text field";
            else
            {
                QTest::mouseClick(target, Qt::LeftButton, Qt::NoModifier, QPoint(4, target->height() / 2));
                step("click");
                // Keys go where the window sends them: the focus widget (a spin
                // box's or editable list's line edit has the box as focus proxy).
                if (keysTo != nullptr && QApplication::focusWidget() != nullptr
                    && keysTo != qobject_cast<QPlainTextEdit*>(field) && !qobject_cast<QPlainTextEdit*>(field))
                    keysTo = QApplication::focusWidget();
                if (e.action == "arrows")
                {
                    for (int i = 0; i < e.value.toInt(); i++)
                    {
                        QTest::keyClick(keysTo, Qt::Key_Up);
                        step("Up");
                    }
                    QTest::keyClick(keysTo, Qt::Key_Down);
                    step("Down");
                }
                else
                {
                    QTest::keyClick(keysTo, Qt::Key_A, Qt::ControlModifier);
                    step("Ctrl+A");
                    if (e.value.isEmpty())
                    {
                        QTest::keyClick(keysTo, Qt::Key_Delete);
                        step("Delete");
                    }
                    for (const QChar ch : e.value)
                    {
                        if (ch == '\n')
                        {
                            QTest::keyClick(keysTo, Qt::Key_Return);
                            step("Return");
                            continue;
                        }
                        QTest::keyClicks(keysTo, QString(ch));
                        step("key " + keyName(ch));
                    }
                    if (e.action == "keys")
                    {
                        QTest::keyClick(keysTo, Qt::Key_Return);
                        step("Return");
                    }
                }
                leave();
            }
        }
        else if (e.action == "check")
        {
            QAbstractButton* button = qobject_cast<QAbstractButton*>(field);
            if (button == nullptr)
                problem = "not a tick box";
            else
            {
                // On the box itself: a tick box stretched by its layout is not
                // hit right of its text.
                QTest::mouseClick(button, Qt::LeftButton, Qt::NoModifier, QPoint(8, button->height() / 2));
                step("click");
                leave();
            }
        }
        else if (e.action == "combo")
        {
            problem = edit(field, e);
            if (problem.isEmpty())
            {
                step("picked");
                leave();
            }
        }
        else if (e.action.startsWith("slider"))
        {
            QSlider* slider = qobject_cast<QSlider*>(field);
            if (slider == nullptr)
                problem = "not a slider";
            else
            {
                QStyleOptionSlider option;
                option.initFrom(slider);
                option.orientation = slider->orientation();
                option.minimum = slider->minimum();
                option.maximum = slider->maximum();
                option.sliderPosition = slider->sliderPosition();
                option.sliderValue = slider->value();
                const QRect handle = slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, slider);
                if (e.action == "slider-click")
                {
                    QTest::mouseClick(slider, Qt::LeftButton, Qt::NoModifier, QPoint(handle.right() + 40, handle.center().y()));
                    step("click right of the handle");
                }
                else if (e.action == "slider-drag")
                {
                    QPoint at = handle.center();
                    QTest::mousePress(slider, Qt::LeftButton, Qt::NoModifier, at);
                    step("press on the handle");
                    // Dragged to where the handle stands for 50, 60 and 70 % of
                    // the range, whatever the slider's width in pixels.
                    const QRect groove = slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderGroove, slider);
                    const int span = groove.width() - handle.width();
                    const int offset = at.x() - handle.left();
                    for (int percent : { 50, 60, 70 })
                    {
                        const int wanted = slider->minimum() + (slider->maximum() - slider->minimum()) * percent / 100;
                        at.setX(groove.x() + QStyle::sliderPositionFromValue(slider->minimum(), slider->maximum(), wanted, span) + offset);
                        QMouseEvent move(QEvent::MouseMove, at, slider->mapToGlobal(at), Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
                        QApplication::sendEvent(slider, &move);
                        step(QString("drag to %1 %").arg(percent));
                    }
                    QTest::mouseRelease(slider, Qt::LeftButton, Qt::NoModifier, at);
                    step("let go");
                }
                else
                {
                    slider->setFocus(Qt::TabFocusReason);
                    QTest::keyClick(slider, Qt::Key_Right);
                    step("Right");
                    QTest::keyClick(slider, Qt::Key_Right);
                    step("Right");
                    QTest::keyClick(slider, Qt::Key_PageUp);
                    step("Page Up");
                    QTest::keyClick(slider, Qt::Key_End);
                    step("End");
                }
                leave();
            }
        }
        else
            problem = "unknown action " + e.action;

        if (!problem.isEmpty())
        {
            out << "error: " << problem << "\n";
            problems++;
            continue;
        }
        undo.commit();
        out << "undo steps: " << (tree->undoStack()->count() - stepsBefore) << "\n";
    }

    out.flush();
    if (rundown != nullptr)
        delete rundown;
    return problems == 0 ? 0 : 1;
}
