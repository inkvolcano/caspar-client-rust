// The release-notes Markdown oracle (item 328).
//
// The C++ client shows release notes with QTextEdit::setMarkdown
// (UpdateDialog::showChosen, ServerDownloadDialog::showBuild), which parses
// with Qt's md4c importer in the GitHub dialect into a QTextDocument. This
// program does the same for each file named on the command line and prints
// the document Qt built, block by block and fragment by fragment, so the
// Rust renderer is held to it (crates/caspar-common/tests/markdown.rs). With
// PICTURES set to a folder, it also paints each document into
// <folder>/<name>.png, as a read-only QTextEdit 540 px wide shows it; with
// FONTS set to the client's font folder, in Open Sans at 12 px, as
// tests/visual/release-notes draws the Rust side.
//
//   QT_QPA_PLATFORM=offscreen markdown_oracle a.md b.md > golden
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QTextStream>
#include <QtGui/QAbstractTextDocumentLayout>
#include <QtGui/QFontDatabase>
#include <QtGui/QImage>
#include <QtGui/QPainter>
#include <QtGui/QTextBlock>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtGui/QTextList>
#include <QtGui/QTextTable>
#include <QtWidgets/QApplication>
#include <QtWidgets/QTextEdit>

static QString quoted(const QString& text)
{
    QString out;
    for (QChar c : text) {
        if (c == '\\') out += "\\\\";
        else if (c == '"') out += "\\\"";
        else if (c == '\n') out += "\\n";
        else if (c == QChar(0x2028)) out += "\\u2028";
        else if (c == QChar(0x2029)) out += "\\u2029";
        else if (c == QChar(0xfffc)) out += "\\ufffc";
        else if (c == '\t') out += "\\t";
        else out += c;
    }
    return "\"" + out + "\"";
}

static QString listStyle(int style)
{
    switch (style) {
    case QTextListFormat::ListDisc: return "disc";
    case QTextListFormat::ListCircle: return "circle";
    case QTextListFormat::ListSquare: return "square";
    case QTextListFormat::ListDecimal: return "decimal";
    default: return QString::number(style);
    }
}

static void dump(QTextStream& out, const QString& name, QTextDocument& doc)
{
    out << "== " << name << "\n";
    int n = 0;
    for (QTextBlock block = doc.begin(); block.isValid(); block = block.next(), ++n) {
        const QTextBlockFormat bf = block.blockFormat();
        QStringList parts;
        if (bf.headingLevel() > 0) parts << QString("h%1").arg(bf.headingLevel());
        if (bf.hasProperty(QTextFormat::BlockCodeFence) || bf.nonBreakableLines())
            parts << "code";
        if (bf.hasProperty(QTextFormat::BlockTrailingHorizontalRulerWidth)) parts << "hr";
        if (bf.hasProperty(QTextFormat::BlockQuoteLevel))
            parts << QString("quote=%1").arg(bf.intProperty(QTextFormat::BlockQuoteLevel));
        if (bf.indent() > 0) parts << QString("indent=%1").arg(bf.indent());
        if (bf.leftMargin() != 0) parts << QString("left=%1").arg(bf.leftMargin());
        if (bf.rightMargin() != 0) parts << QString("right=%1").arg(bf.rightMargin());
        if (bf.textIndent() != 0) parts << QString("textindent=%1").arg(bf.textIndent());
        if (QTextList* list = block.textList()) {
            const QTextListFormat lf = list->format();
            parts << QString("list=%1:%2:%3").arg(listStyle(lf.style())).arg(lf.indent())
                         .arg(quoted(list->itemText(block)));
        }
        if (bf.marker() == QTextBlockFormat::MarkerType::Checked) parts << "checked";
        if (bf.marker() == QTextBlockFormat::MarkerType::Unchecked) parts << "unchecked";
        QTextCursor cursor(block);
        if (QTextTable* table = cursor.currentTable()) {
            const QTextTableCell cell = table->cellAt(cursor);
            parts << QString("cell=%1,%2").arg(cell.row()).arg(cell.column());
            if (block.blockFormat().alignment() & Qt::AlignHCenter) parts << "center";
            else if (block.blockFormat().alignment() & Qt::AlignRight) parts << "right";
        }
        parts << QString("margins=%1,%2").arg(bf.topMargin()).arg(bf.bottomMargin());
        out << "B " << parts.join(' ') << "\n";
        for (auto it = block.begin(); !it.atEnd(); ++it) {
            const QTextFragment frag = it.fragment();
            if (!frag.isValid()) continue;
            const QTextCharFormat cf = frag.charFormat();
            QStringList marks;
            if (cf.fontWeight() >= QFont::Bold) marks << "b";
            if (cf.fontItalic()) marks << "i";
            if (cf.fontFixedPitch()) marks << "c";
            if (cf.fontStrikeOut()) marks << "s";
            if (cf.fontUnderline()) marks << "u";
            if (cf.hasProperty(QTextFormat::FontSizeAdjustment))
                marks << QString("size=%1").arg(cf.intProperty(QTextFormat::FontSizeAdjustment));
            if (cf.isAnchor()) marks << "href=" + quoted(cf.anchorHref());
            if (cf.hasProperty(QTextFormat::FontFamilies))
                marks << "font=" + quoted(cf.fontFamilies().toStringList().join(','));
            if (cf.hasProperty(QTextFormat::ForegroundBrush))
                marks << "colour=" + cf.foreground().color().name();
            out << "  " << quoted(frag.text());
            if (!marks.isEmpty()) out << " " << marks.join(' ');
            out << "\n";
        }
    }
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);

    // The dialogs' own widget: a read-only QTextEdit.
    QTextEdit edit;
    edit.setReadOnly(true);
    out << "# QTextEdit read-only interaction flags: "
        << int(edit.textInteractionFlags()) << " (links "
        << ((edit.textInteractionFlags() & Qt::LinksAccessibleByMouse) ? "open" : "do not open")
        << " on click)\n";

    const QString pictures = qEnvironmentVariable("PICTURES");
    const QString fonts = qEnvironmentVariable("FONTS");
    if (!fonts.isEmpty()) {
        QDir dir(fonts);
        for (const QString& f : dir.entryList({ "OpenSans-*.ttf" }))
            QFontDatabase::addApplicationFont(dir.filePath(f));
        QFont font("Open Sans");
        font.setPixelSize(12);
        edit.document()->setDefaultFont(font);
    }
    for (int i = 1; i < argc; ++i) {
        QFile file(QString::fromLocal8Bit(argv[i]));
        if (!file.open(QFile::ReadOnly)) return 1;
        const QString text = QString::fromUtf8(file.readAll());
        const QString name = QFileInfo(file).fileName();

        edit.setMarkdown(text);
        if (!fonts.isEmpty())
            edit.document()->setDefaultFont(edit.document()->defaultFont());
        dump(out, name, *edit.document());

        if (!pictures.isEmpty()) {
            edit.resize(540, 400);
            edit.document()->setTextWidth(540 - 2 * edit.document()->documentMargin());
            const QSizeF size = edit.document()->size();
            QImage image(QSize(540, int(size.height()) + 1), QImage::Format_RGB32);
            image.fill(edit.palette().base().color());
            QPainter painter(&image);
            QAbstractTextDocumentLayout::PaintContext ctx;
            ctx.palette = edit.palette();
            edit.document()->documentLayout()->draw(&painter, ctx);
            painter.end();
            image.save(pictures + "/" + QFileInfo(file).completeBaseName() + ".png");
            if (qEnvironmentVariableIsSet("LAYOUT")) {
                for (QTextBlock b = edit.document()->begin(); b.isValid(); b = b.next()) {
                    const QRectF r = edit.document()->documentLayout()->blockBoundingRect(b);
                    QTextStream(stderr) << "L " << r.x() << " " << r.y() << " " << r.width() << " "
                                        << r.height() << " " << b.layout()->lineCount() << " "
                                        << b.text().left(30) << "\n";
                }
            }
        }
    }
    return 0;
}
