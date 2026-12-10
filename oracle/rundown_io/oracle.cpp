// Oracle for crates/caspar-rundown-io.
//
// The functions under test are the original client's own, cut out of its
// sources unchanged by build.sh (extract.py) into original.inc:
//
//   RundownTreeWidget::openRundown, saveRundown, openAutoSaveCopy,
//     checkForSave, autoSaveStemFor, writeAutoSaveCopy
//   RundownWidget::autoSaveDirectory, autoSaveEnabled, autoSaveMinutes,
//     applyAutoSaveSettings, pendingAutoSaves, autoSaveOriginalPath,
//     clearAutoSaves, autoSaveTick, activeTreeWidget, deleteTabFromPane,
//     checkForSaveBeforeQuit, openRundown
//   MainWindow::offerAutoSaveRecovery
//   RundownVersionsDialog::keepVersion (and its versionsKept)
//
// Everything they touch that is a widget, a dialog, the database or the event
// bus is a stand-in below that writes a line to stdout. Files, folders, MD5,
// text-mode reading, QDir listings and QFileInfo are Qt's own.
//
// The program runs tests/scenario.txt of the crate, the same script the Rust
// test runs, and prints what happened.

#include <QtCore/QByteArray>
#include <QtCore/QCoreApplication>
#include <QtCore/QCryptographicHash>
#include <QtCore/QDateTime>
#include <QtCore/QDir>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QList>
#include <QtCore/QMap>
#include <QtCore/QRegularExpression>
#include <QtCore/QScopedPointer>
#include <QtCore/QString>
#include <QtCore/QStringList>
#include <QtCore/QUrl>

#include <cstdio>

#include "Global.h"
#include "AutoSaveNaming.h"
#include "RundownVersions.h"

// ---------------------------------------------------------------- output

static QString T; // the scratch folder; printed as $T

static QString esc(QString text)
{
    text.replace(T, "$T");
    text.replace("\\", "\\\\");
    text.replace("\n", "\\n");
    text.replace("\r", "\\r");
    return text;
}

static void out(const QString& line)
{
    setvbuf(stdout, nullptr, _IOLBF, 0);
    const QByteArray bytes = esc(line).toUtf8();
    fwrite(bytes.constData(), 1, bytes.size(), stdout);
    fputc('\n', stdout);
}

static QString md5(const QByteArray& bytes)
{
    return QString(QCryptographicHash::hash(bytes, QCryptographicHash::Md5).toHex());
}

static QStringList answers; // what the next dialogs are answered with

static QString nextAnswer()
{
    return answers.isEmpty() ? QString("<none>") : answers.takeFirst();
}

// ---------------------------------------------------------------- stand-ins

struct ConfigurationModel
{
    QString value;
    const QString& getValue() const { return value; }
};

struct DatabaseManager
{
    QMap<QString, QString> config;
    QList<QString> recent;

    static DatabaseManager& getInstance()
    {
        static DatabaseManager instance;
        return instance;
    }

    ConfigurationModel getConfigurationByName(const QString& name) { return ConfigurationModel{config.value(name)}; }

    QList<QString> getOpenRecent() { return recent; }

    void insertOpenRecent(const QString& path)
    {
        out("recent+: " + path);
        recent.prepend(path);
        while (recent.count() > 10)
            recent.removeLast();
    }
};

struct StatusbarEvent
{
    QString message;
    explicit StatusbarEvent(const QString& message, int timeout = 3000, bool isError = false) : message(message)
    {
        Q_UNUSED(timeout);
        Q_UNUSED(isError);
    }
};

struct ActiveRundownChangedEvent
{
    QString path;
    explicit ActiveRundownChangedEvent(const QString& path) : path(path) {}
};

struct NewRundownEvent {};
struct NewRundownMenuEvent { explicit NewRundownMenuEvent(bool) {} };
struct OpenRundownMenuEvent { explicit OpenRundownMenuEvent(bool) {} };
struct OpenRundownFromUrlMenuEvent { explicit OpenRundownFromUrlMenuEvent(bool) {} };

struct OpenRundownEvent
{
    QString path;
    explicit OpenRundownEvent(const QString& path = QString()) : path(path) {}
    const QString& getPath() const { return path; }
};

static void newRundownTab(); // RundownWidget::newRundown, the tab part

struct EventManager
{
    static EventManager& getInstance()
    {
        static EventManager instance;
        return instance;
    }

    void fireStatusbarEvent(const StatusbarEvent& event) { out("status: " + event.message); }
    void fireActiveRundownChangedEvent(const ActiveRundownChangedEvent& event) { out("active: " + event.path); }
    void fireNewRundownEvent(const NewRundownEvent&) { newRundownTab(); }
    void fireNewRundownMenuEvent(const NewRundownMenuEvent&) {}
    void fireOpenRundownMenuEvent(const OpenRundownMenuEvent&) {}
    void fireOpenRundownFromUrlMenuEvent(const OpenRundownFromUrlMenuEvent&) {}
};

struct QWidget
{
    virtual ~QWidget() {}
};

struct QIcon
{
    QIcon() {}
    QIcon(const char*) {}
};

struct QPixmap
{
    QPixmap(const char*) {}
};

struct QFileDialog
{
    static QString getSaveFileName(QWidget*, const QString& title, const QString& directory, const QString& filter)
    {
        const QString answer = nextAnswer();
        out(QString("save dialog: %1 | %2 | %3 -> %4").arg(title, directory, filter, answer));
        return answer;
    }

    static QString getOpenFileName(QWidget*, const QString& title, const QString& directory, const QString& filter)
    {
        const QString answer = nextAnswer();
        out(QString("open dialog: %1 | %2 | %3 -> %4").arg(title, directory, filter, answer));
        return answer;
    }
};

struct QAbstractButton
{
    QString text;
    void setIcon(const QIcon&) {}
    void setFocusPolicy(Qt::FocusPolicy) {}
};

struct QPushButton : QAbstractButton {};

struct QMessageBox
{
    enum StandardButton { Yes = 0x4000, No = 0x10000, Cancel = 0x400000 };
    enum ButtonRole { AcceptRole, DestructiveRole, RejectRole };

    QString title, text, informative;
    QList<QAbstractButton*> all;
    QAbstractButton* clicked = nullptr;
    QAbstractButton* escape = nullptr;
    QAbstractButton* def = nullptr;

    explicit QMessageBox(QWidget*) {}
    ~QMessageBox() { qDeleteAll(all); }

    void setWindowTitle(const QString& value) { title = value; }
    void setWindowIcon(const QIcon&) {}
    void setIconPixmap(const QPixmap&) {}
    void setText(const QString& value) { text = value; }
    void setInformativeText(const QString& value) { informative = value; }

    void setStandardButtons(int buttons)
    {
        // QMessageBox lays Yes, No, Cancel out in that order on every platform
        // style the client uses; the original only reaches them by index to
        // clear their icons.
        if (buttons & Yes) all << named("Yes");
        if (buttons & No) all << named("No");
        if (buttons & Cancel) all << named("Cancel");
    }

    QPushButton* addButton(const QString& label, ButtonRole)
    {
        QPushButton* button = named(label);
        all << button;
        return button;
    }

    void setDefaultButton(QPushButton* button) { def = button; }
    void setEscapeButton(QPushButton* button) { escape = button; }
    QList<QAbstractButton*> buttons() const { return all; }
    QAbstractButton* clickedButton() const { return clicked; }

    int exec()
    {
        QStringList labels;
        for (QAbstractButton* button : all)
            labels << (button == def ? "[" + button->text + "]" : button->text);

        const QString answer = nextAnswer();
        QString line = QString("box: %1 | %2").arg(title, text);
        if (!informative.isEmpty())
            line += " | " + informative;
        out(line + " | " + labels.join(" / ") + " -> " + answer);

        clicked = nullptr;
        if (answer == "Escape")
            clicked = escape;
        for (QAbstractButton* button : all)
        {
            if (button->text == answer)
                clicked = button;
        }

        if (answer == "Yes") return Yes;
        if (answer == "No") return No;
        return Cancel;
    }

    static void warning(QWidget*, const QString& title, const QString& text)
    {
        out(QString("warning: %1 | %2").arg(title, text));
    }

    static QPushButton* named(const QString& label)
    {
        QPushButton* button = new QPushButton();
        button->text = label;
        return button;
    }
};

namespace RundownTiming
{
    // The hard out belongs to the timing bar, not to file handling.
    inline QString hardOutIn(const QString&) { return QString(); }
}

struct TimingBar
{
    void setHardOut(const QString&) {}
};

struct ReferenceImageMarker
{
    void queueSweep() {}
};

struct TreeItem
{
    int children = 0;
    int childCount() const { return children; }
    TreeItem* child(int) { return this; }
};

// The rows of a tab. What it holds is just the bytes serialiseRundown() gives
// back: pasting sets them, the scenario's `content` command edits them.
struct TreeWidget
{
    TreeItem root;
    QByteArray content;
    QString parseError;

    TreeItem* invisibleRootItem() { return &root; }
    const TreeItem* invisibleRootItem() const { return &root; }

    bool pasteXml(const QString& data, bool, bool)
    {
        out(QString("paste: %1 chars, md5 %2").arg(data.size()).arg(md5(data.toUtf8())));
        if (data.contains("BROKEN"))
        {
            parseError = "broken on line 1";
            return false;
        }
        content = data.toUtf8();
        root.children = data.contains("<item") ? 1 : 0;
        return true;
    }

    QString lastParseError() const { return parseError; }
    void setCurrentItem(TreeItem*) {}
    void setFocus() {}
};

struct QTabWidget;

class RundownVersionsDialog
{
    public:
        static void keepVersion(const QString& rundownPath, const QByteArray& replacement = QByteArray());
};

class RundownTreeWidget : public QWidget
{
    public:
        QTabWidget* pane = nullptr;
        QString name; // the scenario's name for this tab

        QString activeRundown = Rundown::DEFAULT_NAME;
        QString hexHash;
        bool repositoryRundown = false;
        bool suppressOpenRecent = false;
        mutable QString autoSaveHash;
        mutable QString autoSavePath;

        TreeWidget* treeWidgetRundown = new TreeWidget();
        TimingBar* timingBar = new TimingBar();
        ReferenceImageMarker* referenceImageMarker = new ReferenceImageMarker();

        explicit RundownTreeWidget(QWidget* parent = nullptr) { Q_UNUSED(parent); }
        ~RundownTreeWidget();

        void wireAllGatewayWidgets() {}
        void checkMissingMedia() {}
        void markSimpleModeItems() {}
        QByteArray serialiseRundown() const { return treeWidgetRundown->content; }

        void openRundown(const QString& path);
        void saveRundown(bool saveAs);
        bool openAutoSaveCopy(const QString& autoSavePath, const QString& originalPath);
        bool checkForSave() const;
        static QString autoSaveStemFor(const QString& activeRundown);
        bool writeAutoSaveCopy(const QString& directory) const;
};

struct QTabWidget
{
    QList<QWidget*> tabs;
    QStringList texts;
    int current = -1;

    int count() const { return tabs.count(); }
    QWidget* widget(int index) const { return tabs.value(index); }
    QWidget* currentWidget() const { return tabs.value(current); }
    QString tabText(int index) const { return texts.value(index); }
    int currentIndex() const { return current; }
    void setCurrentIndex(int index) { current = index; }
    void setTabToolTip(int, const QString&) {}

    int addTab(QWidget* widget, const QString& text)
    {
        tabs << widget;
        texts << text;
        dynamic_cast<RundownTreeWidget*>(widget)->pane = this;
        return tabs.count() - 1;
    }
};

RundownTreeWidget::~RundownTreeWidget()
{
    if (pane != nullptr)
    {
        const int index = pane->tabs.indexOf(this);
        pane->tabs.removeAt(index);
        pane->texts.removeAt(index);
        out("tab closed: " + name);
    }
    extern QMap<QString, RundownTreeWidget*> tabsByName;
    tabsByName.remove(name);
}

struct StubTimer
{
    void start(int msec) { out(QString("timer: start %1").arg(msec)); }
    void stop() { out("timer: stop"); }
};

class RundownWidget : public QWidget
{
    public:
        QTabWidget* tabWidgetRundown = new QTabWidget();
        QTabWidget* tabWidgetRundownSecondary = nullptr;
        QTabWidget* focusedTabWidget = tabWidgetRundown;
        StubTimer* autoSaveTimer = new StubTimer();
        bool splitViewActive = false;

        static QString autoSaveDirectory();
        static QStringList pendingAutoSaves();
        static bool autoSaveEnabled();
        static int autoSaveMinutes();
        static QString autoSaveOriginalPath(const QString& autoSavePath);
        static void clearAutoSaves();

        void applyAutoSaveSettings();
        void autoSaveTick();
        RundownTreeWidget* activeTreeWidget() const;
        void deleteTabFromPane(QTabWidget* pane, int index);
        bool checkForSaveBeforeQuit();
        void openRundown(const OpenRundownEvent& event);

        void connectRundownTreeSignals(RundownTreeWidget*) {}

        int totalTabCount() const
        {
            return tabWidgetRundown->count() + (tabWidgetRundownSecondary != nullptr ? tabWidgetRundownSecondary->count() : 0);
        }
};

static RundownWidget* theRundownWidget = nullptr;
QMap<QString, RundownTreeWidget*> tabsByName;
static int recovered = 0;

class MainWindow : public QWidget
{
    public:
        template <typename W> W findChild() const { return theRundownWidget; }
        void offerAutoSaveRecovery();
};

// RundownWidget::newRundown without the menu events: a new tab in the focused
// pane, made current. The scenario finds recovered tabs as r1, r2, ...
static void newRundownTab()
{
    RundownTreeWidget* widget = new RundownTreeWidget();
    widget->name = QString("r%1").arg(++recovered);
    tabsByName[widget->name] = widget;
    int index = theRundownWidget->focusedTabWidget->addTab(widget, Rundown::DEFAULT_NAME);
    theRundownWidget->focusedTabWidget->setCurrentIndex(index);
    out("new tab: " + widget->name);
}

#define foreach Q_FOREACH

// ---------------------------------------------------------------- the original

#include "original.inc"

// ---------------------------------------------------------------- the script

static QByteArray unescape(const QString& text)
{
    QByteArray bytes;
    const QByteArray in = text.toUtf8();
    for (int i = 0; i < in.size(); i++)
    {
        if (in[i] != '\\' || i + 1 >= in.size())
        {
            bytes.append(in[i]);
            continue;
        }
        const char next = in[++i];
        if (next == 'n') bytes.append('\n');
        else if (next == 'r') bytes.append('\r');
        else if (next == 's') bytes.append(' ');
        else if (next == '0') {}
        else if (next == 'x')
        {
            bytes.append(char(in.mid(i + 1, 2).toInt(nullptr, 16)));
            i += 2;
        }
        else bytes.append(next);
    }
    return bytes;
}

static QString nullable(const QString& value)
{
    if (value.size() > 200)
        return QString("<%1 chars>").arg(value.size());
    return value.isNull() ? QString("<null>") : "\"" + value + "\"";
}

static void state(RundownTreeWidget* tab)
{
    out(QString("state: active=%1 hash=%2 unsaved=%3 autoSaveHash=%4 autoSavePath=%5")
            .arg(tab->activeRundown, tab->hexHash, tab->checkForSave() ? "yes" : "no", tab->autoSaveHash, tab->autoSavePath));
}

// A recovery copy names the rundown's path, which starts with the scratch
// folder: written as $T, so sizes and hashes do not depend on where that is.
static QByteArray portable(QByteArray bytes)
{
    return bytes.replace(T.toUtf8().toPercentEncoding(), "$T");
}

static void list(const QString& path, const QString& indent)
{
    static const QRegularExpression stamp("\\d{4}-\\d\\d-\\d\\d \\d{6}");

    QStringList lines;
    const QFileInfoList entries = QDir(path).entryInfoList(QDir::AllEntries | QDir::Hidden | QDir::NoDotAndDotDot);
    for (const QFileInfo& entry : entries)
    {
        QString name = entry.fileName();
        name.replace(stamp, "<STAMP>");
        if (entry.isDir())
            lines << name + "/";
        else
        {
            QFile file(entry.filePath());
            file.open(QFile::ReadOnly);
            const QByteArray bytes = portable(file.readAll());
            lines << QString("%1 %2 bytes, md5 %3").arg(name).arg(bytes.size()).arg(md5(bytes));
        }
    }
    std::sort(lines.begin(), lines.end());

    for (const QString& line : lines)
    {
        out(indent + line);
        if (line.endsWith("/"))
        {
            // Find the folder again by its real name (the stamp is masked).
            for (const QFileInfo& entry : entries)
            {
                QString name = entry.fileName();
                name.replace(stamp, "<STAMP>");
                if (entry.isDir() && name + "/" == line)
                    list(entry.filePath(), indent + "  ");
            }
        }
    }
}

static void reset()
{
    const QList<RundownTreeWidget*> open = tabsByName.values();
    for (RundownTreeWidget* tab : open)
    {
        tab->pane = nullptr; // not a close
        delete tab;
    }
    tabsByName.clear();
    delete theRundownWidget;
    theRundownWidget = new RundownWidget();
    DatabaseManager::getInstance().config.clear();
    DatabaseManager::getInstance().recent.clear();
    answers.clear();
    recovered = 0;
}

static QTabWidget* paneOf(const QString& which)
{
    if (which != "1")
        return theRundownWidget->tabWidgetRundown;
    if (theRundownWidget->tabWidgetRundownSecondary == nullptr)
    {
        theRundownWidget->tabWidgetRundownSecondary = new QTabWidget();
        theRundownWidget->splitViewActive = true;
    }
    return theRundownWidget->tabWidgetRundownSecondary;
}

static void run(const QString& line)
{
    const QString command = line.section(' ', 0, 0);
    const QString a = QString::fromUtf8(unescape(QString(line.section(' ', 1, 1)).replace("$T", T)));
    const QString rest = QString(line.section(' ', 2)).replace("$T", T);
    const QString b = rest.section(' ', 0, 0);
    RundownTreeWidget* tab = tabsByName.value(a);

    if (command == "reset") reset();
    else if (command == "wipe") QDir(a).removeRecursively();
    else if (command == "mkdir") QDir().mkpath(a);
    else if (command == "rm") QFile::remove(a);
    else if (command == "write")
    {
        QDir().mkpath(QFileInfo(a).absolutePath());
        QFile file(a);
        file.open(QFile::WriteOnly | QFile::Truncate);
        file.write(unescape(rest));
    }
    else if (command == "writelong")
    {
        // A recovery copy whose marker line carries a path of this many a's.
        QFile file(a);
        file.open(QFile::WriteOnly | QFile::Truncate);
        file.write(AutoSaveNaming::marker() + QByteArray(b.toInt(), 'a') + " -->\n<items/>");
    }
    else if (command == "config") DatabaseManager::getInstance().config[a] = rest;
    else if (command == "answer") answers << QString::fromUtf8(unescape(QString(line.section(' ', 1)).replace("$T", T)));
    else if (command == "tab")
    {
        // tab <name> <pane> <tab text>
        RundownTreeWidget* widget = new RundownTreeWidget();
        widget->name = a;
        tabsByName[a] = widget;
        QTabWidget* pane = paneOf(b);
        pane->setCurrentIndex(pane->addTab(widget, rest.section(' ', 1)));
    }
    else if (command == "focus") theRundownWidget->focusedTabWidget = paneOf(a);
    else if (command == "content")
    {
        tab->treeWidgetRundown->content = unescape(rest);
        tab->treeWidgetRundown->root.children = tab->treeWidgetRundown->content.contains("<item") ? 1 : 0;
    }
    else if (command == "repository") tab->repositoryRundown = (b == "1");
    else if (command == "open") tab->openRundown(rest);
    else if (command == "save") tab->saveRundown(false);
    else if (command == "saveas") tab->saveRundown(true);
    else if (command == "state")
    {
        if (tab == nullptr)
            out("state: no such tab");
        else
            state(tab);
    }
    else if (command == "autosave") out(QString("written: %1").arg(tab->writeAutoSaveCopy(rest) ? "yes" : "no"));
    else if (command == "stem") out("stem: " + RundownTreeWidget::autoSaveStemFor(QString::fromUtf8(unescape(QString(line.section(' ', 1))))));
    else if (command == "restore")
    {
        // restore <tab> <copy>: with the original path the copy itself names
        const QString original = RundownWidget::autoSaveOriginalPath(rest);
        out(QString("restored: %1").arg(tab->openAutoSaveCopy(rest, original) ? "yes" : "no"));
    }
    else if (command == "ls") list(a, "  ");
    else if (command == "cat")
    {
        QFile file(a);
        if (!file.open(QFile::ReadOnly))
            out("cat: <missing>");
        else
        {
            // Printable ASCII as it is, every other byte as \xHH.
            QString text;
            for (const char c : portable(file.readAll()))
            {
                const uchar u = uchar(c);
                if (u >= 0x20 && u < 0x7f && u != '\\')
                    text.append(QChar(u));
                else
                    text.append(QString("\\x%1").arg(int(u), 2, 16, QChar('0')));
            }
            out("cat: " + text);
        }
    }
    else if (command == "recent") out("recent: " + QStringList(DatabaseManager::getInstance().getOpenRecent()).join(" | "));
    else if (command == "directory") out("directory: " + RundownWidget::autoSaveDirectory());
    else if (command == "enabled") out(QString("enabled: %1").arg(RundownWidget::autoSaveEnabled() ? "yes" : "no"));
    else if (command == "minutes") out(QString("minutes: %1").arg(RundownWidget::autoSaveMinutes()));
    else if (command == "pending")
    {
        for (const QString& path : RundownWidget::pendingAutoSaves())
            out("pending: " + path + " original=" + nullable(RundownWidget::autoSaveOriginalPath(path)));
    }
    else if (command == "original") out("original: " + nullable(RundownWidget::autoSaveOriginalPath(a)));
    else if (command == "clear") RundownWidget::clearAutoSaves();
    // Another client on the same home (work item 292). The original's recovery
    // folder functions are static and know nothing of other clients, so a
    // second client is the same calls on the same folder: nothing to switch.
    else if (command == "client") {}
    else if (command == "apply") theRundownWidget->applyAutoSaveSettings();
    else if (command == "tick") theRundownWidget->autoSaveTick();
    else if (command == "quit") out(QString("quit: %1").arg(theRundownWidget->checkForSaveBeforeQuit() ? "yes" : "no"));
    else if (command == "close") theRundownWidget->deleteTabFromPane(paneOf(a), b.toInt());
    else if (command == "recover")
    {
        MainWindow window;
        window.offerAutoSaveRecovery();
    }
    else if (command == "openevent")
    {
        // openevent [path]: RundownWidget::openRundown; the new tab is o1, o2...
        const int before = theRundownWidget->focusedTabWidget->count();
        theRundownWidget->openRundown(OpenRundownEvent(QString(line.section(' ', 1)).replace("$T", T)));
        if (theRundownWidget->focusedTabWidget->count() > before)
        {
            RundownTreeWidget* opened = dynamic_cast<RundownTreeWidget*>(theRundownWidget->focusedTabWidget->currentWidget());
            opened->name = QString("o%1").arg(++recovered);
            tabsByName[opened->name] = opened;
            out("new tab: " + opened->name);
        }
    }
    else
    {
        fprintf(stderr, "unknown command: %s\n", qPrintable(line));
        exit(2);
    }
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: oracle <scratch folder> <scenario.txt>\n");
        return 2;
    }

    T = QDir(argv[1]).absolutePath();
    qputenv("HOME", (T + "/home").toUtf8());
    QDir().mkpath(T + "/home");
    QDir::setCurrent(T);

    QCoreApplication application(argc, argv);

    // qDebug and qWarning lines are the log's business (caspar-log), not this
    // golden file's.
    qInstallMessageHandler([](QtMsgType, const QMessageLogContext&, const QString&) {});

    QFile script(argv[2]);
    if (!script.open(QFile::ReadOnly))
        return 2;

    reset();
    for (const QByteArray& raw : script.readAll().split('\n'))
    {
        const QString line = QString::fromUtf8(raw);
        if (line.isEmpty())
            continue;
        if (line.startsWith("# ") || line.startsWith("; "))
        {
            if (line.startsWith("# "))
                out(line);
            continue;
        }
        out("> " + QString(line).replace(T, "$T"));
        run(line);
    }
    return 0;
}
