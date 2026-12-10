// Differential helper for random QSettings trees (work item 171).
//
// crates/caspar-settings/tests/differential_formats.rs generates random
// settings trees and messy INI files, runs them through caspar-settings, and
// has this program run the same ones through Qt's own QSettings. The test
// then checks that both read back the same values and, for INI files, write
// the same bytes.
//
//   settings_differential ini-write <dir> <phase>   every case-*/ folder in <dir>
//   settings_differential ini-read <dir>            (a later run: dumps)
//   settings_differential native-write <dir> <org> <phase>   the same against QSettings'
//   settings_differential native-read <dir> <org>    native format (registry,
//                                                    plist or INI)
//   settings_differential native-clear <org> <app>...
//
// For an `ini` case folder:
//   ops.txt     operations to apply (format below); Qt applies them to qt.ini,
//               one phase per run, and its share of mixed-q.ini/mixed-r.ini
//   rust.ini    what caspar-settings wrote for the same operations
//   raw.ini     (optional) a random INI file; edit.txt the operations applied
//               to a copy of it (raw-qt.ini)
// and this writes qt.ini, mixed-*.ini, raw-qt.ini, then (ini-read) qt.dump,
// rust.dump and raw.dump.
//
// For a `native` case folder: ops.txt and app.txt (two lines: the
// application name Qt writes under, then the one caspar-settings wrote
// under). Writes qt.dump (Qt's own) and rust.dump (what Qt reads from the
// Rust one).
//
// ops.txt, one operation per line, tokens separated by one space:
//   set <key> <value>      rm <key>      ---  (end of a phase: see phase())
// where <key> is hex UTF-16BE ("-" for empty; strings too) and <value> is one of
//   n                          QVariant()
//   s <hex>                    QString
//   L <n> <hex>...             QStringList
//   V <n> <value>...           QVariantList
//   M <n> (<hexkey> <value>)...QVariantMap
//   b <hex>                    QByteArray
//   B 0|1  i <int>  u <uint>  x <qint64>  X <quint64>
//   d <16 hex digits, IEEE bits>   f <8 hex digits>
//   R x y w h   Z w h   P x y
//
// A dump is one line per key in allKeys() order, `esc(key)=describe(value)`,
// then `groups:` and `keys:` lines for childGroups()/childKeys() and
// `status:`. describe() is settings_oracle.cpp's, plus the numeric types.

#include <QtCore/QByteArray>
#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QPoint>
#include <QtCore/QRect>
#include <QtCore/QSettings>
#include <QtCore/QSize>
#include <QtCore/QStringList>

#include <cstdio>
#include <cstring>
#include <memory>

static QString esc(const QString& s)
{
    QString out;
    for (QChar c : s)
    {
        ushort u = c.unicode();
        if (u < 0x20 || u >= 0x7f || u == '\\' || u == '|' || u == ';' || u == '(' || u == ')' || u == '=')
            out += QString("\\u{%1}").arg(u, 0, 16);
        else
            out += c;
    }
    return out;
}

static QString describe(const QVariant& v)
{
    switch (v.metaType().id())
    {
        case QMetaType::UnknownType:
            return "invalid";
        case QMetaType::QString:
            return "string:" + esc(v.toString());
        case QMetaType::QStringList:
        {
            QStringList parts;
            for (const QString& s : v.toStringList())
                parts << esc(s);
            return QString("stringlist[%1]:").arg(parts.size()) + parts.join("|");
        }
        case QMetaType::QVariantList:
        {
            QStringList parts;
            for (const QVariant& item : v.toList())
                parts << describe(item);
            return QString("list[%1]:(").arg(parts.size()) + parts.join(";") + ")";
        }
        case QMetaType::QVariantMap:
        {
            QStringList parts;
            const QVariantMap map = v.toMap();
            for (auto it = map.constBegin(); it != map.constEnd(); ++it)
                parts << esc(it.key()) + "=" + describe(it.value());
            return QString("map[%1]:(").arg(parts.size()) + parts.join(";") + ")";
        }
        case QMetaType::QByteArray:
            return "bytes:" + QString::fromLatin1(v.toByteArray().toHex());
        case QMetaType::QRect:
        {
            QRect r = v.toRect();
            return QString("rect:%1,%2,%3,%4").arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
        }
        case QMetaType::QSize:
            return QString("size:%1,%2").arg(v.toSize().width()).arg(v.toSize().height());
        case QMetaType::QPoint:
            return QString("point:%1,%2").arg(v.toPoint().x()).arg(v.toPoint().y());
        case QMetaType::Int:
            return QString("int:%1").arg(v.toInt());
        case QMetaType::UInt:
            return QString("uint:%1").arg(v.toUInt());
        case QMetaType::Bool:
            return QString("bool:%1").arg(v.toBool() ? "true" : "false");
        case QMetaType::Double:
            return "double:" + v.toString();
        case QMetaType::Float:
            return "float:" + v.toString();
        case QMetaType::LongLong:
            return QString("longlong:%1").arg(v.toLongLong());
        case QMetaType::ULongLong:
            return QString("ulonglong:%1").arg(v.toULongLong());
        default:
            return QString("other:") + v.metaType().name();
    }
}

static void dump(QSettings& s, const QString& path)
{
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate))
    {
        fprintf(stderr, "cannot write %s\n", qPrintable(path));
        exit(2);
    }
    QStringList lines;
    for (const QString& key : s.allKeys())
        lines << esc(key) + "=" + describe(s.value(key));
    QStringList groups;
    for (const QString& g : s.childGroups())
        groups << esc(g);
    QStringList keys;
    for (const QString& k : s.childKeys())
        keys << esc(k);
    lines << "groups:" + groups.join("|");
    lines << "keys:" + keys.join("|");
    const char* status = s.status() == QSettings::NoError       ? "ok"
                         : s.status() == QSettings::AccessError ? "access"
                                                                : "format";
    lines << QString("status:") + status;
    f.write((lines.join("\n") + "\n").toUtf8());
}

struct Tokens
{
    QList<QByteArray> items;
    int pos = 0;
    QByteArray next()
    {
        if (pos >= items.size())
        {
            fprintf(stderr, "spec: ran out of tokens\n");
            exit(2);
        }
        return items[pos++];
    }
};

static QByteArray unhex(const QByteArray& t)
{
    return t == "-" ? QByteArray() : QByteArray::fromHex(t);
}

// UTF-16 code units, four hex digits each: QString::fromUtf8 would drop a
// leading U+FEFF.
static QString text(const QByteArray& t)
{
    const QByteArray raw = unhex(t);
    QString out;
    for (int i = 0; i + 1 < raw.size(); i += 2)
        out += QChar(ushort((uchar(raw[i]) << 8) | uchar(raw[i + 1])));
    return out;
}

static QVariant parseValue(Tokens& t)
{
    const QByteArray kind = t.next();
    if (kind == "n")
        return QVariant();
    if (kind == "s")
        return text(t.next());
    if (kind == "L")
    {
        int n = t.next().toInt();
        QStringList list;
        for (int i = 0; i < n; ++i)
            list << text(t.next());
        return list;
    }
    if (kind == "V")
    {
        int n = t.next().toInt();
        QVariantList list;
        for (int i = 0; i < n; ++i)
            list << parseValue(t);
        return list;
    }
    if (kind == "M")
    {
        int n = t.next().toInt();
        QVariantMap map;
        for (int i = 0; i < n; ++i)
        {
            QString key = text(t.next());
            map.insert(key, parseValue(t));
        }
        return map;
    }
    if (kind == "b")
    {
        // Empty, not null: QDataStream writes a null QByteArray as 0xffffffff,
        // and caspar-settings has no null byte array (DIFFERENCES.md).
        QByteArray b = unhex(t.next());
        return b.isNull() ? QByteArray("") : b;
    }
    if (kind == "B")
        return t.next() == "1";
    if (kind == "i")
        return t.next().toInt();
    if (kind == "u")
        return t.next().toUInt();
    if (kind == "x")
        return t.next().toLongLong();
    if (kind == "X")
        return t.next().toULongLong();
    if (kind == "d")
    {
        quint64 bits = t.next().toULongLong(nullptr, 16);
        double d;
        memcpy(&d, &bits, sizeof d);
        return d;
    }
    if (kind == "f")
    {
        quint32 bits = t.next().toUInt(nullptr, 16);
        float f;
        memcpy(&f, &bits, sizeof f);
        return f;
    }
    if (kind == "R")
    {
        int x = t.next().toInt(), y = t.next().toInt(), w = t.next().toInt(), h = t.next().toInt();
        return QRect(x, y, w, h);
    }
    if (kind == "Z")
    {
        int w = t.next().toInt(), h = t.next().toInt();
        return QSize(w, h);
    }
    if (kind == "P")
    {
        int x = t.next().toInt(), y = t.next().toInt();
        return QPoint(x, y);
    }
    fprintf(stderr, "spec: unknown value kind %s\n", kind.constData());
    exit(2);
}

static QList<QByteArray> readLines(const QString& path)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly))
        return {};
    QList<QByteArray> lines = f.readAll().split('\n');
    while (!lines.isEmpty() && lines.last().isEmpty())
        lines.removeLast();
    return lines;
}

// The operations of one phase of ops.txt (phases are separated by `---`).
// Each phase is its own run of this program, as if a different process -
// the C++ client, its Push tool, or the Rust client - opened the file next:
// within one process QSettings keeps a cache per file and would not read
// back what the file says.
static QList<QByteArray> phase(const QList<QByteArray>& lines, int wanted, bool* found)
{
    QList<QByteArray> out;
    int current = 0;
    for (const QByteArray& line : lines)
    {
        if (line == "---")
        {
            ++current;
            continue;
        }
        if (current == wanted)
            out << line;
    }
    *found = wanted <= current;
    return out;
}

static void apply(const QList<QByteArray>& lines, QSettings& s)
{
    for (const QByteArray& line : lines)
    {
        Tokens t;
        t.items = line.split(' ');
        const QByteArray op = t.next();
        const QString key = text(t.next());
        if (op == "set")
            s.setValue(key, parseValue(t));
        else if (op == "rm")
            s.remove(key);
        else
        {
            fprintf(stderr, "spec: unknown op %s\n", op.constData());
            exit(2);
        }
    }
}

static QStringList cases(const QString& dir)
{
    QStringList out;
    for (const QString& name : QDir(dir).entryList({ "case-*" }, QDir::Dirs, QDir::Name))
        out << dir + "/" + name;
    return out;
}

// Writing and reading are separate runs: within one process QSettings
// shares a cache per file, so a QSettings opened after another wrote would
// see the values with their original types instead of what the file says.
// Phase n of each case: always on qt.ini, and on mixed-q.ini (Qt writes the
// even phases, caspar-settings the odd ones) or mixed-r.ini (the other way
// round). Phase 0 also edits a copy of raw.ini as edit.txt says.
static int runIniWrite(const QString& dir, int n)
{
    for (const QString& c : cases(dir))
    {
        bool found = false;
        const QList<QByteArray> ops = phase(readLines(c + "/ops.txt"), n, &found);
        if (found)
        {
            if (n == 0)
                QFile::remove(c + "/qt.ini");
            {
                QSettings s(c + "/qt.ini", QSettings::IniFormat);
                apply(ops, s);
            }
            const QString mixed = c + (n % 2 == 0 ? "/mixed-q.ini" : "/mixed-r.ini");
            QSettings s(mixed, QSettings::IniFormat);
            apply(ops, s);
        }
        if (n == 0 && QFile::exists(c + "/raw.ini"))
        {
            QFile::remove(c + "/raw-qt.ini");
            QFile::copy(c + "/raw.ini", c + "/raw-qt.ini");
            QFile(c + "/raw-qt.ini").setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
            QSettings s(c + "/raw-qt.ini", QSettings::IniFormat);
            apply(readLines(c + "/edit.txt"), s);
        }
    }
    return 0;
}

static int runIniRead(const QString& dir)
{
    for (const QString& c : cases(dir))
    {
        for (const char* name : { "qt", "rust", "raw" })
        {
            const QString ini = c + "/" + name + ".ini";
            // A case that only removed keys may leave no file: dump that too.
            if (!QFile::exists(ini) && strcmp(name, "raw") == 0)
                continue;
            QSettings s(ini, QSettings::IniFormat);
            dump(s, c + "/" + name + ".dump");
        }
    }
    return 0;
}

static bool nativeApps(const QString& c, QString& qtApp, QString& rustApp)
{
    const QList<QByteArray> apps = readLines(c + "/app.txt");
    if (apps.size() < 2)
    {
        fprintf(stderr, "%s: app.txt needs two lines\n", qPrintable(c));
        return false;
    }
    qtApp = QString::fromUtf8(apps[0]);
    rustApp = QString::fromUtf8(apps[1]);
    return true;
}

static int runNativeWrite(const QString& dir, const QString& org, int n)
{
    for (const QString& c : cases(dir))
    {
        QString qtApp, rustApp;
        if (!nativeApps(c, qtApp, rustApp))
            return 2;
        bool found = false;
        const QList<QByteArray> ops = phase(readLines(c + "/ops.txt"), n, &found);
        if (!found)
            continue;
        QSettings s(org, qtApp);
        if (n == 0)
            s.clear();
        apply(ops, s);
    }
    return 0;
}

static int runNativeRead(const QString& dir, const QString& org)
{
    for (const QString& c : cases(dir))
    {
        QString qtApp, rustApp;
        if (!nativeApps(c, qtApp, rustApp))
            return 2;
        {
            QSettings s(org, qtApp);
            dump(s, c + "/qt.dump");
        }
        {
            QSettings s(org, rustApp);
            dump(s, c + "/rust.dump");
        }
    }
    return 0;
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() >= 4 && args[1] == "ini-write")
        return runIniWrite(args[2], args[3].toInt());
    if (args.size() >= 3 && args[1] == "ini-read")
        return runIniRead(args[2]);
    if (args.size() >= 5 && args[1] == "native-write")
        return runNativeWrite(args[2], args[3], args[4].toInt());
    if (args.size() >= 4 && args[1] == "native-read")
        return runNativeRead(args[2], args[3]);
    if (args.size() >= 3 && args[1] == "native-clear")
    {
        for (int i = 3; i < args.size(); ++i)
        {
            QSettings s(args[2], args[i]);
            s.clear();
        }
        return 0;
    }
    fprintf(stderr, "usage: settings_differential ini-write <dir> <phase> | ini-read <dir> | native-write <dir> <org> <phase> | native-read <dir> <org> | native-clear <org> <app>...\n");
    return 2;
}
