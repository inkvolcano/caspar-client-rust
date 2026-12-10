// How Qt's shortcut map decides, asked of Qt itself: a main window with
// actions and shortcuts made as the client makes them, and key presses sent
// through the platform as a keyboard would. Prints, for each press, which
// actions fired (or were ambiguous) and whether the focused widget got the key.
//
// Lines on stdin:
//   window                                  a fresh main window, nothing on it
//   action <name> <window|app> <0|1 enabled> <key>[;<key>...]
//   shortcut <name> <window|app> <0|1 enabled> <key>
//   focus <lineedit|tree>
//   key <portable key>

#include <QtCore/QTextStream>
#include <QtGui/QAction>
#include <QtGui/QKeySequence>
#include <QtGui/QShortcut>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMainWindow>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>

static QStringList fired;
static QStringList received;

class Recorder : public QObject
{
    public:
        bool eventFilter(QObject* watched, QEvent* event) override
        {
            if (event->type() == QEvent::KeyPress && watched->isWidgetType())
            {
                const QWidget* w = static_cast<QWidget*>(watched);
                if (w == QApplication::focusWidget())
                    received << QKeySequence(static_cast<QKeyEvent*>(event)->keyCombination()).toString(QKeySequence::PortableText);
            }
            return false;
        }
};

int main(int argc, char* argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    Recorder recorder;
    app.installEventFilter(&recorder);

    QMainWindow* window = nullptr;
    QLineEdit* lineEdit = nullptr;
    QTreeWidget* tree = nullptr;
    QTextStream in(stdin);
    QTextStream out(stdout);

    auto fresh = [&]() {
        delete window;
        window = new QMainWindow();
        QWidget* central = new QWidget(window);
        QVBoxLayout* layout = new QVBoxLayout(central);
        lineEdit = new QLineEdit(central);
        tree = new QTreeWidget(central);
        layout->addWidget(lineEdit);
        layout->addWidget(tree);
        window->setCentralWidget(central);
        window->show();
        window->activateWindow();
        QApplication::setActiveWindow(window);
        tree->setFocus();
        QApplication::processEvents();
    };
    fresh();

    while (!in.atEnd())
    {
        const QString line = in.readLine();
        const QStringList parts = line.split(' ', Qt::SkipEmptyParts);
        if (parts.isEmpty())
            continue;
        out << line << "\t";
        if (parts[0] == "window")
        {
            fresh();
            out << "ok\n";
        }
        else if (parts[0] == "action" || parts[0] == "shortcut")
        {
            const QString name = parts[1];
            const Qt::ShortcutContext context = parts[2] == "app" ? Qt::ApplicationShortcut : Qt::WindowShortcut;
            const bool enabled = parts[3] == "1";
            const QStringList keys = parts.mid(4).join(' ').split(';');
            if (parts[0] == "action")
            {
                QAction* action = new QAction(name, window);
                QList<QKeySequence> sequences;
                for (const QString& k : keys)
                    sequences << QKeySequence::fromString(k);
                action->setShortcuts(sequences);
                action->setShortcutContext(context);
                action->setEnabled(enabled);
                window->addAction(action);
                QObject::connect(action, &QAction::triggered, [name]() { fired << name; });
            }
            else
            {
                QShortcut* shortcut = new QShortcut(QKeySequence::fromString(keys[0]), window);
                shortcut->setContext(context);
                shortcut->setEnabled(enabled);
                QObject::connect(shortcut, &QShortcut::activated, [name]() { fired << name; });
                QObject::connect(shortcut, &QShortcut::activatedAmbiguously, [name]() { fired << ("ambiguous:" + name); });
            }
            out << "ok\n";
        }
        else if (parts[0] == "focus")
        {
            (parts[1] == "lineedit" ? static_cast<QWidget*>(lineEdit) : static_cast<QWidget*>(tree))->setFocus();
            QApplication::processEvents();
            out << "ok\n";
        }
        else if (parts[0] == "key")
        {
            fired.clear();
            received.clear();
            const QKeyCombination c = QKeySequence::fromString(parts.mid(1).join(' '))[0];
            QTest::keyPress(window->windowHandle(), c.key(), c.keyboardModifiers());
            QTest::keyRelease(window->windowHandle(), c.key(), c.keyboardModifiers());
            QApplication::processEvents();
            out << "fired=" << (fired.isEmpty() ? "-" : fired.join(",")) << "\twidget=" << (received.isEmpty() ? "-" : received.join(",")) << "\n";
        }
    }
    delete window;
    return 0;
}
