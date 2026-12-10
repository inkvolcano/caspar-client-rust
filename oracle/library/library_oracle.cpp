// The Library panel's text handling, run under real Qt 6, so the Rust port is
// checked against what Qt does rather than what anyone remembers it doing.
//
//   library_oracle <cases>
//
// Two kinds of case:
//
//  * The original's own headers, compiled unmodified: OgrafLibrary.h (naming
//    and walk limits), OgrafManifest.h (isManifestFileName, isEnabledIn) and
//    MediaListing.h (the sort the Library applies).
//
//  * Expressions from the Library widgets that cannot be compiled on their own
//    because the widgets need the whole client (DatabaseManager, EventManager,
//    a QApplication). Each is copied verbatim and names the file and function
//    it comes from: the drag payloads, the drop-frame timecode, the preset
//    import and export, the id parsing and the case-insensitive filter.
//
// Output is one line per case, every invisible character escaped.

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QPair>
#include <QtCore/QStringList>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtCore/QVector>

#include <algorithm>

#include "OgrafLibrary.h"
#include "OgrafManifest.h"
#include "MediaListing.h"

static QTextStream out(stdout);

static QString show(const QString& text)
{
    QString shown;
    for (const QChar c : text)
    {
        if (c == '\\') shown += "\\\\";
        else if (c == '\r') shown += "\\r";
        else if (c == '\n') shown += "\\n";
        else if (c == '\t') shown += "\\t";
        else if (c == '|') shown += "\\p";
        else if (c.unicode() < 0x20 || c.unicode() == 0xFEFF || c.unicode() == 0xFFFD)
            shown += QString("\\u%1").arg(c.unicode(), 4, 16, QChar('0'));
        else shown += c;
    }
    return "[" + shown + "]";
}

static QString hex(const QByteArray& bytes)
{
    return QString::fromLatin1(bytes.toHex(' '));
}

// \r \n \t \\ \p (a bar) and \xNN for a raw byte.
static QByteArray unescapeBytes(const QString& text)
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
            if (next == 'p') { bytes += '|'; i++; continue; }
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
    return bytes;
}

static QString unescape(const QString& text)
{
    return QString::fromUtf8(unescapeBytes(text));
}

// VideoTreeBaseWidget::mouseMoveEvent (and its Audio, Image, Template and Tool
// copies), with the selected items' columns passed in.
static QString dragItems(const QString& objectName, const QList<QStringList>& items)
{
    QString data;
    foreach (const QStringList& item, items)
    {
        data.append(QString("<%1>,,%2,,%3,,%4,,%5,,%6,,%7,,%8;").arg(objectName)
                                                                .arg(item.at(0))
                                                                .arg(item.at(1))
                                                                .arg(item.at(2))
                                                                .arg(item.at(3))
                                                                .arg(item.at(4))
                                                                .arg(item.at(5))
                                                                .arg(item.at(6)));
    }
    data.remove(data.length() - 1, 1); // Remove last index of ;
    return data;
}

// PresetTreeBaseWidget::mouseMoveEvent.
static QString dragPreset(const QString& objectName, const QStringList& item)
{
    return QString("<%1>,,%2,,%3,,%4").arg(objectName)
                                      .arg(item.at(0))
                                      .arg(item.at(1))
                                      .arg(item.at(2));
}

// DataTreeBaseWidget::mouseMoveEvent.
static QString dragData(const QString& objectName, const QStringList& item)
{
    return QString("<%1>,,%2").arg(objectName).arg(item.at(2));
}

// LibraryWidget::mediaChanged, with useDropFrameNotation on.
static QString dropFrame(const QString& original)
{
    QString timecode = original;
    timecode.replace(original.lastIndexOf(":"), 1, ".");
    return timecode;
}

// LibraryWidget::applySort, with the stored setting passed in. Rows are
// name;size;timestamp;timecode.
static QStringList sorted(const QString& key, const QStringList& rows)
{
    struct Model { QString name; qint64 size; QString timestamp; QString timecode; };
    QList<Model> models;
    for (const QString& row : rows)
    {
        const QStringList f = row.split(';');
        models.append({ f.at(0), f.at(1).toLongLong(), f.at(2), f.at(3) });
    }

    const MediaListing::SortBy sortBy = MediaListing::fromKey(key);
    if (sortBy != MediaListing::SortBy::Name)
    {
        QVector<QPair<MediaListing::Entry, int>> keyed;
        keyed.reserve(models.count());
        for (int i = 0; i < models.count(); i++)
        {
            const Model& model = models.at(i);

            MediaListing::Entry entry;
            entry.name = model.name;
            entry.sizeBytes = model.size;
            entry.timestamp = model.timestamp;
            entry.durationMs = MediaListing::msFromTimecode(model.timecode);

            keyed.append(qMakePair(entry, i));
        }

        std::stable_sort(keyed.begin(), keyed.end(),
                         [sortBy](const QPair<MediaListing::Entry, int>& left, const QPair<MediaListing::Entry, int>& right) {
            return MediaListing::lessThan(left.first, right.first, sortBy);
        });

        QList<Model> result;
        for (const auto& k : keyed)
            result.append(models.at(k.second));
        models.swap(result);
    }

    QStringList names;
    for (const Model& m : models)
        names << m.name;
    return names;
}

// LibraryWidget::importPreset: the name and the text stored for a file.
static QString importPreset(QTemporaryDir& dir, const QString& fileName, const QByteArray& bytes)
{
    const QString path = dir.filePath(fileName);
    {
        QFile raw(path);
        raw.open(QFile::WriteOnly);
        raw.write(bytes);
    }

    QFile file(path);
    if (!file.open(QFile::ReadOnly | QIODevice::Text))
        return "unreadable";

    const QString& data = file.readAll();
    file.close();
    if (data.isEmpty())
        return "nothing stored";

    QFileInfo info(path);
    return show(info.baseName()) + " " + hex(data.toUtf8());
}

// LibraryWidget::exportPreset: the bytes written for a preset's text.
static QString exportPreset(QTemporaryDir& dir, const QString& data)
{
    const QString path = dir.filePath("export.xml");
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

    QFile back(path);
    back.open(QFile::ReadOnly);
    return hex(back.readAll());
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    if (argc < 2)
        return 2;

    QFile file(argv[1]);
    if (!file.open(QIODevice::ReadOnly))
        return 2;

    QTemporaryDir dir;

    while (!file.atEnd())
    {
        QString line = QString::fromUtf8(file.readLine());
        if (line.endsWith('\n')) line.chop(1);
        if (line.isEmpty() || line.startsWith('#')) continue;

        const QStringList a = line.split('|');
        const QString& m = a.at(0);
        auto S = [&](int n) { return unescape(a.at(n)); };

        QString result;
        if (m == "itemName") result = show(OgrafLibrary::itemNameFor(S(1)));
        else if (m == "displayName") result = show(OgrafLibrary::displayNameFor(S(1), S(2)));
        else if (m == "ignored") result = OgrafLibrary::isIgnoredDirectory(S(1)) ? "yes" : "no";
        else if (m == "manifest") result = Ograf::isManifestFileName(S(1)) ? "yes" : "no";
        else if (m == "enabled") result = Ograf::isEnabledIn(S(1)) ? "yes" : "no";
        else if (m == "dropFrame") result = show(dropFrame(S(1)));
        else if (m == "toInt") result = QString::number(S(1).toInt());
        else if (m == "contains") result = S(1).contains(S(2), Qt::CaseInsensitive) ? "yes" : "no";
        else if (m == "sort") result = sorted(S(1), a.mid(2)).join(" ");
        else if (m == "dragItems")
        {
            // dragItems|tree|seven columns|seven columns|...
            QList<QStringList> items;
            for (int i = 2; i + 7 <= a.size(); i += 7)
            {
                QStringList item;
                for (int c = 0; c < 7; c++) item << S(i + c);
                items << item;
            }
            result = show(dragItems(S(1), items));
        }
        else if (m == "dragPreset") result = show(dragPreset("treeWidgetPreset", QStringList() << S(1) << S(2) << S(3)));
        else if (m == "dragData") result = show(dragData("treeWidgetData", QStringList() << S(1) << S(2) << S(3)));
        else if (m == "import") result = importPreset(dir, S(1), unescapeBytes(a.at(2)));
        else if (m == "export") result = exportPreset(dir, S(1));
        else result = "unknown case";

        out << line << " => " << result << "\n";
    }

    return 0;
}
