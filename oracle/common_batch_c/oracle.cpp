// Golden data for caspar-common batch C, written by the original C++.
//
// Compiles the client's own headers (src/Common) against Qt 6 and records, for
// a spread of inputs, exactly what they produce. The Rust tests in
// crates/caspar-common/tests/oracle_batch_c.rs read the same inputs back from
// the golden file and must produce the same outputs.
//
// Build and run with oracle/common_batch_c/build.sh.

#include "Common/BugReportRules.h"
#include "Common/ChannelBadge.h"
#include "Common/ClientRelease.h"
#include "Common/Global.h"
#include "Common/LayoutPreset.h"
#include "Common/LogLines.h"
#include "Common/ServerConfigSchema.h"
#include "Common/ServerConfigXml.h"
#include "Common/ServerReleases.h"

#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QTextStream>
#include <QtGui/QColor>

#include <cstring>

static QFile* out = nullptr;

static void put(const QJsonObject& record)
{
    out->write(QJsonDocument(record).toJson(QJsonDocument::Compact));
    out->write("\n");
}

static QString bits(double value)
{
    quint64 b;
    std::memcpy(&b, &value, sizeof b);
    return QString::number(b, 16);
}

// A small deterministic generator, so the inputs are the same on every run.
static quint64 state = 0x2545F4914F6CDD1DULL;
static quint64 next()
{
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}
static double unit() { return double(next() >> 11) / double(1ULL << 53); }

static void hsl()
{
    QList<double> special = { 0.0, 1.0, 0.5, 1.0 / 3.0, 2.0 / 3.0, 1.0 / 6.0, 5.0 / 6.0, 0.25, 0.75,
                              0.999999, 0.0000001, -1.0, -0.1, 1.1, 0.65, 0.30, 0.85, 0.50 };
    auto record = [](double h, double s, double l) {
        put(QJsonObject{ { "k", "hsl" }, { "h", bits(h) }, { "s", bits(s) }, { "l", bits(l) },
                          { "out", QColor::fromHslF(h, s, l).name() } });
    };
    for (double h : special)
        for (double s : special)
            for (double l : special)
                record(h, s, l);
    for (int i = 0; i < 4000; i++)
        record(unit(), unit(), unit());
}

static void badge()
{
    struct Settings { double angle, offset, saturation, lightness; };
    const QList<Settings> settings = {
        { ChannelColor::DEFAULT_ANGLE, ChannelColor::DEFAULT_OFFSET, ChannelColor::DEFAULT_SATURATION, ChannelColor::DEFAULT_LIGHTNESS },
        { 90.0, 0.0, 0.5, 0.2 }, { 222.5, 10.0, 1.0, 0.5 }, { 137.508, 120.0, 0.0, 0.3 }, { 33.3, 359.9, 0.95, 0.45 },
        { -45.0, 20.0, 0.65, 0.30 },
    };
    for (const Settings& s : settings)
    {
        ChannelColor::setAngle(s.angle);
        ChannelColor::setOffset(s.offset);
        ChannelColor::setSaturation(s.saturation);
        ChannelColor::setLightness(s.lightness);
        for (int channel = -3; channel <= 300; channel++)
            for (bool big : { false, true })
                put(QJsonObject{ { "k", "badge" }, { "angle", bits(s.angle) }, { "offset", bits(s.offset) },
                                  { "saturation", bits(s.saturation) }, { "lightness", bits(s.lightness) },
                                  { "channel", channel }, { "big", big }, { "hue", bits(ChannelColor::hue(channel)) },
                                  { "out", ChannelBadge::style(channel, big) } });
    }
}

static void css()
{
    const QStringList colours = { "", "#ff0000", "rgba(1, 2, 3, 4)", "%1 &amp; <x>" };
    const QStringList panels = { "Library", "Inspector", "AudioLevels", "Preview", "Live", "Clock", "ServerStatus",
                                 "Activity", "TriggerBanks", "NDI", "Performance", "Unknown" };
    for (int i = 0; i < 400; i++)
    {
        auto pick = [&colours]() { return colours.at(int(next() % colours.size())); };
        QJsonObject record{ { "k", "css" } };
        QJsonObject values;
        values["headerLineMaster"] = pick();
        values["headerBlockMaster"] = pick();
        values["headerTextMaster"] = pick();
        values["headerLineRundown"] = pick();
        values["headerBlockRundown"] = pick();
        values["headerTextRundown"] = pick();
        values["librarySectionLine"] = pick();
        const bool customize = (next() % 2) == 0;
        values["customizeHeaders"] = customize;
        ColorCache::setHeaderLineMaster(values["headerLineMaster"].toString());
        ColorCache::setHeaderBlockMaster(values["headerBlockMaster"].toString());
        ColorCache::setHeaderTextMaster(values["headerTextMaster"].toString());
        ColorCache::setHeaderLineRundown(values["headerLineRundown"].toString());
        ColorCache::setHeaderBlockRundown(values["headerBlockRundown"].toString());
        ColorCache::setHeaderTextRundown(values["headerTextRundown"].toString());
        ColorCache::setLibrarySectionLine(values["librarySectionLine"].toString());
        ColorCache::setCustomizeHeaders(customize);
        ColorCache::cachedLineOverrides().clear();
        ColorCache::cachedBlockOverrides().clear();
        ColorCache::cachedTextOverrides().clear();
        QJsonArray overrides;
        for (int j = int(next() % 5); j > 0; j--)
        {
            const QString panel = panels.at(int(next() % panels.size()));
            const QString line = pick(), block = pick(), text = pick();
            ColorCache::setLineOverride(panel, line);
            ColorCache::setBlockOverride(panel, block);
            ColorCache::setTextOverride(panel, text);
            overrides.append(QJsonArray{ panel, line, block, text });
        }
        values["overrides"] = overrides;
        record["in"] = values;
        record["out"] = WidgetHeaderCSS::generate();
        put(record);
    }
}

static const QStringList tricky = {
    "", " ", "Studio A", "  Studio\tA \n", "x\"y\\z/", QString::fromUtf8("caf\xC3\xA9 \xE2\x80\x99 \xF0\x9F\x8E\xAC"),
    QString("a") + QChar(1) + "b" + QChar(0x7f) + "c" + QChar(0x1f), QString(70, 'x'), QString(59, 'x') + QString::fromUtf8("\xF0\x9F\x8E\xAC") + "yy",
    QString::fromUtf8("\xC2\xA0nbsp\xC2\xA0"), QString::fromUtf8("\xE2\x80\xA8line\xE2\x80\xA9"), "tab\there", "%1 %2",
    QString(58, 'y') + "   z" + QString(10, 'q'),
};

static void layout()
{
    for (const QString& name : tricky)
        put(QJsonObject{ { "k", "sanitise" }, { "in", name }, { "out", LayoutPreset::sanitiseName(name) } });

    QMap<QString, QString> values;
    for (int i = 0; i < tricky.size(); i++)
        values.insert(tricky.at(i), tricky.at((i + 3) % tricky.size()));
    values.insert(QString::fromUtf8("\xEF\xBF\xBD"), "private use and astral order");
    values.insert(QString::fromUtf8("\xF0\x9F\x8E\xAC"), "astral");
    QJsonObject in;
    for (auto it = values.constBegin(); it != values.constEnd(); ++it)
        in.insert(it.key(), it.value());
    put(QJsonObject{ { "k", "serialise" }, { "in", in }, { "out", LayoutPreset::serialise(values) } });

    const QStringList documents = {
        "{\"LayoutPanel1\":\"Library\",\"LayoutPanel1\":\"Preview\"}",
        "{\"LayoutPanel1\":\"a\\u0041\\n\\\"\"}", " {\"LayoutPanel1\":\"x\"} ", "{\"LayoutPanel1\":\"x\"} junk",
        "{\"LayoutPanel1\":null}", "{}", "null", "\"text\"", "{\"PanelSpan_Library\":\"2\",\"ShowEmptyPanels\":\"true\"}",
    };
    for (const QString& json : documents)
        for (const QString& scope : { LayoutPreset::scopePanel(), LayoutPreset::scopeSimple(), QString("x") })
        {
            QJsonObject result;
            const QMap<QString, QString> back = LayoutPreset::deserialise(json, scope);
            for (auto it = back.constBegin(); it != back.constEnd(); ++it)
                result.insert(it.key(), it.value());
            put(QJsonObject{ { "k", "deserialise" }, { "in", json }, { "scope", scope }, { "out", result } });
        }
}

static void release()
{
    const QStringList tags = {
        "v2.3.1", "2.3.1", "v2.3.1-206", "v2.3.1-build206", "build-206", "2.3.1 build 206", "nightly", "", "  ",
        "BUILD 7", "v99999999999.1", "v2.3.1.4.5", QString::fromUtf8("v\xD9\xA2.3"), QString::fromUtf8("\xD9\xA2"),
        "build", "v-1.2", "0.0.0", "1", "build 0", QString::fromUtf8("v2\xC2\xB2.3"),
    };
    for (const QString& tag : tags)
    {
        const ClientRelease::Version v = ClientRelease::parse(tag);
        put(QJsonObject{ { "k", "release" }, { "in", tag }, { "valid", v.valid }, { "major", v.major }, { "minor", v.minor },
                          { "revision", v.revision }, { "build", v.build }, { "text", v.text },
                          { "describe", ClientRelease::describe(v) } });
    }
    const QStringList sources = { "github:InkVolcano/casparcg-builds@x", "GITHUB: inkvolcano/casparcg-builds//", "@", "a@b@c", "/",
                                  "someone/else", "inkvolcano/casparcg-builds-evil", "", "inkvolcano/casparcg-builds/extra" };
    for (const QString& source : sources)
        put(QJsonObject{ { "k", "source" }, { "in", source }, { "out", ClientRelease::normaliseSource(source) },
                          { "allowed", ClientRelease::isAllowedSource(source) } });
    const QString hash(64, '1');
    const QStringList sums = { hash + "  app.zip", hash + "\tapp.zip", "  " + hash + "  app.zip  ", hash + " *dir/sub\\app.zip",
                               QString(64, QChar(0x0661)) + "  app.zip", QString(64, 'F') + "  app.zip", "# " + hash + "  app.zip",
                               hash + "  App.zip", hash + "app.zip",
                               // mutation testing (item 364): more line shapes
                               " " + hash + " app.zip", hash + " other.zip\n" + QString(64, '2') + " app.zip", "\n\n" + hash + "  app.zip\r\n",
                               hash + "  /abs/app.zip", hash + "  app.zip.part", QString(63, '1') + "  app.zip", QString(65, '1') + "  app.zip",
                               "nohash", " app.zip", hash + " " };
    for (const QString& file : sums)
        put(QJsonObject{ { "k", "sha" }, { "in", file }, { "out", ClientRelease::sha256For("app.zip", file) } });

    // Mutation testing (item 364): the asset picked per platform, the label
    // a build gets, and download records.
    const QList<QStringList> assetLists = {
        { "casparcg-client-v2.3.1-209-windows.zip", "casparcg-client-v2.3.1-209-symbols.zip", "SHA256SUMS.txt" },
        { "SHA256SUMS.txt", "casparcg-client-windows.zip.sha256", "casparcg-client-windows.zip.asc", "client-symbols-windows.zip",
          "client-windows.pdb", "client-WINDOWS.ZIP", "client-windows.zip" },
        { "client.deb", "client.DEB", "client-linux.tar.gz" },
        { "client-arm64.dmg", "client-x86_64.dmg", "client.dmg" },
        { "client-x86_64.dmg", "client-ARM64.DMG" },
        { "notes.txt", "client-windows.txt", "symbols.deb", "client.windows.zip.asc" },
        { "client-windows-sha256.zip", "client-windows.zip" },
        {},
    };
    for (const QString& platform : { "windows", "linux", "macos-arm64", "macos-x86_64", "other" })
        for (const QStringList& names : assetLists)
            put(QJsonObject{ { "k", "asset" }, { "platform", platform }, { "in", QJsonArray::fromStringList(names) },
                              { "out", ClientRelease::assetFor(platform, names) } });

    const QStringList labelTags = { "v2.3.1-208", "v2.3.1-209", "v2.3.1-207", "v2.3.2", "nonsense" };
    for (const QString& candidate : labelTags)
        for (const QString& running : { "v2.3.1-208", "nonsense" })
            for (bool newest : { false, true })
                put(QJsonObject{ { "k", "label" }, { "in", candidate }, { "running", running }, { "newest", newest },
                                  { "out", ClientRelease::choiceLabel(ClientRelease::parse(candidate), ClientRelease::parse(running), newest) } });

    const QString h64(64, 'a');
    const QStringList records = {
        "tag=v2.3.1-209\nasset=a.zip\nsha256=" + h64 + "\nsize=10\nwhen=2026-12-10 10:00\n",
        "  tag = v2.3.1-209 \r\nasset= a.zip\nsha256=" + h64.toUpper() + "\nsize= 10\nwhen=\n",
        "=x\ntag=v2.3.1-209\nasset=a.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=a.zip\nsha256=" + h64 + "\nsize=0\n",
        "tag=v2.3.1-209\nasset=a.zip\nsha256=" + h64 + "\nsize=-5\n",
        "tag=v2.3.1-209\nasset=a.zip\nsha256=" + h64 + "\nsize=ten\n",
        "tag=v2.3.1-209\nasset=dir/a.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=.a.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=a\x01.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=a\x1f.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=a .zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=c:a.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=nonsense\nasset=a.zip\nsha256=" + h64 + "\nsize=10\n",
        "tag=v2.3.1-209\nasset=a.zip\nsha256=" + QString(63, 'a') + "\nsize=10\n",
        "tag=v2.3.1-209\nsha256=" + h64 + "\nsize=10\n",
        "",
    };
    for (const QString& text : records)
    {
        const ClientRelease::DownloadRecord r = ClientRelease::parseRecord(text);
        put(QJsonObject{ { "k", "record" }, { "in", text }, { "valid", r.valid }, { "tag", r.tag }, { "asset", r.asset },
                          { "sha256", r.sha256 }, { "size", QString::number(r.size) }, { "when", r.when } });
    }
}

static void logLines()
{
    const QStringList texts = {
        "[2026-11-15 09:38:20.246] [8990] [D] a\r\n  b\r\n[2026-11-15 09:38:20.246] [1] [W]  two spaces\n",
        "pre\n[2026-11-15 09:38:20.2] [x] [F]\n[2026-11-15 09:38:20.246]  [8990]\t[C] tabs\n",
        "[2026-11-15 09:38:20.246] [8990] [X] bad level\n[2026-11-15 09:38:20.246][8990] [I] no space\n",
        QString::fromUtf8("[\xD9\xA2\xD9\xA0\xD9\xA2\xD9\xA6-11-15 09:38:20.246] [1] [I] arabic year\n"),
        "\n\n", "only", "[2026-11-15 09:38:20.246] [8990] [I] last line without newline",
    };
    for (const QString& text : texts)
    {
        QJsonArray entries;
        for (const LogLines::Entry& entry : LogLines::parse(text))
            entries.append(QJsonObject{ { "time", entry.time }, { "level", QString(entry.level) }, { "text", entry.text },
                                        { "format", LogLines::format(entry) } });
        put(QJsonObject{ { "k", "loglines" }, { "in", text }, { "out", entries } });
    }
}

static const char* const SHIPPED =
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\n<configuration>\n    <paths>\n        <media-path>media/</media-path>\n"
    "        <log-path disable=\"false\">log/</log-path>\n        <data-path>data/</data-path>\n        <template-path>template/</template-path>\n"
    "    </paths>\n    <lock-clear-phrase>secret</lock-clear-phrase>\n    <channels>\n        <channel>\n            <video-mode>720p5000</video-mode>\n"
    "            <consumers>\n                <screen />\n                <system-audio />\n            </consumers>\n        </channel>\n    </channels>\n"
    "    <controllers>\n        <tcp>\n            <port>5250</port>\n            <protocol>AMCP</protocol>\n        </tcp>\n    </controllers>\n"
    "    <amcp>\n        <media-server>\n            <host>localhost</host>\n            <port>8000</port>\n        </media-server>\n    </amcp>\n"
    "</configuration>\n\n<!--\n<log-level> info  [trace|debug|info|warning|error|fatal]</log-level>\n<channels><channel><video-mode>PAL</video-mode></channel></channels>\n-->\n";

static const char* const RICH =
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<!-- before -->\r\n<configuration>\r\n  <paths><media-path>media/</media-path><log-path disabled='true'>log/</log-path></paths>\r\n"
    "  <log-level>debug</log-level><accelerator>vulkan</accelerator>\r\n  <video-modes><video-mode><id>my1080</id><width>1920</width><height>0</height>"
    "<time-scale>25000</time-scale><duration>1000</duration></video-mode><video-mode><id>pal</id></video-mode><mode/></video-modes>\r\n"
    "  <channels>\r\n    <channel><video-mode>my1080</video-mode><color-depth>16</color-depth><color-space>BT2020</color-space>\r\n"
    "      <consumers><decklink><device>2</device><video-mode>MY1080</video-mode><pixel-format>rgba</pixel-format><key-only>1</key-only>"
    "<subregion><src-x>10</src-x><width>x</width></subregion><vanc/><ports><port><device>3</device></port><port/><wrong/></ports></decklink>"
    "<decklink><device>2</device></decklink><ndi><name>A &amp; B</name></ndi><bluefish/><artnet><fixtures><fixture><type>dimmer</type><start-address>510</start-address>"
    "<fixture-count>3</fixture-count></fixture><fixture><type>RGB</type><start-address>1</start-address><fixture-count>2</fixture-count>"
    "<fixture-channels>2</fixture-channels></fixture><light/></fixtures><refresh-rate>0</refresh-rate><host>10.0.0.256</host></artnet>"
    "<ffmpeg><path>out.mp4</path></ffmpeg><ffmpeg><path>out.mp4</path></ffmpeg><screen><delay>40ms</delay><stretch>Fill</stretch></screen>"
    "<system-audio><delay>2 frames</delay></system-audio><unknown/></consumers>\r\n"
    "      <producers><producer id=\"10\">AMB LOOP</producer><producer id=\"10\">RED</producer><producer>x</producer><other/><producer id=\"20\"/></producers>\r\n"
    "    </channel><channel/><notachannel/>\r\n  </channels>\r\n"
    "  <controllers><tcp><port>5250</port><protocol>amcp</protocol></tcp><tcp><port>5250</port><protocol>OSC</protocol><host>0.0.0.0</host></tcp><udp/></controllers>\r\n"
    "  <osc><default-port>70000</default-port><predefined-clients><predefined-client><address>127.0.0.1</address><port>6250</port></predefined-client>"
    "<predefined-client><address>host</address></predefined-client><client/></predefined-clients></osc>\r\n"
    "  <html><enable-gpu>yes</enable-gpu><angle-backend>D3D11</angle-backend></html><ndi><discovery-server>x:1</discovery-server></ndi>\r\n"
    "  <amcp><media-server><port>-1</port></media-server></amcp><ffmpeg><producer><threads>1.5</threads><options><http>-a b</http></options></producer></ffmpeg>\r\n"
    "  <flash><buffer-depth/></flash>\r\n</configuration>\r\n<!-- after 1 --><!-- after 2 -->\r\n";

static QJsonObject documentJson(const ServerConfigXml::Document& d)
{
    return QJsonObject{ { "ok", d.ok }, { "error", d.error }, { "line", d.errorLine },
                        { "written", d.ok ? ServerConfigXml::write(d) : QString() } };
}

static void xml()
{
    QStringList inputs = {
        SHIPPED, RICH, ServerConfigSchema::starterConfig(),
        "<a>x &amp;  &lt; y</a>", "<a>&amp;  &lt;</a>", "<a>p<![CDATA[ ]]>q</a>", "<a>l1\r\nl2\rl3</a>",
        "<a b=\"x\ty\nz\r\nw &#10; &amp;\"/>", "<a xmlns=\"u\" xmlns:p=\"v\" p:c=\"1\" d=\"2\"><p:e/></a>",
        "<a><!-- x -- y --></a>", "", "   ", "<a>", "<a></b>", "<a/><b/>", "<a/>junk", "junk<a/>", "<a>&foo;</a>",
        "<a>&#x41;&#66;</a>", "<!DOCTYPE a [ <!ENTITY e \"zz\"> ]><a>&e;</a>", "<?xml version=\"1.0\"?>\n<a/>\n<!-- c -->\n",
        "<a>x\n\n<b>\n</a>", "<a b='1' b='2'/>", "<a>]]></a>", "<a>&amp</a>", "<a b=\"<\"/>",
        QString::fromUtf8("\xEF\xBB\xBF<a/>"), QString::fromUtf8("<a>\xC2\xA0</a>"), "<x:a/>",
        "<a>  text <b/> more <!-- c --> end  </a>", "<a><b>1</b>text</a>", "<a>\n  <b/>\n</a>", "<a/>\n\n",
        "<!-- only a comment -->", "<a t=\"&quot;&apos;&lt;&gt;\">&quot;</a>", "<a>\t</a>", "<a><b></b></a>",
        "<a>x<!-- c -->y</a>", "<a><?pi x?>t</a>", "<a>&#0;</a>", "<a>&#xD800;</a>", "<a b=c/>", "<a b/>",
        "<a\nb=\"1\"\n/>", "<a><b>\n\n</b></a>", "\n\n<a>\n<b\n",
    };
    for (const QString& input : inputs)
        put(QJsonObject{ { "k", "xml" }, { "in", input }, { "out", documentJson(ServerConfigXml::parse(input)) } });

    // Damaged copies of real configs: every way of cutting one short, and
    // characters dropped at deterministic places.
    for (const QString& base : { QString(SHIPPED), QString(RICH) })
    {
        for (int cut = 0; cut < base.size(); cut += 7)
            put(QJsonObject{ { "k", "xml-damaged" }, { "in", base.left(cut) },
                              { "out", documentJson(ServerConfigXml::parse(base.left(cut))) } });
        for (int i = 0; i < 300; i++)
        {
            QString damaged = base;
            damaged.remove(int(next() % damaged.size()), 1);
            put(QJsonObject{ { "k", "xml-damaged" }, { "in", damaged }, { "out", documentJson(ServerConfigXml::parse(damaged)) } });
        }
    }
}

static QString typeName(ServerConfigSchema::Type type)
{
    using ServerConfigSchema::Type;
    switch (type)
    {
        case Type::Bool: return "Bool";
        case Type::Int: return "Int";
        case Type::Float: return "Float";
        case Type::Text: return "Text";
        case Type::Path: return "Path";
        case Type::Enum: return "Enum";
        case Type::VideoMode: return "VideoMode";
        case Type::Host: return "Host";
        case Type::IPv4: return "IPv4";
        case Type::Port: return "Port";
        case Type::Timespan: return "Timespan";
        case Type::Presence: return "Presence";
    }
    return "?";
}

static void schema()
{
    const QStringList kinds = { "general", "paths", "scanner", "osc", "html", "ndi", "ffmpeg", "audio", "flash", "channel",
                                "screen", "decklink", "port", "ndi-output", "system-audio", "ffmpeg-output", "artnet",
                                "fixture", "bluefish", "producer", "tcp", "predefined-client", "custom-mode", "template-host",
                                "nonsense" };
    for (const QString& kind : kinds)
    {
        QJsonArray fields;
        for (const ServerConfigSchema::Field& f : ServerConfigSchema::fieldsFor(kind))
            fields.append(QJsonObject{ { "path", f.path }, { "type", typeName(f.type) }, { "default", f.defaultText },
                                       { "values", QJsonArray::fromStringList(f.values) }, { "since", int(f.since) },
                                       { "label", f.label }, { "help", f.help }, { "required", f.required },
                                       { "keepGroups", f.keepGroups }, { "caseSensitive", f.caseSensitive },
                                       { "section", f.section } });
        put(QJsonObject{ { "k", "fields" }, { "in", kind }, { "out", fields } });
    }

    const QStringList values = { "", " ", "true", "TRUE", "1", "0", "-3", "+4", "12345678901234567890", "1.5", "1e3", "inf",
                                 "nan", "0x10", "65535", "65536", "0", "127.0.0.1", "256.1.1.1", "01.2.3.4", "10.0.0.1 ",
                                 "40ms", "2", "1.5s", QString::fromUtf8("3\xC2\xB5s"), QString::fromUtf8("3\xCE\xBCs"),
                                 "3 ms", "PAL", "pal", "dci1080p2500", "DCI", "my1080", "BT709", "bt709", "Fill",
                                 QString::fromUtf8("\xD9\xA1\xD9\xA2"), "1 2" };
    for (const QString& kind : kinds)
        for (const ServerConfigSchema::Field& f : ServerConfigSchema::fieldsFor(kind))
            for (const QString& value : values)
                put(QJsonObject{ { "k", "value" }, { "kind", kind }, { "path", f.path }, { "in", value },
                                  { "out", ServerConfigSchema::valueProblem(f, value, QStringList() << "my1080") } });

    const QStringList versions = { "2.5.0 7a5e4e2 Stable", "2.4.3", "1.9", "3.0", "2.10", "master", "MASTER x", "", "x",
                                   QString::fromUtf8("\xD9\xA2.5") };
    for (const QString& text : versions)
        put(QJsonObject{ { "k", "version" }, { "in", text }, { "out", int(ServerConfigSchema::versionFromText(text)) } });

    QStringList configs = { SHIPPED, RICH, ServerConfigSchema::starterConfig(), "<configuration><paths>", "<other/>",
                            "<configuration/>", "<configuration><paths/><channels/><controllers/></configuration>" };
    for (const QString& config : configs)
    {
        const ServerConfigXml::Document document = ServerConfigXml::parse(config);
        for (int version = 0; version <= 2; version++)
            for (bool windows : { true, false })
            {
                QJsonArray problems;
                for (const ServerConfigSchema::Problem& p :
                     ServerConfigSchema::check(document, ServerConfigSchema::Version(version), windows))
                    problems.append(QJsonObject{ { "stops", p.stopsServer }, { "where", p.where }, { "text", p.text } });
                put(QJsonObject{ { "k", "check" }, { "in", config }, { "version", version }, { "windows", windows },
                                  { "out", problems } });
            }

        // Titles and new items, for every element of the file.
        if (!document.ok)
            continue;
        QList<ServerConfigXml::NodePtr> all = { document.root };
        for (int i = 0; i < all.size(); i++)
            for (const ServerConfigXml::NodePtr& c : ServerConfigXml::elements(all.at(i)))
                all.append(c);
        const QStringList itemKinds = { "channel", "screen", "decklink", "ndi", "system-audio", "ffmpeg", "artnet", "bluefish",
                                        "producer", "tcp", "predefined-client", "custom-mode", "template-host", "port",
                                        "fixture", "other" };
        for (int i = 0; i < all.size(); i++)
            for (const QString& kind : itemKinds)
            {
                const ServerConfigXml::NodePtr item = ServerConfigSchema::newItem(kind, document.root, all.at(i));
                ServerConfigXml::Document single;
                single.ok = true;
                single.root = item;
                put(QJsonObject{ { "k", "item" }, { "config", config }, { "index", i }, { "kind", kind },
                                  { "title", ServerConfigSchema::itemTitle(all.at(i), kind, i) },
                                  { "new", ServerConfigXml::write(single) } });
            }
    }
}

static void serverReleases()
{
    const QStringList configs = { SHIPPED, RICH,
        "<media-path>./././media/</media-path><data-path>  .\\data\\ </data-path><font-path a=\"1\">fonts</font-path><template-path></template-path>",
        "<!-- unclosed <media-path>m/</media-path>", "<media-path>a</media-path><!-- x --><media-path>b</media-path>",
        "<media-path>m</data-path><data-path>d</data-path>", "<media-path >m</media-path><media-pathx>m</media-pathx>",
        QString::fromUtf8("<media-path>\xC3\xA9t\xC3\xA9/</media-path><!--\xC3\xA9--><data-path>d</data-path>") };
    for (const QString& config : configs)
        for (const QString& folder : { QString("C:\\CasparCG\\CasparCG Server"), QString("D:/x/"), QString() })
        {
            const ServerReleases::CarriedConfig carried = ServerReleases::carryConfig(config, folder);
            put(QJsonObject{ { "k", "carry" }, { "in", config }, { "folder", folder }, { "xml", carried.xml },
                              { "changed", QJsonArray::fromStringList(carried.changed) } });
        }
    const QStringList tags = { "v2.5.1-stable", "V2.5.1-STABLE", "2.5.1-stable-stable", "v2.4.0-rc1", " v-x- ", "vv1", "v2.5.1-stable\n" };
    for (const QString& tag : tags)
        put(QJsonObject{ { "k", "tag" }, { "in", tag }, { "out", ServerReleases::versionFromTag(tag) } });
    const QStringList sizes = { "296M", "1.5G", "x", " 12K ", "1.2.3M", ".5M", "5", "5T", "" };
    for (const QString& size : sizes)
        put(QJsonObject{ { "k", "size" }, { "in", size }, { "out", QString::number(ServerReleases::listingSize(size)) } });
}

int main(int argc, char* argv[])
{
    if (argc != 2)
    {
        QTextStream(stderr) << "usage: common_batch_c <golden file to write>\n";
        return 2;
    }
    QFile file(QString::fromLocal8Bit(argv[1]));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return 1;
    out = &file;
    hsl();
    badge();
    css();
    layout();
    release();
    logLines();
    xml();
    schema();
    serverReleases();
    return 0;
}
