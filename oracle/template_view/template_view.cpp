// Qt WebEngine side of the template preview parity check (item 222).
//
//   template_view TEMPLATES_DIR SCENARIOS_FILE SCENARIO OUT_DIR
//
// Runs one scenario of crates/caspar-preview/tests/template_view/scenarios.txt
// in a QWebEngineView set up exactly as PreviewWidget::loadTemplate sets it up,
// driven by PreviewWidget's own template transport (loadTemplate, clearTemplate,
// runTemplateScript, templatePlay/Next/Update/Stop and the loadFinished handler),
// with the scripts built by the original Common/TemplatePreviewData.h. Writes
// OUT_DIR/SCENARIO.json (the scripts run, the calls the page saw, the page's
// text) and OUT_DIR/SCENARIO-SHOT.png for each shot.
//
// PreviewWidget itself needs the whole client (database, library, devices), so
// its template functions are copied below, statement for statement, with the
// widget's members as fields of Mirror. build.sh refuses to build when those
// functions in PreviewWidget.cpp no longer match the copies (mirror.sha256).

#include "TemplatePreviewData.h"
#include "TemplateScan.h"

#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QProcess>
#include <QtCore/QRegularExpression>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtCore/QUrl>
#include <QtWebEngineCore/QWebEnginePage>
#include <QtWebEngineCore/QWebEngineSettings>
#include <QtWebEngineWidgets/QWebEngineView>
#include <QtWidgets/QApplication>

#include <cstdio>
#include <functional>

static const int PANEL_WIDTH = 640;
static const int PANEL_HEIGHT = 360;

// tests/template_view/instrument.js, read at start: run first on each
// template page that loads, before the client's own handler.
static QString INSTRUMENT;

static const char* READ_BACK =
    "JSON.stringify({ calls: window.__casparCalls || null, html: (function () { if (!document.body) return ''; var b = document.body.cloneNode(true); Array.prototype.slice.call(b.querySelectorAll('script')).forEach(function (s) { s.remove(); }); return b.innerHTML; })() })";

struct Scenario
{
    QString name;
    QString templateName;
    bool library = true;
    int designWidth = 1920;
    int designHeight = 1080;
    bool json = true;
    bool uppercase = false;
    bool stored = false;
    int newline = 0;
    QList<QPair<QString, QString>> fields;
    QStringList steps;
};

static QString decode(const QString& in)
{
    QString out;
    for (int i = 0; i < in.size(); i++)
    {
        if (in[i] != '\\' || i + 1 >= in.size())
        {
            out += in[i];
            continue;
        }
        const QChar c = in[++i];
        if (c == 'n') out += '\n';
        else if (c == 'r') out += '\r';
        else if (c == 't') out += '\t';
        else if (c == 'u' && i + 4 < in.size())
        {
            out += QChar(char16_t(in.mid(i + 1, 4).toUShort(nullptr, 16)));
            i += 4;
        }
        else out += c;
    }
    return out;
}

static bool readScenario(const QString& file, const QString& name, Scenario* s)
{
    QFile f(file);
    if (!f.open(QIODevice::ReadOnly))
        return false;
    bool in = false;
    for (const QString& raw : QString::fromUtf8(f.readAll()).split('\n'))
    {
        const QString line = raw.trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QString word = line.section(' ', 0, 0);
        const QString rest = line.section(' ', 1);
        if (word == "scenario")
        {
            if (in)
                break;
            in = rest == name;
            s->name = rest;
            continue;
        }
        if (!in)
            continue;
        if (word == "template") s->templateName = rest;
        else if (word == "select") s->library = rest == "library";
        else if (word == "design")
        {
            s->designWidth = rest.section('x', 0, 0).toInt();
            s->designHeight = rest.section('x', 1, 1).toInt();
        }
        else if (word == "json") s->json = rest == "1";
        else if (word == "uppercase") s->uppercase = rest == "1";
        else if (word == "stored") s->stored = rest == "1";
        else if (word == "newline") s->newline = rest.toInt();
        else if (word == "field") s->fields.append(qMakePair(rest.section(' ', 0, 0), decode(rest.section(' ', 1))));
        else if (word == "step") s->steps.append(rest);
    }
    return in;
}

// PreviewWidget's template members and functions.
class Mirror : public QObject
{
public:
    Scenario scenario;
    QString templatesDir;
    QString currentTemplate;
    bool rundownSelection = false;

    QWebEngineView* templateView = nullptr;
    bool templatePageLoaded = false;
    bool showingOgraf = false;
    QStringList pendingTemplateScripts;

    QJsonArray scripts;
    int templateLoads = 0;

    void runJavaScript(const QString& script)
    {
        this->scripts.append(script);
        this->templateView->page()->runJavaScript(script);
    }

    // ---- PreviewWidget::loadTemplate (the CASPARCG_HAS_WEBENGINE branch) ----
    void loadTemplate(const QString& filePath)
    {
        if (this->templateView == nullptr)
        {
            QWebEngineView* view = new QWebEngineView();

            view->page()->setBackgroundColor(Qt::black);
            view->settings()->setAttribute(QWebEngineSettings::LocalContentCanAccessFileUrls, true);
            view->settings()->setAttribute(QWebEngineSettings::ShowScrollBars, false);

            // The harness's instrumentation, connected first so it runs first.
            QObject::connect(view, &QWebEngineView::loadFinished, this, [this, view](bool ok) {
                if (ok && view->url().isLocalFile())
                {
                    view->page()->runJavaScript(INSTRUMENT);
                    this->templateLoads++;
                }
            });

            QObject::connect(view, &QWebEngineView::loadFinished, this, [this](bool ok) {
                if (!ok)
                    return;

                this->templatePageLoaded = true;

                if (!this->showingOgraf)
                    fitTemplatePage();

                const QStringList pending = this->pendingTemplateScripts;
                this->pendingTemplateScripts.clear();
                for (const QString& script : pending)
                    runTemplateScript(script);
            });

            // In the panel's layout; here a frameless window where the panel's
            // web view would be.
            view->setWindowFlags(Qt::FramelessWindowHint);
            view->setGeometry(0, 0, PANEL_WIDTH, PANEL_HEIGHT);
            this->templateView = view;
        }

        this->templateView->setVisible(true);
        this->templateView->move(0, 0);

        this->templatePageLoaded = false;
        this->pendingTemplateScripts.clear();
        this->templateView->load(QUrl::fromLocalFile(filePath));
    }

    // ---- PreviewWidget::clearTemplate ----
    void clearTemplate()
    {
        this->showingOgraf = false;

        if (this->templateView == nullptr)
            return;

        this->templatePageLoaded = false;
        this->pendingTemplateScripts.clear();
        this->templateView->setHtml(QString());

        this->templateView->setVisible(false);
    }

    // ---- PreviewWidget::runTemplateScript ----
    void runTemplateScript(const QString& script)
    {
        if (this->templateView == nullptr || !this->templateView->isVisible())
            return;

        if (!this->templatePageLoaded)
        {
            this->pendingTemplateScripts.append(script);
            return;
        }

        runJavaScript(script);
    }

    // ---- PreviewWidget::templateDataJson (resolveTemplateFile is the path) ----
    QString templateDataJson() const
    {
        QString filePath = QDir(this->templatesDir).filePath(this->currentTemplate + ".html");

        QString content;
        if (!TemplateScan::readText(filePath, &content))
            return "{}";

        QRegularExpression debugDataRegex("window\\.debugData\\s*=\\s*\\{([^}]*)\\}");
        QRegularExpressionMatch match = debugDataRegex.match(content);

        if (!match.hasMatch())
            return "{}";

        return "{" + match.captured(1) + "}";
    }

    // ---- PreviewWidget::templateDataString ----
    QString templateDataString() const
    {
        if (this->rundownSelection && !this->scenario.fields.isEmpty())
        {
            if (this->scenario.stored)
                return this->scenario.fields.at(0).second;

            return TemplatePreviewData::dataString(this->scenario.fields, this->scenario.json,
                                                   this->scenario.uppercase, this->scenario.newline);
        }

        return TemplatePreviewData::debugDataAsJson(templateDataJson());
    }

    // ---- PreviewWidget::templateDesignSize ----
    QSize templateDesignSize() const
    {
        if (!this->rundownSelection)
            return QSize(1920, 1080);
        return QSize(this->scenario.designWidth, this->scenario.designHeight);
    }

    // ---- PreviewWidget::fitTemplatePage ----
    void fitTemplatePage()
    {
        if (this->templateView == nullptr || !this->templatePageLoaded || this->showingOgraf)
            return;

        const QSize design = templateDesignSize();
        const TemplatePreviewData::Fit f = TemplatePreviewData::fit(this->templateView->width(), this->templateView->height(),
                                                                    design.width(), design.height());

        runJavaScript(TemplatePreviewData::fitScript(f, design.width(), design.height()));
    }

    // ---- PreviewWidget::templatePlay/Next/Update/Stop (OGraf branches left out) ----
    void templatePlay()
    {
        const QString data = templateDataString();
        if (!data.isEmpty())
            runTemplateScript(QString("try { if (window.update) window.update(%1); } catch (e) {}").arg(TemplatePreviewData::jsString(data)));
        runTemplateScript("try { if (window.play) window.play(); } catch (e) {}");
    }

    void templateNext()
    {
        runTemplateScript("try { if (window.next) window.next(); } catch (e) {}");
    }

    void templateUpdate()
    {
        const QString data = templateDataString();
        if (!data.isEmpty())
            runTemplateScript(QString("try { if (window.update) window.update(%1); } catch (e) {}").arg(TemplatePreviewData::jsString(data)));
    }

    void templateStop()
    {
        runTemplateScript("try { if (window.stop) window.stop(); } catch (e) {}");
    }
};

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    if (argc != 5)
    {
        std::fprintf(stderr, "usage: template_view TEMPLATES_DIR SCENARIOS_FILE SCENARIO OUT_DIR\n");
        return 2;
    }
    const QString templates = QDir(QString::fromLocal8Bit(argv[1])).absolutePath();
    const QString outDir = QString::fromLocal8Bit(argv[4]);

    {
        QFile instrument(QFileInfo(QString::fromLocal8Bit(argv[2])).dir().filePath("instrument.js"));
        if (!instrument.open(QIODevice::ReadOnly))
        {
            std::fprintf(stderr, "no instrument.js beside the scenarios\n");
            return 2;
        }
        INSTRUMENT = QString::fromUtf8(instrument.readAll());
    }

    Mirror mirror;
    mirror.templatesDir = templates;
    if (!readScenario(QString::fromLocal8Bit(argv[2]), QString::fromLocal8Bit(argv[3]), &mirror.scenario))
    {
        std::fprintf(stderr, "no scenario %s\n", argv[3]);
        return 2;
    }
    const Scenario& s = mirror.scenario;

    QJsonArray shots;
    int step = -1;
    QElapsedTimer clock;
    qint64 waitUntil = 0;
    int loadsBefore = 0;
    QTimer timer;
    timer.setInterval(10);

    const auto open = [&](const QString& name, bool rundown) {
        mirror.currentTemplate = name;
        mirror.rundownSelection = rundown;
        loadsBefore = mirror.templateLoads;
        mirror.loadTemplate(QDir(templates).filePath(name + ".html"));
    };

    std::function<void()> next;
    next = [&]() {
        if (clock.isValid() && clock.elapsed() < waitUntil)
            return;
        while (++step < s.steps.size())
        {
            const QString cmd = s.steps.at(step).section(' ', 0, 0);
            const QString arg = s.steps.at(step).section(' ', 1);
            if (cmd == "play") mirror.templatePlay();
            else if (cmd == "next") mirror.templateNext();
            else if (cmd == "update") mirror.templateUpdate();
            else if (cmd == "stop") mirror.templateStop();
            else if (cmd == "clear") mirror.clearTemplate();
            else if (cmd == "open") open(arg, false);
            else if (cmd == "loaded")
            {
                if (mirror.templateLoads == loadsBefore || !mirror.templatePageLoaded)
                {
                    step--;
                    return;
                }
                loadsBefore = mirror.templateLoads;
            }
            else if (cmd == "wait")
            {
                clock.start();
                waitUntil = arg.toInt();
                return;
            }
            else if (cmd == "shot")
            {
                const QString path = QDir(outDir).filePath(s.name + "-" + arg + ".png");
                QProcess::execute("import", { "-window", "root", "-crop",
                                              QString("%1x%2+0+0").arg(PANEL_WIDTH).arg(PANEL_HEIGHT), "+repage", path });
                shots.append(arg);
            }
        }
        timer.stop();
        mirror.templateView->page()->runJavaScript(READ_BACK, [&](const QVariant& result) {
            QJsonObject out;
            out["scenario"] = s.name;
            out["scripts"] = mirror.scripts;
            out["page"] = QJsonDocument::fromJson(result.toString().toUtf8()).object();
            out["shots"] = shots;
            QFile file(QDir(outDir).filePath(s.name + ".json"));
            file.open(QIODevice::WriteOnly);
            file.write(QJsonDocument(out).toJson(QJsonDocument::Indented));
            file.close();
            app.quit();
        });
    };

    QObject::connect(&timer, &QTimer::timeout, next);
    open(s.templateName, !s.library);
    timer.start();
    QTimer::singleShot(30000, &app, [&]() {
        std::fprintf(stderr, "%s: timed out at step %d\n", argv[3], step);
        app.exit(1);
    });
    return app.exec();
}
