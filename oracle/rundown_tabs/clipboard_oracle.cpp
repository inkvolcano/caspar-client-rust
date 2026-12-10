// The clipboard text of the C++ client's rundown (Copy, Cut, Save as Preset,
// Paste as Linked Clones), run on rundowns read from a file.
// crates/caspar-rundown-tabs/tests/golden/clipboard.golden is written by this
// program (work item 221).
//
//   clipboard_oracle <cases>
//
// A case is a rundown in the format of oracle/commands' `rundown` cases, under
// a header naming the operation and the rows selected, in the order the
// operator selected them (Ctrl+click):
//
//   === <name> copy|linked <row> <row> ...
//
// <row> is a position: "1" is the second top level row, "1.0" the first row
// inside it.
//
// copy: RundownTreeBaseWidget::copySelectedItems. What it leaves on the
// clipboard is also the value Save as Preset stores
// (RundownTreeWidget::saveAsPreset inserts qApp->clipboard()->text()).
// linked: copySelectedItems, then RundownTreeBaseWidget::pasteAsLinkedClones,
// which gives the copied rows clone group ids and rewrites the clipboard with
// them before pasting. The paste itself is pasteXml, checked by
// oracle/commands and oracle/rundown_diff; here it only records the text it
// was handed. Clone group ids are QUuids: they are printed as uuid-1, uuid-2...
// in order of first appearance.
//
// copySelectedItems, writeProperties and pasteAsLinkedClones are the original
// source, cut out of RundownTreeBaseWidget.cpp by build.sh unchanged. The row
// widgets' own writeProperties write the colour, and a movie its timecode
// (Rundown*Widget.cpp); OracleWidget does the same.

#define main commands_oracle_main
#include "../commands/commands_oracle.cpp"
#undef main

#include "Models/LibraryModel.h"

#include <QtCore/QPointer>
#include <QtCore/QRegularExpression>
#include <QtCore/QUuid>
#include <QtCore/QVector>
#include <QtGui/QClipboard>

// ---------------------------------------------------------------- stand-ins

class AbstractRundownWidget
{
public:
    virtual ~AbstractRundownWidget() {}
    virtual AbstractCommand* getCommand() = 0;
    virtual LibraryModel* getLibraryModel() = 0;
    virtual void writeProperties(QXmlStreamWriter& writer) = 0;
    virtual bool isGroup() const = 0;
};

class OracleWidget : public QWidget, public AbstractRundownWidget
{
public:
    OracleWidget(const LibraryModel& model, AbstractCommand* command, const QString& color, const QString& timecode)
        : model(model), command(command), color(color), timecode(timecode) {}
    ~OracleWidget() override { delete command; }

    AbstractCommand* getCommand() override { return command; }
    LibraryModel* getLibraryModel() override { return &model; }
    void writeProperties(QXmlStreamWriter& writer) override
    {
        writer.writeTextElement("color", color);
        if (model.getType() == Rundown::MOVIE)
            writer.writeTextElement("timecode", model.getTimecode());
    }
    bool isGroup() const override { return model.getType() == "GROUP"; }

    LibraryModel model;
    AbstractCommand* command;
    QString color;
    QString timecode;
};

static QString pastedText;

class RundownTreeBaseWidget : public QTreeWidget
{
public:
    static bool s_isCutOperation;
    static QVector<QPointer<AbstractCommand>> s_copiedCommands;

    void writeProperties(QTreeWidgetItem* item, QXmlStreamWriter& writer) const;
    bool copySelectedItems();
    bool pasteAsLinkedClones();

    // pasteXml is checked elsewhere; the text it is handed is the result.
    bool pasteSelectedItems(bool, bool)
    {
        pastedText = qApp->clipboard()->text();
        return true;
    }
};

bool RundownTreeBaseWidget::s_isCutOperation = false;
QVector<QPointer<AbstractCommand>> RundownTreeBaseWidget::s_copiedCommands = {};

#include "original_clipboard.inc"

// ---------------------------------------------------------------- driving

static void attachWidgets(QTreeWidget& tree, QTreeWidgetItem* parent)
{
    for (int i = 0; i < parent->childCount(); i++)
    {
        QTreeWidgetItem* item = parent->child(i);
        Row* row = rowOf(item);
        LibraryModel model(0, row->label, row->name, row->deviceName, row->type, 0, row->timecode);
        tree.setItemWidget(item, 0, new OracleWidget(model, row->command, row->color, row->timecode));
        row->command = nullptr;
        attachWidgets(tree, item);
    }
}

static QTreeWidgetItem* itemAt(QTreeWidget& tree, const QString& path)
{
    QTreeWidgetItem* item = tree.invisibleRootItem();
    for (const QString& index : path.split('.'))
        item = item ? item->child(index.toInt()) : nullptr;
    return item;
}

// QUuids in order of first appearance.
static QString masked(QString text, QStringList& seen)
{
    static const QRegularExpression uuid("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    QRegularExpressionMatchIterator it = uuid.globalMatch(text);
    while (it.hasNext())
    {
        QString id = it.next().captured(0);
        if (!seen.contains(id))
            seen << id;
    }
    for (int i = 0; i < seen.size(); i++)
        text.replace(seen.at(i), QString("uuid-%1").arg(i + 1));
    return text;
}

static void listCloneIds(QTreeWidget& tree, QTreeWidgetItem* parent, const QString& prefix, QStringList& seen)
{
    for (int i = 0; i < parent->childCount(); i++)
    {
        QTreeWidgetItem* item = parent->child(i);
        QString path = prefix.isEmpty() ? QString::number(i) : prefix + "." + QString::number(i);
        AbstractRundownWidget* widget = dynamic_cast<AbstractRundownWidget*>(tree.itemWidget(item, 0));
        out << "source " << path << " " << masked(widget->getCommand()->getCloneGroupId(), seen) << "\n";
        listCloneIds(tree, item, path, seen);
    }
}

int main(int argc, char* argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);

    if (argc < 2)
    {
        fprintf(stderr, "usage: clipboard_oracle <cases>\n");
        return 2;
    }

    for (const Document& doc : documents(QString::fromLocal8Bit(argv[1])))
    {
        QStringList header = doc.name.split(' ', Qt::SkipEmptyParts);
        const QString op = header.value(1);
        out << "=== " << doc.name << "\n";

        // Never deleted: deleting a command that is in a clone group can
        // recurse until the stack runs out in the original
        // (CloneGroupRegistry::unregisterCommand, known C++ bug #39).
        RundownTreeBaseWidget& tree = *new RundownTreeBaseWidget;
        tree.setSelectionMode(QAbstractItemView::ExtendedSelection);
        QString error;
        bool allowRemote = false;
        if (!pasteXml(tree, doc.text, error, allowRemote))
        {
            out << "error " << show(error) << "\n";
            continue;
        }
        attachWidgets(tree, tree.invisibleRootItem());
        for (int i = 2; i < header.size(); i++)
        {
            QTreeWidgetItem* item = itemAt(tree, header.at(i));
            if (item == nullptr)
            {
                fprintf(stderr, "%s: no row %s\n", qPrintable(doc.name), qPrintable(header.at(i)));
                return 2;
            }
            item->setSelected(true);
        }

        qApp->clipboard()->setText(QString("not rundown data"));
        pastedText.clear();
        QStringList seen;
        if (op == "copy")
        {
            tree.copySelectedItems();
            out << "--- clipboard\n" << masked(qApp->clipboard()->text(), seen) << "\n";
        }
        else if (op == "linked")
        {
            tree.copySelectedItems();
            bool pasted = tree.pasteAsLinkedClones();
            out << "pasted " << (pasted ? "true" : "false") << "\n";
            listCloneIds(tree, tree.invisibleRootItem(), QString(), seen);
            out << "--- linked\n" << masked(pastedText, seen) << "\n";
        }
        else
        {
            fprintf(stderr, "unknown operation %s\n", qPrintable(op));
            return 2;
        }

        RundownTreeBaseWidget::s_copiedCommands.clear();
        rows.clear();
    }
    out.flush();
    return 0;
}
