// Item 423 probe: where Qt 6.4 opens keyboard context menus and what is in them.
#include <QtWidgets>
#include <qpa/qwindowsysteminterface.h>
#include <cstdio>

static void flush() { for (int i = 0; i < 5; ++i) QCoreApplication::processEvents(); }

static void keyboardMenu(QWidget* top) {
    // What qxcbkeyboard does for Key_Menu: a keyboard context menu event on the window.
    QWindowSystemInterface::handleContextMenuEvent(
        top->windowHandle(), false, QPoint(5, 5), top->mapToGlobal(QPoint(5, 5)), Qt::NoModifier);
    QWindowSystemInterface::flushWindowSystemEvents();
    flush();
}

static void dumpPopup(const char* what, QWidget* origin) {
    QWidget* p = QApplication::activePopupWidget();
    QMenu* m = qobject_cast<QMenu*>(p);
    if (!m) { printf("%s: no menu\n", what); return; }
    QPoint at = origin->mapFromGlobal(m->pos());
    printf("%s: menu at %d,%d (widget %dx%d) active=%s\n", what, at.x(), at.y(), origin->width(), origin->height(),
           m->activeAction() ? qPrintable(m->activeAction()->text()) : "-");
    for (QAction* a : m->actions())
        printf("   [%s] %s%s\n", a->isSeparator() ? "--" : (a->isEnabled() ? "on" : "off"),
               qPrintable(a->text().replace('\t', " TAB ")), a->menu() ? " >" : "");
    auto key = [&](Qt::Key k, const QString& t = QString()) {
        QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(m->windowHandle(), QEvent::KeyPress, k, Qt::NoModifier, t);
        QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(m->windowHandle(), QEvent::KeyRelease, k, Qt::NoModifier, t);
        flush();
    };
    key(Qt::Key_Down);
    printf("   Down -> %s\n", m->activeAction() ? qPrintable(m->activeAction()->text()) : "-");
    key(Qt::Key_Up); key(Qt::Key_Up);
    printf("   Up Up -> %s\n", m->activeAction() ? qPrintable(m->activeAction()->text()) : "-");
    key(Qt::Key_Escape);
    printf("   Esc -> popup %s, focus %s\n", QApplication::activePopupWidget() ? "open" : "closed",
           QApplication::focusWidget() ? qPrintable(QApplication::focusWidget()->objectName()) : "-");
}

int main(int argc, char** argv) {
    QApplication app(argc, argv);
    printf("Undo=%s Redo=%s Cut=%s Copy=%s Paste=%s SelectAll=%s\n",
        qPrintable(QKeySequence(QKeySequence::Undo).toString(QKeySequence::NativeText)),
        qPrintable(QKeySequence(QKeySequence::Redo).toString(QKeySequence::NativeText)),
        qPrintable(QKeySequence(QKeySequence::Cut).toString(QKeySequence::NativeText)),
        qPrintable(QKeySequence(QKeySequence::Copy).toString(QKeySequence::NativeText)),
        qPrintable(QKeySequence(QKeySequence::Paste).toString(QKeySequence::NativeText)),
        qPrintable(QKeySequence(QKeySequence::SelectAll).toString(QKeySequence::NativeText)));
    if (qEnvironmentVariableIsSet("ONLY_KEYS")) return 0;
    QWidget top; top.setObjectName("top"); top.resize(600, 500);
    auto* lay = new QVBoxLayout(&top);
    auto* tabs = new QTabWidget; tabs->setObjectName("tabs");
    for (const char* t : {"Rundown one.xml", "Two", "Three"}) tabs->addTab(new QWidget, t);
    auto* tree = new QTreeWidget; tree->setObjectName("tree"); tree->setHeaderHidden(true);
    tree->setRootIsDecorated(false); tree->setIndentation(20);
    for (int i = 0; i < 40; ++i) tree->addTopLevelItem(new QTreeWidgetItem(QStringList(QString("row %1").arg(i))));
    tree->setContextMenuPolicy(Qt::CustomContextMenu);
    QMenu treeMenu; treeMenu.addAction("First"); treeMenu.addAction("Second"); treeMenu.addSeparator(); treeMenu.addAction("Third")->setEnabled(false); treeMenu.addAction("Fourth");
    QObject::connect(tree, &QWidget::customContextMenuRequested, [&](const QPoint& p) {
        printf("tree customContextMenuRequested at %d,%d\n", p.x(), p.y());
        treeMenu.popup(tree->mapToGlobal(p));
    });
    tabs->tabBar()->setContextMenuPolicy(Qt::CustomContextMenu);
    QObject::connect(tabs->tabBar(), &QWidget::customContextMenuRequested, [&](const QPoint& p) {
        printf("tabbar request at %d,%d -> tabAt %d (bar %dx%d, current %d)\n", p.x(), p.y(), tabs->tabBar()->tabAt(p),
               tabs->tabBar()->width(), tabs->tabBar()->height(), tabs->currentIndex());
    });
    auto* edit = new QLineEdit("hello world"); edit->setObjectName("edit");
    auto* ro = new QLineEdit("read only"); ro->setObjectName("ro"); ro->setReadOnly(true);
    auto* spin = new QSpinBox; spin->setObjectName("spin"); spin->setRange(0, 10); spin->setValue(10);
    auto* text = new QPlainTextEdit("line one\nline two"); text->setObjectName("text");
    lay->addWidget(tabs); lay->addWidget(tree); lay->addWidget(edit); lay->addWidget(ro); lay->addWidget(spin); lay->addWidget(text);
    top.show(); flush();

    tree->setFocus(); flush();
    keyboardMenu(&top); dumpPopup("tree, no current row", tree);
    tree->setCurrentItem(tree->topLevelItem(2)); flush();
    keyboardMenu(&top); dumpPopup("tree, current row 2", tree);
    printf("   row 2 visualRect %d,%d %dx%d viewport at %d,%d\n", tree->visualItemRect(tree->topLevelItem(2)).x(), tree->visualItemRect(tree->topLevelItem(2)).y(),
           tree->visualItemRect(tree->topLevelItem(2)).width(), tree->visualItemRect(tree->topLevelItem(2)).height(), tree->viewport()->x(), tree->viewport()->y());
    tree->setCurrentItem(tree->topLevelItem(39)); tree->scrollToTop(); flush();
    keyboardMenu(&top); dumpPopup("tree, current row 39 off screen", tree);

    tabs->tabBar()->setFocus(); flush();
    printf("tab bar focus policy %d, has focus %d\n", int(tabs->tabBar()->focusPolicy()), tabs->tabBar()->hasFocus());
    for (int i = 0; i < 3; ++i) printf("   tab %d rect x=%d w=%d\n", i, tabs->tabBar()->tabRect(i).x(), tabs->tabBar()->tabRect(i).width());
    keyboardMenu(&top);
    tabs->setCurrentIndex(2); flush(); keyboardMenu(&top);

    edit->setFocus(); edit->setCursorPosition(5); flush();
    printf("edit cursorRect center %d,%d\n", edit->inputMethodQuery(Qt::ImCursorRectangle).toRect().center().x(), edit->inputMethodQuery(Qt::ImCursorRectangle).toRect().center().y());
    keyboardMenu(&top); dumpPopup("line edit, no selection", edit);
    edit->setSelection(0, 5); flush(); QGuiApplication::clipboard()->setText("clip");
    keyboardMenu(&top); dumpPopup("line edit, selection, clipboard", edit);
    edit->selectAll(); flush();
    keyboardMenu(&top); dumpPopup("line edit, all selected", edit);
    edit->setText(""); flush(); QGuiApplication::clipboard()->clear();
    keyboardMenu(&top); dumpPopup("line edit, empty, no clipboard", edit);
    ro->setFocus(); flush(); keyboardMenu(&top); dumpPopup("read-only line edit", ro);
    spin->setFocus(); flush(); QTimer::singleShot(50, [&]{ dumpPopup("spin box at max (exec)", spin); }); keyboardMenu(&top);
    text->setFocus(); flush(); keyboardMenu(&top); dumpPopup("plain text edit", text);

    // A mnemonic letter in the line edit menu.
    edit->setText("abc def"); edit->setFocus(); edit->setSelection(0, 3); flush();
    keyboardMenu(&top);
    if (QMenu* m = qobject_cast<QMenu*>(QApplication::activePopupWidget())) {
        QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(m->windowHandle(), QEvent::KeyPress, Qt::Key_T, Qt::NoModifier, "t");
        flush();
        printf("letter t: popup %s, text '%s', focus %s\n", QApplication::activePopupWidget() ? "open" : "closed", qPrintable(edit->text()),
               QApplication::focusWidget() ? qPrintable(QApplication::focusWidget()->objectName()) : "-");
    }
    // Shift+F10 on this platform.
    edit->setFocus(); flush();
    QWindowSystemInterface::handleKeyEvent<QWindowSystemInterface::SynchronousDelivery>(top.windowHandle(), QEvent::KeyPress, Qt::Key_F10, Qt::ShiftModifier);
    flush();
    printf("Shift+F10 key event (not Windows): popup %s\n", QApplication::activePopupWidget() ? "open" : "closed");
    return 0;
}
