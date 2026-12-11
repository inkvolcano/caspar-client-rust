// Random Inspector edit sequences in the original's window (item 349). For
// every sequence in sequences.txt (gen_sequences.py), a rundown of its rows is
// opened in a real RundownTreeWidget and the steps are played on the real
// InspectorWidget the way inspector_window_oracle.cpp plays one edit: rows are
// made current in the tree, fields are edited with QTest mouse and keys, and
// undo and redo are taken from the Edit menu (aboutToShow commits the gesture
// in progress, as MainWindow connects it). After every step the rundown is
// saved with File > Save and each top-level row that changed is written out,
// with the undo and redo texts.
//
//   inspector_sequence_oracle <sequences.txt> <defaults.xml>
//
// Shares inspector_window_oracle.cpp's helpers (its main is renamed here).

#define main inspector_window_main
#include "inspector_window_oracle.cpp"
#undef main

struct Step
{
    QString kind; // select, edit, undo, redo
    int row = 0;
    QList<Edit> edits;
    QString line;
};

struct Sequence
{
    QString head;
    QStringList types;
    QList<Step> steps;
};

static QList<Sequence> readSequences(const QString& path)
{
    QList<Sequence> sequences;
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", qPrintable(path));
    for (const QString& raw : QString::fromUtf8(file.readAll()).split('\n'))
    {
        const QString line = raw.trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("== "))
        {
            Sequence s;
            s.head = line.mid(3);
            s.types = s.head.mid(s.head.indexOf(':') + 1).split(' ', Qt::SkipEmptyParts);
            sequences << s;
            continue;
        }
        if (sequences.isEmpty())
            qFatal("a step before a sequence: %s", qPrintable(line));
        QList<Step>& steps = sequences.last().steps;
        if (line.startsWith('+'))
        {
            const QStringList parts = line.mid(1).split('|');
            if (parts.count() != 4 || steps.isEmpty() || steps.last().kind != "edit")
                qFatal("bad edit: %s", qPrintable(line));
            steps.last().edits << readEdit(parts);
            steps.last().line += "\n" + line;
            continue;
        }
        Step step;
        step.line = line;
        if (line.startsWith("select "))
        {
            step.kind = "select";
            step.row = line.mid(7).toInt();
        }
        else if (line.startsWith("edit "))
        {
            const QStringList parts = line.mid(5).split('|');
            if (parts.count() != 4)
                qFatal("bad edit: %s", qPrintable(line));
            step.kind = "edit";
            step.edits << readEdit(parts);
        }
        else if (line == "undo" || line == "redo")
            step.kind = line;
        else
            qFatal("bad step: %s", qPrintable(line));
        steps << step;
    }
    return sequences;
}

// The saved rundown's top-level rows, each as File > Save writes it.
static QStringList rowsOf(const QByteArray& saved)
{
    const QString text = QString::fromUtf8(saved);
    QStringList rows;
    int at = text.indexOf("\n    <item>\n");
    while (at >= 0)
    {
        const int end = text.indexOf("\n    </item>", at);
        if (end < 0)
            break;
        rows << text.mid(at + 1, end + 12 - (at + 1));
        at = text.indexOf("\n    <item>\n", end);
    }
    return rows;
}

static QByteArray save(RundownTreeWidget* rundown, const QString& path)
{
    rundown->saveRundown(false);
    QFile file(path);
    file.open(QFile::ReadOnly);
    return file.readAll();
}

// A click on the row, as the operator makes it: itemClicked sends the row to
// the Inspector even when it is current already (unless it was sent in the
// last 500 ms for the same command).
static void clickRow(RundownTreeBaseWidget* tree, QTreeWidgetItem* row)
{
    tree->setFocus();
    tree->scrollToItem(row);
    settle();
    const QPoint at = tree->visualItemRect(row).topLeft() + QPoint(8, 4);
    QTest::mouseClick(tree->viewport(), Qt::LeftButton, Qt::NoModifier, at);
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: %s sequences.txt defaults.xml\n", argv[0]);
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

    const QList<Sequence> sequences = readSequences(argv[1]);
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

    out << "# The original's Inspector, random edit sequences. Generated by\n"
        << "# oracle/inspector_window/build.sh; do not edit.\n";

    int problems = 0;
    int n = 0;
    for (const Sequence& s : sequences)
    {
        n++;
        out << "\n== " << s.head << "\n";
        QString items;
        QString missing;
        for (const QString& type : s.types)
        {
            if (!defaults.contains(type))
                missing = type;
            items += defaults.value(type);
        }
        if (!missing.isEmpty())
        {
            out << "error: no item of type " << missing << " in defaults.xml\n";
            problems++;
            continue;
        }

        const QString base = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n"
                             "    <allowremotetriggering>false</allowremotetriggering>"
                           + items + "\n</items>\n";
        const QString path = QDir(home.path()).filePath(QString("sequence-%1.xml").arg(n));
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

        QStringList rows = rowsOf(save(rundown, path));
        out << "start: " << rows.count() << " rows\n";
        for (int i = 0; i < rows.count(); i++)
            out << "row " << i << ":\n" << shown(rows[i]) << "\n";

        int current = 0;
        for (const Step& step : s.steps)
        {
            out << "-- " << step.line << "\n";
            out.flush();
            if (step.kind == "select")
            {
                QTreeWidgetItem* row = tree->topLevelItem(step.row);
                if (row == nullptr)
                {
                    out << "error: no row " << step.row << "\n";
                    problems++;
                    continue;
                }
                clickRow(tree, row);
                current = step.row;
            }
            else if (step.kind == "undo" && tree->undoStack()->undoText() == "Paste Items")
            {
                // Undoing the open empties the rundown, and the Inspector is
                // left on a deleted row with no row to click (known issue 104).
                out << "skipped: the open (Paste Items) is not undone\n";
            }
            else if (step.kind == "undo" || step.kind == "redo")
            {
                // The Edit menu opens (aboutToShow), then the action.
                undo.commit();
                if (step.kind == "undo")
                    tree->undoStack()->undo();
                else
                    tree->undoStack()->redo();
                settle();
                // An undo rebuilds every row with its signals blocked, and the
                // Inspector keeps the deleted command: the next edit there
                // writes into freed memory and crashes the client (known issue
                // 104). The operator clicks the row again first, as here.
                if (QTreeWidgetItem* row = tree->topLevelItem(current))
                    clickRow(tree, row);
            }
            else
            {
                for (const Edit& e : step.edits)
                {
                    QString problem;
                    QWidget* section = sectionWidget(*inspector, e.section);
                    if (section == nullptr)
                        problem = "no section \"" + e.section + "\" (shown: " + visibleSections(*inspector) + ")";
                    QList<QWidget*> inputs;
                    if (problem.isEmpty())
                    {
                        inputs = rowInputs(section, e.label);
                        if (e.nth >= inputs.count())
                            problem = QString("no field %1 on the row \"%2\" (%3 found)").arg(e.nth).arg(e.label).arg(inputs.count());
                    }
                    // A hidden row is not there for the operator, as the
                    // window does not draw it.
                    if (problem.isEmpty() && !inputs[e.nth]->isVisibleTo(section))
                        problem = "no field on the row \"" + e.label + "\"";
                    if (problem.isEmpty())
                    {
                        if (!inputs[e.nth]->isEnabled())
                            out << "note: " << e.label << " is disabled\n";
                        problem = edit(inputs[e.nth], e);
                    }
                    settle();
                    // The window cannot list a list's entries: the entry is
                    // what matters.
                    if (problem.startsWith("no entry ") && problem.contains(" in ["))
                        problem = problem.left(problem.indexOf(" in [")) + " in the list";
                    // A field that is not there is part of the answer: the
                    // window has to agree on it, and the sequence goes on.
                    if (!problem.isEmpty())
                    {
                        out << "skipped: " << problem << "\n";
                        break;
                    }
                }
            }
            settle();

            const QStringList now = rowsOf(save(rundown, path));
            if (now.count() != rows.count())
                out << "rows: " << now.count() << "\n";
            for (int i = 0; i < now.count(); i++)
                if (i >= rows.count() || now[i] != rows[i])
                    out << "row " << i << ":\n" << shown(now[i]) << "\n";
            rows = now;
            out << "undo: \"" << tree->undoStack()->undoText() << "\" redo: \"" << tree->undoStack()->redoText()
                << "\"\n";
        }
    }

    out.flush();
    if (rundown != nullptr)
        delete rundown;
    return problems == 0 ? 0 : 1;
}
