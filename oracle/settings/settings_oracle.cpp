// Settings oracle: drives Qt's own QSettings (INI format, as the client's Push
// tool and the Linux build use it), QJsonDocument, and the original client's
// header-only Common/LayoutPreset.h, and writes what they produce.
//
//   settings_oracle ini-write <dir>        one <scenario>.ini per scenario
//   settings_oracle ini-read <file.ini>    every key QSettings reads, typed
//   settings_oracle push-load <file.ini>   the rows PushWindow::loadSettings shows
//   settings_oracle layout                 LayoutPreset key sets and JSON round trips
//
// The scenarios here are repeated, value for value, in
// crates/caspar-settings/tests/oracle.rs (and the inputs in tests/golden/ini-read). Change both together.

#include "LayoutPreset.h"

#include <QtCore/QByteArray>
#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QPoint>
#include <QtCore/QRect>
#include <QtCore/QSettings>
#include <QtCore/QSize>
#include <QtCore/QTextStream>

#include <cstdio>
#include <functional>

static QString esc(const QString& s)
{
    QString out;
    for (QChar c : s)
    {
        ushort u = c.unicode();
        if (u < 0x20 || u >= 0x7f || u == '\\' || u == '|' || u == ';' || u == '(' || u == ')')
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
        case QMetaType::Bool:
            return QString("bool:%1").arg(v.toBool() ? "true" : "false");
        case QMetaType::Double:
            return "double:" + v.toString();
        case QMetaType::LongLong:
            return QString("longlong:%1").arg(v.toLongLong());
        default:
            return QString("other:") + v.metaType().name();
    }
}

struct Scenario
{
    const char* name;
    const char* seed; // file content before the scenario runs, or nullptr
    std::function<void(QSettings&)> run;
};

static QByteArray pushTargets()
{
    // As PushWindow::saveSettings builds it.
    QJsonArray targets;
    {
        QJsonObject entry;
        entry.insert("send", true);
        entry.insert("name", QString("Studio A"));
        entry.insert("host", QString("10.0.0.5"));
        entry.insert("port", 3000);
        entry.insert("token", QString("s3cr\"et\\"));
        targets.append(entry);
    }
    {
        QJsonObject entry;
        entry.insert("send", false);
        entry.insert("name", QString::fromUtf8("Régie \xF0\x9F\x8E\xAC"));
        entry.insert("host", QString("https://relay.example.com/relay/relay.php"));
        entry.insert("port", 3000);
        entry.insert("token", QString("tab\there"));
        targets.append(entry);
    }
    {
        QJsonObject entry;
        entry.insert("send", true);
        entry.insert("name", QString());
        entry.insert("host", QString("github:owner/repo@main"));
        entry.insert("port", 3000);
        entry.insert("token", QString(QChar(1)) + "ctl");
        targets.append(entry);
    }
    return QJsonDocument(targets).toJson(QJsonDocument::Compact);
}

static QList<Scenario> scenarios()
{
    QList<Scenario> list;

    list.append({ "push", nullptr, [](QSettings& s) {
        s.setValue("source", QString("C:/Templates/Main show"));
        s.setValue("targets", pushTargets());
    } });

    list.append({ "push-empty", nullptr, [](QSettings& s) {
        s.setValue("source", QString());
        s.setValue("targets", QJsonDocument(QJsonArray()).toJson(QJsonDocument::Compact));
    } });

    list.append({ "strings", nullptr, [](QSettings& s) {
        s.setValue("plain", QString("hello world"));
        s.setValue("empty", QString());
        s.setValue("lead", QString(" lead"));
        s.setValue("trail", QString("trail "));
        s.setValue("semicolon", QString("a;b"));
        s.setValue("comma", QString("a,b"));
        s.setValue("equals", QString("a=b"));
        s.setValue("quote", QString("say \"hi\""));
        s.setValue("backslash", QString("C:\\path\\to"));
        s.setValue("newline", QString("one\ntwo\r\nthree"));
        s.setValue("tab", QString("a\tb\vc\fd\ae\bf"));
        s.setValue("nul", QString("a") + QChar(0) + QString("b"));
        s.setValue("ctrl-digit", QString(QChar(1)) + QString("9z"));
        s.setValue("ctrl-hex", QString(QChar(0x1f)) + QString("fg"));
        s.setValue("at", QString("@home"));
        s.setValue("atat", QString("@@x"));
        s.setValue("unicode", QString::fromUtf8("caf\xC3\xA9 \xE2\x82\xAC \xF0\x9F\x8E\xAC"));
        s.setValue("del", QString("a") + QChar(0x7f) + QString("b"));
        s.setValue("latin1", QString(QChar(0xe9)) + QString(QChar(0xff)));
        s.setValue("json", QString("{\"a\":[1,2]}"));
    } });

    list.append({ "types", nullptr, [](QSettings& s) {
        s.setValue("bool-true", true);
        s.setValue("bool-false", false);
        s.setValue("int", -42);
        s.setValue("uint", 4000000000u);
        s.setValue("longlong", qint64(-9000000000LL));
        s.setValue("ulonglong", quint64(18000000000000000000ULL));
        s.setValue("double-tenth", 0.1);
        s.setValue("double-big", 1e20);
        s.setValue("double-small", 1e-5);
        s.setValue("double-half", 1.5);
        s.setValue("double-whole", 3.0);
        s.setValue("double-negzero", -0.0);
        s.setValue("double-long", 123456789.125);
        s.setValue("double-third", 1.0 / 3.0);
        s.setValue("double-e16", 1e16);
        s.setValue("double-e15", 123456789012345.0);
        s.setValue("float", 0.1f);
        s.setValue("list-empty", QStringList());
        s.setValue("list-one-empty", QStringList() << QString());
        s.setValue("list-one", QStringList() << "only");
        s.setValue("list-three", QStringList() << "a" << "b,c" << " d ");
        s.setValue("list-at", QStringList() << "@x" << "y");
        s.setValue("rect", QRect(1, -2, 300, 400));
        s.setValue("size", QSize(1920, 1080));
        s.setValue("point", QPoint(-5, 7));
        s.setValue("bytes", QByteArray("a\0b\x7f\x80\xff" "9", 7));
        s.setValue("bytes-empty", QByteArray());
        s.setValue("bytes-text", QByteArray("plain,text"));
        s.setValue("invalid", QVariant());
    } });

    list.append({ "variants", nullptr, [](QSettings& s) {
        s.setValue("list-one-string", QVariantList() << QString("x"));
        s.setValue("list-one-int", QVariantList() << 42);
        s.setValue("list-one-bytes", QVariantList() << QByteArray("z\0y", 3));
        s.setValue("list-nested", QVariantList() << QVariant(QVariantList() << QString::fromUtf8("\xC3\xA9") << -1));
        QVariantMap map;
        map.insert("b", QString("s"));
        map.insert("a", 1);
        map.insert("c", true);
        map.insert("d", 2.5);
        map.insert("e", QStringList() << "p" << "q");
        map.insert("f", qint64(1) << 40);
        s.setValue("map", map);
        s.setValue("map-empty", QVariantMap());
        s.setValue("list-mixed", QVariantList() << true << 1.5 << QByteArray("z") << QVariant() << QString("@a"));
        s.setValue("list-one-null-string", QVariantList() << QString());
    } });

    list.append({ "keys", nullptr, [](QSettings& s) {
        s.setValue("zeta", 1);
        s.setValue("Alpha", 2);
        s.setValue("alpha", 3);
        s.setValue("group/inner", QString("x"));
        s.setValue("group/sub/deep", QString("y"));
        s.setValue("General/x", QString("in a group called General"));
        s.setValue("general", QString("top-level key called general"));
        s.setValue("//slashes//everywhere/", QString("normalised"));
        s.setValue("with space", QString("s"));
        s.setValue("per%cent", QString("p"));
        s.setValue(QString::fromUtf8("caf\xC3\xA9"), QString("k"));
        s.setValue(QString::fromUtf8("\xE2\x82\xAC"), QString("euro"));
        s.setValue("dots.and-dash_es", QString("d"));
        s.setValue("Zgroup/a", QString("z"));
        s.setValue("agroup/a", QString("a"));
        s.setValue("back\\slash", QString("b"));
    } });

    list.append({ "update",
                  "; a comment that is lost\n"
                  "[General]\n"
                  "source=/old/path\n"
                  "zzz=last\n"
                  "aaa=first\n"
                  "\n"
                  "[Window]\n"
                  "geometry=@Rect(0 0 10 10)\n"
                  "keep=\"quoted, value\"\n",
                  [](QSettings& s) {
                      s.setValue("source", QString("/new/path"));
                      s.remove("zzz");
                      s.setValue("Window/added", true);
                      s.remove("Window/geometry");
                  } });

    list.append({ "remove-group",
                  "[General]\n"
                  "a=1\n"
                  "[grp]\n"
                  "x=1\n"
                  "y=2\n",
                  [](QSettings& s) {
                      s.remove("grp");
                      s.setValue("b", 2);
                  } });

    return list;
}

static int iniWrite(const QString& dir)
{
    QDir().mkpath(dir);
    for (const Scenario& scenario : scenarios())
    {
        const QString path = QDir(dir).filePath(QString(scenario.name) + ".ini");
        QFile::remove(path);
        if (scenario.seed)
        {
            QFile f(path);
            f.open(QIODevice::WriteOnly);
            f.write(scenario.seed);
        }
        {
            QSettings settings(path, QSettings::IniFormat);
            scenario.run(settings);
            settings.sync();
            if (settings.status() != QSettings::NoError)
                fprintf(stderr, "%s: status %d\n", scenario.name, int(settings.status()));
        }
    }
    return 0;
}

static int iniRead(const QString& path)
{
    QSettings settings(path, QSettings::IniFormat);
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    out << "status " << int(settings.status()) << "\n";
    QStringList keys = settings.allKeys();
    for (const QString& key : keys)
        out << esc(key) << "\t" << describe(settings.value(key)) << "\n";
    out << "groups";
    for (const QString& g : settings.childGroups())
        out << " " << esc(g);
    out << "\n";
    return 0;
}

static int pushLoad(const QString& path)
{
    // PushWindow::loadSettings, without the table.
    QSettings settings(path, QSettings::IniFormat);
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    out << "source " << esc(settings.value("source").toString()) << "\n";

    QJsonArray targets = QJsonDocument::fromJson(settings.value("targets").toByteArray()).array();
    foreach (const QJsonValue& value, targets)
    {
        QJsonObject entry = value.toObject();
        QString host = entry.value("host").toString();
        bool whole = host.contains("://") || host.startsWith("github:", Qt::CaseInsensitive);
        out << "target " << (entry.value("send").toBool(true) ? "checked" : "unchecked")
            << "|" << esc(entry.value("name").toString())
            << "|" << esc(whole ? host : QString("%1:%2").arg(host).arg(entry.value("port").toInt(3000)))
            << "|" << esc(entry.value("token").toString()) << "\n";
    }
    out << "rows " << targets.size() << "\n";
    return 0;
}

static int layout()
{
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);

    for (const QString& scope : { LayoutPreset::scopePanel(), LayoutPreset::scopeSimple(), QString("bogus") })
        out << "keys " << scope << " " << LayoutPreset::keysFor(scope).join(",") << "\n";

    QMap<QString, QString> values;
    values.insert("LayoutColumnOrder", "panel1,mainwindow,panel2");
    values.insert("LayoutPanel1", "AudioLevels,Library,StatusBar");
    values.insert("LayoutPanel2", "");
    values.insert("ShowEmptyPanels", "false");
    values.insert("PanelSizeMode_Library", "expanding");
    values.insert("LibraryPanelHeight", "412");
    values.insert("b", QString("quote\" back\\ slash/ ctl") + QChar(1) + QChar(0x1f) + "\n\t\r\b\f");
    values.insert("a", QString::fromUtf8("caf\xC3\xA9 \xE2\x82\xAC \xF0\x9F\x8E\xAC ") + QChar(0x7f) + QChar(0x2028));
    values.insert("Z", "upper sorts first");
    values.insert(QString::fromUtf8("\xC3\xA9"), "non-ascii key");
    values.insert("", "empty key");
    out << "serialise " << LayoutPreset::serialise(values).toUtf8().toHex() << "\n";
    out << "serialise-empty " << LayoutPreset::serialise(QMap<QString, QString>()) << "\n";

    const char* inputs[] = {
        "{\"LayoutPanel1\":\"Library\",\"LayoutPanel2\":5,\"ShowEmptyPanels\":true,\"Unknown\":\"x\","
        "\"PanelSpan_Clock\":\"2\",\"SimpleModeRows\":\"4\",\"LayoutPanel3\":null,\"LayoutPanel4\":\"\"}",
        "{\"SimpleModeRows\":\"4\",\"SimpleLayoutPanel1\":\"Preview\\u00e9\\n\",\"LayoutPanel1\":\"x\"}",
        "[\"LayoutPanel1\"]",
        "not json",
        "",
        "{\"LayoutPanel1\":\"first\",\"LayoutPanel1\":\"second\"}",
        "{\"LayoutPanel1\":{\"nested\":\"x\"},\"LayoutPanel2\":[\"a\"]}",
        "  {\"LayoutPanel1\" : \"spaced\" }  ",
        "{\"LayoutPanel1\":\"\\ud83c\\udfac surrogate\"}",
    };
    int n = 0;
    for (const char* input : inputs)
    {
        for (const QString& scope : { LayoutPreset::scopePanel(), LayoutPreset::scopeSimple() })
        {
            QMap<QString, QString> parsed = LayoutPreset::deserialise(QString::fromUtf8(input), scope);
            out << "deserialise " << n << " " << scope << " " << parsed.size();
            for (auto it = parsed.constBegin(); it != parsed.constEnd(); ++it)
                out << " " << esc(it.key()) << "=" << esc(it.value());
            out << "\n";
        }
        n++;
    }

    const char* names[] = { "  Studio   A  ", "", "   ", "tab\there", "ctl\x01\x1f\x7f" "end",
                            "\xC3\xA9t\xC3\xA9", "0123456789012345678901234567890123456789012345678901234567890123456789",
                            "0123456789012345678901234567890123456789012345678901234567 9 tail" };
    for (const char* name : names)
        out << "sanitise " << esc(QString::fromUtf8(name)) << " -> " << esc(LayoutPreset::sanitiseName(QString::fromUtf8(name))) << "\n";

    const char* pairs[][2] = { { "Studio", "studio" }, { " Studio ", "STUDIO" }, { "Studio", "Studio 2" },
                               { "\xC3\xA9t\xC3\xA9", "\xC3\x89T\xC3\x89" } };
    for (const auto& pair : pairs)
        out << "same " << esc(QString::fromUtf8(pair[0])) << " " << esc(QString::fromUtf8(pair[1])) << " "
            << (LayoutPreset::sameName(QString::fromUtf8(pair[0]), QString::fromUtf8(pair[1])) ? "yes" : "no") << "\n";

    return 0;
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() >= 3 && args[1] == "ini-write")
        return iniWrite(args[2]);
    if (args.size() >= 3 && args[1] == "ini-read")
        return iniRead(args[2]);
    if (args.size() >= 3 && args[1] == "push-load")
        return pushLoad(args[2]);
    if (args.size() >= 2 && args[1] == "layout")
        return layout();
    fprintf(stderr, "usage: settings_oracle ini-write <dir> | ini-read <file> | push-load <file> | layout\n");
    return 2;
}
