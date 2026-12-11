// dnd_peer: the Qt side of crates/caspar-dnd/tests/macos_qt.rs (item 420).
//
//   dnd_peer X Y W H
//
// Opens a window at X,Y (W x H) that does what the C++ client's rundown and
// Library do with drags: it takes a drop that carries one of the client
// formats (dragEnterEvent/dropEvent, acceptProposedAction) and prints what
// it got, and it starts a QDrag with QDrag::exec(Qt::CopyAction) when the
// mouse is pressed and moved past the start distance.
//
// Commands on stdin, one per line, answered on stdout:
//   drag MIME HEX [MIME HEX ...]  what the next drag carries     -> ok
//   dragfile PATH                 the next drag is that file      -> ok
//   put MIME HEX [MIME HEX ...]   QClipboard::setMimeData         -> ok
//   get MIME                      clipboard data as hex           -> data HEX
//   formats                       clipboard formats               -> formats A B ...
//   quit
// Unprompted lines:
//   ready                         the window is shown
//   drop MIME=HEX [MIME=HEX ...]  a drop, client formats in the order offered
//   dragged ACTION                QDrag::exec returned (0 ignore, 1 copy)
#include <QDateTime>
#include <QApplication>
#include <QClipboard>
#include <QDrag>
#include <QDragEnterEvent>
#include <QDropEvent>
#include <QMimeData>
#include <QMouseEvent>
#include <QSocketNotifier>
#include <QTextStream>
#include <QTimer>
#include <QUrl>
#include <QWidget>

#include <cstdio>
#include <unistd.h>

static const QStringList clientFormats = {
    "application/rundown-item", "application/rundown-clone",
    "application/library-item", "application/library-dataitem"};

static void say(const QString &line)
{
    std::fputs(line.toUtf8().constData(), stdout);
    std::fputc('\n', stdout);
    std::fflush(stdout);
}

static QMimeData *mimeFrom(const QStringList &args)
{
    auto *md = new QMimeData;
    for (int i = 1; i + 1 < args.size(); i += 2)
        md->setData(args[i], QByteArray::fromHex(args[i + 1].toLatin1()));
    return md;
}

class Peer : public QWidget
{
public:
    QStringList next;

    Peer() { setAcceptDrops(true); setWindowTitle("dnd_peer"); }

protected:
    void dragEnterEvent(QDragEnterEvent *e) override
    {
        for (const QString &f : clientFormats)
            if (e->mimeData()->hasFormat(f)) { e->acceptProposedAction(); return; }
    }
    void dragMoveEvent(QDragMoveEvent *e) override { e->acceptProposedAction(); }
    void dropEvent(QDropEvent *e) override
    {
        QStringList parts{"drop"};
        for (const QString &f : e->mimeData()->formats())
            if (clientFormats.contains(f))
                parts << f + "=" + QString::fromLatin1(e->mimeData()->data(f).toHex());
        say(parts.join(' '));
        e->acceptProposedAction();
    }
    void mousePressEvent(QMouseEvent *e) override { pressAt = e->position().toPoint(); }
    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (!(e->buttons() & Qt::LeftButton) || next.isEmpty())
            return;
        if ((e->position().toPoint() - pressAt).manhattanLength() < QApplication::startDragDistance())
            return;
        auto *drag = new QDrag(this);
        if (next[0] == "dragfile") {
            // A file, as a file manager offers one.
            auto *md = new QMimeData;
            md->setUrls({QUrl::fromLocalFile(next.value(1))});
            drag->setMimeData(md);
        } else {
            drag->setMimeData(mimeFrom(next));
        }
        next.clear();
        // CASPAR_DND_TRACE: what Qt negotiated, on the clock the Rust side uses.
        const bool tracing = qEnvironmentVariableIsSet("CASPAR_DND_TRACE");
        auto trace = [](const QString &what) {
            std::fprintf(stderr, "trace %lld qt %s\n", QDateTime::currentMSecsSinceEpoch(),
                         what.toUtf8().constData());
            std::fflush(stderr);
        };
        if (tracing) {
            trace("exec start");
            QObject::connect(drag, &QDrag::actionChanged, drag, [trace](Qt::DropAction a) {
                trace(QString("action %1").arg(int(a)));
            });
            QObject::connect(drag, &QDrag::targetChanged, drag, [trace](QObject *t) {
                trace(QString("target %1").arg(t ? "set" : "none"));
            });
        }
        const Qt::DropAction action = drag->exec(Qt::CopyAction);
        if (tracing)
            trace(QString("exec returned %1").arg(int(action)));
        say(QString("dragged %1").arg(int(action)));
    }

private:
    QPoint pressAt;
};

int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    const QStringList a = app.arguments();
    Peer peer;
    if (a.size() >= 5)
        peer.setGeometry(a[1].toInt(), a[2].toInt(), a[3].toInt(), a[4].toInt());
    peer.show();
    peer.raise();
    peer.activateWindow();
    QTimer::singleShot(500, [] { say("ready"); });

    // Raw reads, split into lines here: stdio's buffer could hold lines the
    // notifier never fires for again.
    QByteArray pending;
    auto handle = [&](const QStringList &args) {
        const QString cmd = args[0];
        if (cmd == "drag" || cmd == "dragfile") {
            peer.next = args;
            say("ok");
        } else if (cmd == "put") {
            QMimeData *md = mimeFrom(args);
            // As QCocoaDrag::drag does to every drag's data.
            md->setData("application/x-qt-mime-type-name", "dummy");
            QApplication::clipboard()->setMimeData(md);
            say("ok");
        } else if (cmd == "get" && args.size() > 1) {
            const QMimeData *md = QApplication::clipboard()->mimeData();
            say("data " + QString::fromLatin1(md ? md->data(args[1]).toHex() : QByteArray()));
        } else if (cmd == "formats") {
            const QMimeData *md = QApplication::clipboard()->mimeData();
            say(("formats " + (md ? md->formats() : QStringList()).join(' ')).trimmed());
        } else if (cmd == "quit") {
            app.quit();
        }
    };
    QSocketNotifier input(STDIN_FILENO, QSocketNotifier::Read);
    QObject::connect(&input, &QSocketNotifier::activated, [&] {
        char buf[1 << 16];
        const ssize_t n = ::read(STDIN_FILENO, buf, sizeof buf);
        if (n <= 0) { input.setEnabled(false); app.quit(); return; }
        pending.append(buf, int(n));
        int nl;
        while ((nl = pending.indexOf('\n')) >= 0) {
            const QString line = QString::fromUtf8(pending.left(nl)).trimmed();
            pending.remove(0, nl + 1);
            const QStringList args = line.split(' ', Qt::SkipEmptyParts);
            if (!args.isEmpty())
                handle(args);
        }
    });
    return app.exec();
}
