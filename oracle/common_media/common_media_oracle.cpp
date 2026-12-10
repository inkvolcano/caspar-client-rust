// Oracle for caspar-common batch B (media, audio and templates).
//
// Compiles the original C++ headers from src/Common of inkvolcano/casparcg-client
// against Qt 6 and prints what they produce for a fixed set of inputs, one
// "label<TAB>value" line each. crates/caspar-common/tests/common_media_oracle.rs
// produces the same lines from the Rust port and compares them with the golden
// file this writes (crates/caspar-common/tests/golden/common_media.txt).
//
// Build and run with oracle/common_media/build.sh (CASPARCG_CLIENT=path to casparcg-client).

#include "Common/ClipWindow.h"
#include "Common/LoudnessMeter.h"
#include "Common/MediaCheck.h"
#include "Common/MediaInfoSummary.h"
#include "Common/MeterBallistics.h"
#include "Common/AudioLevelTrack.h"
#include "Common/NdiInputRules.h"
#include "Common/OgrafLibrary.h"
#include "Common/OgrafManifest.h"
#include "Common/PresenterOutputRules.h"
#include "Common/ReferenceCaptureRules.h"
#include "Common/ReferenceImage.h"
#include "Common/TemplatePreviewData.h"
#include "Common/TemplateRoot.h"
#include "Common/TemplateScan.h"
#include "Common/WatchFolderRules.h"

#include <QtCore/QTextStream>

#include <cmath>

static QTextStream out(stdout);

static void line(const QString& label, const QString& value)
{
    QString v = value;
    v.replace("\\", "\\\\").replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t");
    out << label << "\t" << v << "\n";
}

static QString num(double d) { return QString::number(d, 'f', 9); }
static QString flag(bool b) { return b ? "true" : "false"; }

static const char* jsonCases[] = {
    "{\"a\":[1.0,2.50,1e2,-0.0,0.1,9007199254740993,18446744073709551616,1e300,-5,1e-7,123456.789e3,\"\\u00e9\\t\\u0001/\\u007f\\ud83d\\ude00\\q\"],\"b\":{\"z\":1,\"a\":null,\"\\u00e9\":2,\"Z\":3,\"z\":4},\"c\":true}",
    "{ this is not json", "[1,2,3]", "{\"a\":1,}", "{\"a\" 1}", "{\"a\":1", "[1,2", "{\"a\":\"x", "{\"a\":tru}",
    "{} x", "{\"a\":01}", "[1E400]", "[1e-400]", "[nul]", "[null]", "{\"a\":nul}", "[-]", "[1 2]", "[1,]", "[,1]",
    "{\"a\":1 \"b\":2}", "{,}", "{\"a\"}", "[\"x\"]  ", "[0.000001,1234567890123456789012,5e-324,0.5e1]", "\"just a string\"",
};

static const char* mediaInfoCases[] = {
    R"J({"field_order":"progressive","streams":[{"codec":{"long_name":"H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10","type":"video"},"width":1920,"height":1080,"pix_fmt":"yuv420p","duration":"10.000000","nb_frames":"250"},{"codec":{"long_name":"AAC (Advanced Audio Coding)","type":"audio"},"channels":2,"sample_rate":"48000"}],"format":{"duration":"155.2"}})J",
    R"J({"field_order":"bff","streams":[{"codec":{"long_name":"DV (Digital Video)","type":"video"},"width":720,"height":576,"pix_fmt":"yuv420p","duration":"3","nb_frames":"75"},{"codec":{"long_name":"PCM signed 16-bit little-endian","type":"audio"},"channels":1,"sample_rate":"44100"}],"format":{"duration":"3599.5"}})J",
    R"J({"field_order":"progressive","streams":[{"codec":{"long_name":"VP8","type":"video"},"width":"640","height":"360","pix_fmt":"ya8","nb_frames":"1001","duration":"40.04"},{"codec":{"name":"opus","type":"audio"},"channels":6,"sample_rate":"22050"}],"format":{"duration":"7322.49"}})J",
    R"J({"streams":[{"codec":{"long_name":"Some codec (x) image","type":"video"},"width":10,"height":0,"nb_frames":"37","duration":"1.7"}],"format":{"duration":"0.4"}})J",
    R"J({"field_order":"progressive","streams":[{"codec":{"long_name":"PCM unsigned 8 bit","type":"audio"},"channels":2,"sample_rate":"8000"}],"format":{"duration":"61.5"}})J",
    R"J({"streams":[{"codec_type":"video","codec_long_name":"Motion JPEG","width":1,"height":1}]})J",
    R"J({"path":"C:\CasparCG\media\x.mov","streams":[{"codec":{"long_name":"Apple ProRes (iCodec Pro)","type":"video"},"width":1920,"height":1080,"duration":"30","nb_frames":"719"}],"format":{"duration":"30"}})J",
    "[]", "{}", "garbage",
};

static const char* ografCases[] = {
    R"J({"id":"x","main":"g.mjs","stepCount":2.5,"schema":{"type":"object","properties":{
        "z":{"type":"number","default":0.1},"a":{"type":"number","default":1e21},"b":{"type":"number","default":123456789},
        "c":{"type":"number","default":-0.0},"d":{"type":"array","default":[1,2.50,"x",{"k":null,"\u00e9":true}]},
        "e":{"type":"object","default":{"b":1,"a":[]}},"f":{"type":"string","default":null},"g":{"enum":[1.5,true,"a|b",null,"",{"x":1}]},
        "h":{"type":"integer","default":9007199254740993},"i":{"type":"number","default":1e-7},"\u00c9":{"title":"","default":"accent"},
        "nest":{"type":"object","properties":{"deep":{"type":"object","properties":{"leaf":{"type":"boolean","default":false}}},"plain":{"type":"string"}}}}}})J",
    R"J({"id":"y","main":"sub/g.mjs","name":"  ","stepCount":3e10,"supportsRealTime":"yes","customActions":[{"id":"a"},{"name":"no id"},5,{"id":"b","name":"B"}],"thumbnails":[{"file":"t.png"},{"file":"../t.png"},{"file":"\\x.png"},{"file":"C:t.png"},{}]})J",
    R"J({"id":"x","main":"..mjs"})J", "{\"id\":\"x\",\"main\":\"a\\\\b.mjs\"}", "{ this is not json", "[1]", "{\"id\":\"\",\"main\":\"x\"}",
};

int main(int argc, char* argv[])
{
    Q_UNUSED(argc);
    Q_UNUSED(argv);

    // ---- Qt JSON, through TemplatePreviewData and Ograf, which use it.
    for (const char* json : jsonCases)
    {
        QJsonParseError error;
        const QJsonDocument doc = QJsonDocument::fromJson(QByteArray(json), &error);
        line(QString("json %1").arg(QString::fromUtf8(json).left(40)),
             error.error != QJsonParseError::NoError ? "error: " + error.errorString()
                                                     : QString::fromUtf8(doc.toJson(QJsonDocument::Compact)));
    }

    // ---- ClipWindow
    const double clip[][4] = { {8.2, 32.12, 4.0, 10.0}, {3.68, 32.12, 0, 32.12}, {5, 30, 10, 0}, {15, 32, 4, 10}, {-1, -5, -3, -2}, {1e9, 3, 2, 0} };
    for (const auto& c : clip)
    {
        const ClipWindow::Window w = ClipWindow::from(c[0], c[1], c[2], c[3]);
        line(QString("clip %1 %2 %3 %4").arg(c[0]).arg(c[1]).arg(c[2]).arg(c[3]),
             QStringList({ num(w.in), num(w.out), num(w.length), num(w.elapsed), num(w.remaining) }).join(" "));
    }

    // ---- NDI input
    line("ndi play", NdiInputRules::command("PLAY", 2, 10, "STUDIO-PC (Camera 1)", "MIX", 20, "Linear", "RIGHT", false));
    line("ndi percent", NdiInputRules::command("LOADBG", 1, 20, " A%1 (B%2) \\ \"q\" ", "WIPE", 5, "easeInSine", "LEFT", true));
    line("ndi list", NdiInputRules::parseList("200 NDI LIST OK\r\n1 \"A (B)\" x\r\n  02 \" C (D) \" y\r\n+3 \"E\" z\r\nx4 \"F\" w\r\n1 \"A (B)\" again\r\n5 \"G \"H\" I\" j\r\n\r\n").join("|"));
    line("ndi complete", QStringList({ flag(NdiInputRules::replyComplete("404 X\n")), flag(NdiInputRules::replyComplete("200 OK\r\n")),
                                       flag(NdiInputRules::replyComplete("200 OK\n\n")), flag(NdiInputRules::replyComplete("400")) }).join(" "));

    // ---- Presenter output
    for (const char* a : { "192.168.1.20", "::FFFF:10.0.0.1", "::ffff:abcd", " fe80::1%eth0 ", "0.0.0.0", "::", "%x", "host.local" })
        line(QString("presenter host %1").arg(a), PresenterOutputRules::hostForUrl(a));
    line("presenter url", PresenterOutputRules::pageUrl("10.0.0.4", 3000, QString::fromUtf8(" t\xc3\xa9st/~_-.+=&% ")));
    line("presenter play", PresenterOutputRules::playCommand(3, 999, "http://x/%1?a=%2"));
    line("presenter clear", PresenterOutputRules::clearCommand(1, 0));

    // ---- Reference capture
    ReferenceCaptureRules::Situation s;
    s.channel = 3;
    s.server = "Main";
    line("capture why none", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Automatic, s).why);
    s.configRead = true;
    line("capture why declared", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Ndi, s).why);
    s.ndiDeclared = true;
    line("capture why runtime", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Ndi, s).why);
    s.ndiAvailable = true;
    line("capture why unnamed", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Ndi, s).why);
    s.ndiName = "Out 1";
    line("capture why missing", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Ndi, s).why);
    line("capture why server", ReferenceCaptureRules::plan(ReferenceCaptureRules::Setting::Server, s).why);
    line("capture setting", ReferenceCaptureRules::settingText(ReferenceCaptureRules::settingFrom("NDI")));
    const QStringList sources = { "A (Out 1) ", "B (out 1)", "C (CasparCG)", "D (CasparCG 2)", "E CasparCG", "F (x (CasparCG 3))", "G (CasparCG  4)" };
    line("capture find named", ReferenceCaptureRules::findSource(sources, " OUT 1 "));
    line("capture find unnamed", ReferenceCaptureRules::findSource({ "E CasparCG", "F (x (CasparCG 3))", "D (CasparCG 2)\n" }, ""));
    line("capture still", ReferenceCaptureRules::stillCommand(2, ReferenceCaptureRules::stillName(1765340000123)));

    // ---- Reference image (the strings; the picture bytes come from a different encoder)
    line("image suffixes", QStringList({ flag(ReferenceImage::isImageFile(".png")), flag(ReferenceImage::isImageFile("a.GiF")),
                                         flag(ReferenceImage::isImageFile("a.png/")), flag(ReferenceImage::isImageFile("a.tga")) }).join(" "));
    for (const QSize& size : { QSize(1920, 1080), QSize(200, 100), QSize(300, 600), QSize(1, 1000), QSize(1000, 1), QSize(0, 5), QSize(385, 217) })
    {
        const QSize h = ReferenceImage::hoverSize(size);
        line(QString("image hover %1x%2").arg(size.width()).arg(size.height()), QString("%1x%2").arg(h.width()).arg(h.height()));
    }
    line("image note", ReferenceImage::hoverHtml("", " a \"b\" & <c>\n d' "));
    line("image hint", ReferenceImage::hoverWithHint("", "n", "<h> & \"h\""));
    line("image bad uri", ReferenceImage::tooltipHtml("data:image/png;base64,!!!!"));
    line("image marks", ReferenceImage::markGlyphs("data:image/x", "n"));

    // ---- Watch folders
    using WatchFolderRules::Media;
    QList<Media> all;
    for (const char* n : { "IN/b", "IN/B2", "in/a", "IN/_x", "IN/Z", "IN/\xc3\xa9t\xc3\xa9", "IN/SUB/deep", "INX/no", "IN/a" })
    {
        Media m;
        m.name = QString::fromUtf8(n);
        m.type = "MOVIE";
        all << m;
    }
    QStringList names;
    for (const Media& m : WatchFolderRules::fresh(all, " \\in\\ ", { "in/b2" }))
        names << m.name;
    line("watch fresh", names.join("|"));
    line("watch gone", WatchFolderRules::gone(all, "IN", { "IN/A", "in/gone", "OUT/x" }).join("|"));
    line("watch folders", WatchFolderRules::foldersOf({ "b/x/y", "a//b/c", "/lead/x", "B/z", "_/q", "\xc3\xa9/x" }).join("|"));
    line("watch seen", WatchFolderRules::splitSeen(" a \n\nb\nA\n\xc3\x9f").join("|"));

    // ---- Media check
    MediaCheck::Evidence e;
    e.libraryUsable = true;
    line("mediacheck explain", MediaCheck::explain("STILL", "  a%1 b  ", e));
    line("mediacheck extensions", MediaCheck::extensionsFor("PLAYOUT").join(","));

    // ---- Media info
    for (const char* json : mediaInfoCases)
        line(QString("mediainfo %1").arg(QString::fromUtf8(json).left(50)), MediaInfoSummary::summarize(QByteArray(json), false)
             + " / " + MediaInfoSummary::summarize(QByteArray(json), true));
    for (double r : { 23.976, 23.99, 24.01, 12.5, 15.0, 0.001, 47.123, 1000.0, 59.94, 29.95, 7.005 })
        line(QString("mediainfo rate %1").arg(r), MediaInfoSummary::rateText(r));
    for (double l : { 0.0, 0.49, 0.5, 59.5, 3599.5, 3600.0, 86399.4, -3.0, 1e6 })
        line(QString("mediainfo length %1").arg(l), MediaInfoSummary::lengthText(l));

    // ---- Loudness and meters
    {
        Loudness::Meter m;
        m.configure(48000, 2);
        std::vector<float> planar(480 * 2);
        double phase = 0;
        for (int block = 0; block < 400; block++)
        {
            for (int i = 0; i < 480; i++)
            {
                const float v = float(0.1 * std::sin(phase));
                phase += 2.0 * 3.14159265358979323846 * 1000.0 / 48000;
                planar[i] = v;
                planar[480 + i] = float(0.5 * v);
            }
            m.addPlanar(planar.data(), 480, 480);
        }
        line("loudness meter", QStringList({ num(m.momentary()), num(m.shortTerm()), num(m.integrated()), num(m.seconds()) }).join(" "));
        Loudness::PeakEstimate p;
        qint64 t = 1234567;
        for (int i = 0; i < 400; i++, t += 37)
            p.add({ 0.2 + (i % 7) * 0.01, 0.1, 0.05, 0.3, 0.3, 0.02 }, t);
        line("loudness estimate", QStringList({ num(p.shortTerm(t)), num(p.integrated()) }).join(" "));
    }
    for (double v : { -23.04, -23.05, -0.04, 0.0, -70.25, Loudness::none() })
        line(QString("loudness text %1").arg(v), Loudness::text(v));
    {
        MeterBallistics::Meter meter;
        meter.reset();
        QStringList trace;
        const double readings[] = { -20, -3, -40, -40, -61, -0.05, -10, -10 };
        qint64 t = 0;
        for (double r : readings)
        {
            meter.addReading(r, t);
            trace << num(meter.level()) + "/" + num(meter.peak()) + "/" + flag(meter.clipped());
            t += 333;
        }
        for (int i = 0; i < 6; i++)
        {
            t += 700;
            meter.advanceTo(t);
            trace << num(meter.level()) + "/" + num(meter.peak());
        }
        line("meter trace", trace.join(" "));
        AudioLevelTrack track;
        track.addPeak(0, 0, 0.123456789);
        track.addPeak(41, 7, 1.7);
        QStringList levels;
        for (double l : track.dbfsAt(45))
            levels << num(l);
        line("level track", levels.join(" ") + " | " + num(AudioLevelTrack::dbfsFor(0.123456789)));
    }

    // ---- OGraf
    for (const char* json : ografCases)
    {
        const Ograf::Manifest m = Ograf::parse(QByteArray(json));
        QStringList actions;
        for (const Ograf::CustomAction& a : m.customActions)
            actions << a.id + "=" + a.name;
        line(QString("ograf %1").arg(QString::fromUtf8(json).left(30)),
             QStringList({ flag(m.valid), m.error, m.id, m.name, QString::number(m.stepCount), flag(m.supportsRealTime),
                           actions.join(","), m.thumbnails.join(",") }).join(" ; "));
        line(QString("ograf defaults %1").arg(QString::fromUtf8(json).left(30)),
             QString::fromUtf8(QJsonDocument(Ograf::defaultDataFor(m.schema)).toJson(QJsonDocument::Compact)));
        for (const Ograf::Field& f : Ograf::fieldsFor(m.schema))
            line(QString("ograf field %1").arg(f.key),
                 QStringList({ f.label, f.value, flag(f.hasDefault), QString::number(f.mode), f.cycleValues }).join(" ; "));
    }
    line("ograf library", QStringList({ OgrafLibrary::itemNameFor("\\\\a\\b.OGRAF.json"), OgrafLibrary::displayNameFor(" ", "x/y/.ograf.json"),
                                        OgrafLibrary::itemNameFor("json") }).join(" ; "));

    // ---- Template preview
    const QList<QPair<QString, QString>> fields = {
        { "f1", QString::fromUtf8("stra\xc3\x9f" "e &amp; <i>\r\nnext\rlast\t'q'") }, { "f0", "dup" }, { "f0", "dup2" },
        { QString::fromUtf8("\xc3\xa9"), QString::fromUtf8("\xe2\x80\xa8\x01\x7f\\/") },
    };
    for (int nl = 0; nl <= 2; nl++)
        for (bool upper : { false, true })
        {
            line(QString("preview xml %1 %2").arg(nl).arg(upper), TemplatePreviewData::dataString(fields, false, upper, nl));
            line(QString("preview json %1 %2").arg(nl).arg(upper), TemplatePreviewData::dataString(fields, true, upper, nl));
        }
    line("preview debug", TemplatePreviewData::debugDataAsJson("{ 'a': 'it''s', \"n\": 1.50, 'list': [1,'x'] }"));
    line("preview debug2", TemplatePreviewData::debugDataAsJson("{\"b\":\"x\",\"a\":0.1}"));
    line("preview js", TemplatePreviewData::jsString(QString::fromUtf8("a\"b\\c\nd\xe2\x80\xa8\xe2\x80\xa9\x01</script>\xc3\xa9")));
    const TemplatePreviewData::Fit f = TemplatePreviewData::fit(333, 777, 1280, 720);
    line("preview fit", TemplatePreviewData::fitScript(f, 1280, 720));

    // ---- Template root and scan
    line("root empty", TemplateRoot::resolve(" ").problem);
    line("root relative", TemplateRoot::resolve(" a/b ").problem);
    line("root missing", TemplateRoot::resolve("/no/such/folder/xyz").problem);
    line("root file", TemplateRoot::resolve("/etc/hostname").problem);
    line("root path", TemplateRoot::resolve("//tmp/./").path);
    line("root pack", TemplateRoot::packPath(TemplateRoot::resolve("/tmp/"), " P "));
    line("scan notice", TemplateScan::skippedNotice(123456789) + " | " + TemplateScan::skippedNotice(0));
    line("scan strip", QString::fromLatin1(TemplateScan::withoutBase64Payloads("a base64,AAA=+/ b base64,base64,QQ!c base64,")));

    return 0;
}
