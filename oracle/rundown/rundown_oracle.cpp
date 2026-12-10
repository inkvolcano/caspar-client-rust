// Writes the rundown file compatibility corpus of crates/caspar-commands
// (tests/compat) with the original client's own code.
//
//   rundown_oracle <seeds> <out dir>
//
// Every file in the corpus is something the C++ client wrote: a document is
// opened the way File > Open opens one and saved the way File > Save saves
// one, so the bytes are the original's. What goes in is chosen so that every
// property of every one of the 46 item types (45 commands and the group) is
// set to something other than its default:
//
//   1. a seed per type: the base properties every command has and the
//      elements only written when set (transforms, template data, HTTP data,
//      watch folders...), from <seeds>;
//   2. then every value the seeded item writes that is still its default is
//      changed, one at a time, to the first candidate the original keeps
//      (a value it ignores or refuses is not taken).
//
// Two variants of each type are written: A (non-default values) and B (other
// values: precision, whitespace and control characters). coverage.txt lists
// every property of every type with its default and both written values.
//
// The command classes, TransformData, KeyValueModel, Xml and RundownTiming
// are the original's, compiled unmodified; the row wrapper and pasteXml are
// the transcriptions in oracle/commands/commands_oracle.cpp, included here.
// What this file transcribes on top says where each piece comes from.

#define main commands_oracle_main
#include "../commands/commands_oracle.cpp"
#undef main

#include "AutoSaveNaming.h"

#include <QtCore/QCryptographicHash>
#include <QtCore/QDir>
#include <QtCore/QRegularExpression>

#include <boost/property_tree/xml_parser.hpp>

using wptree = boost::property_tree::wptree;

static QString outDir;
static QStringList manifest;
static int failures = 0;

static void fail(const QString& what)
{
    fprintf(stderr, "FAIL %s\n", qPrintable(what));
    failures++;
}

static void writeFile(const QString& relative, const QByteArray& bytes)
{
    const QString path = outDir + "/" + relative;
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (!file.open(QFile::WriteOnly | QFile::Truncate))
    {
        fprintf(stderr, "cannot write %s\n", qPrintable(path));
        exit(2);
    }
    file.write(bytes);
}

static QByteArray readFile(const QString& relative)
{
    QFile file(outDir + "/" + relative);
    file.open(QFile::ReadOnly);
    return file.readAll();
}

// ---------------------------------------------------------------- the client's file paths

// RundownTreeWidget::openRundown: the file in text mode, as UTF-8, without a
// byte-order mark.
static QString openText(const QString& relative)
{
    QFile file(outDir + "/" + relative);
    if (!file.open(QFile::ReadOnly | QIODevice::Text))
        return QString();
    QString data = QString::fromUtf8(file.readAll());
    if (data.startsWith(QChar(0xFEFF)))
        data.remove(0, 1);
    return data;
}

// What one open rundown tab holds.
struct Opened
{
    QTreeWidget* tree = nullptr;
    bool allowRemote = false;
    QString hardOut;
    QString error;
    bool loaded = false;
};

// The end of RundownTreeBaseWidget::pasteXml: a bank number arriving on a
// pasted row is taken if nobody holds it and cleared if someone else does,
// top-level rows and their children only. TriggerBankRegistry::assign ignores
// banks outside 1..BANK_COUNT, so those are never cleared. A fresh client:
// nothing is held when the file opens.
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

// openRundown after the text is read: pasteXml with preserveCloneLinks into an
// empty tab, then the hard out from the text.
static Opened openData(const QString& data)
{
    Opened opened;
    opened.tree = new QTreeWidget();
    opened.loaded = pasteXml(*opened.tree, data, opened.error, opened.allowRemote);
    // pasteXml returns before settling banks when it fails part-way.
    if (opened.loaded)
        settleBanks(*opened.tree);
    opened.hardOut = RundownTiming::hardOutIn(data);
    return opened;
}

static void writeRows(QTreeWidget& tree, QXmlStreamWriter& writer)
{
    for (int i = 0; i < tree.invisibleRootItem()->childCount(); i++)
        writeRow(tree.invisibleRootItem()->child(i), writer);
}

// RundownTreeWidget::serialiseRundown.
static QByteArray save(const Opened& opened)
{
    QByteArray data;
    QXmlStreamWriter writer(&data);
    writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
    writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    writer.writeTextElement("allowremotetriggering", (opened.allowRemote == true) ? "true" : "false");
    if (!opened.hardOut.isEmpty())
        writer.writeTextElement("hardout", opened.hardOut);
    writeRows(*opened.tree, writer);
    writer.writeEndElement();
    writer.writeEndDocument();
    return data;
}

// RundownTreeBaseWidget::copySelectedItems: what Save as Preset stores.
static QString copyItems(const QList<QTreeWidgetItem*>& selected)
{
    QString data;
    QXmlStreamWriter writer(&data);
    writer.setAutoFormatting(XmlFormatting::ENABLE_FORMATTING);
    writer.setAutoFormattingIndent(XmlFormatting::NUMBER_OF_SPACES);
    writer.writeStartDocument();
    writer.writeStartElement("items");
    for (QTreeWidgetItem* item : selected)
        writeRow(item, writer);
    writer.writeEndElement();
    writer.writeEndDocument();
    return data;
}

// LibraryWidget::exportPreset.
static void exportPreset(const QString& relative, const QString& data)
{
    const QString path = outDir + "/" + relative;
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (file.exists())
        file.remove();
    if (file.open(QFile::WriteOnly))
    {
        if (!data.isEmpty())
        {
            QTextStream stream(&file);
            stream << data;
        }
        file.close();
    }
}

// LibraryWidget::importPreset: what the preset table holds after importing.
static QString importPreset(const QString& relative)
{
    QFile file(outDir + "/" + relative);
    if (!file.open(QFile::ReadOnly | QIODevice::Text))
        return QString();
    const QString& data = file.readAll();
    return data;
}

// RundownTreeWidget::autoSaveTo: the marker line, then the rundown unchanged.
static QByteArray autoSavePayload(const QString& activeRundown, const QByteArray& rundown)
{
    QByteArray payload;
    payload.append(AutoSaveNaming::marker());
    payload.append(activeRundown.toUtf8().toPercentEncoding());
    payload.append(" -->\n");
    payload.append(rundown);
    return payload;
}

// RundownTreeWidget::openAutoSaveCopy: the marker line dropped, the rest
// opened as a file (through a scratch copy, so in text mode).
static Opened openAutoSave(const QString& relative)
{
    QByteArray content = readFile(relative);
    if (content.startsWith(AutoSaveNaming::marker()))
    {
        const int newline = content.indexOf('\n');
        content = content.mid(newline + 1);
    }
    const QString scratch = relative + ".restoring";
    writeFile(scratch, content);
    const QString data = openText(scratch);
    QFile::remove(outDir + "/" + scratch);
    return openData(data);
}

static void release(Opened& opened)
{
    delete opened.tree;
    opened.tree = nullptr;
}

// A file the client saved opens and saves to the same bytes again.
static void checkSaveIsStable(const QString& relative)
{
    Opened again = openData(openText(relative));
    if (!again.loaded)
        fail(relative + ": does not open again: " + again.error);
    else if (save(again) != readFile(relative))
        fail(relative + ": saving it again changes it");
    release(again);
}

// Saves a document as File > Save would after opening it, and records it.
static void saveRundown(const QString& relative, const QString& document)
{
    Opened opened = openData(document);
    if (!opened.loaded)
        fail(relative + ": the generated document does not open: " + opened.error);
    writeFile(relative, save(opened));
    release(opened);
    checkSaveIsStable(relative);
    manifest << "rundown\t" + relative;
}

// ---------------------------------------------------------------- trees

// A leaf's place in an item: element names, each with its index among
// same-named siblings.
using Path = QList<QPair<std::wstring, int>>;

static QString pathText(const Path& path)
{
    QStringList parts;
    for (const auto& step : path)
        parts << QString::fromStdWString(step.first) + (step.second > 0 ? QString("[%1]").arg(step.second) : QString());
    return parts.join('/');
}

static void leaves(const wptree& pt, Path prefix, QList<Path>& result)
{
    QMap<std::wstring, int> seen;
    for (const auto& child : pt)
    {
        Path path = prefix;
        path << qMakePair(child.first, seen[child.first]++);
        if (child.first == L"<xmlattr>" || child.first == L"<xmlcomment>")
            continue;
        if (child.second.empty())
            result << path;
        else
            leaves(child.second, path, result);
    }
}

static wptree* find(wptree& pt, const Path& path)
{
    wptree* at = &pt;
    for (const auto& step : path)
    {
        int index = 0;
        wptree* next = nullptr;
        for (auto& child : *at)
        {
            if (child.first != step.first)
                continue;
            if (index++ == step.second)
            {
                next = &child.second;
                break;
            }
        }
        if (next == nullptr)
            return nullptr;
        at = next;
    }
    return at;
}

static bool valueAt(const wptree& pt, const Path& path, QString& value)
{
    wptree* at = find(const_cast<wptree&>(pt), path);
    if (at == nullptr)
        return false;
    value = QString::fromStdWString(at->data());
    return true;
}

static QString xmlOf(const wptree& pt)
{
    std::wostringstream stream;
    boost::property_tree::xml_parser::write_xml(stream, pt);
    return QString::fromStdWString(stream.str());
}

// One item read the way pasteXml reads it and written the way a snapshot
// writes it, parsed back into a tree. A group gets the rows it was given.
static bool roundTrip(const wptree& item, wptree& written)
{
    const int before = rows.size();
    wptree items;
    items.add_child(L"items.item", item);
    Opened opened = openData(xmlOf(items));
    const bool ok = opened.loaded && opened.tree->invisibleRootItem()->childCount() == 1;
    if (ok)
    {
        QString xml;
        QXmlStreamWriter writer(&xml);
        writer.writeStartDocument();
        writer.writeStartElement("items");
        writeRows(*opened.tree, writer);
        writer.writeEndElement();
        writer.writeEndDocument();
        QString error;
        wptree pt;
        parse(xml, pt, error);
        written = pt.get_child(L"items.item");
    }
    while (rows.size() > before)
    {
        Row* row = rows.takeLast();
        delete row->command;
        delete row;
    }
    release(opened);
    return ok;
}

// ---------------------------------------------------------------- generating items

static const QStringList CANDIDATES_A_NUMBER = { "0.375", "7", "2", "1" };
static const QStringList CANDIDATES_A_TEXT = {
    QString::fromUtf8("Ünï & <ok> \"q\" 'a' \xF0\x9F\x8E\xAC"), "PUSH", "Linear", "#FF8C00", "12:00:00" };
static const QStringList CANDIDATES_B_NUMBER = { "1234.5678", "-3", "5", "3" };
static const QStringList CANDIDATES_B_TEXT = { "  spaced  ", "line one\nline two\ttab\r\nend", "]]> &amp; done" };

static bool isNumber(const QString& text)
{
    static const QRegularExpression number("^-?[0-9]+(\\.[0-9]+)?(e[-+]?[0-9]+)?$");
    return number.match(text).hasMatch();
}

struct Property { QString path, defaultValue, a, b; };
static QMap<QString, QList<Property>> coverage;

static QStringList candidatesFor(const QString& value, bool variantB)
{
    if (value == "true") return variantB ? QStringList() : QStringList{ "false" };
    if (value == "false") return variantB ? QStringList() : QStringList{ "true" };
    if (isNumber(value)) return variantB ? CANDIDATES_B_NUMBER : CANDIDATES_A_NUMBER;
    return variantB ? CANDIDATES_B_TEXT : CANDIDATES_A_TEXT;
}

// The item of one type with every leaf moved off its default where the
// original lets it be (A), or onto the B values (B).
static wptree generate(const QString& type, const wptree& seeded, const wptree& defaults, bool variantB)
{
    wptree current = seeded;
    QList<Path> paths;
    leaves(seeded, Path(), paths);
    for (const Path& path : paths)
    {
        const std::wstring head = path.first().first;
        if (head == L"type" || head == L"items" || head == L"expanded")
            continue;
        QString now, fallback;
        valueAt(seeded, path, now);
        const bool hasDefault = valueAt(defaults, path, fallback);
        // A: already off its default (or only there because a seed put it
        // there) is good as it is.
        if (!variantB && (!hasDefault || now != fallback))
            continue;
        for (const QString& candidate : candidatesFor(now, variantB))
        {
            wptree trial = current;
            find(trial, path)->put_value(candidate.toStdWString());
            wptree written;
            QString result;
            if (!roundTrip(trial, written) || !valueAt(written, path, result))
                continue;
            if (result == now || (hasDefault && result == fallback))
                continue;
            find(current, path)->put_value(candidate.toStdWString());
            break;
        }
    }
    wptree written;
    if (!roundTrip(current, written))
        fail(type + ": the generated item does not read");
    return written;
}

// ---------------------------------------------------------------- seeds

static QMap<QString, QString> seeds;
static QList<Document> edited;

static wptree parseItem(const QString& xml)
{
    QString error;
    wptree pt;
    if (!parse("<item>" + xml + "</item>", pt, error))
    {
        fprintf(stderr, "bad seed: %s\n%s\n", qPrintable(error), qPrintable(xml));
        exit(2);
    }
    return pt.get_child(L"item");
}

static QStringList allTypes()
{
    return { Rundown::BLENDMODE, Rundown::BRIGHTNESS, Rundown::CONTRAST, Rundown::CLIP, Rundown::CHROMAKEY,
             Rundown::DECKLINKINPUT, Rundown::NDIINPUT, Rundown::FILERECORDER, Rundown::FILL, Rundown::GRID,
             Rundown::GPIOUTPUT, Rundown::KEYER, Rundown::LEVELS, Rundown::AUDIO, Rundown::MOVIE, Rundown::STILL,
             Rundown::OPACITY, Rundown::SATURATION, Rundown::TEMPLATE, Rundown::VOLUME, Rundown::COMMIT,
             Rundown::IMAGESCROLLER, Rundown::SEPARATOR, Rundown::PRINT, Rundown::CLEAROUTPUT, Rundown::SOLIDCOLOR,
             Rundown::CUSTOMCOMMAND, Rundown::OSCOUTPUT, Rundown::PLAYOUTCOMMAND, Rundown::FADETOBLACK,
             Rundown::PERSPECTIVE, Rundown::ROTATION, Rundown::ANCHOR, Rundown::CROP, Rundown::HTTPGET,
             Rundown::HTTPPOST, Rundown::RESET, Rundown::HTML, Rundown::ROUTECHANNEL, Rundown::ROUTEVIDEOLAYER,
             Rundown::AUTOPLAYGATEWAY, Rundown::FOCUSGATEWAY, Rundown::COMMANDGATEWAY, Rundown::STOPAUTOLOOPS,
             Rundown::SHELLCOMMAND, "GROUP" };
}

// The seed of a type, or of one of its extra variants ("GROUP+dropdown"):
// the base properties, then the type's own.
static QString seedFor(const QString& type, const QString& variant = QString())
{
    QString base = seeds.value("*");
    base.replace("%TYPE%", type.toLower());
    return "<type>" + type + "</type>" + base + seeds.value(variant.isEmpty() ? type : variant);
}

struct Generated { wptree defaults, a, b; QList<wptree> more; };

static Generated generateType(const QString& type)
{
    Generated g;
    roundTrip(parseItem("<type>" + type + "</type>" + (type == "GROUP" ? "<items/>" : "")), g.defaults);
    wptree seeded;
    if (!roundTrip(parseItem(seedFor(type) + (type == "GROUP" ? "<items/>" : "")), seeded))
        fail(type + ": the seed does not read");
    g.a = generate(type, seeded, g.defaults, false);
    g.b = generate(type, g.a, g.defaults, true);

    // Properties another one switches off (a group is a dropdown only when it
    // is not a shotbox): a variant of their own.
    for (const QString& variant : seeds.keys())
    {
        if (!variant.startsWith(type + "+"))
            continue;
        wptree extra;
        if (!roundTrip(parseItem(seedFor(type, variant) + (type == "GROUP" ? "<items/>" : "")), extra))
            fail(variant + ": the seed does not read");
        g.more << generate(type, extra, g.defaults, false);
    }

    QList<Path> paths;
    for (const wptree& item : QList<wptree>{ g.a, g.b } + g.more)
    {
        QList<Path> found;
        leaves(item, Path(), found);
        for (const Path& p : found)
            if (!paths.contains(p))
                paths << p;
    }
    for (const Path& path : paths)
    {
        // The wrapper's expanded flag is set by the files that hold rows.
        const std::wstring head = path.first().first;
        if (head == L"type" || head == L"items" || head == L"expanded")
            continue;
        Property property;
        property.path = pathText(path);
        if (!valueAt(g.defaults, path, property.defaultValue))
            property.defaultValue = "(not written)";
        if (!valueAt(g.a, path, property.a))
            property.a = "(not written)";
        if (!valueAt(g.b, path, property.b))
            property.b = "(not written)";
        // Written only by an extra variant: shown as A.
        for (const wptree& item : g.more)
            if (property.a == "(not written)" && valueAt(item, path, property.a))
                break;
        coverage[type] << property;
    }
    return g;
}

// ---------------------------------------------------------------- the corpus

static QString itemsDocument(const QList<wptree>& items, bool allowRemote, const QString& hardOut)
{
    wptree doc;
    wptree& list = doc.add_child(L"items", wptree());
    list.add(L"allowremotetriggering", allowRemote ? L"true" : L"false");
    if (!hardOut.isEmpty())
        list.add(L"hardout", hardOut.toStdWString());
    for (const wptree& item : items)
        list.add_child(L"item", item);
    return xmlOf(doc);
}

static wptree withRows(wptree group, const QList<wptree>& rows, bool expanded)
{
    group.put(L"expanded", expanded ? L"true" : L"false");
    group.erase(L"items");
    wptree& list = group.add_child(L"items", wptree());
    for (const wptree& row : rows)
        list.add_child(L"item", row);
    return group;
}

static QString shown(const QString& value)
{
    return show(value);
}

int main(int argc, char* argv[])
{
    QApplication app(argc, argv);
    if (argc != 3)
    {
        fprintf(stderr, "usage: rundown_oracle <seeds> <out dir>\n");
        return 2;
    }
    outDir = argv[2];
    QDir(outDir).removeRecursively();
    QDir().mkpath(outDir);

    for (const Document& doc : documents(argv[1]))
    {
        if (doc.name.startsWith("edited "))
            edited << Document{ doc.name.mid(7), doc.text, true };
        else
            seeds.insert(doc.name, doc.text);
    }

    QMap<QString, Generated> generated;
    for (const QString& type : allTypes())
        generated.insert(type, generateType(type));

    // Each type on its own: A then B.
    for (const QString& type : allTypes())
    {
        const Generated& g = generated[type];
        wptree a = g.a, b = g.b;
        if (type == "GROUP")
        {
            a = withRows(a, { generated[Rundown::STILL].a, generated[Rundown::TEMPLATE].a }, true);
            b = withRows(b, { generated[Rundown::MOVIE].b }, false);
        }
        saveRundown("rundowns/types/" + type + ".xml", itemsDocument(QList<wptree>{ a, b } + g.more, true, QString()));
    }

    // Every type at its defaults.
    {
        QList<wptree> items;
        for (const QString& type : allTypes())
            items << (type == "GROUP" ? withRows(generated[type].defaults, {}, false) : generated[type].defaults);
        saveRundown("rundowns/defaults.xml", itemsDocument(items, false, QString()));
    }

    // Everything at once, as deep as groups go: every A at the top, a group
    // of every B, and inside it a group of every type at its defaults.
    QString everything;
    {
        QList<wptree> top, inner, innermost;
        for (const QString& type : allTypes())
        {
            if (type == "GROUP")
                continue;
            top << generated[type].a;
            inner << generated[type].b;
            innermost << generated[type].defaults;
        }
        inner << withRows(generated["GROUP"].b, innermost, true);
        top << withRows(generated["GROUP"].a, inner, true);
        everything = itemsDocument(top, true, "21:30:00");
        saveRundown("rundowns/everything.xml", everything);
    }

    // Presets: Save as Preset (the copied rows), then File > Export Preset.
    {
        Opened opened = openData(openText("rundowns/everything.xml"));
        QTreeWidgetItem* root = opened.tree->invisibleRootItem();
        QList<QTreeWidgetItem*> topLevel;
        for (int i = 0; i < root->childCount(); i++)
            topLevel << root->child(i);
        QTreeWidgetItem* group = topLevel.last();

        const QList<QPair<QString, QList<QTreeWidgetItem*>>> presets = {
            { "every-type", topLevel },
            { "one-template", { topLevel.at(allTypes().indexOf(Rundown::TEMPLATE)) } },
            { "group", { group } },
            { "rows-inside-a-group", { group->child(0), group->child(1), group->child(group->childCount() - 1) } },
        };
        for (const auto& preset : presets)
        {
            const QString relative = "presets/" + preset.first + ".xml";
            const QString text = copyItems(preset.second);
            exportPreset(relative, text);
            if (importPreset(relative) != text)
                fail(relative + ": importing the export does not give the preset back");

            // Dropping it on an empty rundown (pasteXml without clone links:
            // every row read leaves its clone group) and copying the rows.
            const QString droppedRelative = "presets/" + preset.first + ".dropped.xml";
            Opened dropped = openData(text);
            std::function<void(QTreeWidgetItem*)> unlink = [&](QTreeWidgetItem* item) {
                rowOf(item)->command->setCloneGroupId("");
                for (int i = 0; i < item->childCount(); i++)
                    unlink(item->child(i));
            };
            QList<QTreeWidgetItem*> all;
            for (int i = 0; i < dropped.tree->invisibleRootItem()->childCount(); i++)
            {
                all << dropped.tree->invisibleRootItem()->child(i);
                unlink(all.last());
            }
            writeFile(droppedRelative, copyItems(all).toUtf8());
            release(dropped);
            manifest << "preset\t" + relative + "\t" + droppedRelative;
        }
        release(opened);
    }

    // Auto-save recovery copies.
    {
        const QByteArray rundown = readFile("rundowns/types/GROUP.xml");
        const QList<QPair<QString, QString>> copies = {
            { "/home/operator/Shows/" + QString::fromUtf8("Évening --> news & weather.xml"), "" },
            { "C:\\Users\\Operator\\Rundowns\\Late show 100%.xml", "" },
            { "", "" },
        };
        int n = 0;
        for (const auto& copy : copies)
        {
            // The real name is the stem (MANIFEST has it); the corpus keeps
            // ASCII file names so every checkout spells them the same.
            const QString stem = AutoSaveNaming::stemFor(copy.first);
            const QString relative = QString("autosave/copy-%1.xml").arg(++n);
            writeFile(relative, autoSavePayload(copy.first, rundown));
            Opened restored = openAutoSave(relative);
            if (save(restored) != rundown)
                fail(relative + ": restoring it does not give the rundown back");
            release(restored);
            manifest << "autosave\t" + relative + "\t" + stem;
        }
    }

    // Files edited by hand or written by older versions: what File > Open and
    // File > Save make of them.
    for (const Document& doc : edited)
    {
        const QString relative = "edited/" + doc.name + ".xml";
        const QString saved = "edited/" + doc.name + ".saved.xml";
        writeFile(relative, doc.text.toUtf8());
        Opened opened = openData(openText(relative));
        QByteArray bytes = save(opened);
        if (!opened.loaded)
            bytes.prepend(("<!-- error: " + opened.error + " -->\n").toUtf8());
        writeFile(saved, bytes);
        release(opened);
        manifest << "edited\t" + relative + "\t" + saved;
    }

    // What is in the corpus, and what every property became.
    {
        QString text;
        QTextStream report(&text);
        report << "# Every property of every item type: default, then variant A, then variant B.\n";
        report << "# '=' marks a value that is still the default; seeds.txt says why for each.\n";
        for (const QString& type : allTypes())
        {
            report << "\n== " << type << "\n";
            for (const Property& p : coverage[type])
            {
                const bool same = p.a == p.defaultValue && p.b == p.defaultValue;
                report << (same ? "= " : "  ") << p.path << "  " << shown(p.defaultValue) << " -> "
                       << shown(p.a) << " | " << shown(p.b) << "\n";
            }
        }
        report.flush();
        writeFile("coverage.txt", text.toUtf8());
        manifest.sort();
        writeFile("MANIFEST", (manifest.join('\n') + '\n').toUtf8());
    }

    if (failures > 0)
        fprintf(stderr, "%d checks failed\n", failures);
    return failures > 0 ? 1 : 0;
}
