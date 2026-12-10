// LD_PRELOAD probe for the C++ client (item 407): GEOMETRY_MS after start
// (8000 by default) it writes every visible widget of the main window to
// GEOMETRY_OUT as JSON: class, objectName, text and rectangle in
// device-independent pixels from the window's inside top-left. Tabs of a
// QTabBar, entries of a QMenuBar and sections of a QHeaderView are listed as
// their own entries, as the Rust window gives each its own widget. The C++
// client is not changed or rebuilt. See README.md.
#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QTimer>
#include <QtGui/QAction>
#include <QtGui/QTextDocument>
#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QApplication>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QGroupBox>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLayout>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMainWindow>
#include <QtWidgets/QMenuBar>
#include <QtWidgets/QTabBar>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QWidget>
#include <cstdlib>

static QString plain(const QString& text)
{
    if (!Qt::mightBeRichText(text)) return text;
    QTextDocument doc;
    doc.setHtml(text);
    return doc.toPlainText();
}

static QString textOf(QWidget* w)
{
    if (auto* l = qobject_cast<QLabel*>(w)) return plain(l->text());
    if (auto* b = qobject_cast<QAbstractButton*>(w)) return b->text();
    if (auto* e = qobject_cast<QLineEdit*>(w)) return e->text().isEmpty() ? e->placeholderText() : e->text();
    if (auto* c = qobject_cast<QComboBox*>(w)) return c->currentText();
    if (auto* s = qobject_cast<QAbstractSpinBox*>(w)) return s->text();
    if (auto* g = qobject_cast<QGroupBox*>(w)) return g->title();
    return QString();
}

static QJsonArray rect(QWidget* top, QWidget* w, QRect r)
{
    QPoint p = w->mapTo(top, r.topLeft());
    return QJsonArray{p.x(), p.y(), r.width(), r.height()};
}

static QJsonObject entry(const QString& cls, const QString& name, const QString& text, QJsonArray r)
{
    return QJsonObject{{"class", cls}, {"name", name}, {"text", text.trimmed()}, {"rect", r}};
}

// Where a QLabel draws its text inside the box the layout gave it (QLabel's
// paintEvent: contentsRect less margin and indent, the text's size from the
// font, placed by the label's alignment). An egui label's rectangle is its
// text, so this is what the Rust side is compared with.
static QRect labelTextRect(QLabel* l)
{
    QRect cr = l->contentsRect().adjusted(l->margin(), l->margin(), -l->margin(), -l->margin());
    QString text = plain(l->text());
    int flags = int(l->alignment()) | (l->wordWrap() ? Qt::TextWordWrap : 0) | Qt::TextShowMnemonic;
    QRect br = l->fontMetrics().boundingRect(cr, flags, text);
    // boundingRect can be wider than the box for elided text: keep it inside.
    return br.intersected(cr);
}

static bool shown(QWidget* w, QWidget* top)
{
    if (!w->isVisible()) return false;
    // Inside the window: a widget scrolled out of its viewport still counts
    // as visible to Qt.
    QRect r(w->mapTo(top, QPoint(0, 0)), w->size());
    return r.intersects(top->rect());
}

static void dump()
{
    QWidget* top = nullptr;
    for (QWidget* w : QApplication::topLevelWidgets())
        if (w->isVisible() && qobject_cast<QMainWindow*>(w)) top = w;
    if (!top) {
        QTimer::singleShot(1000, qApp, &dump);
        return;
    }
    QJsonArray widgets;
    for (QWidget* w : top->findChildren<QWidget*>()) {
        if (!shown(w, top)) continue;
        QString cls = w->metaObject()->className();
        QJsonObject e = entry(cls, w->objectName(), textOf(w), rect(top, w, w->rect()));
        if (auto* l = qobject_cast<QLabel*>(w); l && !l->text().isEmpty())
            e.insert("text_rect", rect(top, w, labelTextRect(l)));
        if (QWidget* parent = w->parentWidget())
            e.insert("parent", QString(parent->metaObject()->className()) + " " + parent->objectName());
        if (QLayout* layout = w->layout()) {
            QMargins m = layout->contentsMargins();
            e.insert("margins", QJsonArray{m.left(), m.top(), m.right(), m.bottom()});
            e.insert("spacing", layout->spacing());
        }
        widgets.append(e);
        if (auto* bar = qobject_cast<QTabBar*>(w)) {
            for (int i = 0; i < bar->count(); i++)
                if (bar->isTabVisible(i))
                    widgets.append(entry("QTabBar::tab", w->objectName(), bar->tabText(i), rect(top, w, bar->tabRect(i))));
        } else if (auto* menu = qobject_cast<QMenuBar*>(w)) {
            for (QAction* a : menu->actions())
                if (a->isVisible() && !a->isSeparator())
                    widgets.append(entry("QMenuBar::item", w->objectName(), QString(a->text()).remove('&'),
                                         rect(top, w, menu->actionGeometry(a))));
        } else if (auto* header = qobject_cast<QHeaderView*>(w)) {
            auto* model = header->model();
            for (int i = 0; model && i < header->count(); i++) {
                if (header->isSectionHidden(i)) continue;
                int pos = header->sectionViewportPosition(i), size = header->sectionSize(i);
                QRect r = header->orientation() == Qt::Horizontal ? QRect(pos, 0, size, header->height())
                                                                  : QRect(0, pos, header->width(), size);
                widgets.append(entry("QHeaderView::section", w->objectName(),
                                     model->headerData(i, header->orientation()).toString(),
                                     rect(top, header->viewport(), r)));
            }
        } else if (auto* tree = qobject_cast<QTreeWidget*>(w)) {
            for (int i = 0; i < tree->topLevelItemCount(); i++) {
                QTreeWidgetItem* item = tree->topLevelItem(i);
                QRect r = tree->visualItemRect(item);
                if (r.isEmpty() || !tree->viewport()->rect().intersects(r)) continue;
                widgets.append(entry("QTreeWidgetItem", w->objectName(), item->text(0),
                                     rect(top, tree->viewport(), r)));
            }
        }
    }
    QJsonObject doc{{"client", "cpp"},
                    {"scale", top->devicePixelRatioF()},
                    {"size", QJsonArray{top->width(), top->height()}},
                    {"widgets", widgets}};
    QString path = qEnvironmentVariable("GEOMETRY_OUT", "geometry.json");
    QFile tmp(path + ".tmp");
    if (tmp.open(QIODevice::WriteOnly)) {
        tmp.write(QJsonDocument(doc).toJson(QJsonDocument::Indented));
        tmp.close();
        QFile::remove(path);
        tmp.rename(path);
    }
}

static void start()
{
    int ms = std::getenv("GEOMETRY_MS") ? std::atoi(std::getenv("GEOMETRY_MS")) : 8000;
    QTimer::singleShot(ms, qApp, &dump);
}
Q_COREAPP_STARTUP_FUNCTION(start)
