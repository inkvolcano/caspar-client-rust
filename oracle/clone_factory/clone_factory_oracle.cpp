// Linked clones and new rows in the original's own rundowns, driven by a
// script and printed. Built by build.sh against the client's libraries
// (widgets, core, ...): the real RundownTreeWidget, RundownItemFactory,
// CloneGroupRegistry and every rundown item widget, nothing stubbed.
//
//   clone_factory_oracle --fields <item_factory.types>
//       For each type the factory knows, a new row of it as File > Save
//       writes it. gen_cases.py builds its random edits from these.
//
//   clone_factory_oracle <cases>
//       Runs the cases and prints what every open rundown holds after each
//       "pass". crates/caspar-rundown/tests/clone_factory_differential.rs
//       replays the same cases on the port and must print the same.
//
// A case starts with "=== name". Each line after it is one step:
//
//   tab <n>                 rundown tab n (made on first use) becomes the
//                           active one; the others are set inactive
//   new <TYPE>\t<device>\t<label>\t<name>\t<timecode>
//                           a Library item added to the active rundown
//                           (AddRudnownItemEvent -> insertRundownItem ->
//                           RundownItemFactory::createWidget)
//   select <row> [<row>...] the rows (top level, from 0) of the active
//                           rundown are selected, the first one current
//   clone                   Create Linked Clone
//   unlink                  Unlink Clone
//   copy                    Ctrl+C
//   paste                   Ctrl+V
//   pastelinked             Ctrl+Shift+V (Paste as Linked Clones)
//   delete                  Delete
//   edit <row> <xml>        the row's command reads <xml> (what is inside
//                           <item>) with its signals on, as an edit in the
//                           Inspector changes properties one by one. The
//                           row's own clone group id is put in first, so an
//                           edit never links or unlinks.
//   pass                    one pass of the event loop; then every tab's
//                           serializeTree()
//
// A step that would run into the original's crash in
// CloneGroupRegistry::unregisterCommand (docs/known-issues-in-cpp-client.md
// #39: a group dissolving while another group has one member left) is not
// run; "skipped (#39)" is printed instead and the port skips it too.
//
// Every UUID in the output (clone group ids, gateway ids) is replaced by
// "uuid-N", numbered in the order they first appear in the case, because the
// original makes them with QUuid::createUuid().

// The registry's groups are read (to tell when a step would run into #39)
// and emptied between cases (tearing a case down unregisters every command,
// which runs into #39 just the same). Nothing of it is changed otherwise.
#define private public
#include "CloneGroupRegistry.h"
#undef private

#include "DatabaseManager.h"
#include "EventManager.h"
#include "DeviceManager.h"
#include "GpiManager.h"
#include "Models/LibraryModel.h"
#include "Models/DeviceModel.h"
#include "Models/ConfigurationModel.h"

#include "Commands/AbstractCommand.h"
#include "Rundown/AbstractRundownWidget.h"
#include "Rundown/RundownItemFactory.h"
#include "Rundown/RundownTreeBaseWidget.h"
#include "Rundown/RundownTreeWidget.h"

#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtCore/QMetaObject>
#include <QtCore/QRegularExpression>
#include <QtCore/QSet>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtCore/QXmlStreamWriter>
#include <QtSql/QSqlDatabase>
#include <QtWidgets/QApplication>
#include <QtWidgets/QTreeWidget>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <sstream>

static QTextStream out(stdout);

static QStringList readLines(const QString& path)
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

static void settle()
{
    for (int i = 0; i < 4; i++)
    {
        QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
        QCoreApplication::processEvents();
    }
}

struct Tabs
{
    QWidget* window = nullptr;
    QMap<int, RundownTreeWidget*> tabs;
    int active = -1;

    RundownTreeWidget* activeTab() const { return tabs.value(active, nullptr); }

    RundownTreeBaseWidget* tree() const
    {
        RundownTreeWidget* tab = activeTab();
        return tab == nullptr ? nullptr : tab->treeWidget();
    }

    void activate(int n)
    {
        if (!tabs.contains(n))
        {
            RundownTreeWidget* tab = new RundownTreeWidget(window);
            tab->setGeometry(0, 0, 500, 900);
            tab->show();
            tabs.insert(n, tab);
        }
        active = n;
        for (auto it = tabs.begin(); it != tabs.end(); ++it)
            it.value()->setActive(it.key() == n);
    }

    void clear()
    {
        CloneGroupRegistry::getInstance().groups.clear();
        for (RundownTreeWidget* tab : tabs)
        {
            tab->treeWidget()->clearSelection();
            tab->treeWidget()->setCurrentItem(nullptr);
            tab->treeWidget()->removeAllItems();
        }
        settle();
        for (RundownTreeWidget* tab : tabs)
            delete tab;
        tabs.clear();
        active = -1;
        settle();
    }
};

static AbstractRundownWidget* rowWidget(RundownTreeBaseWidget* tree, int row)
{
    if (tree == nullptr || row < 0 || row >= tree->topLevelItemCount())
        return nullptr;
    return dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(tree->topLevelItem(row), 0));
}

// ------------------------------------------------------------------ #39

// unregisterCommand walks every group and dissolves each one left with one
// member, re-entering itself for that member while its own loop is still
// going. With one group to dissolve that is safe; with a second group of
// one member around, the nested call erases the node the outer loop stands
// on and the original crashes (or worse). Any step that unregisters a
// command while some group already has one member is skipped.
static bool risksIssue39()
{
    for (const auto& members : CloneGroupRegistry::getInstance().groups)
        if (members.size() == 1)
            return true;
    return false;
}

// ------------------------------------------------------------------ output

static QMap<QString, QString> uuids;

static QString normalised(QString text)
{
    static const QRegularExpression uuid(
        "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    QString result;
    qsizetype at = 0;
    auto it = uuid.globalMatch(text);
    while (it.hasNext())
    {
        const auto match = it.next();
        result += text.mid(at, match.capturedStart() - at);
        const QString found = match.captured(0);
        if (!uuids.contains(found))
            uuids.insert(found, QString("uuid-%1").arg(uuids.size() + 1));
        result += uuids.value(found);
        at = match.capturedEnd();
    }
    result += text.mid(at);
    return result;
}

static void dump(const Tabs& tabs)
{
    for (auto it = tabs.tabs.begin(); it != tabs.tabs.end(); ++it)
        out << "  tab " << it.key() << " " << normalised(it.value()->treeWidget()->serializeTree()) << "\n";
}

// ------------------------------------------------------------------ steps

// The port's deliberate difference (crates/caspar-rundown/DIFFERENCES.md, "A
// linked clone and a Ctrl+drag copy keep the whole command"): the original's
// Create Linked Clone goes through cloneItem(), which copies only some of the
// command, so the copy lost its note, story id, disabled flag, embedded
// transforms and so on until the next sync. The port copies the whole command
// but for the trigger bank and the Simple Mode slot. Here the copy is given
// the rest of the source's command the way a sync gives it (signals blocked),
// so the cases check everything else against the original. Only Create
// Linked Clone is changed; the rest is the original as it is.
static void keepTheWholeCommand(AbstractCommand* source, AbstractCommand* copy)
{
    if (source == nullptr || copy == nullptr)
        return;
    const int bank = copy->getTriggerBank();
    const int slot = copy->getSimpleModeSlot();
    QString xml;
    QXmlStreamWriter writer(&xml);
    writer.writeStartElement("item");
    source->writeProperties(writer);
    writer.writeEndElement();
    std::wstringstream stream;
    stream << xml.toStdWString();
    boost::property_tree::wptree pt;
    boost::property_tree::xml_parser::read_xml(stream, pt);
    // clone() copied the template data and HTTP rows; reading them again
    // would append them a second time (known issue #29).
    auto& item = pt.get_child(L"item");
    item.erase(L"templatedata");
    item.erase(L"httpdata");
    copy->blockSignals(true);
    copy->readProperties(item);
    copy->setTriggerBank(bank);
    copy->setSimpleModeSlot(slot);
    copy->blockSignals(false);
}

static QString step(Tabs& tabs, const QString& line)
{
    const QString op = line.section(' ', 0, 0);
    const QString rest = line.section(' ', 1);

    if (op == "pass")
    {
        settle();
        out << "pass\n";
        dump(tabs);
        return QString();
    }
    if (op == "tab")
    {
        tabs.activate(rest.toInt());
        return QString();
    }

    RundownTreeWidget* tab = tabs.activeTab();
    RundownTreeBaseWidget* tree = tabs.tree();
    if (tab == nullptr)
        return "no tab";

    if (op == "new")
    {
        const QStringList f = rest.split('\t');
        if (f.size() != 5)
            return "bad new";
        // LibraryModel(id, label, name, deviceName, type, thumbnailId, timecode)
        EventManager::getInstance().fireAddRudnownItemEvent(LibraryModel(0, f[2], f[3], f[1], f[0], 0, f[4]));
        return QString();
    }
    if (op == "select")
    {
        const QStringList rows = rest.split(' ', Qt::SkipEmptyParts);
        for (const QString& r : rows)
            if (r.toInt() < 0 || r.toInt() >= tree->topLevelItemCount())
                return "no row";
        tree->clearSelection();
        bool first = true;
        for (const QString& r : rows)
        {
            QTreeWidgetItem* item = tree->topLevelItem(r.toInt());
            if (first)
                tree->setCurrentItem(item);
            item->setSelected(true);
            first = false;
        }
        return QString();
    }
    if (op == "clone")
    {
        QTreeWidgetItem* before = tree->currentItem();
        auto* source = before == nullptr ? nullptr : dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(before, 0));
        QMetaObject::invokeMethod(tab, "createLinkedClone", Qt::DirectConnection);
        QTreeWidgetItem* after = tree->currentItem();
        auto* copy = after == nullptr ? nullptr : dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(after, 0));
        if (source != nullptr && copy != nullptr && copy != source)
            keepTheWholeCommand(source->getCommand(), copy->getCommand());
        return QString();
    }
    if (op == "copy")
    {
        tree->copySelectedItems();
        return QString();
    }
    if (op == "pastelinked")
    {
        tree->pasteAsLinkedClones();
        return QString();
    }
    if (op == "unlink" || op == "delete" || op == "paste")
    {
        if (risksIssue39())
            return "skipped (#39)";
        if (op == "unlink")
            QMetaObject::invokeMethod(tab, "unlinkClone", Qt::DirectConnection);
        else if (op == "delete")
            tree->removeSelectedItems();
        else
            tree->pasteSelectedItems(false, false);
        return QString();
    }
    if (op == "edit")
    {
        AbstractRundownWidget* widget = rowWidget(tree, rest.section(' ', 0, 0).toInt());
        if (widget == nullptr || widget->getCommand() == nullptr)
            return "no row";
        AbstractCommand* command = widget->getCommand();
        const QString xml = "<item>" + rest.section(' ', 1) + "</item>";
        try
        {
            std::wstringstream stream;
            stream << xml.toStdWString();
            boost::property_tree::wptree pt;
            boost::property_tree::xml_parser::read_xml(stream, pt);
            auto& item = pt.get_child(L"item");
            item.put(L"clonegroupid", command->getCloneGroupId().toStdWString());
            command->readProperties(item);
        }
        catch (const std::exception&)
        {
            return "edit failed";
        }
        return QString();
    }
    return "bad step";
}

static int fields(const QString& typesPath)
{
    for (const QString& type : readLines(typesPath))
    {
        if (type.isEmpty())
            continue;
        AbstractRundownWidget* widget = RundownItemFactory::getInstance().createWidget(LibraryModel(0, "", "", "", type, 0, ""));
        if (widget == nullptr || widget->getCommand() == nullptr)
        {
            out << type << " none\n";
            continue;
        }
        QString xml;
        QXmlStreamWriter writer(&xml);
        writer.writeStartElement("item");
        widget->getCommand()->writeProperties(writer);
        writer.writeEndElement();
        out << type << " " << xml << "\n";
    }
    out.flush();
    std::_Exit(0);
}

int main(int argc, char* argv[])
{
    if (argc < 2)
    {
        fprintf(stderr, "usage: %s <cases> | --fields <types>\n", argv[0]);
        return 2;
    }

    QTemporaryDir home;
    qputenv("HOME", home.path().toUtf8());
    qputenv("QT_QPA_PLATFORM", "offscreen");

    QApplication app(argc, argv);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(":memory:");
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Studio A", "127.0.0.1", 5250, "", "", "", "2.4.0",
                                                            "No", 2, "1080i5000,1080i5000", 0, 0));
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "HideWhatsNew", "true"));
    // A new movie row takes this from the settings (RundownWidgetHelper's
    // config cache, read once); "true" so that it shows.
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "UseFreezeOnLoad", "true"));
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    if (QString(argv[1]) == "--fields")
        return argc > 2 ? fields(argv[2]) : 2;

    Tabs tabs;
    QWidget window;
    window.resize(500, 900);
    tabs.window = &window;
    window.show();
    DeviceManager::getInstance().initialize();
    settle();

    for (const QString& line : readLines(QString::fromLocal8Bit(argv[1])))
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("=== "))
        {
            tabs.clear();
            uuids.clear();
            out << line << "\n";
            continue;
        }
        out << "> " << line << "\n";
        const QString problem = step(tabs, line);
        if (!problem.isEmpty())
            out << problem << "\n";
        // A crash leaves the steps before it on record.
        out.flush();
    }
    tabs.clear();
    out.flush();
    // The managers' destructors crash at exit (see oracle/visual_inspector).
    std::_Exit(0);
}
