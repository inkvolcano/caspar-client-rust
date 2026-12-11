// A real QSpinBox / QDoubleSpinBox, typed into, stepped and scrolled the way
// an operator does, in whatever locale the environment sets (the C++ client
// never sets a QLocale, so its fields follow LC_ALL / LC_NUMERIC / LANG).
// After every step it prints the line edit's text, the value, the cursor and
// the other end of the selection.
//
//   LC_ALL=nl_NL.UTF-8 QT_QPA_PLATFORM=offscreen spin_oracle spin_cases.txt
//
// A case line is
//   id | int min max step | prefix | suffix | special | value | ops
//   id | double min max step decimals | prefix | suffix | special | value | ops
// with ops separated by spaces: sel (Ctrl+A), t:<text> (typed one character
// at a time), bs, del, left, right, home, end, up, down, pgup, pgdn, cup and
// cdown (Ctrl+Up/Down), w:<angle> and cw:<angle> (the wheel, Ctrl), enter,
// out (the focus leaves), in (it comes back). Text is escaped as \uXXXX.
#include <QtCore/QFile>
#include <QtCore/QLocale>
#include <QtCore/QTextStream>
#include <QtGui/QWheelEvent>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QDoubleSpinBox>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QSpinBox>
#include <QtWidgets/QVBoxLayout>
#include <QtWidgets/QWidget>

static QString unesc(const QString& in)
{
    QString text;
    for (int i = 0; i < in.size(); i++)
    {
        if (in[i] == '\\' && i + 5 < in.size() + 0 && in[i + 1] == 'u')
        {
            text += QChar(in.mid(i + 2, 4).toUShort(nullptr, 16));
            i += 5;
        }
        else
            text += in[i];
    }
    return text;
}

static QString esc(const QString& s)
{
    QString out;
    for (QChar c : s)
    {
        if (c.unicode() < 0x21 || c.unicode() >= 0x7f || c == '\\' || c == '|')
            out += QString("\\u%1").arg(c.unicode(), 4, 16, QChar('0'));
        else
            out += c;
    }
    return out;
}

static QLineEdit* editOf(QAbstractSpinBox* spin)
{
    return spin->findChild<QLineEdit*>();
}

static QString state(QAbstractSpinBox* spin)
{
    QLineEdit* edit = editOf(spin);
    const QString value = qobject_cast<QSpinBox*>(spin)
        ? QString::number(qobject_cast<QSpinBox*>(spin)->value())
        : QString::number(qobject_cast<QDoubleSpinBox*>(spin)->value(), 'g', 17);
    // The cursor and the other end of the selection, in characters, not
    // UTF-16 units.
    const int pos = edit->cursorPosition();
    int anchor = pos;
    if (edit->hasSelectedText())
    {
        const int start = edit->selectionStart();
        const int end = start + edit->selectedText().size();
        anchor = pos == start ? end : start;
    }
    auto chars = [&](int units) { return QString::number(edit->text().left(units).toUcs4().size()); };
    return esc(edit->text()) + "|" + value + "|" + chars(pos) + "|" + chars(anchor);
}

static void key(QWidget* w, int k, Qt::KeyboardModifiers m = Qt::NoModifier)
{
    QTest::keyClick(w, Qt::Key(k), m);
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QTextStream out(stdout);
    out << "# locale " << QLocale().name() << " decimal " << esc(QLocale().decimalPoint()) << " group "
        << esc(QLocale().groupSeparator()) << "\n";
    QFile f(argv[1]);
    if (!f.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", argv[1]);
    QWidget window;
    QVBoxLayout* layout = new QVBoxLayout(&window);
    QLineEdit* other = new QLineEdit(&window);
    layout->addWidget(other);
    window.show();
    window.activateWindow();
    QApplication::setActiveWindow(&window);
    for (const QString& raw : QString::fromUtf8(f.readAll()).split('\n'))
    {
        if (raw.isEmpty() || raw.startsWith('#'))
            continue;
        const QStringList p = raw.split('|');
        const QStringList cfg = p[1].trimmed().split(' ');
        QAbstractSpinBox* spin;
        if (cfg[0] == "int")
        {
            QSpinBox* s = new QSpinBox(&window);
            s->setRange(cfg[1].toInt(), cfg[2].toInt());
            s->setSingleStep(cfg[3].toInt());
            s->setPrefix(unesc(p[2].trimmed()));
            s->setSuffix(unesc(p[3].trimmed()));
            s->setSpecialValueText(unesc(p[4].trimmed()));
            s->setValue(p[5].trimmed().toInt());
            spin = s;
        }
        else
        {
            QDoubleSpinBox* s = new QDoubleSpinBox(&window);
            s->setDecimals(cfg[4].toInt());
            s->setRange(cfg[1].toDouble(), cfg[2].toDouble());
            s->setSingleStep(cfg[3].toDouble());
            s->setPrefix(unesc(p[2].trimmed()));
            s->setSuffix(unesc(p[3].trimmed()));
            s->setSpecialValueText(unesc(p[4].trimmed()));
            s->setValue(p[5].trimmed().toDouble());
            spin = s;
        }
        layout->addWidget(spin);
        spin->setFocus();
        QApplication::processEvents();
        out << "== " << p[0].trimmed() << " | " << state(spin) << "\n";
        for (const QString& op : p[6].trimmed().split(' ', Qt::SkipEmptyParts))
        {
            if (op == "sel")
                key(spin, Qt::Key_A, Qt::ControlModifier);
            else if (op.startsWith("t:"))
            {
                for (QChar c : unesc(op.mid(2)))
                {
                    QKeyEvent press(QEvent::KeyPress, 0, Qt::NoModifier, QString(c));
                    QApplication::sendEvent(spin, &press);
                    QKeyEvent release(QEvent::KeyRelease, 0, Qt::NoModifier, QString(c));
                    QApplication::sendEvent(spin, &release);
                }
            }
            else if (op == "bs")
                key(spin, Qt::Key_Backspace);
            else if (op == "del")
                key(spin, Qt::Key_Delete);
            else if (op == "left")
                key(spin, Qt::Key_Left);
            else if (op == "right")
                key(spin, Qt::Key_Right);
            else if (op == "home")
                key(spin, Qt::Key_Home);
            else if (op == "end")
                key(spin, Qt::Key_End);
            else if (op == "up")
                key(spin, Qt::Key_Up);
            else if (op == "down")
                key(spin, Qt::Key_Down);
            else if (op == "pgup")
                key(spin, Qt::Key_PageUp);
            else if (op == "pgdn")
                key(spin, Qt::Key_PageDown);
            else if (op == "cup")
                key(spin, Qt::Key_Up, Qt::ControlModifier);
            else if (op == "cdown")
                key(spin, Qt::Key_Down, Qt::ControlModifier);
            else if (op.startsWith("w:") || op.startsWith("cw:"))
            {
                const bool ctrl = op.startsWith("c");
                const int angle = op.mid(ctrl ? 3 : 2).toInt();
                const QPointF at(spin->width() / 2, spin->height() / 2);
                QWheelEvent wheel(at, spin->mapToGlobal(at), QPoint(), QPoint(0, angle), Qt::NoButton,
                                  ctrl ? Qt::ControlModifier : Qt::NoModifier, Qt::NoScrollPhase, false);
                QApplication::sendEvent(spin, &wheel);
            }
            else if (op == "enter")
                key(spin, Qt::Key_Return);
            else if (op == "out")
                other->setFocus();
            else if (op == "in")
                spin->setFocus();
            else
                qFatal("unknown op %s", qPrintable(op));
            QApplication::processEvents();
            out << op << " | " << state(spin) << "\n";
        }
        delete spin;
    }
    return 0;
}
