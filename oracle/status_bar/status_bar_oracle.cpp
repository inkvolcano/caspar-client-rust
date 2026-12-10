// What a StatusBarWidget line shows: the label is Qt::RichText, so the
// message is read as HTML. Each case in cases.txt is put into the label's
// text exactly as StatusBarWidget::showLatestMessage builds it, and the
// document's plain text is written out.
//
// Escapes in cases.txt and the golden: \n \t \r \\ and \u{hex}.
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QGuiApplication>
#include <QtGui/QTextDocument>
#include <cstdio>

static QString unescape(const QString& in)
{
    QString out;
    for (int i = 0; i < in.size(); i++)
    {
        QChar c = in[i];
        if (c != '\\' || i + 1 >= in.size()) { out += c; continue; }
        QChar n = in[++i];
        if (n == 'n') out += '\n';
        else if (n == 't') out += '\t';
        else if (n == 'r') out += '\r';
        else if (n == '\\') out += '\\';
        else if (n == 'u')
        {
            int close = in.indexOf('}', i);
            uint cp = in.mid(i + 2, close - i - 2).toUInt(nullptr, 16);
            out += QString::fromUcs4(reinterpret_cast<const char32_t*>(&cp), 1);
            i = close;
        }
    }
    return out;
}

static QString escape(const QString& in)
{
    QString out;
    for (char32_t cp : in.toUcs4())
    {
        if (cp == '\n') out += "\\n";
        else if (cp == '\t') out += "\\t";
        else if (cp == '\r') out += "\\r";
        else if (cp == '\\') out += "\\\\";
        else if (cp < 0x20 || cp > 0x7e) out += QString("\\u{%1}").arg(uint(cp), 0, 16);
        else out += QChar(cp);
    }
    return out;
}

int main(int argc, char** argv)
{
    QGuiApplication app(argc, argv);
    QFile file(argv[1]);
    file.open(QIODevice::ReadOnly);
    QTextStream in(&file);
    QTextStream out(stdout);
    while (!in.atEnd())
    {
        QString line = in.readLine();
        QString message = unescape(line);
        // StatusBarWidget::showLatestMessage and rebuildHistory.
        QString html = QString("<span style='color: rgba(100,100,100,180);'>%1</span>  %2")
            .arg("12:00:00", message);
        QTextDocument doc;
        doc.setHtml(html);
        out << line << '\t' << escape(doc.toPlainText()) << '\n';
    }
    return 0;
}
