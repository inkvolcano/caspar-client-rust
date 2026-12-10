// Records how every dialog of the original client behaves when it opens and
// when a key is pressed in it: size, minimum and maximum size, size grip,
// title-bar buttons, where it is placed against its parent, which widget has
// the focus, the default button, the Tab order, and what Enter and Esc do.
// Each dialog is built from the client's own libraries, unchanged, and opened
// the way the client opens it (show() or exec(), static QInputDialog getters
// included). One block per dialog on stdout; build.sh writes it to
// crates/caspar-common/tests/golden/dialog_behaviour.golden.
//
// Runs under Xvfb (xcb, 1920x1080, no window manager, so geometry is what Qt
// asks for) with Main.cpp's style sheets and fonts loaded.

#define private public
#define protected public
#include "../Widgets/SheetsActionsDialog.h"
#undef private
#undef protected

#define main casparcg_client_main
#include "Main.cpp"
#undef main

#include "../Widgets/AboutDialog.h"
#include "../Widgets/DeviceDialog.h"
#include "../Widgets/FindReplaceDialog.h"
#include "../Widgets/HelpDialog.h"
#include "../Widgets/ImportDeviceDialog.h"
#include "../Widgets/LiveDialog.h"
#include "../Widgets/LogViewerDialog.h"
#include "../Widgets/OscOutputDialog.h"
#include "../Widgets/PresenterOutputDialog.h"
#include "../Widgets/PresetDialog.h"
#include "../Widgets/ReadinessDialog.h"
#include "../Widgets/ServerConfigDialog.h"
#include "../Widgets/ServerDownloadDialog.h"
#include "../Widgets/SettingsDialog.h"
#include "../Widgets/SimpleIconDialog.h"
#include "../Widgets/UpdateDialog.h"
#include "../Widgets/WhatsNewDialog.h"
#include "../Widgets/Inspector/KeyValueDialog.h"
#include "../Widgets/Rundown/OpenRundownFromUrlDialog.h"

#include <QtCore/QPointer>
#include <QtCore/QThread>
#include <QtCore/QTimer>
#include <QtGui/QKeyEvent>
#include <QtGui/QScreen>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QFormLayout>
#include <QtWidgets/QGroupBox>
#include <QtWidgets/QInputDialog>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMainWindow>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QTextEdit>

#include <functional>

namespace
{
    enum class Mode { Measure, Enter, Esc, Reopen };

    Mode mode = Mode::Measure;
    QSet<QWidget*> probed;
    QStringList events; // buttons clicked, message boxes seen
    QMainWindow* mainWindow = nullptr;
    QPoint reopenMoved;
    QSize reopenResized;

    void settle(int rounds = 12)
    {
        for (int i = 0; i < rounds; i++)
        {
            QCoreApplication::processEvents();
            QThread::msleep(15);
        }
    }

    QString clean(QString text)
    {
        text.replace("&&", "\x01").remove('&').replace("\x01", "&");
        text.replace('\n', ' ');
        return text.simplified().left(48);
    }

    QString labelFor(QWidget* widget)
    {
        for (QWidget* p = widget->parentWidget(); p != nullptr; p = p->parentWidget())
        {
            QFormLayout* form = qobject_cast<QFormLayout*>(p->layout());
            if (form != nullptr)
            {
                QWidget* label = form->labelForField(widget);
                if (QLabel* l = qobject_cast<QLabel*>(label))
                    return clean(l->text());
            }
            if (p->isWindow())
                break;
        }
        for (QLabel* l : widget->window()->findChildren<QLabel*>())
        {
            if (l->buddy() == widget)
                return clean(l->text());
        }
        return QString();
    }

    QString describe(QWidget* w)
    {
        if (w == nullptr)
            return "none";
        QString name;
        if (QAbstractButton* b = qobject_cast<QAbstractButton*>(w))
            name = clean(b->text());
        if (name.isEmpty())
            name = clean(w->accessibleName());
        if (name.isEmpty())
            name = labelFor(w);
        if (name.isEmpty())
        {
            if (QLineEdit* e = qobject_cast<QLineEdit*>(w))
                name = clean(e->placeholderText());
        }
        if (name.isEmpty())
            name = w->objectName();
        if (name.isEmpty())
        {
            if (QGroupBox* g = qobject_cast<QGroupBox*>(w->parentWidget()))
                name = "in " + clean(g->title());
        }
        QString cls = w->metaObject()->className();
        if (QPushButton* pb = qobject_cast<QPushButton*>(w); pb && pb->isDefault())
            cls += "*";
        return QString("%1 \"%2\"").arg(cls, name);
    }

    QString sizeText(QSize s)
    {
        auto one = [](int v) { return v >= QWIDGETSIZE_MAX ? QString("max") : QString::number(v); };
        return one(s.width()) + "x" + one(s.height());
    }

    // The client logs to stdout, so the table goes to its own file.
    FILE* table = stdout;

    void out(const QString& line)
    {
        fprintf(table, "%s\n", qPrintable(line));
        fflush(table);
    }

    QPoint centreOf(const QRect& r) { return QPoint(r.x() + r.width() / 2, r.y() + r.height() / 2); }

    void measure(QDialog* d)
    {
        QWidget* parent = d->parentWidget() ? d->parentWidget()->window() : nullptr;
        out(QString("parent %1").arg(parent == nullptr ? QString("none") : parent == mainWindow ? QString("main window") : QString(parent->metaObject()->className())));
        if (parent != nullptr)
            out(QString("parent geometry %1,%2 %3x%4").arg(parent->x()).arg(parent->y()).arg(parent->width()).arg(parent->height()));
        out(QString("modal %1").arg(d->isModal() ? "yes" : "no"));
        out(QString("size %1").arg(sizeText(d->size())));
        out(QString("minimum %1 hint %2").arg(sizeText(d->minimumSize()), sizeText(d->minimumSizeHint())));
        out(QString("maximum %1").arg(sizeText(d->maximumSize())));
        const QLayout* layout = d->layout();
        out(QString("layout constraint %1").arg(layout == nullptr ? -1 : int(layout->sizeConstraint())));
        out(QString("size grip %1").arg(d->isSizeGripEnabled() ? "yes" : "no"));
        const Qt::WindowFlags f = d->windowFlags();
        out(QString("title buttons help=%1 min=%2 max=%3 close=%4")
            .arg(f.testFlag(Qt::WindowContextHelpButtonHint)).arg(f.testFlag(Qt::WindowMinimizeButtonHint))
            .arg(f.testFlag(Qt::WindowMaximizeButtonHint)).arg(f.testFlag(Qt::WindowCloseButtonHint)));
        const QRect screen = d->screen()->availableGeometry();
        if (parent != nullptr)
        {
            const QPoint off = centreOf(d->frameGeometry()) - centreOf(parent->frameGeometry());
            out(QString("centre from parent %1,%2").arg(off.x()).arg(off.y()));
        }
        const QPoint soff = centreOf(d->frameGeometry()) - centreOf(screen);
        out(QString("centre from screen %1,%2 top-left %3,%4").arg(soff.x()).arg(soff.y()).arg(d->x()).arg(d->y()));
        out(QString("focus %1").arg(describe(QApplication::focusWidget())));
        out(QString("focus widget %1").arg(describe(d->focusWidget())));
        QPushButton* def = nullptr;
        for (QPushButton* pb : d->findChildren<QPushButton*>())
            if (pb->isDefault() && pb->isVisible())
                def = pb;
        out(QString("default %1").arg(def == nullptr ? QString("none") : describe(def)));
        QStringList chain;
        QWidget* start = d->focusWidget() ? d->focusWidget() : d;
        QWidget* w = start;
        int guard = 0;
        do
        {
            if (w != d && d->isAncestorOf(w) && w->isVisibleTo(d) && w->isEnabled() && (w->focusPolicy() & Qt::TabFocus) && !w->focusProxy())
                chain << describe(w);
            w = w->nextInFocusChain();
        } while (w != start && ++guard < 2000);
        const int total = chain.size();
        if (chain.size() > 40)
            chain = chain.mid(0, 40) << QString("... %1 more").arg(total - 40);
        out(QString("tab %1: %2").arg(total).arg(chain.join(" | ")));
    }

    void press(QDialog* d, int key)
    {
        QWidget* target = QApplication::focusWidget();
        if (target == nullptr || !d->isAncestorOf(target))
            target = d->focusWidget() ? d->focusWidget() : d;
        QKeyEvent down(QEvent::KeyPress, key, Qt::NoModifier, key == Qt::Key_Escape ? "\x1b" : "\r");
        QKeyEvent up(QEvent::KeyRelease, key, Qt::NoModifier, key == Qt::Key_Escape ? "\x1b" : "\r");
        QApplication::sendEvent(target, &down);
        QApplication::sendEvent(target, &up);
    }

    // Handles whichever dialog is up: the one under test, or a message box it
    // opened, or a second dialog it opened.
    bool probing = false;

    void probeOne();

    void probe()
    {
        // One dialog a tick, never re-entered: handling one runs the event
        // loop, which may delete others (WA_DeleteOnClose).
        if (probing)
            return;
        probing = true;
        probeOne();
        probing = false;
    }

    void probeOne()
    {
        for (QWidget* top : QApplication::topLevelWidgets())
        {
            QDialog* d = qobject_cast<QDialog*>(top);
            if (d == nullptr || !d->isVisible() || probed.contains(d))
                continue;
            probed.insert(d);
            if (QMessageBox* box = qobject_cast<QMessageBox*>(d))
            {
                events << QString("message box \"%1\"").arg(clean(box->text()));
                box->reject();
                return;
            }
            if (!events.isEmpty() || mode == Mode::Enter && probed.size() > 1)
            {
                events << QString("opened %1").arg(clean(d->windowTitle()));
                d->reject();
                return;
            }
            d->activateWindow();
            d->raise();
            settle(6);
            for (QAbstractButton* b : d->findChildren<QAbstractButton*>())
                QObject::connect(b, &QAbstractButton::clicked, [b]() { events << QString("clicked \"%1\"").arg(clean(b->text())); });
            QObject::connect(d, &QDialog::finished, [](int r) { events << QString("finished %1").arg(r == QDialog::Accepted ? "accepted" : "rejected"); });
            if (mode == Mode::Measure)
            {
                measure(d);
                d->reject();
            }
            else if (mode == Mode::Reopen)
            {
                if (reopenMoved.isNull())
                {
                    d->move(d->pos() + QPoint(37, 23));
                    d->resize(d->size() + QSize(31, 17));
                    settle(4);
                    reopenMoved = d->pos();
                    reopenResized = d->size();
                    d->reject();
                }
                else
                {
                    out(QString("reopened moved %1 resized %2")
                        .arg(d->pos() == reopenMoved ? "kept" : "reset")
                        .arg(d->size() == reopenResized ? "kept" : "reset"));
                    d->reject();
                }
            }
            else
            {
                const int key = mode == Mode::Enter ? Qt::Key_Return : Qt::Key_Escape;
                QPointer<QDialog> alive(d);
                press(d, key);
                settle(6);
                QStringList seen = events;
                events.clear();
                events << "done";
                out(QString("%1: %2; open %3").arg(mode == Mode::Enter ? "enter" : "esc")
                    .arg(seen.isEmpty() ? QString("nothing") : seen.join(", "))
                    .arg(alive && alive->isVisible() ? "yes" : "no"));
                if (alive && alive->isVisible())
                    alive->reject();
            }
            return;
        }
    }

    struct Case
    {
        QString name;
        QString how; // exec, show
        std::function<void()> open;
    };

    void runCase(const Case& c, Mode m)
    {
        mode = m;
        probed.clear();
        events.clear();
        c.open();
        settle(20);
        for (QWidget* top : QApplication::topLevelWidgets())
            if (QDialog* d = qobject_cast<QDialog*>(top); d && d->isVisible())
                d->reject();
        settle(4);
    }
}

int main(int argc, char* argv[])
{
    Application application(argc, argv);
    if (argc > 1)
        table = fopen(argv[1], "w");
    application.setApplicationName("CasparCG Client");
    CommandLineArgs args;
    loadDatabase(&args);
    DatabaseManager::getInstance().initialize();
    loadStyleSheets(application);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    LibraryManager::getInstance().initialize();
    DeviceManager::getInstance().initialize();
    OscDeviceManager::getInstance().initialize();

    const QRect screen = QGuiApplication::primaryScreen()->availableGeometry();
    out(QString("# screen %1x%2; main window at 60,40 size 1200x700 (off the screen's centre)").arg(screen.width()).arg(screen.height()));
    mainWindow = new QMainWindow();
    mainWindow->setWindowTitle("CasparCG Client");
    mainWindow->setGeometry(60, 40, 1200, 700);
    mainWindow->show();
    settle(20);

    QTimer timer;
    QObject::connect(&timer, &QTimer::timeout, probe);
    timer.start(30);

    QWidget* p = mainWindow;
    SettingsDialog* settings = nullptr;
    auto showDialog = [](QDialog* d) { d->setAttribute(Qt::WA_DeleteOnClose); d->show(); };
    auto execDialog = [](QDialog* d) { d->exec(); d->deleteLater(); };

    QList<Case> cases = {
        {"about", "exec", [&]() { execDialog(new AboutDialog(p)); }},
        {"help", "exec", [&]() { execDialog(new HelpDialog(p)); }},
        {"whats-new", "exec", [&]() { execDialog(new WhatsNewDialog(p)); }},
        {"update", "exec", [&]() { execDialog(new UpdateDialog(p)); }},
        {"settings", "exec", [&]() { execDialog(new SettingsDialog(p)); }},
        {"device", "exec", [&]() { execDialog(new DeviceDialog(settings)); }},
        {"osc-output", "exec", [&]() { execDialog(new OscOutputDialog(settings)); }},
        {"import-device", "exec", [&]() { execDialog(new ImportDeviceDialog(settings)); }},
        {"live", "exec", [&]() { execDialog(new LiveDialog(p)); }},
        {"preset", "exec", [&]() { execDialog(new PresetDialog(p)); }},
        {"key-value", "exec", [&]() { execDialog(new KeyValueDialog(p)); }},
        {"open-from-url", "exec", [&]() { execDialog(new OpenRundownFromUrlDialog(p)); }},
        {"simple-icon", "exec", [&]() { execDialog(new SimpleIconDialog(QString(), p)); }},
        {"sheets-actions", "exec", [&]() { execDialog(new SheetsActionsDialog("Sheet", {"A", "B"}, {"tpl"}, SheetsTabActions(), p)); }},
        {"sheets-edit-action", "exec", [&]() {
            SheetsActionsDialog* owner = new SheetsActionsDialog("Sheet", {"A", "B"}, {"tpl"}, SheetsTabActions(), p);
            SheetsActionDef def;
            owner->editDefinition(def);
            owner->deleteLater(); }},
        {"find-replace", "show", [&]() { FindReplaceDialog::open(nullptr, p); }},
        {"readiness", "show", [&]() { ReadinessDialog::openFor(nullptr, p); }},
        {"log-viewer", "show", [&]() { LogViewerDialog::openFor(p); }},
        {"presenter-output", "show", [&]() { PresenterOutputDialog::open(p); }},
        {"server-config", "show", [&]() { ServerConfigDialog::openFor("Server", p); }},
        {"server-download", "show", [&]() { ServerDownloadDialog::openFor("Server", p); }},
        {"input-timed-lock", "exec", [&]() { bool ok; QInputDialog::getInt(p, "Timed Channel Lock", "Lock Ch1 for how many minutes?", 5, 1, 120, 1, &ok); }},
        {"input-auto-loop-delay", "exec", [&]() { bool ok; QInputDialog::getInt(p, "Auto-Loop Delay", "Seconds between fires:", 10, 1, 3600, 1, &ok); }},
        {"input-save-layout", "exec", [&]() { bool ok; QInputDialog::getText(p, "Save Layout", "Name this layout:", QLineEdit::Normal, "Layout", &ok); }},
        {"input-rename-layout", "exec", [&]() { bool ok; QInputDialog::getText(p, "Rename Layout", "New name:", QLineEdit::Normal, "Layout", &ok); }},
        {"input-as-run-day", "exec", [&]() { bool ok; QInputDialog::getItem(p, "Export As-Run Log", "Day to export:", {"2026-12-10", "2026-12-09"}, 0, false, &ok); }},
        {"input-push-message", "exec", [&]() { bool ok; QInputDialog::getText(settings, "Push to the source", "1 file(s) will be committed to source:\n\nfile\n\nCommit message:", QLineEdit::Normal, QString(), &ok); }},
    };

    for (const Case& c : cases)
    {
        const bool nested = c.name == "device" || c.name == "osc-output" || c.name == "import-device" || c.name == "input-push-message";
        if (nested)
        {
            settings = new SettingsDialog(p);
            settings->show();
            settle(10);
            probed.insert(settings);
        }
        out(QString("[%1] %2").arg(c.name, c.how));
        runCase(c, Mode::Measure);
        runCase(c, Mode::Enter);
        runCase(c, Mode::Esc);
        reopenMoved = QPoint();
        runCase(c, Mode::Reopen);
        runCase(c, Mode::Reopen);
        if (nested)
        {
            settings->hide();
            settings->deleteLater();
            settings = nullptr;
            settle(4);
        }
        out("");
    }

    // A parent near the screen's edge: the dialog is kept on the screen.
    mainWindow->setGeometry(screen.width() - 400, screen.height() - 300, 1200, 700);
    settle(10);
    out("[find-replace-parent-at-edge] show");
    runCase(cases[15], Mode::Measure);
    out("");

    timer.stop();
    OscDeviceManager::getInstance().uninitialize();
    DeviceManager::getInstance().uninitialize();
    LibraryManager::getInstance().uninitialize();
    GpiManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return 0;
}
