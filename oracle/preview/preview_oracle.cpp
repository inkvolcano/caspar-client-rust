// Prints what the original C++ client's own headers produce for the strings the
// preview panels build, one case a line:
//
//     function <TAB> JSON array of arguments <TAB> JSON string of the result
//
// crates/caspar-preview/tests/golden.rs feeds the same arguments to the Rust
// port and compares. Built by oracle/preview/build.sh.

#include "TemplatePreviewData.h"
#include "PresenterOutputRules.h"
#include "ReferenceCaptureRules.h"
#include "ReferenceImage.h"
#include "NdiInputRules.h"
#include "LoudnessMeter.h"
#include "FrozenRules.h"
#include "StreamCommand.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QTextStream>

static QTextStream out(stdout);

static void emitCase(const QString& function, const QJsonArray& arguments, const QString& result)
{
    out << function << "\t" << QString::fromUtf8(QJsonDocument(arguments).toJson(QJsonDocument::Compact)) << "\t"
        << QString::fromUtf8(QJsonDocument(QJsonArray{ result }).toJson(QJsonDocument::Compact)).mid(1).chopped(1) << "\n";
}

static QJsonArray pairs(const QList<QPair<QString, QString>>& fields)
{
    QJsonArray array;
    for (const auto& f : fields)
        array.append(QJsonArray{ f.first, f.second });
    return array;
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    out.setEncoding(QStringConverter::Utf8);

    // ---- TemplatePreviewData ------------------------------------------------
    const QList<QList<QPair<QString, QString>>> fieldSets = {
        {},
        { { "f0", "Name" } },
        { { "f0", QString::fromUtf8("S\xc3\xa9ville & \"Co\"") }, { "f1", "line one\nline two" }, { "label", "<b>Keynote</b>" } },
        { { "b", "2" }, { "aa", "3" }, { "a", "1" }, { "B", "4" }, { QString::fromUtf8("\xc3\xa9"), "5" }, { "a", "again" }, { "Z", "6" }, { "", "empty key" } },
        { { "f0", "tab\there, cr\r\nlf, quote ' and \\ slash / and \x01 control \x7f del" } },
        { { "f0", QString::fromUtf8("stra\xc3\x9f" "e \xf0\x9f\x98\x80 \xe2\x80\xa8 line sep") } },
        { { "f0", "a\rb\r\nc\nd" }, { "f1", "<&>'\"" } },
        { { "id\"quote", "x" }, { "key<", "y" } },
    };
    for (const auto& fields : fieldSets)
    {
        for (int json = 0; json < 2; json++)
            for (int upper = 0; upper < 2; upper++)
                for (int newline = 0; newline < 3; newline++)
                    emitCase("dataString", QJsonArray{ pairs(fields), json == 1, upper == 1, newline },
                             TemplatePreviewData::dataString(fields, json == 1, upper == 1, newline));
    }

    const QStringList debugData = {
        "{ \"hours\": \"0\", \"minutes\": \"15\" }",
        "{ 'f0': 'Name', 'f1': 'Title' }",
        "{ f0: someVariable }",
        "{}",
        "{ \"n\": 1, \"f\": 1.5, \"t\": true, \"z\": null, \"a\": [1, \"two\"], \"o\": { \"k\": \"v\" } }",
        "{ \"big\": 12345678901234567890, \"small\": 0.000001, \"neg\": -0.0, \"e\": 1e21, \"int\": 3.0 }",
        "{ \"b\": 1, \"a\": 2 }",
        "",
        "[1]",
        QString::fromUtf8("{ 'caf\xc3\xa9': 'it''s' }"),
        "{ 'a': 'say \"hi\"' }",
    };
    for (const QString& text : debugData)
        emitCase("debugDataAsJson", QJsonArray{ text }, TemplatePreviewData::debugDataAsJson(text));

    const QStringList literals = {
        "",
        "plain",
        QString::fromUtf8("a \"quote\", a 'quote', a \\backslash\\, a\nbreak, </script> and \xe2\x80\xa8"),
        QString::fromUtf8("\xe2\x80\xa9 paragraph, tab\t, cr\r, bell \x07, del \x7f, nul-ish \x01"),
        QString::fromUtf8("S\xc3\xa9ville \xf0\x9f\x98\x80 \xe6\x97\xa5\xe6\x9c\xac"),
        "{\"f0\":\"Name\"}",
        "<templateData><componentData id=\"f0\"><data id=\"text\" value=\"x\"/></componentData></templateData>",
    };
    for (const QString& text : literals)
        emitCase("jsString", QJsonArray{ text }, TemplatePreviewData::jsString(text));

    const int fits[][4] = { {480, 270, 1920, 1080}, {480, 400, 1920, 1080}, {300, 270, 1920, 1080}, {0, 270, 1920, 1080},
                            {357, 163, 1920, 1080}, {640, 360, 720, 576}, {333, 777, 1280, 720}, {1920, 1080, 1920, 1080},
                            {100, 100, 3840, 2160}, {5000, 300, 1024, 768} };
    for (const auto& f : fits)
    {
        const TemplatePreviewData::Fit fit = TemplatePreviewData::fit(f[0], f[1], f[2], f[3]);
        emitCase("fitScript", QJsonArray{ f[0], f[1], f[2], f[3] }, TemplatePreviewData::fitScript(fit, f[2], f[3]));
    }

    // ---- PresenterOutputRules -----------------------------------------------
    const QStringList addresses = { "192.168.1.20", "::ffff:192.168.1.20", "::FFFF:10.0.0.4", "fe80::1%12", "2001:db8::5", "127.0.0.1",
                                    "", "0.0.0.0", "::", "  10.0.0.9  ", "::ffff:1.2.3", "::1", "host.example%eth0" };
    for (const QString& address : addresses)
        emitCase("hostForUrl", QJsonArray{ address }, PresenterOutputRules::hostForUrl(address));

    const QStringList tokens = { "", "  ", "abc 1&2", "plain-_.~", QString::fromUtf8("t\xc3\xb6ken/\xe2\x82\xac+=?#%"), " padded " };
    for (const QString& address : QStringList{ "192.168.1.20", "fe80::1", "", "::ffff:10.0.0.4" })
        for (int port : { 3000, 8080, 0, 70000, 65535, -1 })
            for (const QString& token : tokens)
                emitCase("pageUrl", QJsonArray{ address, port, token }, PresenterOutputRules::pageUrl(address, port, token));
    emitCase("playCommand", QJsonArray{ 3, 999, "http://192.168.1.20:3000/runsheet?view=presenter&output=1" },
             PresenterOutputRules::playCommand(3, 999, "http://192.168.1.20:3000/runsheet?view=presenter&output=1"));
    emitCase("playCommand", QJsonArray{ 1, 0, "http://[fe80::1]:3000/runsheet?view=presenter&output=1&token=a%20b" },
             PresenterOutputRules::playCommand(1, 0, "http://[fe80::1]:3000/runsheet?view=presenter&output=1&token=a%20b"));
    emitCase("clearCommand", QJsonArray{ 3, 999 }, PresenterOutputRules::clearCommand(3, 999));
    emitCase("clearCommand", QJsonArray{ 12, 0 }, PresenterOutputRules::clearCommand(12, 0));

    // ---- ReferenceCaptureRules ----------------------------------------------
    for (int setting = 0; setting < 3; setting++)
    {
        for (int bits = 0; bits < 64; bits++)
        {
            ReferenceCaptureRules::Situation s;
            s.channel = 2;
            s.server = "Main";
            s.configRead = bits & 1;
            s.ndiDeclared = bits & 2;
            s.ndiAvailable = bits & 4;
            s.mediaFolderSet = bits & 8;
            s.ndiName = (bits & 16) ? "Channel 2" : "";
            s.ndiSource = (bits & 32) ? "PLAYOUT-1 (Channel 2)" : "";
            const ReferenceCaptureRules::Plan plan = ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting(setting), s);
            emitCase("plan", QJsonArray{ setting, bits }, QString("%1|%2").arg(int(plan.route)).arg(plan.why));
        }
    }
    const QList<QStringList> sourceSets = {
        { "PLAYOUT-1 (Channel 1)", "PLAYOUT-1 (channel 2)", "CAMERA-PC (Cam 1)" },
        { "PLAYOUT-1 (CasparCG 1)", "CAMERA-PC (Cam 1)" },
        { "PLAYOUT-1 (CasparCG 1)", "PLAYOUT-2 (CasparCG)" },
        { "NoBrackets", "PLAYOUT (A) (B)  ", "X ( spaced )", "CasparCG 12", "Y (CasparCG  3)" },
        {},
    };
    for (const QStringList& sources : sourceSets)
        for (const QString& name : QStringList{ "Channel 2", "Channel 3", "", "nobrackets", "B", " spaced ", "CasparCG 1" })
            emitCase("findSource", QJsonArray{ QJsonArray::fromStringList(sources), name }, ReferenceCaptureRules::findSource(sources, name));
    emitCase("stillCommand", QJsonArray{ 2, "42" }, ReferenceCaptureRules::stillCommand(2, ReferenceCaptureRules::stillName(42)));
    emitCase("stillCommand", QJsonArray{ 1, "1765342796123" }, ReferenceCaptureRules::stillCommand(1, ReferenceCaptureRules::stillName(1765342796123LL)));
    for (const QString& text : QStringList{ "", "ndi", "server", "auto", "NDI", "other" })
        emitCase("settingRoundTrip", QJsonArray{ text }, ReferenceCaptureRules::settingText(ReferenceCaptureRules::settingFrom(text)));

    // ---- ReferenceImage sizes -------------------------------------------------
    const int sizes[][2] = { {1920, 1080}, {1080, 1920}, {100, 100}, {0, 0}, {384, 216}, {1000, 10}, {7, 1000}, {720, 576}, {1, 1}, {3840, 2160}, {641, 479} };
    for (const auto& s : sizes)
    {
        const QSize hover = ReferenceImage::hoverSize(QSize(s[0], s[1]));
        emitCase("hoverSize", QJsonArray{ s[0], s[1] }, QString("%1x%2").arg(hover.width()).arg(hover.height()));
        const QSize stored = QSize(s[0], s[1]).scaled(ReferenceImage::MAX_SIDE, ReferenceImage::MAX_SIDE, Qt::KeepAspectRatio);
        emitCase("fitSize480", QJsonArray{ s[0], s[1] }, QString("%1x%2").arg(stored.width()).arg(stored.height()));
    }

    // ---- NdiInputRules --------------------------------------------------------
    const QStringList replies = {
        "200 NDI LIST OK\r\n1 \"MACHINE (Source)\" 10.0.0.5:5961\r\n2 \"OTHER (Cam 2)\" 10.0.0.6:5961\r\n\r\n",
        "200 NDI LIST OK\r\n\r\n",
        "200 NDI LIST OK\r\n1 \"A (x)\" 1.2.3.4:1\r\n1 \"A (x)\" 1.2.3.4:1\r\nnot a line\r\nx \"B\" addr\r\n3 \"\" addr\r\n 4  \"  C (y)  \"  addr\r\n5 \"quote \" inside\" addr\r\n",
        "501 NDI LIST FAILED\r\n",
        "400 ERROR\r\nNDI LIST\r\n",
        "404 NDI LIST ERROR\r\n",
        "200 NDI LIST OK\n1 \"UNIX (lf)\" a\n\n",
        "200 NDI LIST OK\r\n1 \"PART",
        "501",
        "",
        "\"1\" \"X\"",
    };
    for (const QString& reply : replies)
    {
        emitCase("parseList", QJsonArray{ reply }, NdiInputRules::parseList(reply).join("|"));
        emitCase("replyComplete", QJsonArray{ reply }, NdiInputRules::replyComplete(reply) ? "true" : "false");
    }

    // ---- Loudness text --------------------------------------------------------
    for (double lufs : { -23.04, -23.05, -22.95, 0.0, -0.04, -70.0, -9.999, 3.25, -12.35, -0.05, -100.25 })
        emitCase("loudnessText", QJsonArray{ lufs }, Loudness::text(lufs));
    emitCase("loudnessText", QJsonArray{ "none" }, Loudness::text(Loudness::none()));

    // ---- The Live panel's stream commands, as CasparDevice sends them ---------
    for (const QString& parameters : QStringList{ "", "  ", "-format mpegts -codec:v mpeg2video -q:v {quality} -filter:v {key}scale={width}:{height}" })
        for (int key = 0; key < 2; key++)
            for (int compact = 0; compact < 2; compact++)
            {
                const int w = compact ? 288 : 0, h = compact ? 162 : 0;
                emitCase("startStream", QJsonArray{ 2, 9250, 25, key == 1, parameters, w, h },
                         StreamCommand::buildAdd(2, 9250, StreamCommand::parametersFor(parameters, 25, key == 1, w, h)));
            }
    emitCase("stopStream", QJsonArray{ 2, 9250 }, StreamCommand::buildRemove(2, 9250));

    out.flush();
    return 0;
}
