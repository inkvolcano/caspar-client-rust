// Oracle for Qt's & mnemonics (work item 422): how QKeySequence::mnemonic
// reads a text, how QPainter draws it (Qt::TextShowMnemonic: which characters
// are underlined), and what Alt+letter and plain letters do to buttons,
// labels with buddies, QMenu entries, QMenuBar titles and QTabWidget tabs,
// including clashes (two widgets with the same letter: QShortcutMap marks the
// shortcut ambiguous and each press moves the focus to the next one).
//
// Every case runs twice: "on" is Windows and Linux; "mac" is macOS, where Qt
// switches mnemonics off (qt_set_sequence_auto_mnemonic(false)) and QMenu
// searches by typed letters (SH_Menu_KeyboardSearch, forced here by a proxy
// style). Reads mnemonics.cases on stdin; runs on the offscreen platform.
#include <QtCore/QTextStream>
#include <QtGui/QKeySequence>
#include <QtGui/QShortcut>
#include <QtGui/QTextLayout>
#include <QtTest/QTest>
#include <QtGui/QAction>
#include <QtWidgets/QApplication>
#include <QtWidgets/QDialog>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMainWindow>
#include <QtWidgets/QMenu>
#include <QtWidgets/QMenuBar>
#include <QtWidgets/QProxyStyle>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QTabWidget>
#include <QtWidgets/QVBoxLayout>

Q_GUI_EXPORT void qt_set_sequence_auto_mnemonic(bool b);

static bool g_mac = false;

class Style : public QProxyStyle
{
public:
    Style() : QProxyStyle("Fusion") {}
    int styleHint(StyleHint hint, const QStyleOption* option, const QWidget* widget, QStyleHintReturn* ret) const override
    {
        // QMacStyle's answers (qmacstyle_mac.mm); Fusion and the Windows
        // styles answer false to both.
        if (hint == SH_Menu_KeyboardSearch || hint == SH_Menu_SpaceActivatesItem)
            return g_mac;
        // QMacStyle: no Alt navigation (the menu bar is the native one there).
        if (hint == SH_MenuBar_AltKeyNavigation && g_mac)
            return false;
        return QProxyStyle::styleHint(hint, option, widget, ret);
    }
};

// What QPainter draws for a text with Qt::TextShowMnemonic (qt_format_text):
// the text without its markers, and the positions (UTF-16) underlined.
static QString drawn(const QString& text)
{
    QString out;
    QStringList under;
    for (int i = 0; i < text.size(); ++i)
    {
        if (text.at(i) == u'&')
        {
            ++i;
            if (i >= text.size())
                break;
            if (text.at(i) != u'&')
                under << QString::number(out.size());
        }
        out += text.at(i);
    }
    return "\"" + out + "\" under=" + (under.isEmpty() ? "-" : under.join(","));
}

static QString name(QObject* o)
{
    if (!o)
        return "-";
    return o->objectName().isEmpty() ? QString(o->metaObject()->className()) : o->objectName();
}

static void press(QWidget* target, const QString& key)
{
    if (key == "Alt")
    {
        QTest::keyPress(target, Qt::Key_Alt);
        QTest::keyRelease(target, Qt::Key_Alt, Qt::NoModifier);
        return;
    }
    const QKeySequence seq = QKeySequence::fromString(key, QKeySequence::PortableText);
    const QKeyCombination k = seq[0];
    // QTest gives a letter its text only without modifiers; Shift makes it
    // upper case as a keyboard would.
    QString text;
    const int code = int(k.key());
    if (code >= 0x20 && code < 0x7f && !(k.keyboardModifiers() & (Qt::ControlModifier | Qt::AltModifier)))
        text = (k.keyboardModifiers() & Qt::ShiftModifier) ? QString(QChar(code)).toUpper() : QString(QChar(code)).toLower();
    QTest::sendKeyEvent(QTest::Press, target, k.key(), text, k.keyboardModifiers());
    QTest::sendKeyEvent(QTest::Release, target, k.key(), text, k.keyboardModifiers());
}

static QWidget* keyTarget(QWidget* fallback)
{
    if (QWidget* p = QApplication::activePopupWidget())
        return p;
    if (QWidget* f = QApplication::focusWidget())
        return f;
    return fallback;
}


// QShortcutMap remembers the last ambiguous key across windows (ambigCount,
// prevSequence): dispatch another shortcut first so every case starts fresh.
static void resetAmbiguity(QWidget* window)
{
    QShortcut reset(QKeySequence(Qt::CTRL | Qt::Key_F11), window);
    QApplication::processEvents();
    press(keyTarget(window), "Ctrl+F11");
    QApplication::processEvents();
}

// win: widgets of one dialog, top to bottom.
//   edit            a QLineEdit (named edit1, edit2, ... in order)
//   button TEXT     a QPushButton; suffix ! = Qt::NoFocus, - = disabled, ~ = hidden
//   label TEXT>N    a QLabel whose buddy is the N-th edit
static QString runWin(const QStringList& widgets, const QStringList& keys)
{
    QDialog d;
    auto* lay = new QVBoxLayout(&d);
    QStringList clicked;
    QList<QPair<QLabel*, int>> buddies;
    QList<QLineEdit*> edits;
    int buttons = 0;
    for (QString w : widgets)
    {
        w = w.trimmed();
        if (w == "edit")
        {
            auto* e = new QLineEdit(&d);
            e->setObjectName(QString("edit%1").arg(edits.size() + 1));
            edits << e;
            lay->addWidget(e);
        }
        else if (w.startsWith("button "))
        {
            QString t = w.mid(7);
            bool nofocus = false, disabled = false, hidden = false;
            while (!t.isEmpty() && QString("!-~").contains(t.back()))
            {
                nofocus |= t.back() == u'!';
                disabled |= t.back() == u'-';
                hidden |= t.back() == u'~';
                t.chop(1);
            }
            auto* b = new QPushButton(t, &d);
            b->setAutoDefault(false);
            b->setObjectName(QString("button%1").arg(++buttons));
            if (nofocus)
                b->setFocusPolicy(Qt::NoFocus);
            b->setEnabled(!disabled);
            lay->addWidget(b);
            if (hidden)
                b->hide();
            QObject::connect(b, &QPushButton::clicked, [&clicked, b]() { clicked << b->objectName(); });
        }
        else if (w.startsWith("action "))
        {
            // A window QAction with this shortcut (a playout hotkey).
            auto* a = new QAction(&d);
            a->setShortcut(QKeySequence::fromString(w.mid(7), QKeySequence::PortableText));
            d.addAction(a);
            QObject::connect(a, &QAction::triggered, [&clicked]() { clicked << "action"; });
        }
        else if (w.startsWith("label "))
        {
            const QString t = w.mid(6).section('>', 0, 0);
            auto* l = new QLabel(t, &d);
            lay->addWidget(l);
            buddies << qMakePair(l, w.section('>', 1).toInt());
        }
    }
    for (auto& p : buddies)
        p.first->setBuddy(edits.value(p.second - 1));
    d.show();
    QApplication::setActiveWindow(&d);
    if (!edits.isEmpty())
        edits.first()->setFocus();
    QApplication::processEvents();
    resetAmbiguity(&d);
    QStringList out;
    for (const QString& k : keys)
    {
        clicked.clear();
        press(keyTarget(&d), k);
        QTest::qWait(150); // animateClick
        QApplication::processEvents();
        QString texts;
        for (QLineEdit* e : edits)
            texts += e->text().isEmpty() ? "" : QString(" %1=%2").arg(e->objectName(), e->text());
        out << QString("%1: focus=%2 clicked=%3%4").arg(k, name(QApplication::focusWidget()),
                                                        clicked.isEmpty() ? "-" : clicked.join(","), texts);
    }
    return out.join(" | ");
}

static QString runMenu(const QStringList& items, const QStringList& keys)
{
    QWidget host;
    host.resize(400, 400);
    host.show();
    QApplication::setActiveWindow(&host);
    QMenu menu(&host);
    QStringList triggered;
    for (const QString& t : items)
    {
        QAction* a = menu.addAction(t.trimmed());
        QObject::connect(a, &QAction::triggered, [&triggered, a]() { triggered << a->text(); });
    }
    menu.popup(QPoint(50, 50));
    QApplication::processEvents();
    QStringList out;
    for (const QString& k : keys)
    {
        triggered.clear();
        if (menu.isVisible())
            press(&menu, k);
        QApplication::processEvents();
        out << QString("%1: current=%2 triggered=%3 open=%4")
                   .arg(k, menu.activeAction() ? "\"" + menu.activeAction()->text() + "\"" : "-",
                        triggered.isEmpty() ? "-" : "\"" + triggered.join("\",\"") + "\"", menu.isVisible() ? "1" : "0");
    }
    return out.join(" | ");
}

static QString runBar(const QStringList& titles, const QStringList& keys)
{
    QMainWindow w;
    auto* edit = new QLineEdit(&w);
    edit->setObjectName("edit1");
    w.setCentralWidget(edit);
    QList<QMenu*> menus;
    for (const QString& t : titles)
    {
        QMenu* m = w.menuBar()->addMenu(t.trimmed());
        m->addAction("Entry");
        menus << m;
    }
    w.show();
    QApplication::setActiveWindow(&w);
    edit->setFocus();
    QApplication::processEvents();
    QStringList out;
    for (const QString& k : keys)
    {
        press(keyTarget(&w), k);
        QApplication::processEvents();
        QString open = "-";
        for (QMenu* m : menus)
            if (m->isVisible())
                open = "\"" + m->title() + "\"";
        QAction* a = w.menuBar()->activeAction();
        out << QString("%1: highlighted=%2 open=%3 focus=%4 text=%5")
                   .arg(k, a ? "\"" + a->text() + "\"" : "-", open, name(QApplication::focusWidget()),
                        edit->text().isEmpty() ? "-" : edit->text());
    }
    for (QMenu* m : menus)
        m->hide();
    return out.join(" | ");
}

static QString runTabs(const QStringList& titles, const QStringList& keys)
{
    QTabWidget tabs;
    QStringList fired;
    for (const QString& t : titles)
    {
        if (t.trimmed().startsWith("action "))
        {
            auto* a = new QAction(&tabs);
            a->setShortcut(QKeySequence::fromString(t.trimmed().mid(7), QKeySequence::PortableText));
            tabs.addAction(a);
            QObject::connect(a, &QAction::triggered, [&fired]() { fired << "action"; });
            continue;
        }
        auto* e = new QLineEdit;
        tabs.addTab(e, t.trimmed());
    }
    tabs.show();
    QApplication::setActiveWindow(&tabs);
    tabs.currentWidget()->setFocus();
    QApplication::processEvents();
    resetAmbiguity(&tabs);
    QStringList out;
    for (const QString& k : keys)
    {
        press(keyTarget(&tabs), k);
        QApplication::processEvents();
        out << QString("%1: current=%2%3").arg(k).arg(tabs.currentIndex()).arg(fired.isEmpty() ? "" : " fired=" + fired.join(","));
        fired.clear();
    }
    return out.join(" | ");
}

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    QApplication::setStyle(new Style);
    QApplication::setEffectEnabled(Qt::UI_AnimateMenu, false);
    QTextStream in(stdin), out(stdout);
    QStringList lines;
    while (!in.atEnd())
        lines << in.readLine();
    for (int pass = 0; pass < 2; ++pass)
    {
        g_mac = pass == 1;
        qt_set_sequence_auto_mnemonic(!g_mac);
        const QString os = g_mac ? "mac" : "on";
        for (const QString& raw : lines)
        {
            const QString line = raw.trimmed();
            if (line.isEmpty() || line.startsWith('#'))
                continue;
            const QString kind = line.section(' ', 0, 0);
            if (kind == "parse")
            {
                const QString text = line.section(' ', 1);
                const QKeySequence seq = QKeySequence::mnemonic(text);
                out << "parse " << os << " \"" << text << "\" key=" << (seq.isEmpty() ? "-" : seq.toString(QKeySequence::PortableText))
                    << " drawn=" << drawn(text) << '\n';
                continue;
            }
            // kind name | items ; items | keys
            const QString nm = line.section(' ', 1, 1);
            const QStringList parts = line.section(' ', 2).split(" | ");
            const QStringList items = parts.value(0).split(" ; ");
            const QStringList keys = parts.value(1).split(' ', Qt::SkipEmptyParts);
            QString result;
            if (kind == "win")
                result = runWin(items, keys);
            else if (kind == "menu")
                result = runMenu(items, keys);
            else if (kind == "bar")
                result = runBar(items, keys);
            else if (kind == "tabs")
                result = runTabs(items, keys);
            out << kind << ' ' << os << ' ' << nm << ' ' << result << '\n';
            out.flush();
        }
    }
    return 0;
}
