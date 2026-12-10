// Absorb Transforms and Extract Transforms of the C++ client, run on rundowns
// read from a file. crates/caspar-rundown/tests/golden/transforms.golden is
// written by this program.
//
//   transforms_oracle <cases>
//
// A case is a rundown in the format of oracle/commands' `rundown` cases, under
// a header naming the operation and the current row:
//
//   === <name> absorb|extract <row>
//
// <row> is the current item's position: "1" is the second top level row,
// "1.0" the first row inside it, "-" no current item.
//
// The two functions and getTransformFromCommand are the original source, cut
// out of RundownTreeWidget.cpp by build.sh into original_transforms.inc and
// compiled here unchanged. The original commands do the work; what this file
// supplies is the part of the widget world those functions touch: the tree
// (a real QTreeWidget), a row widget holding a library model and a command,
// the item factory, and the status bar event. Reading and writing the rundown
// reuses oracle/commands, which transcribes RundownTreeBaseWidget's
// readProperties and writeProperties.

#define main commands_oracle_main
#include "../commands/commands_oracle.cpp"
#undef main

#include "Models/LibraryModel.h"

// ---------------------------------------------------------------- stand-ins

// Events/StatusbarEvent.h and EventManager::fireStatusbarEvent.
class StatusbarEvent
{
public:
    explicit StatusbarEvent(const QString& message) : message(message) {}
    QString message;
};

static QStringList statusMessages;

class EventManager
{
public:
    static EventManager& getInstance()
    {
        static EventManager instance;
        return instance;
    }
    void fireStatusbarEvent(const StatusbarEvent& event) { statusMessages << event.message; }
};

// The part of AbstractRundownWidget the two functions call.
class AbstractRundownWidget
{
public:
    virtual ~AbstractRundownWidget() {}
    virtual AbstractCommand* getCommand() = 0;
    virtual LibraryModel* getLibraryModel() = 0;
    virtual void setInGroup(bool inGroup) = 0;
    virtual void setCompactView(bool compactView) = 0;
};

// A row widget: its library model, colour and command (Rundown*Widget).
class OracleWidget : public QWidget, public AbstractRundownWidget
{
public:
    OracleWidget(const LibraryModel& model, AbstractCommand* command, const QString& color, const QString& timecode)
        : model(model), command(command), color(color), timecode(timecode) {}
    ~OracleWidget() override { delete command; }

    AbstractCommand* getCommand() override { return command; }
    LibraryModel* getLibraryModel() override { return &model; }
    void setInGroup(bool) override {}
    void setCompactView(bool) override {}

    LibraryModel model;
    AbstractCommand* command;
    QString color;
    QString timecode;
};

// RundownItemFactory::createWidget: the widget for the type, with the
// command's defaults and the colour the widget's constructor defaults to.
class RundownItemFactory
{
public:
    static RundownItemFactory& getInstance()
    {
        static RundownItemFactory instance;
        return instance;
    }
    AbstractRundownWidget* createWidget(const LibraryModel& model)
    {
        QString color = Color::DEFAULT_TRANSPARENT_COLOR;
        AbstractCommand* command = createCommand(model.getType(), color);
        return new OracleWidget(model, command, color, "");
    }
};

// RundownTreeBaseWidget, as far as the two functions use it.
class OracleTree : public QTreeWidget
{
public:
    void updateAllGroupWidgets() {}
    bool getCompactView() const { return false; }
    void doItemsLayout() { QTreeWidget::doItemsLayout(); }
};

class RundownTreeWidget
{
public:
    bool active = true;
    OracleTree* treeWidgetRundown = nullptr;

    void absorbTransforms();
    void extractTransforms();
};

#include "original_transforms.inc"

// ---------------------------------------------------------------- driving

// Every row read by pasteXml gets the widget its type's widget would be.
static void attachWidgets(OracleTree& tree, QTreeWidgetItem* parent)
{
    for (int i = 0; i < parent->childCount(); i++)
    {
        QTreeWidgetItem* item = parent->child(i);
        Row* row = rowOf(item);
        LibraryModel model(0, row->label, row->name, row->deviceName, row->type, 0, row->timecode);
        // The widget owns the command from here on.
        tree.setItemWidget(item, 0, new OracleWidget(model, row->command, row->color, row->timecode));
        row->command = nullptr;
        attachWidgets(tree, item);
    }
}

// writeRow of oracle/commands, reading the widget instead of the Row.
static void writeWidgetRow(OracleTree& tree, QTreeWidgetItem* item, QXmlStreamWriter& writer)
{
    OracleWidget* widget = dynamic_cast<OracleWidget*>(tree.itemWidget(item, 0));
    const LibraryModel& model = widget->model;
    if (model.getType() == "GROUP")
    {
        writer.writeStartElement("item");
        writer.writeTextElement("type", model.getType());
        writer.writeTextElement("label", model.getLabel());
        writer.writeTextElement("expanded", (item->isExpanded() == true ? "true" : "false"));
        widget->command->writeProperties(writer);
        writer.writeTextElement("color", widget->color);

        writer.writeStartElement("items");
        for (int i = 0; i < item->childCount(); i++)
            writeWidgetRow(tree, item->child(i), writer);
        writer.writeEndElement();
        writer.writeEndElement();
    }
    else
    {
        writer.writeStartElement("item");
        writer.writeTextElement("type", model.getType());
        writer.writeTextElement("devicename", model.getDeviceName());
        writer.writeTextElement("label", model.getLabel());
        writer.writeTextElement("name", model.getName());
        widget->command->writeProperties(writer);
        writer.writeTextElement("color", widget->color);
        if (model.getType() == Rundown::MOVIE)
            writer.writeTextElement("timecode", widget->timecode);
        writer.writeEndElement();
    }
}

static QTreeWidgetItem* itemAt(OracleTree& tree, const QString& path)
{
    if (path == "-")
        return nullptr;
    QTreeWidgetItem* item = tree.invisibleRootItem();
    for (const QString& index : path.split('.'))
        item = item->child(index.toInt());
    return item;
}

int main(int argc, char* argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);

    if (argc < 2)
    {
        fprintf(stderr, "usage: transforms_oracle <cases>\n");
        return 2;
    }

    for (const Document& doc : documents(QString::fromLocal8Bit(argv[1])))
    {
        const QStringList header = doc.name.split(' ');
        const QString op = header.value(1);
        const QString path = header.value(2);
        out << "=== " << doc.name << "\n";

        OracleTree tree;
        QString error;
        bool allowRemote = false;
        if (!pasteXml(tree, doc.text, error, allowRemote))
        {
            out << "error " << show(error) << "\n";
            continue;
        }
        attachWidgets(tree, tree.invisibleRootItem());
        tree.setCurrentItem(itemAt(tree, path));

        RundownTreeWidget widget;
        widget.treeWidgetRundown = &tree;
        statusMessages.clear();
        if (op == "absorb")
            widget.absorbTransforms();
        else if (op == "extract")
            widget.extractTransforms();
        else
        {
            fprintf(stderr, "unknown operation %s\n", qPrintable(op));
            return 2;
        }

        for (const QString& message : statusMessages)
            out << "status " << show(message) << "\n";

        // serialiseRundown, as in oracle/commands.
        QByteArray saved;
        {
            QXmlStreamWriter writer(&saved);
            writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
            writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
            writer.writeStartDocument();
            writer.writeStartElement("items");
            writer.writeTextElement("allowremotetriggering", (allowRemote == true) ? "true" : "false");
            for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
                writeWidgetRow(tree, tree.invisibleRootItem()->child(i), writer);
            writer.writeEndElement();
            writer.writeEndDocument();
        }
        out << "--- saved\n" << QString::fromUtf8(saved) << "\n";

        qDeleteAll(rows);
        rows.clear();
    }
    out.flush();
    return 0;
}
