// The C++ client's own rundown item commands, driven from files and made to
// print what they do. The golden files of crates/caspar-commands are written by
// this program, so they state what the original does rather than what anyone
// remembers it doing.
//
//   commands_oracle ptree     <cases>   boost read_xml, the tree it builds
//   commands_oracle get       <cases>   pt.get<T>(key, default) on one value
//   commands_oracle write     <cases>   QXmlStreamWriter::writeTextElement
//   commands_oracle rundown   <cases>   open a rundown and save it again
//   commands_oracle template  <cases>   TemplateCommand::getTemplateData
//   commands_oracle color     <cases>   SolidColorCommand::getPremultipliedColor
//
// The commands, TransformData, KeyValueModel and Xml are compiled unmodified
// from the original checkout. The rundown wrapper - the <item> element with its
// type, label, colour and children - lives in widgets that cannot be built on
// their own, so `rundown` transcribes RundownTreeBaseWidget::readProperties,
// pasteXml, writeProperties and RundownTreeWidget::serialiseRundown, keeping the
// real QTreeWidget for the expanded state. Each transcribed line says where it
// comes from.

#include <QtCore/QFile>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>
#include <QtCore/QXmlStreamWriter>
#include <QtWidgets/QApplication>
#include <QtWidgets/QTreeWidget>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <functional>
#include <sstream>

#include "Global.h"
#include "RundownTiming.h"

#include "Commands/AnchorCommand.h"
#include "Commands/AudioCommand.h"
#include "Commands/BlendModeCommand.h"
#include "Commands/BrightnessCommand.h"
#include "Commands/ChromaCommand.h"
#include "Commands/ClearOutputCommand.h"
#include "Commands/ClipCommand.h"
#include "Commands/CommitCommand.h"
#include "Commands/ContrastCommand.h"
#include "Commands/CropCommand.h"
#include "Commands/CustomCommand.h"
#include "Commands/DeckLinkInputCommand.h"
#include "Commands/FadeToBlackCommand.h"
#include "Commands/FileRecorderCommand.h"
#include "Commands/FillCommand.h"
#include "Commands/GatewayCommand.h"
#include "Commands/GpiOutputCommand.h"
#include "Commands/GridCommand.h"
#include "Commands/GroupCommand.h"
#include "Commands/HtmlCommand.h"
#include "Commands/HttpGetCommand.h"
#include "Commands/HttpPostCommand.h"
#include "Commands/ImageScrollerCommand.h"
#include "Commands/KeyerCommand.h"
#include "Commands/LevelsCommand.h"
#include "Commands/MovieCommand.h"
#include "Commands/NdiInputCommand.h"
#include "Commands/OpacityCommand.h"
#include "Commands/OscOutputCommand.h"
#include "Commands/PerspectiveCommand.h"
#include "Commands/PlayoutCommand.h"
#include "Commands/PrintCommand.h"
#include "Commands/ResetCommand.h"
#include "Commands/RotationCommand.h"
#include "Commands/RouteChannelCommand.h"
#include "Commands/RouteVideolayerCommand.h"
#include "Commands/SaturationCommand.h"
#include "Commands/SeparatorCommand.h"
#include "Commands/ShellCommand.h"
#include "Commands/SolidColorCommand.h"
#include "Commands/StillCommand.h"
#include "Commands/StopAutoLoopsCommand.h"
#include "Commands/TemplateCommand.h"
#include "Commands/VolumeCommand.h"

static QTextStream out(stdout);

// Every character that could hide in a golden file made visible.
static QString show(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else if (c.unicode() < 0x20) shown += QString("\\x%1").arg(c.unicode(), 2, 16, QChar('0'));
        else shown += c;
    }
    return "[" + shown + "]";
}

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

static bool parse(const QString& xml, boost::property_tree::wptree& pt, QString& error)
{
    std::wstringstream stream;
    stream << xml.toStdWString();
    try
    {
        boost::property_tree::xml_parser::read_xml(stream, pt);
    }
    catch (const std::exception& e)
    {
        error = QString::fromUtf8(e.what());
        return false;
    }
    return true;
}

// ---------------------------------------------------------------- ptree

static void dump(const boost::property_tree::wptree& pt, int depth)
{
    for (const auto& child : pt)
    {
        out << QString(depth * 2, ' ') << show(QString::fromStdWString(child.first)) << " = "
            << show(QString::fromStdWString(child.second.data())) << "\n";
        dump(child.second, depth + 1);
    }
}

static int ptree(const QString& path)
{
    for (const Document& doc : documents(path))
    {
        out << "=== " << doc.name << "\n";
        boost::property_tree::wptree pt;
        QString error;
        if (!parse(doc.text, pt, error))
        {
            out << "error " << show(error) << "\n";
            continue;
        }
        out << "root = " << show(QString::fromStdWString(pt.data())) << "\n";
        dump(pt, 1);

        // What get() and get_child() find when a key is there more than once.
        if (pt.count(L"r") > 0)
        {
            const auto& r = pt.get_child(L"r");
            out << "first k = " << show(QString::fromStdWString(r.get(L"k", L"(none)"))) << "\n";
            out << "count k = " << r.count(L"k") << "\n";
        }
    }
    return 0;
}

// ---------------------------------------------------------------- get

template <typename T>
static QString getAs(const boost::property_tree::wptree& pt, T fallback, std::function<QString(T)> print)
{
    // With a default: the default when the text is not a T.
    QString withDefault = print(pt.get(L"v", fallback));
    // Without one: throws when the text is not a T.
    QString without;
    try { without = print(pt.get<T>(L"v")); }
    catch (const std::exception& e) { without = "throws"; }
    return withDefault + "/" + without;
}

static int get(const QString& path)
{
    for (const QString& line : lines(path))
    {
        if (line.startsWith('#')) continue;
        const QString value = unescape(line);

        boost::property_tree::wptree pt;
        pt.put(L"v", value.toStdWString());

        auto printInt = [](int v) { return QString::number(v); };
        auto printBool = [](bool v) { return QString(v ? "true" : "false"); };
        auto printFloat = [](float v) { return QString::asprintf("%.9g", double(v)); };
        auto printDouble = [](double v) { return QString::asprintf("%.17g", v); };

        out << show(value)
            << " int=" << getAs<int>(pt, -7, printInt)
            << " bool=" << getAs<bool>(pt, true, printBool)
            << " float=" << getAs<float>(pt, -7.5f, printFloat)
            << " double=" << getAs<double>(pt, -7.5, printDouble)
            << "\n";
    }
    return 0;
}

// ---------------------------------------------------------------- write

static int write(const QString& path)
{
    for (const QString& line : lines(path))
    {
        if (line.startsWith('#')) continue;
        const QString value = unescape(line);

        // To a QString, unformatted: undo snapshots and clone sync.
        QString text;
        {
            QXmlStreamWriter writer(&text);
            writer.writeStartDocument();
            writer.writeStartElement("command");
            writer.writeTextElement("t", value);
            writer.writeEndElement();
            writer.writeEndDocument();
        }

        // To bytes, formatted: a saved rundown.
        QByteArray bytes;
        {
            QXmlStreamWriter writer(&bytes);
            writer.setAutoFormatting(true);
            writer.setAutoFormattingIndent(4);
            writer.writeStartDocument();
            writer.writeStartElement("items");
            writer.writeStartElement("item");
            writer.writeTextElement("t", value);
            writer.writeStartElement("empty");
            writer.writeEndElement();
            writer.writeEndElement();
            writer.writeEndElement();
            writer.writeEndDocument();
        }

        out << show(value) << "\n  " << show(text) << "\n  " << show(QString::fromUtf8(bytes)) << "\n";
    }
    return 0;
}

// ---------------------------------------------------------------- rundown

// RundownItemFactory::createWidget, and the colour each widget's constructor
// defaults to (Rundown*Widget.h).
static AbstractCommand* createCommand(const QString& type, QString& color)
{
    color = Color::DEFAULT_TRANSPARENT_COLOR;
    if (type == Rundown::BLENDMODE) return new BlendModeCommand();
    if (type == Rundown::BRIGHTNESS) return new BrightnessCommand();
    if (type == Rundown::CONTRAST) return new ContrastCommand();
    if (type == Rundown::CLIP) return new ClipCommand();
    if (type == Rundown::CHROMAKEY) return new ChromaCommand();
    if (type == Rundown::DECKLINKINPUT) return new DeckLinkInputCommand();
    if (type == Rundown::NDIINPUT) return new NdiInputCommand();
    if (type == Rundown::FILERECORDER) return new FileRecorderCommand();
    if (type == Rundown::FILL) return new FillCommand();
    if (type == Rundown::GRID) return new GridCommand();
    if (type == Rundown::GPIOUTPUT) return new GpiOutputCommand();
    if (type == Rundown::KEYER) return new KeyerCommand();
    if (type == Rundown::LEVELS) return new LevelsCommand();
    if (type == Rundown::AUDIO) return new AudioCommand();
    if (type == Rundown::MOVIE) return new MovieCommand();
    if (type == Rundown::STILL) return new StillCommand();
    if (type == Rundown::OPACITY) return new OpacityCommand();
    if (type == Rundown::SATURATION) return new SaturationCommand();
    if (type == Rundown::TEMPLATE) return new TemplateCommand();
    if (type == Rundown::VOLUME) return new VolumeCommand();
    if (type == Rundown::COMMIT) return new CommitCommand();
    if (type == Rundown::IMAGESCROLLER) return new ImageScrollerCommand();
    if (type == Rundown::SEPARATOR) { color = Color::DEFAULT_SEPARATOR_COLOR; return new SeparatorCommand(); }
    if (type == Rundown::PRINT) return new PrintCommand();
    if (type == Rundown::CLEAROUTPUT) return new ClearOutputCommand();
    if (type == Rundown::SOLIDCOLOR) return new SolidColorCommand();
    if (type == Rundown::CUSTOMCOMMAND) return new CustomCommand();
    if (type == Rundown::OSCOUTPUT) return new OscOutputCommand();
    if (type == Rundown::PLAYOUTCOMMAND) return new PlayoutCommand();
    if (type == Rundown::FADETOBLACK) return new FadeToBlackCommand();
    if (type == Rundown::PERSPECTIVE) return new PerspectiveCommand();
    if (type == Rundown::ROTATION) return new RotationCommand();
    if (type == Rundown::ANCHOR) return new AnchorCommand();
    if (type == Rundown::CROP) return new CropCommand();
    if (type == Rundown::HTTPGET) return new HttpGetCommand();
    if (type == Rundown::HTTPPOST) return new HttpPostCommand();
    if (type == Rundown::RESET) return new ResetCommand();
    if (type == Rundown::HTML) return new HtmlCommand();
    if (type == Rundown::ROUTECHANNEL) return new RouteChannelCommand();
    if (type == Rundown::ROUTEVIDEOLAYER) return new RouteVideolayerCommand();
    if (type == Rundown::AUTOPLAYGATEWAY) { color = Color::DEFAULT_AUTOPLAYGATEWAY_COLOR; return new GatewayCommand(); }
    if (type == Rundown::FOCUSGATEWAY) { color = Color::DEFAULT_FOCUSGATEWAY_COLOR; return new GatewayCommand(); }
    if (type == Rundown::COMMANDGATEWAY) { color = Color::DEFAULT_COMMANDGATEWAY_COLOR; return new GatewayCommand(); }
    if (type == Rundown::STOPAUTOLOOPS) return new StopAutoLoopsCommand();
    if (type == Rundown::SHELLCOMMAND) return new ShellCommand();
    if (type == "GROUP") return new GroupCommand();
    return nullptr;
}

// What a row of the rundown holds: the widget's library model and colour, and
// its command.
struct Row
{
    QString type, deviceName, label, name, color, timecode;
    AbstractCommand* command = nullptr;
};

static QList<Row*> rows;

// RundownTreeBaseWidget::readProperties and each widget's readProperties.
static Row* readRow(boost::property_tree::wptree& pt)
{
    Row* row = new Row();
    row->type = QString::fromStdWString(pt.get(L"type", L""));
    if (row->type == "GROUP")
    {
        row->label = QString::fromStdWString(pt.get(L"label", L""));
    }
    else
    {
        row->deviceName = QString::fromStdWString(pt.get(L"devicename", L""));
        row->label = QString::fromStdWString(pt.get(L"label", L""));
        row->name = QString::fromStdWString(pt.get(L"name", L""));
    }

    row->command = createCommand(row->type, row->color);
    if (row->command == nullptr)
    {
        // The original dereferences the null widget here and ends; the port
        // skips the row, as pasteXml's own comment says it means to.
        delete row;
        return nullptr;
    }
    row->command->readProperties(pt);

    if (row->type == Rundown::MOVIE)
    {
        // RundownMovieWidget::readProperties
        row->color = QString::fromStdWString(pt.get(L"color", Color::DEFAULT_TRANSPARENT_COLOR.toStdWString()));
        row->timecode = QString::fromStdWString(pt.get(L"timecode", L""));
    }
    else if (pt.count(L"color") > 0)
    {
        row->color = QString::fromStdWString(pt.get<std::wstring>(L"color"));
    }

    rows << row;
    return row;
}

static Row* rowOf(QTreeWidgetItem* item)
{
    return static_cast<Row*>(item->data(0, Qt::UserRole).value<void*>());
}

static QTreeWidgetItem* itemFor(Row* row)
{
    QTreeWidgetItem* item = new QTreeWidgetItem();
    item->setData(0, Qt::UserRole, QVariant::fromValue<void*>(row));
    return item;
}

// RundownTreeBaseWidget::pasteXml with preserveCloneLinks (opening a file),
// into an empty tree with no current item: every item goes to the bottom.
static bool pasteXml(QTreeWidget& tree, const QString& xml, QString& error, bool& allowRemote)
{
    boost::property_tree::wptree pt;
    if (!parse(xml, pt, error))
        return false;
    if (pt.count(L"items") == 0)
    {
        error = "there is no <items> element, so this is not rundown data";
        return false;
    }

    if (pt.get_child(L"items").count(L"allowremotetriggering") > 0)
        allowRemote = pt.get_child(L"items").get(L"allowremotetriggering", false);

    try
    {
        for (auto& parentValue : pt.get_child(L"items"))
        {
            if (parentValue.first != L"item")
                continue;

            Row* parentRow = readRow(parentValue.second);
            if (parentRow == nullptr)
                continue;

            QTreeWidgetItem* parentItem = itemFor(parentRow);
            tree.invisibleRootItem()->addChild(parentItem);

            if (parentRow->type == "GROUP")
            {
                bool expanded = parentValue.second.get(L"expanded", false);
                parentItem->setExpanded(expanded);

                for (auto& childValue : parentValue.second.get_child(L"items"))
                {
                    if (childValue.first != L"item")
                        continue;

                    Row* childRow = readRow(childValue.second);
                    if (childRow == nullptr)
                        continue;

                    QTreeWidgetItem* childItem = itemFor(childRow);
                    parentItem->addChild(childItem);

                    if (childRow->type == "GROUP")
                    {
                        bool childExpanded = childValue.second.get(L"expanded", false);
                        childItem->setExpanded(childExpanded);

                        if (childValue.second.count(L"items") > 0)
                        {
                            for (auto& grandchildValue : childValue.second.get_child(L"items"))
                            {
                                if (grandchildValue.first != L"item")
                                    continue;

                                Row* gcRow = readRow(grandchildValue.second);
                                if (gcRow == nullptr)
                                    continue;

                                childItem->addChild(itemFor(gcRow));
                            }
                        }
                    }
                }
            }
        }
    }
    catch (const std::exception& e)
    {
        error = QString::fromUtf8(e.what());
        return false;
    }

    return true;
}

// RundownTreeBaseWidget::writeProperties and each widget's writeProperties.
static void writeRow(QTreeWidgetItem* item, QXmlStreamWriter& writer)
{
    Row* row = rowOf(item);
    if (row->type == "GROUP")
    {
        writer.writeStartElement("item");
        writer.writeTextElement("type", row->type);
        writer.writeTextElement("label", row->label);
        writer.writeTextElement("expanded", (item->isExpanded() == true ? "true" : "false"));
        row->command->writeProperties(writer);
        writer.writeTextElement("color", row->color);

        writer.writeStartElement("items");
        for (int i = 0; i < item->childCount(); i++)
            writeRow(item->child(i), writer);
        writer.writeEndElement();
        writer.writeEndElement();
    }
    else
    {
        writer.writeStartElement("item");
        writer.writeTextElement("type", row->type);
        writer.writeTextElement("devicename", row->deviceName);
        writer.writeTextElement("label", row->label);
        writer.writeTextElement("name", row->name);
        row->command->writeProperties(writer);
        writer.writeTextElement("color", row->color);
        if (row->type == Rundown::MOVIE)
            writer.writeTextElement("timecode", row->timecode);
        writer.writeEndElement();
    }
}

static int rundown(const QString& path)
{
    for (const Document& doc : documents(path))
    {
        out << "=== " << doc.name << "\n";

        QTreeWidget tree;
        QString error;
        bool allowRemote = false;
        const bool loaded = pasteXml(tree, doc.text, error, allowRemote);
        if (!loaded)
            out << "error " << show(error) << "\n";

        // RundownTreeWidget::serialiseRundown: what File > Save writes.
        QByteArray saved;
        {
            QXmlStreamWriter writer(&saved);
            writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
            writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
            writer.writeStartDocument();
            writer.writeStartElement("items");
            writer.writeTextElement("allowremotetriggering", (allowRemote == true) ? "true" : "false");
            const QString hardOut = RundownTiming::hardOutIn(doc.text);
            if (!hardOut.isEmpty())
                writer.writeTextElement("hardout", hardOut);
            for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
                writeRow(tree.invisibleRootItem()->child(i), writer);
            writer.writeEndElement();
            writer.writeEndDocument();
        }

        // RundownTreeBaseWidget::serializeTree: an undo snapshot.
        QString snapshot;
        {
            QXmlStreamWriter writer(&snapshot);
            writer.writeStartDocument();
            writer.writeStartElement("items");
            for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
                writeRow(tree.invisibleRootItem()->child(i), writer);
            writer.writeEndElement();
            writer.writeEndDocument();
        }

        out << "--- saved\n" << QString::fromUtf8(saved) << "\n--- snapshot\n" << snapshot << "\n";

        for (Row* row : rows) delete row->command;
        qDeleteAll(rows);
        rows.clear();
    }
    return 0;
}

// ---------------------------------------------------------------- template

// flags|key=value|key=value...  flags: s stored data, j json, u uppercase, 0/1/2 newline behaviour
static int templateData(const QString& path)
{
    for (const QString& line : lines(path))
    {
        if (line.startsWith('#')) continue;
        const QStringList parts = line.split('|');
        const QString flags = parts.at(0);

        TemplateCommand command;
        command.setUseStoredData(flags.contains('s'));
        command.setSendAsJson(flags.contains('j'));
        command.setUseUppercaseData(flags.contains('u'));
        if (flags.contains('0')) command.setNewlineBehavior(0);
        if (flags.contains('1')) command.setNewlineBehavior(1);
        if (flags.contains('2')) command.setNewlineBehavior(2);

        QList<KeyValueModel> models;
        for (int i = 1; i < parts.size(); i++)
        {
            const QString pair = unescape(parts.at(i));
            const int eq = pair.indexOf('=');
            models.append(KeyValueModel(pair.left(eq), pair.mid(eq + 1)));
        }
        command.setTemplateDataModels(models);

        out << line << "\n  " << show(command.getTemplateData()) << "\n";
    }
    return 0;
}

static int color(const QString& path)
{
    // Every line is a colour; colours start with '#', so there are no comments.
    for (const QString& line : lines(path))
    {
        SolidColorCommand command;
        command.setColor(unescape(line));
        out << show(unescape(line)) << " " << show(command.getPremultipliedColor()) << "\n";
    }
    return 0;
}

int main(int argc, char* argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);

    if (argc < 3)
    {
        fprintf(stderr, "usage: commands_oracle ptree|get|write|rundown|template|color <cases>\n");
        return 2;
    }

    const QString mode = argv[1];
    const QString path = QString::fromLocal8Bit(argv[2]);
    int status = 2;
    if (mode == "ptree") status = ptree(path);
    else if (mode == "get") status = get(path);
    else if (mode == "write") status = write(path);
    else if (mode == "rundown") status = rundown(path);
    else if (mode == "template") status = templateData(path);
    else if (mode == "color") status = color(path);
    out.flush();
    return status;
}
