// Item 283: where Qt puts the keyboard focus after a dialog, a message box,
// a menu or a playout key, recorded with QApplication::focusChanged.
//
// The window is built as MainWindow is: a QMenuBar, the rundown
// (QTreeWidget, setFocusPolicy(Qt::StrongFocus)), the Inspector's fields
// (QLineEdit) and window-wide shortcuts on QActions (F2 Play, F3 Stop). The
// dialogs are the kinds the client opens: SettingsDialog (modal exec),
// QMessageBox::question, FindReplaceDialog (modeless show), the About box.
//
// Prints one line per step: "<step>\t<objectName of the focus widget>".
// build.sh builds it; run under Xvfb. The golden file is
// crates/caspar-ui/tests/golden/focus.golden.
#include <QtCore/QTimer>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QDialog>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMainWindow>
#include <QtWidgets/QMenu>
#include <QtWidgets/QMenuBar>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>

#include <cstdio>

static QString name(QWidget* w)
{
    if (!w)
        return "none";
    return w->objectName().isEmpty() ? QString(w->metaObject()->className()) : w->objectName();
}

static void record(const char* step)
{
    QApplication::processEvents();
    QTest::qWait(50);
    // A slow X server and window manager (CI) re-activate the main window
    // a while after a dialog or menu closed: wait for the focus to land.
    (void)QTest::qWaitFor(
        []() {
            return QApplication::activePopupWidget() == nullptr && QApplication::activeModalWidget() == nullptr
                && QApplication::focusWidget() != nullptr;
        },
        5000);
    std::printf("%s\t%s\n", step, qPrintable(name(QApplication::focusWidget())));
    std::fflush(stdout);
}

// Closes the active modal widget with Esc once it shows.
static void escapeSoon()
{
    QTimer::singleShot(150, []() {
        QWidget* modal = QApplication::activeModalWidget();
        QWidget* target = modal ? modal : QApplication::activePopupWidget();
        if (!target)
            target = QApplication::activeWindow();
        QTest::keyClick(target, Qt::Key_Escape);
    });
}

int main(int argc, char* argv[])
{
    QApplication app(argc, argv);
    QMainWindow window;
    window.setObjectName("mainWindow");
    QWidget* central = new QWidget(&window);
    QVBoxLayout* layout = new QVBoxLayout(central);
    QTreeWidget* rundown = new QTreeWidget(central);
    rundown->setObjectName("rundown");
    rundown->setFocusPolicy(Qt::StrongFocus);
    for (int i = 0; i < 5; ++i)
        new QTreeWidgetItem(rundown, QStringList(QString("row %1").arg(i)));
    QLineEdit* inspectorName = new QLineEdit(central);
    inspectorName->setObjectName("inspectorName");
    layout->addWidget(rundown);
    layout->addWidget(inspectorName);
    window.setCentralWidget(central);

    QMenuBar* bar = new QMenuBar(&window);
    QMenu* edit = new QMenu("Edit", &window);
    QAction* settings = edit->addAction("Settings...");
    QObject::connect(settings, &QAction::triggered, &window, [&]() {
        QDialog dialog(&window);
        dialog.setObjectName("settingsDialog");
        QLineEdit* field = new QLineEdit(&dialog);
        field->setObjectName("settingsField");
        (new QVBoxLayout(&dialog))->addWidget(field);
        escapeSoon();
        dialog.exec();
    });
    QMenu* rundownMenu = new QMenu("Rundown", &window);
    QAction* goTop = rundownMenu->addAction("Go to Top");
    QObject::connect(goTop, &QAction::triggered, &window, [&]() { rundown->setCurrentItem(rundown->topLevelItem(0)); });
    bar->addMenu(edit);
    bar->addMenu(rundownMenu);
    window.setMenuBar(bar);

    QAction* play = new QAction("Play", &window);
    play->setShortcut(QKeySequence("F2"));
    window.addAction(play);
    QAction* stop = new QAction("Stop", &window);
    stop->setShortcut(QKeySequence("F3"));
    window.addAction(stop);

    window.resize(800, 600);
    window.show();
    window.activateWindow();
    (void)QTest::qWaitForWindowActive(&window);

    rundown->setFocus();
    rundown->setCurrentItem(rundown->topLevelItem(2));
    record("start");

    settings->trigger();
    record("settings-dialog-esc");

    escapeSoon();
    QMessageBox::question(&window, "Remove", "Remove the rundown?");
    record("message-box-esc");

    {
        QDialog* find = new QDialog(&window);
        find->setObjectName("findReplace");
        QLineEdit* field = new QLineEdit(find);
        field->setObjectName("findField");
        (new QVBoxLayout(find))->addWidget(field);
        find->setAttribute(Qt::WA_DeleteOnClose);
        find->show();
        find->activateWindow();
        (void)QTest::qWaitForWindowActive(find);
        record("find-replace-open");
        find->close();
        (void)QTest::qWaitForWindowActive(&window);
        record("find-replace-closed");
    }

    // A menu opened from the bar and closed with Esc, then one whose entry
    // is chosen.
    QTimer::singleShot(150, []() {
        if (QWidget* popup = QApplication::activePopupWidget())
            QTest::keyClick(popup, Qt::Key_Escape);
    });
    edit->exec(window.mapToGlobal(QPoint(10, 10)));
    record("menu-esc");
    QTimer::singleShot(150, [&]() {
        if (QWidget* popup = QApplication::activePopupWidget())
        {
            QTest::keyClick(popup, Qt::Key_Down);
            QTest::keyClick(popup, Qt::Key_Return);
        }
    });
    rundownMenu->exec(window.mapToGlobal(QPoint(10, 10)));
    record("menu-command");

    QTest::keyClick(rundown, Qt::Key_F2);
    record("f2-play");
    QTest::keyClick(rundown, Qt::Key_F3);
    record("f3-stop");

    // The same from an Inspector field.
    inspectorName->setFocus();
    record("inspector-start");
    settings->trigger();
    record("inspector-settings-dialog-esc");
    QTest::keyClick(inspectorName, Qt::Key_F2);
    record("inspector-f2-play");
    return 0;
}
