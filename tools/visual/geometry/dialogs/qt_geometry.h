// Widget geometry of a Qt dialog, for the C++ vs Rust geometry differential
// (tools/visual/geometry/dialogs, item 408). Header-only, so the C++ visual
// harnesses (tests/visual/dialogs, tests/visual/settings) include it and
// call geometryDump() where they grab a picture.
//
// When GEOMETRY_OUT names a folder, geometryDump(dialog, scene) writes
// <folder>/<scene>.jsonl: a first line with the dialog's size, then one line
// per visible widget (and per tab, list row and header section) with its
// kind, class, objectName, text, the label naming it, and its rect in the
// dialog's client area in device-independent pixels. Labels, check boxes
// and radio buttons also carry the box their text is drawn in (tx..th),
// since a QLabel in a layout is often wider than its text. The Rust side
// (caspar_common::geometry_dump) writes the same lines from egui.
#pragma once

#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QRegularExpression>
#include <QtCore/QTextStream>
#include <QtGui/QTextDocumentFragment>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QAbstractItemView>
#include <QtWidgets/QAbstractSlider>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QFormLayout>
#include <QtWidgets/QGridLayout>
#include <QtWidgets/QGroupBox>
#include <QtWidgets/QBoxLayout>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QProgressBar>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QRadioButton>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QStyle>
#include <QtWidgets/QStyleOptionButton>
#include <QtWidgets/QTabBar>
#include <QtWidgets/QTextEdit>
#include <QtWidgets/QToolButton>
#include <QtWidgets/QTreeWidget>

namespace geometry_dump
{
    inline QString clean(QString text)
    {
        if (Qt::mightBeRichText(text))
            text = QTextDocumentFragment::fromHtml(text).toPlainText();
        text.replace("&&", "\x01").remove('&').replace("\x01", "&");
        return text.simplified();
    }

    inline QString json(const QString& text)
    {
        QString out = "\"";
        for (QChar c : text)
        {
            if (c == '"') out += "\\\"";
            else if (c == '\\') out += "\\\\";
            else if (c.unicode() < 0x20) out += QString("\\u%1").arg(c.unicode(), 4, 16, QChar('0'));
            else out += c;
        }
        return out + "\"";
    }

    inline QString labelFor(QWidget* widget)
    {
        for (QWidget* p = widget->parentWidget(); p != nullptr; p = p->parentWidget())
        {
            if (QFormLayout* form = qobject_cast<QFormLayout*>(p->layout()))
                if (QLabel* l = qobject_cast<QLabel*>(form->labelForField(widget)))
                    return clean(l->text());
            if (p->isWindow())
                break;
        }
        for (QLabel* l : widget->window()->findChildren<QLabel*>())
            if (l->buddy() == widget)
                return clean(l->text());
        // A label in the grid cell left of the field.
        if (QWidget* p = widget->parentWidget())
        {
            if (QGridLayout* grid = qobject_cast<QGridLayout*>(p->layout()))
            {
                const int index = grid->indexOf(widget);
                if (index >= 0)
                {
                    int row, col, rs, cs;
                    grid->getItemPosition(index, &row, &col, &rs, &cs);
                    for (int c = col - 1; c >= 0; c--)
                    {
                        QLayoutItem* item = grid->itemAtPosition(row, c);
                        if (item == nullptr || item->widget() == nullptr)
                            continue;
                        if (QLabel* l = qobject_cast<QLabel*>(item->widget()))
                            return clean(l->text());
                        break;
                    }
                }
            }
            else if (QHBoxLayout* row = qobject_cast<QHBoxLayout*>(p->layout()))
            {
                const int index = row->indexOf(widget);
                for (int i = index - 1; i >= 0; i--)
                {
                    QWidget* left = row->itemAt(i)->widget();
                    if (left == nullptr)
                        continue;
                    if (QLabel* l = qobject_cast<QLabel*>(left))
                        return clean(l->text());
                    break;
                }
            }
        }
        return QString();
    }

    inline QString kindOf(QWidget* w)
    {
        if (qobject_cast<QCheckBox*>(w)) return "check";
        if (qobject_cast<QRadioButton*>(w)) return "radio";
        if (qobject_cast<QAbstractButton*>(w)) return "button";
        if (QLabel* l = qobject_cast<QLabel*>(w)) return l->text().isEmpty() && !l->pixmap().isNull() ? "image" : "label";
        if (qobject_cast<QLineEdit*>(w) || qobject_cast<QAbstractSpinBox*>(w) || qobject_cast<QPlainTextEdit*>(w) || qobject_cast<QTextEdit*>(w)) return "input";
        if (qobject_cast<QComboBox*>(w)) return "combo";
        if (qobject_cast<QTabBar*>(w)) return "tabbar";
        if (qobject_cast<QHeaderView*>(w)) return "headerview";
        if (qobject_cast<QAbstractItemView*>(w)) return "list";
        if (qobject_cast<QScrollBar*>(w)) return "scrollbar";
        if (qobject_cast<QAbstractSlider*>(w)) return "slider";
        if (qobject_cast<QProgressBar*>(w)) return "progress";
        if (qobject_cast<QGroupBox*>(w)) return "group";
        return "other";
    }

    inline QString textOf(QWidget* w)
    {
        if (QAbstractButton* b = qobject_cast<QAbstractButton*>(w)) return clean(b->text().isEmpty() ? b->toolTip() : b->text());
        if (QLabel* l = qobject_cast<QLabel*>(w)) return clean(l->text());
        if (QLineEdit* e = qobject_cast<QLineEdit*>(w)) return clean(e->text().isEmpty() ? e->placeholderText() : e->text());
        if (QAbstractSpinBox* s = qobject_cast<QAbstractSpinBox*>(w)) return clean(s->text());
        if (QComboBox* c = qobject_cast<QComboBox*>(w)) return clean(c->currentText());
        if (QGroupBox* g = qobject_cast<QGroupBox*>(w)) return clean(g->title());
        if (QPlainTextEdit* p = qobject_cast<QPlainTextEdit*>(w)) return clean(p->toPlainText()).left(60);
        if (QTextEdit* t = qobject_cast<QTextEdit*>(w)) return clean(t->toPlainText()).left(60);
        return QString();
    }

    inline QString line(const QString& kind, const QString& cls, const QString& name, const QString& text, const QString& forName, const QRect& r)
    {
        return QString("{\"kind\":\"%1\",\"cls\":%2,\"name\":%3,\"text\":%4,\"for\":%5,\"x\":%6,\"y\":%7,\"w\":%8,\"h\":%9")
            .arg(kind, json(cls), json(name), json(text), json(forName))
            .arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
    }

    // The box a label's (or check box's) text is drawn in, in dialog coordinates.
    inline QRect textBox(QWidget* dialog, QWidget* w)
    {
        if (QLabel* l = qobject_cast<QLabel*>(w))
        {
            if (l->text().isEmpty())
                return QRect();
            QRect cr = l->contentsRect().adjusted(l->margin(), l->margin(), -l->margin(), -l->margin());
            int flags = int(l->alignment()) | (l->wordWrap() ? Qt::TextWordWrap : 0);
            const QString plain = Qt::mightBeRichText(l->text()) ? QTextDocumentFragment::fromHtml(l->text()).toPlainText() : QString(l->text()).remove('&');
            QRect box = l->fontMetrics().boundingRect(cr, flags, plain);
            return QRect(l->mapTo(dialog, box.topLeft()), box.size());
        }
        if (QAbstractButton* b = qobject_cast<QAbstractButton*>(w); b && (qobject_cast<QCheckBox*>(w) || qobject_cast<QRadioButton*>(w)))
        {
            QStyleOptionButton opt;
            opt.initFrom(b);
            opt.text = b->text();
            const bool check = qobject_cast<QCheckBox*>(w) != nullptr;
            QRect click = b->style()->subElementRect(check ? QStyle::SE_CheckBoxClickRect : QStyle::SE_RadioButtonClickRect, &opt, b);
            return QRect(b->mapTo(dialog, click.topLeft()), click.size());
        }
        return QRect();
    }

    inline bool shown(QWidget* dialog, QWidget* w)
    {
        if (!w->isVisibleTo(dialog) || w->width() <= 0 || w->height() <= 0)
            return false;
        // Clipped away entirely by a scroll area or a parent.
        QRect r(w->mapTo(dialog, QPoint(0, 0)), w->size());
        for (QWidget* p = w->parentWidget(); p != nullptr && p != dialog; p = p->parentWidget())
            r &= QRect(p->mapTo(dialog, QPoint(0, 0)), p->size());
        return !r.isEmpty();
    }
}

inline void geometryDump(QWidget* dialog, const QString& scene)
{
    using namespace geometry_dump;
    const QString folder = qEnvironmentVariable("GEOMETRY_OUT");
    if (folder.isEmpty())
        return;
    QDir().mkpath(folder);
    QFile file(QDir(folder).filePath(QString(scene).replace(QRegularExpression("[^A-Za-z0-9-]"), "_") + ".jsonl"));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return;
    QTextStream out(&file);
    out << QString("{\"dialog\":%1,\"w\":%2,\"h\":%3}\n").arg(json(dialog->windowTitle())).arg(dialog->width()).arg(dialog->height());
    for (QWidget* w : dialog->findChildren<QWidget*>())
    {
        if (!shown(dialog, w))
            continue;
        // A spin box's or combo box's own line edit is part of it.
        if (qobject_cast<QLineEdit*>(w) && (qobject_cast<QAbstractSpinBox*>(w->parentWidget()) || qobject_cast<QComboBox*>(w->parentWidget())))
            continue;
        const QString kind = kindOf(w);
        const QRect r(w->mapTo(dialog, QPoint(0, 0)), w->size());
        QString forName = (kind == "input" || kind == "combo" || kind == "slider") ? labelFor(w) : QString();
        QString text = textOf(w);
        QString l = line(kind, w->metaObject()->className(), w->objectName(), text, forName, r);
        if (QAbstractButton* b = qobject_cast<QAbstractButton*>(w); b && !b->icon().isNull() && !b->text().isEmpty())
            l += ",\"icon\":1"; // a picture beside the text (Qt's standard button icons on Linux)
        const QRect t = textBox(dialog, w);
        if (!t.isNull())
            l += QString(",\"tx\":%1,\"ty\":%2,\"tw\":%3,\"th\":%4").arg(t.x()).arg(t.y()).arg(t.width()).arg(t.height());
        out << l << "}\n";
        if (QTabBar* bar = qobject_cast<QTabBar*>(w))
        {
            for (int i = 0; i < bar->count(); i++)
            {
                const QRect tr = bar->tabRect(i);
                out << line("tab", "QTabBar::tab", QString(), clean(bar->tabText(i)), QString(), QRect(bar->mapTo(dialog, tr.topLeft()), tr.size())) << "}\n";
            }
        }
        if (QHeaderView* header = qobject_cast<QHeaderView*>(w))
        {
            QAbstractItemModel* model = header->model();
            for (int i = 0; model != nullptr && i < header->count(); i++)
            {
                if (header->isSectionHidden(i))
                    continue;
                const int pos = header->sectionViewportPosition(i);
                const int size = header->sectionSize(i);
                QRect sr = header->orientation() == Qt::Horizontal ? QRect(pos, 0, size, header->height()) : QRect(0, pos, header->width(), size);
                sr.moveTopLeft(header->viewport()->mapTo(dialog, sr.topLeft()));
                out << line("header", "QHeaderView::section", QString(), clean(model->headerData(i, header->orientation()).toString()), QString(), sr) << "}\n";
            }
        }
        if (QAbstractItemView* view = qobject_cast<QAbstractItemView*>(w); view && !qobject_cast<QHeaderView*>(w) && view->model() != nullptr)
        {
            QAbstractItemModel* model = view->model();
            for (int row = 0; row < model->rowCount() && row < 200; row++)
            {
                const QModelIndex index = model->index(row, 0, view->rootIndex());
                QRect vr = view->visualRect(index);
                if (vr.isEmpty() || !view->viewport()->rect().intersects(vr))
                    continue;
                if (QTreeView* tree = qobject_cast<QTreeView*>(view))
                {
                    // The whole row, as egui lays a row out.
                    vr.setLeft(0);
                    vr.setRight(view->viewport()->width() - 1);
                    Q_UNUSED(tree);
                }
                vr.moveTopLeft(view->viewport()->mapTo(dialog, vr.topLeft()));
                out << line("row", "row", QString(), clean(index.data().toString()), QString(), vr) << "}\n";
            }
        }
    }
}
