// Reverse compatibility oracle for rundown XML (work item 90).
//
// Built by oracle/reverse/build.sh from oracle/commands/commands_oracle.cpp,
// which reads rundown XML with the client's own, unchanged command classes
// (RundownTreeBaseWidget::pasteXml and every widget's readProperties) and
// writes it back with their writeProperties.
//
//   rundown_reverse reread <file.docs>
//
// Every document in the file is something the Rust client wrote
// (crates/caspar-commands/tests/reverse.rs): "=== <kind>:<name> escaped" and
// the text with \\ \r \n \t escaped. Its kind says what wrote it:
//
//   saved     File > Save (serialiseRundown), also Rundown versions
//   copy      Copy (copySelectedItems): the clipboard, and a preset's value
//   snapshot  serializeTree: undo snapshots
//
// The C++ client reads each one, and writes it again the same way. What it
// writes is printed in the same form, so when it reads everything the Rust
// client wrote, the output is the input, byte for byte.

#define main commands_oracle_main
#include "../commands/commands_oracle.cpp"
#undef main

static QString esc(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else shown += c;
    }
    return shown;
}

static QString writeAgain(const QString& kind, QTreeWidget& tree, bool allowRemote, const QString& text)
{
    if (kind == "saved")
    {
        QByteArray saved;
        QXmlStreamWriter writer(&saved);
        writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
        writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
        writer.writeStartDocument();
        writer.writeStartElement("items");
        writer.writeTextElement("allowremotetriggering", (allowRemote == true) ? "true" : "false");
        const QString hardOut = RundownTiming::hardOutIn(text);
        if (!hardOut.isEmpty())
            writer.writeTextElement("hardout", hardOut);
        for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
            writeRow(tree.invisibleRootItem()->child(i), writer);
        writer.writeEndElement();
        writer.writeEndDocument();
        return QString::fromUtf8(saved);
    }

    QString data;
    QXmlStreamWriter writer(&data);
    if (kind == "copy")
    {
        // copySelectedItems with every top-level row selected.
        writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
        writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
    }
    writer.writeStartDocument();
    writer.writeStartElement("items");
    for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
        writeRow(tree.invisibleRootItem()->child(i), writer);
    writer.writeEndElement();
    writer.writeEndDocument();
    return data;
}

static int reread(const QString& path)
{
    for (const Document& doc : documents(path))
    {
        const QString kind = doc.name.section(':', 0, 0);
        QTreeWidget tree;
        QString error;
        bool allowRemote = false;
        out << "=== " << doc.name << " escaped\n";
        if (!pasteXml(tree, doc.text, error, allowRemote))
            out << "error " << show(error) << "\n";
        else
            out << esc(writeAgain(kind, tree, allowRemote, doc.text)) << "\n";

        for (Row* row : rows) delete row->command;
        qDeleteAll(rows);
        rows.clear();
    }
    return 0;
}

int main(int argc, char* argv[])
{
    QApplication app(argc, argv);
    if (argc < 3 || QString(argv[1]) != "reread")
    {
        fprintf(stderr, "usage: rundown_reverse reread <file.docs>\n");
        return 2;
    }
    const int status = reread(QString::fromLocal8Bit(argv[2]));
    out.flush();
    return status;
}
