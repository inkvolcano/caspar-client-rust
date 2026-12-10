// Rundown and preset files as older builds of the C++ client wrote them
// (work item 293).
//
//   history_oracle write <in.xml> <rundown out> <preset out>
//   history_oracle resave <in.xml> <out>
//
// Compiled by build.sh once against each release in releases.txt (its own
// Core/Commands, unmodified) and once against the current client. `write`
// opens <in.xml> the way File > Open does and writes what that release's
// File > Save and Export Preset wrote; `resave` is File > Open then File > Save
// (run by the current client's build on each old file).
//
// Only the item rows are transcribed here, from RundownTreeBaseWidget's
// readProperties/writeProperties and RundownTreeWidget::serialiseRundown (they
// have not changed in the releases listed, apart from the hard out, which is
// written when the release has it). Each command reads and writes itself with
// the release's own readProperties/writeProperties. An item type the release
// did not have is dropped on open, as that release would have dropped it.

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QString>
#include <QtCore/QXmlStreamWriter>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <sstream>

#include "Global.h"
#include "Commands/AbstractCommand.h"

// Every command class any release had; a release without the header leaves
// the type out.
#define HAS(header) __has_include(header)
#if HAS("Commands/BlendModeCommand.h")
#include "Commands/BlendModeCommand.h"
#endif
#if HAS("Commands/BrightnessCommand.h")
#include "Commands/BrightnessCommand.h"
#endif
#if HAS("Commands/ContrastCommand.h")
#include "Commands/ContrastCommand.h"
#endif
#if HAS("Commands/ClipCommand.h")
#include "Commands/ClipCommand.h"
#endif
#if HAS("Commands/ChromaCommand.h")
#include "Commands/ChromaCommand.h"
#endif
#if HAS("Commands/DeckLinkInputCommand.h")
#include "Commands/DeckLinkInputCommand.h"
#endif
#if HAS("Commands/NdiInputCommand.h")
#include "Commands/NdiInputCommand.h"
#endif
#if HAS("Commands/FileRecorderCommand.h")
#include "Commands/FileRecorderCommand.h"
#endif
#if HAS("Commands/FillCommand.h")
#include "Commands/FillCommand.h"
#endif
#if HAS("Commands/GridCommand.h")
#include "Commands/GridCommand.h"
#endif
#if HAS("Commands/GpiOutputCommand.h")
#include "Commands/GpiOutputCommand.h"
#endif
#if HAS("Commands/KeyerCommand.h")
#include "Commands/KeyerCommand.h"
#endif
#if HAS("Commands/LevelsCommand.h")
#include "Commands/LevelsCommand.h"
#endif
#if HAS("Commands/AudioCommand.h")
#include "Commands/AudioCommand.h"
#endif
#if HAS("Commands/MovieCommand.h")
#include "Commands/MovieCommand.h"
#endif
#if HAS("Commands/StillCommand.h")
#include "Commands/StillCommand.h"
#endif
#if HAS("Commands/OpacityCommand.h")
#include "Commands/OpacityCommand.h"
#endif
#if HAS("Commands/SaturationCommand.h")
#include "Commands/SaturationCommand.h"
#endif
#if HAS("Commands/TemplateCommand.h")
#include "Commands/TemplateCommand.h"
#endif
#if HAS("Commands/VolumeCommand.h")
#include "Commands/VolumeCommand.h"
#endif
#if HAS("Commands/CommitCommand.h")
#include "Commands/CommitCommand.h"
#endif
#if HAS("Commands/ImageScrollerCommand.h")
#include "Commands/ImageScrollerCommand.h"
#endif
#if HAS("Commands/SeparatorCommand.h")
#include "Commands/SeparatorCommand.h"
#endif
#if HAS("Commands/PrintCommand.h")
#include "Commands/PrintCommand.h"
#endif
#if HAS("Commands/ClearOutputCommand.h")
#include "Commands/ClearOutputCommand.h"
#endif
#if HAS("Commands/SolidColorCommand.h")
#include "Commands/SolidColorCommand.h"
#endif
#if HAS("Commands/CustomCommand.h")
#include "Commands/CustomCommand.h"
#endif
#if HAS("Commands/OscOutputCommand.h")
#include "Commands/OscOutputCommand.h"
#endif
#if HAS("Commands/PlayoutCommand.h")
#include "Commands/PlayoutCommand.h"
#endif
#if HAS("Commands/FadeToBlackCommand.h")
#include "Commands/FadeToBlackCommand.h"
#endif
#if HAS("Commands/PerspectiveCommand.h")
#include "Commands/PerspectiveCommand.h"
#endif
#if HAS("Commands/RotationCommand.h")
#include "Commands/RotationCommand.h"
#endif
#if HAS("Commands/AnchorCommand.h")
#include "Commands/AnchorCommand.h"
#endif
#if HAS("Commands/CropCommand.h")
#include "Commands/CropCommand.h"
#endif
#if HAS("Commands/HttpGetCommand.h")
#include "Commands/HttpGetCommand.h"
#endif
#if HAS("Commands/HttpPostCommand.h")
#include "Commands/HttpPostCommand.h"
#endif
#if HAS("Commands/ResetCommand.h")
#include "Commands/ResetCommand.h"
#endif
#if HAS("Commands/HtmlCommand.h")
#include "Commands/HtmlCommand.h"
#endif
#if HAS("Commands/RouteChannelCommand.h")
#include "Commands/RouteChannelCommand.h"
#endif
#if HAS("Commands/RouteVideolayerCommand.h")
#include "Commands/RouteVideolayerCommand.h"
#endif
#if HAS("Commands/GatewayCommand.h")
#include "Commands/GatewayCommand.h"
#endif
#if HAS("Commands/StopAutoLoopsCommand.h")
#include "Commands/StopAutoLoopsCommand.h"
#endif
#if HAS("Commands/ShellCommand.h")
#include "Commands/ShellCommand.h"
#endif
#if HAS("Commands/GroupCommand.h")
#include "Commands/GroupCommand.h"
#endif

using wptree = boost::property_tree::wptree;

// RundownItemFactory::createWidget, by the type text, with the colour each
// widget starts with (the release's Color:: constants in Global.h).
static AbstractCommand* createCommand(const QString& type, QString& color)
{
    color = Color::DEFAULT_TRANSPARENT_COLOR;
#define TYPE(name, Class) if (type == name) return new Class();
#if HAS("Commands/BlendModeCommand.h")
    TYPE("BLENDMODE", BlendModeCommand)
#endif
#if HAS("Commands/BrightnessCommand.h")
    TYPE("BRIGHTNESS", BrightnessCommand)
#endif
#if HAS("Commands/ContrastCommand.h")
    TYPE("CONTRAST", ContrastCommand)
#endif
#if HAS("Commands/ClipCommand.h")
    TYPE("CLIP", ClipCommand)
#endif
#if HAS("Commands/ChromaCommand.h")
    TYPE("CHROMAKEY", ChromaCommand)
#endif
#if HAS("Commands/DeckLinkInputCommand.h")
    TYPE("DECKLINKINPUT", DeckLinkInputCommand)
#endif
#if HAS("Commands/NdiInputCommand.h")
    TYPE("NDIINPUT", NdiInputCommand)
#endif
#if HAS("Commands/FileRecorderCommand.h")
    TYPE("FILERECORDER", FileRecorderCommand)
#endif
#if HAS("Commands/FillCommand.h")
    TYPE("FILL", FillCommand)
#endif
#if HAS("Commands/GridCommand.h")
    TYPE("GRID", GridCommand)
#endif
#if HAS("Commands/GpiOutputCommand.h")
    TYPE("GPIOUTPUT", GpiOutputCommand)
#endif
#if HAS("Commands/KeyerCommand.h")
    TYPE("KEYER", KeyerCommand)
#endif
#if HAS("Commands/LevelsCommand.h")
    TYPE("LEVELS", LevelsCommand)
#endif
#if HAS("Commands/AudioCommand.h")
    TYPE("AUDIO", AudioCommand)
#endif
#if HAS("Commands/MovieCommand.h")
    TYPE("MOVIE", MovieCommand)
#endif
#if HAS("Commands/StillCommand.h")
    TYPE("STILL", StillCommand)
#endif
#if HAS("Commands/OpacityCommand.h")
    TYPE("OPACITY", OpacityCommand)
#endif
#if HAS("Commands/SaturationCommand.h")
    TYPE("SATURATION", SaturationCommand)
#endif
#if HAS("Commands/TemplateCommand.h")
    TYPE("TEMPLATE", TemplateCommand)
#endif
#if HAS("Commands/VolumeCommand.h")
    TYPE("VOLUME", VolumeCommand)
#endif
#if HAS("Commands/CommitCommand.h")
    TYPE("COMMIT", CommitCommand)
#endif
#if HAS("Commands/ImageScrollerCommand.h")
    TYPE("IMAGESCROLLER", ImageScrollerCommand)
#endif
#if HAS("Commands/SeparatorCommand.h")
    if (type == "SEPARATOR") { color = Color::DEFAULT_SEPARATOR_COLOR; return new SeparatorCommand(); }
#endif
#if HAS("Commands/PrintCommand.h")
    TYPE("PRINT", PrintCommand)
#endif
#if HAS("Commands/ClearOutputCommand.h")
    TYPE("CLEAROUTPUT", ClearOutputCommand)
#endif
#if HAS("Commands/SolidColorCommand.h")
    TYPE("SOLIDCOLOR", SolidColorCommand)
#endif
#if HAS("Commands/CustomCommand.h")
    TYPE("CUSTOMCOMMAND", CustomCommand)
#endif
#if HAS("Commands/OscOutputCommand.h")
    TYPE("OSCOUTPUT", OscOutputCommand)
#endif
#if HAS("Commands/PlayoutCommand.h")
    TYPE("PLAYOUTCOMMAND", PlayoutCommand)
#endif
#if HAS("Commands/FadeToBlackCommand.h")
    TYPE("FADETOBLACK", FadeToBlackCommand)
#endif
#if HAS("Commands/PerspectiveCommand.h")
    TYPE("PERSPECTIVE", PerspectiveCommand)
#endif
#if HAS("Commands/RotationCommand.h")
    TYPE("ROTATION", RotationCommand)
#endif
#if HAS("Commands/AnchorCommand.h")
    TYPE("ANCHOR", AnchorCommand)
#endif
#if HAS("Commands/CropCommand.h")
    TYPE("CROP", CropCommand)
#endif
#if HAS("Commands/HttpGetCommand.h")
    TYPE("HTTPGET", HttpGetCommand)
#endif
#if HAS("Commands/HttpPostCommand.h")
    TYPE("HTTPPOST", HttpPostCommand)
#endif
#if HAS("Commands/ResetCommand.h")
    TYPE("RESET", ResetCommand)
#endif
#if HAS("Commands/HtmlCommand.h")
    TYPE("HTML", HtmlCommand)
#endif
#if HAS("Commands/RouteChannelCommand.h")
    TYPE("ROUTECHANNEL", RouteChannelCommand)
#endif
#if HAS("Commands/RouteVideolayerCommand.h")
    TYPE("ROUTEVIDEOLAYER", RouteVideolayerCommand)
#endif
#if HAS("Commands/GatewayCommand.h")
    if (type == "AUTOPLAYGATEWAY" || type == "FOCUSGATEWAY" || type == "COMMANDGATEWAY")
    {
        color = type == "AUTOPLAYGATEWAY" ? Color::DEFAULT_AUTOPLAYGATEWAY_COLOR
              : type == "FOCUSGATEWAY"  ? Color::DEFAULT_FOCUSGATEWAY_COLOR
                                        : Color::DEFAULT_COMMANDGATEWAY_COLOR;
        return new GatewayCommand();
    }
#endif
#if HAS("Commands/StopAutoLoopsCommand.h")
    TYPE("STOPAUTOLOOPS", StopAutoLoopsCommand)
#endif
#if HAS("Commands/ShellCommand.h")
    TYPE("SHELLCOMMAND", ShellCommand)
#endif
#if HAS("Commands/GroupCommand.h")
    TYPE("GROUP", GroupCommand)
#endif
#undef TYPE
    return nullptr;
}

struct Row
{
    QString type, deviceName, label, name, color, timecode;
    AbstractCommand* command = nullptr;
    bool expanded = false;
    QList<Row*> children;
};

static Row* readRow(wptree& pt)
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
        delete row;
        return nullptr;
    }
    row->command->readProperties(pt);
    if (row->type == "MOVIE")
    {
        row->color = QString::fromStdWString(pt.get(L"color", Color::DEFAULT_TRANSPARENT_COLOR.toStdWString()));
        row->timecode = QString::fromStdWString(pt.get(L"timecode", L""));
    }
    else if (pt.count(L"color") > 0)
    {
        row->color = QString::fromStdWString(pt.get<std::wstring>(L"color"));
    }
    return row;
}

// pasteXml's three levels: top, inside a group, inside a group in a group.
static void readItems(wptree& items, QList<Row*>& into, int depth)
{
    for (auto& value : items)
    {
        if (value.first != L"item")
            continue;
        Row* row = readRow(value.second);
        if (row == nullptr)
            continue;
        into << row;
        if (row->type == "GROUP")
        {
            row->expanded = value.second.get(L"expanded", false);
            if (depth < 2 && value.second.count(L"items") > 0)
                readItems(value.second.get_child(L"items"), row->children, depth + 1);
        }
    }
}

static void writeRow(Row* row, QXmlStreamWriter& writer)
{
    writer.writeStartElement("item");
    writer.writeTextElement("type", row->type);
    if (row->type == "GROUP")
    {
        writer.writeTextElement("label", row->label);
        writer.writeTextElement("expanded", row->expanded ? "true" : "false");
        row->command->writeProperties(writer);
        writer.writeTextElement("color", row->color);
        writer.writeStartElement("items");
        for (Row* child : row->children)
            writeRow(child, writer);
        writer.writeEndElement();
    }
    else
    {
        writer.writeTextElement("devicename", row->deviceName);
        writer.writeTextElement("label", row->label);
        writer.writeTextElement("name", row->name);
        row->command->writeProperties(writer);
        writer.writeTextElement("color", row->color);
        if (row->type == "MOVIE")
            writer.writeTextElement("timecode", row->timecode);
    }
    writer.writeEndElement();
}

struct Document
{
    bool allowRemote = false;
    QString hardOut;
    QList<Row*> rows;
};

// RundownTreeWidget::openRundown: text mode, UTF-8, no byte-order mark.
static bool open(const QString& path, Document& rundown)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly | QIODevice::Text))
        return false;
    QString data = QString::fromUtf8(file.readAll());
    if (data.startsWith(QChar(0xFEFF)))
        data.remove(0, 1);
    std::wstringstream stream;
    stream << data.toStdWString();
    wptree pt;
    try
    {
        boost::property_tree::xml_parser::read_xml(stream, pt);
    }
    catch (const std::exception& e)
    {
        std::fprintf(stderr, "%s: %s\n", qPrintable(path), e.what());
        return false;
    }
    wptree& items = pt.get_child(L"items");
    if (items.count(L"allowremotetriggering") > 0)
        rundown.allowRemote = items.get(L"allowremotetriggering", false);
#if WRITES_HARD_OUT
    rundown.hardOut = QString::fromStdWString(items.get(L"hardout", L""));
#endif
    readItems(items, rundown.rows, 0);
    return true;
}

static void writeFile(const QString& path, const QByteArray& bytes)
{
    QFile file(path);
    if (!file.open(QFile::WriteOnly | QFile::Truncate))
    {
        std::fprintf(stderr, "cannot write %s\n", qPrintable(path));
        std::exit(2);
    }
    file.write(bytes);
}

// RundownTreeWidget::serialiseRundown.
static QByteArray saveRundown(const Document& rundown)
{
    QByteArray data;
    QXmlStreamWriter writer(&data);
    writer.setAutoFormatting(true);
    writer.setAutoFormattingIndent(4);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    writer.writeTextElement("allowremotetriggering", rundown.allowRemote ? "true" : "false");
#if WRITES_HARD_OUT
    if (!rundown.hardOut.isEmpty())
        writer.writeTextElement("hardout", rundown.hardOut);
#endif
    for (Row* row : rundown.rows)
        writeRow(row, writer);
    writer.writeEndElement();
    writer.writeEndDocument();
    return data;
}

// RundownTreeBaseWidget::copySelectedItems, every row selected: what Save as
// Preset stores and Export Preset writes.
static QByteArray savePreset(const Document& rundown)
{
    QByteArray data;
    QXmlStreamWriter writer(&data);
    writer.setAutoFormatting(true);
    writer.setAutoFormattingIndent(4);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    for (Row* row : rundown.rows)
        writeRow(row, writer);
    writer.writeEndElement();
    writer.writeEndDocument();
    return data;
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    const QString mode = argc > 1 ? argv[1] : QString();
    Document rundown;
    if (mode == "write" && argc == 5)
    {
        if (!open(argv[2], rundown))
            return 1;
        writeFile(argv[3], saveRundown(rundown));
        writeFile(argv[4], savePreset(rundown));
        return 0;
    }
    if (mode == "resave" && argc == 4)
    {
        if (!open(argv[2], rundown))
            return 1;
        writeFile(argv[3], saveRundown(rundown));
        return 0;
    }
    std::fprintf(stderr, "usage: history_oracle write <in> <rundown> <preset> | resave <in> <out>\n");
    return 2;
}
