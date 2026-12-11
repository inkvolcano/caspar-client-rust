// How the C++ client's QComboBox, QCheckBox and QSpinBox behave under the
// keyboard, the wheel and the mouse (item 397). Each case builds one real
// widget in a small window, plays its ops and prints, after every op, the
// widget's state, the signals it emitted and whether the key went on to the
// parent (a key the widget ignores reaches the dialog: Enter, Esc).
//
//   QT_QPA_PLATFORM=offscreen behaviour_oracle cases.txt
//
// A case line is   id | kind | style | ops
//   kind   combo, editable (NoInsert like every editable combo in the client),
//          check, tristate, spin, guarded-combo, guarded-spin (WheelGuard)
//   style  Windows (windowsvista and windows behave alike here) or Fusion
//   ops    space-separated: down up pgdn pgup home end f4 altdown altup space
//          enter esc tab left right ctrlup ctrldown t:<text> (each character
//          a key press) wait:<ms> w:<angle> (the wheel over the widget) click
//          (left button on the widget) row:<n> (click popup row n) hover:<n>
//          (mouse over popup row n) focus spacedown spaceup cur:<n>
//          (setCurrentIndex from code) val:<n> (setValue from code)
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QWheelEvent>
#include <QtGui/qpa/qwindowsysteminterface.h>
#include <QtTest/QTest>
#include <QtWidgets/QAbstractItemView>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QCompleter>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QScrollArea>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QSpinBox>
#include <QtWidgets/QStyleFactory>
#include <QtWidgets/QVBoxLayout>
#include <QtWidgets/QWidget>

// WheelGuard.h comes in with -include (build.sh).

static QStringList signals_;
static QStringList parentKeys;

class Parent : public QWidget
{
protected:
    void keyPressEvent(QKeyEvent* e) override
    {
        parentKeys << QString("parent-got:%1").arg(QKeySequence(e->key()).toString());
        e->accept();
    }
};

static const QStringList ITEMS = {"Apple", "Banana", "Blueberry", "Cherry", "cherry pie", "Date",
                                  "Elderberry", "Fig", "Grape", "Kiwi", "Lemon", "Lime", "Mango", "Melon"};

static QWidget* keyTarget(QWidget* fallback)
{
    if (QWidget* p = QApplication::activePopupWidget())
        return p->focusWidget() ? p->focusWidget() : p;
    if (QWidget* f = QApplication::focusWidget())
        return f;
    return fallback;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QFile file(argv[1]);
    file.open(QIODevice::ReadOnly | QIODevice::Text);
    QTextStream in(&file);
    QTextStream out(stdout);
    while (!in.atEnd())
    {
        QString line = in.readLine();
        if (line.trimmed().isEmpty() || line.startsWith('#'))
            continue;
        QStringList parts = line.split('|');
        for (QString& p : parts)
            p = p.trimmed();
        const QString id = parts[0], kind = parts[1], styleName = parts[2];
        const QStringList ops = parts[3].split(' ', Qt::SkipEmptyParts);
        QApplication::setStyle(QStyleFactory::create(styleName));
        // The client's Flat style sheets for that platform (build.sh).
        app.setStyleSheet(QString::fromUtf8(qgetenv(styleName == "Fusion" ? "CSS_LINUX" : "CSS_WINDOWS")));

        Parent window;
        window.resize(400, 600);
        window.move(0, 0);
        auto* layout = new QVBoxLayout(&window);
        auto* before = new QLineEdit(&window); // somewhere else to have the focus
        layout->addWidget(before);
        QWidget* w = nullptr;
        QComboBox* combo = nullptr;
        QCheckBox* check = nullptr;
        QSpinBox* spin = nullptr;
        if (kind.contains("combo") || kind == "editable")
        {
            combo = new QComboBox(&window);
            combo->addItems(kind.endsWith("3") ? ITEMS.mid(0, 3) : ITEMS);
            combo->setCurrentIndex(2);
            if (kind == "editable")
            {
                combo->setEditable(true);
                combo->setInsertPolicy(QComboBox::NoInsert);
                QObject::connect(combo, &QComboBox::editTextChanged, [](const QString& t) { signals_ << "editTextChanged(" + t + ")"; });
                QObject::connect(combo->lineEdit(), &QLineEdit::editingFinished, [] { signals_ << "editingFinished"; });
            }
            QObject::connect(combo, &QComboBox::activated, [](int i) { signals_ << QString("activated(%1)").arg(i); });
            QObject::connect(combo, &QComboBox::currentIndexChanged, [](int i) { signals_ << QString("currentIndexChanged(%1)").arg(i); });
            QObject::connect(combo, &QComboBox::highlighted, [](int i) { signals_ << QString("highlighted(%1)").arg(i); });
            if (kind.startsWith("guarded"))
                WheelGuard::apply(combo);
            w = combo;
        }
        else if (kind == "check" || kind == "tristate")
        {
            check = new QCheckBox("Loop", &window);
            check->setTristate(kind == "tristate");
            QObject::connect(check, &QCheckBox::toggled, [](bool b) { signals_ << QString("toggled(%1)").arg(b); });
            QObject::connect(check, &QCheckBox::stateChanged, [](int s) { signals_ << QString("stateChanged(%1)").arg(s); });
            QObject::connect(check, &QCheckBox::clicked, [](bool b) { signals_ << QString("clicked(%1)").arg(b); });
            w = check;
        }
        else
        {
            spin = new QSpinBox(&window);
            spin->setRange(0, 100);
            spin->setValue(50);
            QObject::connect(spin, &QSpinBox::valueChanged, [](int v) { signals_ << QString("valueChanged(%1)").arg(v); });
            QObject::connect(spin, &QSpinBox::editingFinished, [] { signals_ << "editingFinished"; });
            if (kind.startsWith("guarded"))
                WheelGuard::apply(spin);
            w = spin;
        }
        layout->addWidget(w);
        layout->addStretch();
        window.show();
        window.activateWindow();
        QTest::qWaitForWindowActive(&window);
        before->setFocus();
        QTest::qWait(5);
        signals_.clear();
        out << "case " << id << " (" << kind << ", " << styleName << ") focus-policy=" << int(w->focusPolicy()) << "\n";

        for (const QString& op : ops)
        {
            signals_.clear();
            parentKeys.clear();
            QWidget* target = keyTarget(w);
            auto key = [&](Qt::Key k, Qt::KeyboardModifiers m = Qt::NoModifier) { QTest::keyClick(keyTarget(w), k, m); };
            if (op == "down") key(Qt::Key_Down);
            else if (op == "up") key(Qt::Key_Up);
            else if (op == "pgdn") key(Qt::Key_PageDown);
            else if (op == "pgup") key(Qt::Key_PageUp);
            else if (op == "home") key(Qt::Key_Home);
            else if (op == "end") key(Qt::Key_End);
            else if (op == "f4") key(Qt::Key_F4);
            else if (op == "altdown") key(Qt::Key_Down, Qt::AltModifier);
            else if (op == "altup") key(Qt::Key_Up, Qt::AltModifier);
            else if (op == "ctrlup") key(Qt::Key_Up, Qt::ControlModifier);
            else if (op == "ctrldown") key(Qt::Key_Down, Qt::ControlModifier);
            else if (op == "space") key(Qt::Key_Space);
            else if (op == "spacedown") QTest::keyPress(target, Qt::Key_Space);
            else if (op == "spaceup") QTest::keyRelease(target, Qt::Key_Space);
            else if (op == "enter") key(Qt::Key_Return);
            else if (op == "esc") key(Qt::Key_Escape);
            else if (op == "tab") key(Qt::Key_Tab);
            else if (op == "left") key(Qt::Key_Left);
            else if (op == "right") key(Qt::Key_Right);
            else if (op == "focus") w->setFocus(Qt::OtherFocusReason);
            else if (op == "click") QTest::mouseClick(w, Qt::LeftButton, {}, QPoint(check ? 5 : w->width() / 2, w->height() / 2));
            else if (op == "clicktext") QTest::mouseClick(w, Qt::LeftButton, {}, QPoint(25, w->height() / 2));
            else if (op == "clickfar") QTest::mouseClick(w, Qt::LeftButton, {}, QPoint(w->width() - 5, w->height() / 2));
            else if (op.startsWith("t:")) QTest::keyClicks(target, op.mid(2));
            else if (op.startsWith("wait:")) QTest::qWait(op.mid(5).toInt());
            else if (op.startsWith("cur:")) combo->setCurrentIndex(op.mid(4).toInt());
            else if (op.startsWith("val:")) spin->setValue(op.mid(4).toInt());
            else if (op.startsWith("w:"))
            {
                const int angle = op.mid(2).toInt();
                QPoint local(w->width() / 2, w->height() / 2);
                // Through the window system, as a real wheel: a spontaneous
                // event, so the focus policy applies (WheelFocus).
                QWindow* win = window.windowHandle();
                QPoint inWin = w->mapTo(&window, local);
                QWindowSystemInterface::handleWheelEvent(win, inWin, window.mapToGlobal(inWin), QPoint(), QPoint(0, angle));
                QCoreApplication::processEvents();
            }
            else if (op.startsWith("row:") || op.startsWith("hover:"))
            {
                QAbstractItemView* view = combo->view();
                const int row = op.mid(op.indexOf(':') + 1).toInt();
                QRect r = view->visualRect(view->model()->index(row, 0));
                if (op.startsWith("row:"))
                    QTest::mouseClick(view->viewport(), Qt::LeftButton, {}, r.center());
                else
                    QTest::mouseMove(view->viewport(), r.center());
            }
            QTest::qWait(20);

            QString state;
            if (combo)
            {
                QWidget* popup = combo->view()->window();
                const bool open = popup->isVisible();
                state = QString("idx=%1 text=%2 open=%3").arg(combo->currentIndex()).arg(combo->currentText()).arg(open);
                if (open)
                {
                    QRect g = popup->geometry();
                    QPoint at = combo->mapFromGlobal(g.topLeft());
                    QAbstractItemView* view = combo->view();
                    const int first = view->indexAt(QPoint(2, 2)).row();
                    const int last = view->indexAt(QPoint(2, view->viewport()->height() - 2)).row();
                    state += QString(" hl=%1 popup=%2,%3,%4x%5 rows=%6-%7 rowh=%8")
                                 .arg(view->currentIndex().row()).arg(at.x()).arg(at.y()).arg(g.width()).arg(g.height())
                                 .arg(first).arg(last).arg(view->visualRect(view->model()->index(0, 0)).height());
                }
                if (combo->isEditable())
                    state += QString(" edit=\"%1\" sel=%2+%3 completer=%4")
                                 .arg(combo->lineEdit()->text()).arg(combo->lineEdit()->selectionStart())
                                 .arg(combo->lineEdit()->selectedText().size())
                                 .arg(combo->completer() ? (combo->completer()->popup() && combo->completer()->popup()->isVisible() ? "shown" : "hidden") : "none");
            }
            else if (check)
                state = QString("state=%1 down=%2").arg(int(check->checkState())).arg(check->isDown());
            else
                state = QString("value=%1 text=%2").arg(spin->value()).arg(spin->text());
            state += QString(" focus=%1").arg(w->hasFocus() || (combo && combo->view()->hasFocus()));
            out << "  " << op << " -> " << state;
            if (!signals_.isEmpty())
                out << " sig=[" << signals_.join(", ") << "]";
            if (!parentKeys.isEmpty())
                out << " " << parentKeys.join(" ");
            out << "\n";
        }
        out.flush();
        if (QWidget* p = QApplication::activePopupWidget())
            p->close();
    }
    return 0;
}
