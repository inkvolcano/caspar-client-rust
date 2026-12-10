// What the C++ client does to linked clones when one of them changes, driven
// from a script and printed. crates/caspar-rundown/tests/golden/clone_sync.golden
// is written by this program.
//
//   clone_sync_oracle <cases>
//
// The commands and CloneGroupRegistry are compiled unmodified from the
// original checkout, and RundownWidgetHelper::setupCloneSupport - the
// propertyChanged hook every rundown item widget installs on its command, which
// queues the group sync for the next pass of the event loop - is cut out of the
// original header by build.sh. A row here is what a rundown row holds for this
// purpose: the item widget (a plain QWidget, the timer's context and the
// propertyChanged receiver) and its command. Rows are created the way
// RundownTreeBaseWidget::readProperties creates them: the widget first, so the
// hook is in place, then command->readProperties on the <item>.
//
// A case file holds documents ("=== name"). Each line of a document is one
// step:
//
//   read <tab> <TYPE> <xml>     a row read from rundown XML (open, paste, undo):
//                               <xml> is what goes inside <item>
//   channel <row> <n>           setChannel
//   templatename <row> <text>   TemplateCommand::setTemplateName
//   templatedata <row> k=v;...  TemplateCommand::setTemplateDataModels
//   volume <row> <v>            VolumeCommand::setVolume
//   link <row> <id>             setCloneGroupId(id): what Create Linked Clone
//                               and Ctrl+drag do to the source and the copy
//   unlink <row>                setCloneGroupId(""): Unlink Clone
//   destroy <row>               the row is deleted
//   pass                        one pass of the event loop, then every row
//
// <tab> is for the port, which keeps one rundown per tab; the original's
// registry is global, so it is ignored here. Rows are numbered from 0 in the
// order they were read.

#include <QtCore/QFile>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtCore/QVariant>
#include <QtCore/QXmlStreamWriter>
#include <QtWidgets/QApplication>
#include <QtWidgets/QFrame>
#include <QtWidgets/QLabel>
#include <QtWidgets/QWidget>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <sstream>

#include "Global.h"
#include "CloneGroupRegistry.h"
#include "Commands/AbstractCommand.h"
#include "Commands/HttpGetCommand.h"
#include "Commands/MovieCommand.h"
#include "Commands/TemplateCommand.h"
#include "Commands/VolumeCommand.h"
#include "Models/KeyValueModel.h"

namespace RundownWidgetHelper
{
    // The clone badge is a QLabel on the row; what it shows is not printed.
    inline QLabel* createCloneBadge(QFrame* frameItem) { return new QLabel(frameItem); }
    inline void updateCloneBadge(QLabel*, const QString&) {}

#include "original_setup_clone_support.inc"
}

static QTextStream out(stdout);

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
    return result;
}

struct Row
{
    QString type;
    QWidget* widget = nullptr;
    QFrame* frame = nullptr;
    AbstractCommand* command = nullptr;
};

static QList<Row*> rows;

static AbstractCommand* createCommand(const QString& type)
{
    if (type == Rundown::TEMPLATE) return new TemplateCommand();
    if (type == Rundown::MOVIE) return new MovieCommand();
    if (type == Rundown::HTTPGET) return new HttpGetCommand();
    if (type == Rundown::VOLUME) return new VolumeCommand();
    return nullptr;
}

static void dump()
{
    for (int i = 0; i < rows.size(); i++)
    {
        Row* row = rows.at(i);
        if (row == nullptr)
            continue;
        QString xml;
        QXmlStreamWriter writer(&xml);
        writer.writeStartElement("item");
        row->command->writeProperties(writer);
        writer.writeEndElement();
        out << "  " << i << " " << row->type << " " << xml << "\n";
    }
}

static bool step(const QString& line)
{
    const QString op = line.section(' ', 0, 0);
    if (op == "pass")
    {
        QCoreApplication::processEvents();
        out << "pass\n";
        dump();
        return true;
    }
    if (op == "read")
    {
        Row* row = new Row();
        row->type = line.section(' ', 2, 2);
        const QString xml = "<item>" + line.section(' ', 3) + "</item>";
        row->command = createCommand(row->type);
        if (row->command == nullptr)
            return false;
        row->widget = new QWidget();
        row->frame = new QFrame(row->widget);
        RundownWidgetHelper::setupCloneSupport(row->widget, row->frame, row->command);

        std::wstringstream stream;
        stream << xml.toStdWString();
        boost::property_tree::wptree pt;
        boost::property_tree::xml_parser::read_xml(stream, pt);
        row->command->readProperties(pt.get_child(L"item"));
        rows << row;
        return true;
    }

    const int index = line.section(' ', 1, 1).toInt();
    if (index < 0 || index >= rows.size() || rows.at(index) == nullptr)
        return false;
    Row* row = rows.at(index);
    const QString arg = line.section(' ', 2);

    if (op == "channel")
        row->command->setChannel(arg.toInt());
    else if (op == "templatename")
        dynamic_cast<TemplateCommand*>(row->command)->setTemplateName(arg);
    else if (op == "templatedata")
    {
        QList<KeyValueModel> models;
        for (const QString& pair : arg.split(';'))
            models.append(KeyValueModel(pair.section('=', 0, 0), pair.section('=', 1)));
        dynamic_cast<TemplateCommand*>(row->command)->setTemplateDataModels(models);
    }
    else if (op == "volume")
        dynamic_cast<VolumeCommand*>(row->command)->setVolume(arg.toFloat());
    else if (op == "link")
        row->command->setCloneGroupId(arg);
    else if (op == "unlink")
        row->command->setCloneGroupId("");
    else if (op == "destroy")
    {
        // The widget owns the timer's context; the command goes with it.
        delete row->widget;
        delete row->command;
        delete row;
        rows[index] = nullptr;
    }
    else
        return false;
    return true;
}

static void clear()
{
    for (Row* row : rows)
    {
        if (row == nullptr)
            continue;
        delete row->widget;
        delete row->command;
        delete row;
    }
    rows.clear();
    QCoreApplication::processEvents();
}

int main(int argc, char* argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);

    if (argc < 2)
    {
        fprintf(stderr, "usage: clone_sync_oracle <cases>\n");
        return 2;
    }

    for (const QString& line : lines(QString::fromLocal8Bit(argv[1])))
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("=== "))
        {
            clear();
            out << line << "\n";
            continue;
        }
        out << "> " << line << "\n";
        if (!step(line))
            out << "bad step\n";
    }
    clear();
    out.flush();
    return 0;
}
