// How Qt lays out right-to-left, mixed-direction and emoji text, and how a
// QLineEdit moves and deletes through it, for crates/caspar-ui/tests/bidi_text.rs.
//
//   bidi_text_oracle <assets/fonts> <cases.txt>
//
// Run with FONTCONFIG_FILE=oracle/bidi_text/fonts.conf (build.sh does), so the
// fallback faces are the test fonts the Rust test loads. Every position is in
// Unicode code points (Rust chars), not UTF-16 units.
//
// Per case:
//   case <name>
//   auto rtl=<0|1> width=<w> x=<x0> <x1> ...   QTextLayout, Qt::LayoutDirectionAuto
//                                              (QLabel, QLineEdit, drawText): cursorToX
//                                              at each grapheme boundary, `-` elsewhere
//   ltr width=<w> x=...                       Qt::LeftToRight (item views)
//   right_from_start=<p> ... (and left_, _end) QLineEdit: the cursor after each press of
//                                              Right or Left from the start or the end
//   delete=<p:a-b> ...  backspace=<p:a-b> ... QLineEdit: Delete / Backspace at each
//                                              grapheme boundary p removes [a, b)
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtGui/QFontDatabase>
#include <QtGui/QTextLayout>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QLineEdit>

#include <cstdio>

static QString unescape(const QString& s)
{
    QString out;
    for (int i = 0; i < s.size(); ++i) {
        if (s[i] == '\\' && i + 1 < s.size() && (s[i + 1] == 'u' || s[i + 1] == 'U')) {
            int n = s[i + 1] == 'u' ? 4 : 8;
            char32_t c = s.mid(i + 2, n).toUInt(nullptr, 16);
            out += QString::fromUcs4(&c, 1);
            i += 1 + n;
        } else if (s[i] == '\\' && i + 1 < s.size() && s[i + 1] == 'n') {
            out += '\n';
            ++i;
        } else {
            out += s[i];
        }
    }
    return out;
}

// UTF-16 index -> code point index.
static int cp(const QString& t, int utf16)
{
    int n = 0;
    for (int i = 0; i < utf16 && i < t.size(); ++i)
        if (!t[i].isLowSurrogate())
            ++n;
    return n;
}

static QString xs(const QString& t, Qt::LayoutDirection dir, QFont font, bool* rtl, qreal* width)
{
    QTextLayout layout(t, font);
    QTextOption option;
    option.setTextDirection(dir);
    layout.setTextOption(option);
    layout.beginLayout();
    QTextLine line = layout.createLine();
    line.setLineWidth(10000);
    layout.endLayout();
    // Qt::LayoutDirectionAuto takes the direction of the first strong letter.
    *rtl = dir == Qt::RightToLeft || (dir == Qt::LayoutDirectionAuto && t.isRightToLeft());
    *width = line.naturalTextWidth();
    QString out;
    for (int i = 0; i <= t.size(); ++i) {
        if (i < t.size() && t[i].isLowSurrogate())
            continue;
        if (!layout.isValidCursorPosition(i)) {
            out += " -";
            continue;
        }
        int pos = i;
        out += QString::asprintf(" %.2f", line.cursorToX(&pos));
    }
    return out;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QDir fonts(QString::fromLocal8Bit(argv[1]));
    for (const QString& f : fonts.entryList({"OpenSans-*.ttf"}))
        QFontDatabase::addApplicationFont(fonts.filePath(f));
    QFont font("Open Sans");
    font.setPixelSize(12);
    app.setFont(font);

    QFile file(QString::fromLocal8Bit(argv[2]));
    file.open(QIODevice::ReadOnly | QIODevice::Text);
    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        if (line.startsWith('#'))
            continue;
        const QString name = line.section('|', 0, 0);
        const QString text = unescape(line.section('|', 1));
        std::printf("case %s\n", qPrintable(name));
        bool rtl;
        qreal width;
        // The first paragraph only: a QLineEdit has one line, and the Rust test
        // checks each paragraph's first row.
        const QString para = text.section('\n', 0, 0);
        QString x = xs(para, Qt::LayoutDirectionAuto, font, &rtl, &width);
        std::printf("auto rtl=%d width=%.2f x=%s\n", rtl, width, qPrintable(x.trimmed()));
        x = xs(para, Qt::LeftToRight, font, &rtl, &width);
        std::printf("ltr width=%.2f x=%s\n", width, qPrintable(x.trimmed()));

        QLineEdit edit;
        edit.show();
        auto walk = [&](int start, Qt::Key key) {
            edit.setText(para);
            edit.setCursorPosition(start);
            QString out;
            for (int i = 0; i < para.size() + 1; ++i) {
                int before = edit.cursorPosition();
                QTest::keyClick(&edit, key);
                if (edit.cursorPosition() == before)
                    break;
                out += QString::asprintf(" %d", cp(para, edit.cursorPosition()));
            }
            return out.trimmed();
        };
        // A right-to-left field swaps the arrows, so walk both ways from both ends.
        std::printf("right_from_start=%s\n", qPrintable(walk(0, Qt::Key_Right)));
        std::printf("left_from_start=%s\n", qPrintable(walk(0, Qt::Key_Left)));
        std::printf("right_from_end=%s\n", qPrintable(walk(para.size(), Qt::Key_Right)));
        std::printf("left_from_end=%s\n", qPrintable(walk(para.size(), Qt::Key_Left)));

        QTextLayout graphemes(para, font);
        for (Qt::Key key : {Qt::Key_Delete, Qt::Key_Backspace}) {
            QString out;
            for (int i = 0; i <= para.size(); ++i) {
                if (!graphemes.isValidCursorPosition(i))
                    continue;
                edit.setText(para);
                edit.setCursorPosition(i);
                QTest::keyClick(&edit, key);
                const QString after = edit.text();
                // The removed range: the common prefix and suffix are kept.
                int a = 0;
                while (a < after.size() && after[a] == para[a])
                    ++a;
                int removed = para.size() - after.size();
                out += QString::asprintf(" %d:%d-%d", cp(para, i), cp(para, a),
                                         cp(para, a + removed));
            }
            std::printf("%s=%s\n", key == Qt::Key_Delete ? "delete" : "backspace",
                        qPrintable(out.trimmed()));
        }
    }
    return 0;
}
