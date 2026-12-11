// What RundownTreeBaseWidget::pasteItemsAsLinkedClones writes back to the
// clipboard: the clipboard text through boost::property_tree's read_xml and
// write_xml (default settings), with each top-level <item> and each <item>
// directly inside one given a clonegroupid ("id-<n>" in walk order), as the
// original does. Also write_xml of the document as read, untouched.
//
//   ptree_write_oracle <cases>... > golden
//
// Cases are "=== name" lines followed by the document, as ptree.cases.
// Output: "name<TAB>write<TAB>text" and "name<TAB>relink<TAB>text", the text
// on one line with \n \r \t \\ \xNN escapes; "ERROR" when read_xml
// threw, "ERROR <what()>" when the walk did (no <items>).
#include <QFile>
#include <QString>
#include <QStringList>
#include <QTextStream>
#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>
#include <sstream>

using boost::property_tree::wptree;

// Copied from oracle/commands/commands_oracle.cpp, so ptree.cases reads the same.
// Escapes undone: \r \n \t \\ and \xNN for a raw byte.
static QString unescape(const QString& text)
{
    QByteArray bytes;
    const QByteArray utf8 = text.toUtf8();
    for (int i = 0; i < utf8.size(); i++)
    {
        if (utf8[i] == '\\' && i + 1 < utf8.size())
        {
            const char next = utf8[i + 1];
            if (next == 'r') { bytes += '\r'; i++; continue; }
            if (next == 'n') { bytes += '\n'; i++; continue; }
            if (next == 't') { bytes += '\t'; i++; continue; }
            if (next == '\\') { bytes += '\\'; i++; continue; }
            if (next == 'x' && i + 3 < utf8.size())
            {
                bytes += char(utf8.mid(i + 2, 2).toInt(nullptr, 16));
                i += 3;
                continue;
            }
        }
        bytes += utf8[i];
    }
    return QString::fromUtf8(bytes);
}

static QStringList lines(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
    {
        fprintf(stderr, "cannot read %s\n", qPrintable(path));
        exit(2);
    }
    QStringList result;
    for (const QByteArray& line : file.readAll().split('\n'))
        result << QString::fromUtf8(line);
    if (!result.isEmpty() && result.last().isEmpty())
        result.removeLast();
    return result;
}

// Documents in one file: "=== name" starts one, and "=== name escaped" has its
// escapes undone. The newline before the next header is not part of it.
struct Document { QString name; QString text; bool hasLine = false; };

static QList<Document> documents(const QString& path)
{
    QList<Document> docs;
    bool escaped = false;
    for (const QString& line : lines(path))
    {
        if (line.startsWith("=== "))
        {
            if (!docs.isEmpty() && escaped) docs.last().text = unescape(docs.last().text);
            QString name = line.mid(4);
            escaped = name.endsWith(" escaped");
            if (escaped) name.chop(8);
            docs.append(Document{ name, QString(""), false });
            continue;
        }
        if (docs.isEmpty()) continue;
        Document& doc = docs.last();
        if (doc.hasLine) doc.text += "\n";
        doc.text += line;
        doc.hasLine = true;
    }
    if (!docs.isEmpty() && escaped) docs.last().text = unescape(docs.last().text);
    return docs;
}

// The text as the oracle prints it: one line, escapes as `show` in golden.rs.
static QString show(const QString& text)
{
    QString shown;
    for (QChar c : text) {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else if (c.unicode() < 0x20) shown += QString("\\x%1").arg(c.unicode(), 2, 16, QChar('0'));
        else shown += c;
    }
    return shown;
}

static QString writeXml(const wptree& pt) {
    std::wstringstream o;
    boost::property_tree::xml_parser::write_xml(o, pt);
    return QString::fromStdWString(o.str());
}

static QString relink(wptree pt) {
    int cmdIndex = 0;
    for (auto& parentValue : pt.get_child(L"items")) {
        if (parentValue.first != L"item")
            continue;
        parentValue.second.put(L"clonegroupid", QString("id-%1").arg(cmdIndex).toStdWString());
        cmdIndex++;
        auto childItems = parentValue.second.get_child_optional(L"items");
        if (childItems) {
            for (auto& childValue : *childItems) {
                if (childValue.first != L"item")
                    continue;
                childValue.second.put(L"clonegroupid", QString("id-%1").arg(cmdIndex).toStdWString());
                cmdIndex++;
            }
        }
    }
    return writeXml(pt);
}

int main(int argc, char** argv) {
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    for (int a = 1; a < argc; ++a) {
        for (const Document& doc : documents(argv[a])) {
            QString write, relinked;
            try {
                std::wstringstream in;
                in << doc.text.toStdWString();
                wptree pt;
                boost::property_tree::xml_parser::read_xml(in, pt);
                write = writeXml(pt);
                try {
                    relinked = relink(pt);
                } catch (const std::exception& e) {
                    relinked = QString("ERROR ") + e.what();
                }
            } catch (const std::exception& e) {
                write = relinked = "ERROR";
            }
            out << doc.name << "\twrite\t" << show(write) << "\n";
            out << doc.name << "\trelink\t" << show(relinked) << "\n";
        }
    }
    return 0;
}
