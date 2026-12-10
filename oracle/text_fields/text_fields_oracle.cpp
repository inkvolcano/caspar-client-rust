// How Qt's own text fields edit, asked of real QLineEdit / QPlainTextEdit /
// QTextEdit widgets (item 396). The Rust client's shared text field
// (caspar_common::text_field, on qtcompat::line_control/text_control) is
// tested against what this prints: crates/qtcompat/tests/text_fields.rs.
//
// Input (stdin), one case after another:
//
//   case <name> <line|plain|text> [readonly] [maxlen=N] [password]
//        [tabfocus] [selectable=0] [validator=<regex>] [text=<initial, \n \t>]
//   type <text>            QTest::keyClicks
//   key <sequence>         QTest::keySequence(QKeySequence(<sequence>))
//   click <pos>            mouse click that lands the cursor at <pos>
//   shiftclick <pos>       the same with Shift held
//   dclick <pos>           double click on the character at <pos>
//   tclick <pos>           double click then click on the character at <pos>
//   clip <text>            put <text> on the clipboard
//   menu                   print the standard context menu
//   do <Action>            trigger the context menu action named <Action>
//   tab / backtab          Tab or Shift+Tab, prints where the focus went
//   end
//
// Output: one line per step with the field's text, cursor, selection and
// undo/redo availability. Runs on the offscreen platform (Qt's Windows key
// scheme) or xcb (X11 scheme): set QT_QPA_PLATFORM.

#include <QtCore/QRegularExpression>
#include <QtCore/QTextStream>
#include <QtGui/QClipboard>
#include <QtGui/QRegularExpressionValidator>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMenu>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QTextEdit>
#include <QtWidgets/QVBoxLayout>
#include <QtWidgets/QWidget>

#include <memory>

static QString unescape(QString s)
{
    QString out;
    for (int i = 0; i < s.size(); i++)
    {
        if (s[i] == '\\' && i + 1 < s.size())
        {
            const QChar c = s[++i];
            out += c == 'n' ? QChar('\n') : c == 't' ? QChar('\t') : c == 's' ? QChar(' ') : c;
        }
        else
            out += s[i];
    }
    return out;
}

static QString escape(const QString& s)
{
    QString out;
    for (QChar c : s)
    {
        if (c == '\n' || c == QChar::ParagraphSeparator) out += "\\n";
        else if (c == '\t') out += "\\t";
        else if (c == '\\') out += "\\\\";
        else if (c == '"') out += "\\\"";
        else out += c;
    }
    return out;
}

struct Field
{
    QString kind;
    QLineEdit* line = nullptr;
    QPlainTextEdit* plain = nullptr;
    QTextEdit* text = nullptr;

    QWidget* widget() const
    {
        if (line) return line;
        if (plain) return plain;
        return text;
    }
    QWidget* viewport() const
    {
        if (line) return line;
        if (plain) return plain->viewport();
        return text->viewport();
    }
    QTextCursor cursor() const { return plain ? plain->textCursor() : text->textCursor(); }

    QString state() const
    {
        QString t;
        int pos, anchor;
        bool undo, redo;
        if (line)
        {
            t = line->text();
            pos = line->cursorPosition();
            anchor = pos;
            if (line->hasSelectedText())
            {
                const int start = line->selectionStart();
                const int end = line->selectionEnd();
                anchor = pos == start ? end : start;
            }
            undo = line->isUndoAvailable();
            redo = line->isRedoAvailable();
        }
        else
        {
            QTextDocument* doc = plain ? plain->document() : text->document();
            t = doc->toPlainText();
            const QTextCursor c = cursor();
            pos = c.position();
            anchor = c.anchor();
            undo = doc->isUndoAvailable();
            redo = doc->isRedoAvailable();
        }
        return QString("text=\"%1\" cursor=%2 anchor=%3 undo=%4 redo=%5")
            .arg(escape(t)).arg(pos).arg(anchor).arg(undo ? 1 : 0).arg(redo ? 1 : 0);
    }

    // A point in the viewport that a click lands the cursor at `pos`
    // (`middle`: the middle of the character at `pos`).
    QPoint pointFor(int pos, bool middle) const
    {
        if (line)
        {
            const int y = line->height() / 2;
            int first = -1;
            for (int x = 0; x < line->width(); x++)
            {
                const int at = line->cursorPositionAt(QPoint(x, y));
                if (!middle && at == pos) return QPoint(x + 1, y);
                if (middle && at == pos && first < 0) first = x;
                if (middle && at == pos + 1) return QPoint(x - 1, y);
            }
            return QPoint(line->width() - 3, y);
        }
        QTextCursor c(plain ? plain->document() : text->document());
        c.setPosition(pos);
        const QRect r = plain ? plain->cursorRect(c) : text->cursorRect(c);
        if (!middle) return QPoint(r.x() + 1, r.center().y());
        c.setPosition(pos + 1 <= (plain ? plain->document() : text->document())->characterCount() - 1 ? pos + 1 : pos);
        const QRect r2 = plain ? plain->cursorRect(c) : text->cursorRect(c);
        if (r2.y() != r.y()) return QPoint(r.x() + 2, r.center().y());
        return QPoint((r.x() + r2.x()) / 2, r.center().y());
    }

    QMenu* menu(QPoint at) const
    {
        if (line) return line->createStandardContextMenu();
        if (plain) return plain->createStandardContextMenu(at);
        return text->createStandardContextMenu(at);
    }
};

static QString strip(QString s)
{
    s = s.section('\t', 0, 0);
    s.remove('&');
    return s;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QTextStream in(stdin);
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    in.setEncoding(QStringConverter::Utf8);

    std::unique_ptr<QWidget> window;
    Field field;
    QPushButton* before = nullptr;
    QPushButton* after = nullptr;

    while (!in.atEnd())
    {
        const QString raw = in.readLine();
        const QString line = raw.trimmed();
        if (line.isEmpty() || line.startsWith('#')) continue;
        const QString verb = line.section(' ', 0, 0);
        const QString arg = raw.mid(raw.indexOf(verb) + verb.size() + 1);

        if (verb == "case")
        {
            const QStringList words = line.split(' ');
            window = std::make_unique<QWidget>();
            window->resize(600, 200);
            auto* layout = new QVBoxLayout(window.get());
            before = new QPushButton("before");
            layout->addWidget(before);
            field = Field();
            field.kind = words.value(2);
            if (field.kind == "line") field.line = new QLineEdit;
            else if (field.kind == "plain") field.plain = new QPlainTextEdit;
            else field.text = new QTextEdit;
            if (field.text) field.text->setAcceptRichText(false);
            layout->addWidget(field.widget());
            after = new QPushButton("after");
            layout->addWidget(after);
            QString initial;
            bool readOnly = false;
            for (int i = 3; i < words.size(); i++)
            {
                const QString w = words[i];
                if (w == "readonly") readOnly = true;
                else if (w.startsWith("maxlen=")) field.line->setMaxLength(w.mid(7).toInt());
                else if (w == "password") field.line->setEchoMode(QLineEdit::Password);
                else if (w == "tabfocus") (field.plain ? (void)field.plain->setTabChangesFocus(true) : (void)field.text->setTabChangesFocus(true));
                else if (w == "selectable=0")
                {
                    if (field.plain) field.plain->setTextInteractionFlags(Qt::NoTextInteraction);
                    else if (field.text) field.text->setTextInteractionFlags(Qt::NoTextInteraction);
                }
                else if (w.startsWith("validator="))
                    field.line->setValidator(new QRegularExpressionValidator(QRegularExpression(unescape(w.mid(10))), field.line));
                else if (w.startsWith("text="))
                    initial = unescape(raw.mid(raw.indexOf("text=") + 5));
                if (w.startsWith("text=")) break;
            }
            if (field.line) field.line->setText(initial);
            else if (field.plain) field.plain->setPlainText(initial);
            else field.text->setPlainText(initial);
            if (readOnly)
            {
                if (field.line) field.line->setReadOnly(true);
                else if (field.plain) field.plain->setReadOnly(true);
                else field.text->setReadOnly(true);
            }
            window->show();
            window->activateWindow();
            QApplication::setActiveWindow(window.get());
            QTest::qWaitForWindowExposed(window.get());
            field.widget()->setFocus(Qt::OtherFocusReason);
            QApplication::processEvents();
            out << "case " << words.value(1) << " " << field.kind << "\n";
            out << "  start => " << field.state() << "\n";
            continue;
        }
        if (verb == "end")
        {
            window.reset();
            out << "\n";
            continue;
        }

        QWidget* w = field.widget();
        QString extra;
        if (verb == "type")
            QTest::keyClicks(w, unescape(arg));
        else if (verb == "key")
            QTest::keySequence(w, QKeySequence(arg));
        else if (verb == "click" || verb == "shiftclick")
            QTest::mouseClick(field.viewport(), Qt::LeftButton,
                              verb == "shiftclick" ? Qt::ShiftModifier : Qt::NoModifier,
                              field.pointFor(arg.toInt(), false));
        else if (verb == "dclick" || verb == "tclick")
        {
            const QPoint p = field.pointFor(arg.toInt(), true);
            QTest::mouseDClick(field.viewport(), Qt::LeftButton, Qt::NoModifier, p);
            if (verb == "tclick") QTest::mouseClick(field.viewport(), Qt::LeftButton, Qt::NoModifier, p);
        }
        else if (verb == "clip")
            QGuiApplication::clipboard()->setText(unescape(arg));
        else if (verb == "menu" || verb == "do")
        {
            std::unique_ptr<QMenu> menu(field.menu(field.pointFor(0, false)));
            if (verb == "menu")
            {
                QStringList items;
                for (QAction* a : menu->actions())
                {
                    if (a->isSeparator()) { items << "|"; continue; }
                    if (!a->isVisible()) continue;
                    items << QString("%1%2").arg(a->text().replace('\t', " / ")).arg(a->isEnabled() ? "" : " (off)");
                }
                extra = " menu=[" + items.join(", ") + "]";
            }
            else
            {
                bool found = false;
                for (QAction* a : menu->actions())
                    if (!a->isSeparator() && strip(a->text()) == arg.trimmed())
                    {
                        found = true;
                        if (a->isEnabled()) a->trigger();
                        else extra = " (action off)";
                    }
                if (!found) extra = " (no such action)";
            }
        }
        else if (verb == "tab" || verb == "backtab")
        {
            QTest::keyClick(w, Qt::Key_Tab, verb == "tab" ? Qt::NoModifier : Qt::ShiftModifier);
            QWidget* f = QApplication::focusWidget();
            extra = QString(" focus=%1").arg(f == w ? "field" : f == after ? "after" : f == before ? "before" : "other");
        }
        else
        {
            out << "  ?? " << line << "\n";
            continue;
        }
        QApplication::processEvents();
        out << "  " << line << " => " << field.state() << extra << "\n";
        if (verb == "tab" || verb == "backtab") w->setFocus(Qt::OtherFocusReason);
    }
    return 0;
}
