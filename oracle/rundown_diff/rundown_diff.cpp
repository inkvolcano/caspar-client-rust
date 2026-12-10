// Differential oracle for rundown XML (work item 166).
//
//   rundown_diff <dir>
//
// Every `<name>.in.xml` and `<name>.rust.xml` in <dir> is opened the way
// File > Open opens a rundown (QFile in text mode, UTF-8, one byte order mark
// dropped, RundownTreeBaseWidget::pasteXml into an empty tab with clone links
// kept, trigger banks settled, the hard out read from the text) and saved the
// way File > Save saves one (RundownTreeWidget::serialiseRundown). What it
// writes goes to `<name>.in.cpp.xml` / `<name>.rust.cpp.xml`, after an
// `<!-- error: ... -->` line when the original reports the file unreadable
// (the rows read before the failure are still in the tab and saved).
//
// The `.in.xml` files are random rundowns that crates/caspar-rundown/tests/
// differential_xml.rs generates; the `.rust.xml` files are what the Rust
// client saved after opening them. The test then checks that both clients
// wrote the same bytes, and that each reads what the other wrote to the
// rows it wrote itself.
//
// The command classes are the original's, compiled unmodified; the row
// wrapper, pasteXml and writeRow are the transcriptions in
// oracle/commands/commands_oracle.cpp, and the open/settle/save steps below
// are the same transcriptions oracle/rundown/rundown_oracle.cpp uses.

#define main commands_oracle_main
#include "../commands/commands_oracle.cpp"
#undef main

#include <QtCore/QDir>

// RundownTreeWidget::openRundown: the file in text mode, as UTF-8, without a
// byte-order mark.
static bool openText(const QString& path, QString& data)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QIODevice::Text))
        return false;
    data = QString::fromUtf8(file.readAll());
    if (data.startsWith(QChar(0xFEFF)))
        data.remove(0, 1);
    return true;
}

// The end of RundownTreeBaseWidget::pasteXml: a bank number arriving on a
// pasted row is taken if nobody holds it and cleared if someone else does,
// top-level rows and their children only (as oracle/rundown/rundown_oracle.cpp).
static void settleBanks(QTreeWidget& tree)
{
    QMap<int, QTreeWidgetItem*> held;
    auto settle = [&](QTreeWidgetItem* item) {
        Row* row = rowOf(item);
        const int bank = row->command->getTriggerBank();
        if (bank > 0 && !held.contains(bank))
        {
            if (bank >= 1 && bank <= TriggerBank::BANK_COUNT)
                held.insert(bank, item);
        }
        else if (bank > 0 && held.value(bank) != item)
        {
            row->command->setTriggerBank(0);
        }
    };
    for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
    {
        QTreeWidgetItem* item = tree.invisibleRootItem()->child(i);
        settle(item);
        for (int j = 0; j < item->childCount(); j++)
            settle(item->child(j));
    }
}

// openRundown, then serialiseRundown.
static QByteArray openAndSave(const QString& data)
{
    QTreeWidget tree;
    QString error;
    bool allowRemote = false;
    const bool loaded = pasteXml(tree, data, error, allowRemote);
    if (loaded)
        settleBanks(tree);
    const QString hardOut = RundownTiming::hardOutIn(data);

    QByteArray saved;
    QXmlStreamWriter writer(&saved);
    writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
    writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    writer.writeTextElement("allowremotetriggering", (allowRemote == true) ? "true" : "false");
    if (!hardOut.isEmpty())
        writer.writeTextElement("hardout", hardOut);
    for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
        writeRow(tree.invisibleRootItem()->child(i), writer);
    writer.writeEndElement();
    writer.writeEndDocument();

    // The commands are left alive on purpose. Deleting one that is in a
    // clone group runs CloneGroupRegistry::unregisterCommand from
    // QObject::destroyed, on a command already half destroyed, and when the
    // group drops to one member it calls setCloneGroupId on the survivor,
    // which ends the process (SIGSEGV). The client never deletes rows that
    // way while saving, so nothing is compared that this would change.
    qDeleteAll(rows);
    rows.clear();

    QByteArray result;
    if (!loaded)
        result += "<!-- error: " + error.toUtf8() + " -->\n";
    result += saved;
    return result;
}

int main(int argc, char* argv[])
{
    QApplication app(argc, argv);
    if (argc != 2)
    {
        fprintf(stderr, "usage: rundown_diff <dir>\n");
        return 2;
    }
    QDir dir(QString::fromLocal8Bit(argv[1]));
    const QStringList names = dir.entryList({ "*.in.xml", "*.rust.xml" }, QDir::Files, QDir::Name);
    for (const QString& name : names)
    {
        QString data;
        if (!openText(dir.filePath(name), data))
        {
            fprintf(stderr, "cannot read %s\n", qPrintable(name));
            return 2;
        }
        QString target = name;
        target.chop(4);
        QFile file(dir.filePath(target + ".cpp.xml"));
        if (!file.open(QFile::WriteOnly | QFile::Truncate))
        {
            fprintf(stderr, "cannot write %s\n", qPrintable(target));
            return 2;
        }
        file.write(openAndSave(data));
    }
    fprintf(stderr, "rundown_diff: %lld files\n", (long long)names.size());
    return 0;
}
