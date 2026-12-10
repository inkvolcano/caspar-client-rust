// Where Qt 6.4's item views and plain text views scroll to, as the C++
// client uses them (work item 424). Prints one line per case; the Rust
// replay is crates/caspar-common/tests/scroll_to.rs.
//
//   item     QTreeView::scrollTo, ScrollPerItem (the Library's media trees)
//   tree     QTreeView::scrollTo, ScrollPerPixel (the rundown and the
//            Library trees), every hint
//   current  setCurrentItem on a shown tree (QAbstractItemView::currentChanged)
//   hidden   setCurrentItem on a hidden tree, then show()
//   press    a mouse press on a row: no scroll at once, scrollTo after
//            doubleClickInterval + 100 ms (delayedAutoScroll)
//   key      a key press after a mouse press stops that delayed scroll
//   restore  RundownTreeBaseWidget::restoreFromSnapshot (undo/redo): every row
//            deleted and made again with updates off and signals blocked
//   refill   LibraryWidget::mediaChanged: clear(), clearSelection(),
//            addTopLevelItems() between setUpdatesEnabled(false/true)
//   log      LogViewerDialog::refreshView: atEnd = value >= maximum - 2,
//            setPlainText, moveCursor(End) when atEnd
//   http     HttpResponsePanelWidget: appendPlainText, then setValue(maximum)
#include <QtCore/QRandomGenerator>
#include <QtGui/QTextCursor>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QPlainTextEdit>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QTreeWidget>
#include <cstdio>

static QRandomGenerator rng(424);

static int pick(int lo, int hi) { return lo + int(rng.bounded(quint32(hi - lo + 1))); }

static const char* hintName(QAbstractItemView::ScrollHint h)
{
    switch (h)
    {
        case QAbstractItemView::EnsureVisible: return "E";
        case QAbstractItemView::PositionAtTop: return "T";
        case QAbstractItemView::PositionAtBottom: return "B";
        case QAbstractItemView::PositionAtCenter: return "C";
    }
    return "?";
}

struct Tree
{
    QTreeWidget* tree;
    QList<int> heights;
};

static QTreeWidgetItem* row(int height)
{
    QTreeWidgetItem* item = new QTreeWidgetItem();
    item->setText(0, "row");
    item->setSizeHint(0, QSize(50, height));
    return item;
}

static Tree makeTree(bool show, bool perItem = false, int uniform = 0)
{
    Tree t;
    t.tree = new QTreeWidget();
    t.tree->setHeaderHidden(true);
    t.tree->setColumnCount(1);
    t.tree->setFrameShape(QFrame::NoFrame);
    t.tree->setRootIsDecorated(false);
    t.tree->setVerticalScrollMode(perItem ? QAbstractItemView::ScrollPerItem
                                          : QAbstractItemView::ScrollPerPixel);
    t.tree->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    t.tree->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOn);
    // Sizes like the rundown's rows: compact 24, normal 37 and 46, groups,
    // and now and then one taller than the view.
    const int count = pick(1, 60);
    static const int sizes[] = {24, 37, 46, 29, 60, 13};
    for (int i = 0; i < count; i++)
    {
        int h = uniform > 0 ? uniform
                : rng.bounded(20u) == 0 ? pick(100, 400) : sizes[rng.bounded(6u)];
        t.heights << h;
        t.tree->addTopLevelItem(row(h));
    }
    t.tree->resize(200, pick(40, 500));
    if (show)
        t.tree->show();
    QApplication::processEvents();
    return t;
}

static QString heightsText(const Tree& t)
{
    QStringList parts;
    for (int h : t.heights)
        parts << QString::number(h);
    return parts.join(',');
}

static void setStart(Tree& t)
{
    QScrollBar* bar = t.tree->verticalScrollBar();
    bar->setValue(pick(0, qMax(0, bar->maximum())));
    QApplication::processEvents();
}

static void head(const char* kind, Tree& t, int target)
{
    QScrollBar* bar = t.tree->verticalScrollBar();
    printf("%s heights=%s viewport=%d max=%d value=%d row=%d", kind, qPrintable(heightsText(t)),
           t.tree->viewport()->height(), bar->maximum(), bar->value(), target);
}

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    QApplication::setStyle("Fusion");
    printf("doubleClickInterval %d\n", QApplication::doubleClickInterval());

    static const QAbstractItemView::ScrollHint hints[] = {
        QAbstractItemView::EnsureVisible, QAbstractItemView::PositionAtTop,
        QAbstractItemView::PositionAtBottom, QAbstractItemView::PositionAtCenter};

    for (int n = 0; n < 1500; n++)
    {
        Tree t = makeTree(true);
        setStart(t);
        const int target = pick(0, t.heights.count() - 1);
        QAbstractItemView::ScrollHint hint = hints[rng.bounded(4u)];
        head("tree", t, target);
        t.tree->scrollToItem(t.tree->topLevelItem(target), hint);
        printf(" hint=%s -> %d\n", hintName(hint), t.tree->verticalScrollBar()->value());
        delete t.tree;
    }

    for (int n = 0; n < 300; n++)
    {
        Tree t = makeTree(true);
        t.tree->setCurrentItem(t.tree->topLevelItem(0));
        setStart(t);
        const int target = pick(0, t.heights.count() - 1);
        head("current", t, target);
        t.tree->setCurrentItem(t.tree->topLevelItem(target));
        printf(" -> %d\n", t.tree->verticalScrollBar()->value());
        delete t.tree;
    }

    for (int n = 0; n < 100; n++)
    {
        Tree t = makeTree(true);
        t.tree->setCurrentItem(t.tree->topLevelItem(0));
        setStart(t);
        const int target = pick(0, t.heights.count() - 1);
        head("hidden", t, target);
        t.tree->hide();
        t.tree->setCurrentItem(t.tree->topLevelItem(target));
        const int whileHidden = t.tree->verticalScrollBar()->value();
        t.tree->show();
        QApplication::processEvents();
        printf(" hidden=%d -> %d\n", whileHidden, t.tree->verticalScrollBar()->value());
        delete t.tree;
    }

    // A press on a row in view, often one only partly in view.
    for (int n = 0; n < 24; n++)
    {
        Tree t = makeTree(true);
        t.tree->setCurrentItem(t.tree->topLevelItem(0));
        setStart(t);
        QScrollBar* bar = t.tree->verticalScrollBar();
        const int viewport = t.tree->viewport()->height();
        // Rows that show at least one pixel.
        QList<int> shown;
        for (int i = 0; i < t.heights.count(); i++)
        {
            QRect r = t.tree->visualItemRect(t.tree->topLevelItem(i));
            if (r.bottom() >= 0 && r.top() < viewport)
                shown << i;
        }
        const int target = shown.at(int(rng.bounded(quint32(shown.count()))));
        QRect r = t.tree->visualItemRect(t.tree->topLevelItem(target));
        const int y = qBound(0, r.top() >= 0 ? r.top() : r.bottom(), viewport - 1);
        const bool key = n % 6 == 5;
        head(key ? "key" : "press", t, target);
        QTest::mousePress(t.tree->viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(20, y));
        const int atPress = bar->value();
        QTest::mouseRelease(t.tree->viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(20, y));
        if (key)
            QTest::keyClick(t.tree, Qt::Key_Shift);
        const int atRelease = bar->value();
        QTest::qWait(QApplication::doubleClickInterval() + 60);
        const int early = bar->value();
        QTest::qWait(120);
        printf(" y=%d press=%d release=%d before=%d -> %d\n", y, atPress, atRelease, early, bar->value());
        delete t.tree;
    }

    for (int n = 0; n < 100; n++)
    {
        Tree t = makeTree(true);
        setStart(t);
        head("restore", t, -1);
        t.tree->setUpdatesEnabled(false);
        t.tree->blockSignals(true);
        for (int i = t.tree->topLevelItemCount() - 1; i >= 0; i--)
            delete t.tree->topLevelItem(i);
        // Undo may bring back a different number of rows.
        const int more = pick(-3, 3);
        QList<int> heights = t.heights;
        while (more < 0 && heights.count() > 1 && heights.count() > t.heights.count() + more)
            heights.removeLast();
        for (int i = 0; i < more; i++)
            heights << 37;
        for (int h : heights)
            t.tree->invisibleRootItem()->addChild(row(h));
        t.tree->doItemsLayout();
        t.tree->blockSignals(false);
        t.tree->setUpdatesEnabled(true);
        QApplication::processEvents();
        QStringList parts;
        for (int h : heights)
            parts << QString::number(h);
        printf(" after=%s -> %d max=%d\n", qPrintable(parts.join(',')), t.tree->verticalScrollBar()->value(),
               t.tree->verticalScrollBar()->maximum());
        delete t.tree;
    }

    for (int n = 0; n < 60; n++)
    {
        Tree t = makeTree(true);
        t.tree->setCurrentItem(t.tree->topLevelItem(pick(0, t.heights.count() - 1)));
        setStart(t);
        head("refill", t, -1);
        t.tree->clear();
        t.tree->clearSelection();
        QList<QTreeWidgetItem*> rows;
        for (int h : t.heights)
            rows << row(h);
        t.tree->setUpdatesEnabled(false);
        t.tree->addTopLevelItems(rows);
        t.tree->setUpdatesEnabled(true);
        QApplication::processEvents();
        printf(" -> %d current=%d\n", t.tree->verticalScrollBar()->value(),
               t.tree->currentItem() ? t.tree->indexOfTopLevelItem(t.tree->currentItem()) : -1);
        delete t.tree;
    }

    for (int n = 0; n < 300; n++)
    {
        QPlainTextEdit edit;
        edit.setReadOnly(true);
        edit.setLineWrapMode(QPlainTextEdit::NoWrap);
        edit.resize(300, pick(40, 400));
        edit.show();
        const int lines = pick(0, 120);
        QStringList text;
        for (int i = 0; i < lines; i++)
            text << QString("line %1").arg(i);
        edit.setPlainText(text.join('\n'));
        QApplication::processEvents();
        QScrollBar* bar = edit.verticalScrollBar();
        bar->setValue(rng.bounded(3u) == 0 ? bar->maximum() - pick(0, 3) : pick(0, qMax(0, bar->maximum())));
        QApplication::processEvents();
        const int added = pick(0, 5);
        for (int i = 0; i < added; i++)
            text << QString("line %1").arg(lines + i);
        printf("log lines=%d max=%d value=%d added=%d", lines, bar->maximum(), bar->value(), added);
        const bool atEnd = bar->value() >= bar->maximum() - 2;
        edit.setPlainText(text.join('\n'));
        if (atEnd)
            edit.moveCursor(QTextCursor::End);
        const int now = bar->value();
        QApplication::processEvents();
        printf(" -> %d max=%d sync=%d\n", bar->value(), bar->maximum(), now);
    }

    for (int n = 0; n < 60; n++)
    {
        QPlainTextEdit edit;
        edit.setReadOnly(true);
        edit.resize(300, pick(40, 400));
        edit.show();
        const int lines = pick(0, 80);
        for (int i = 0; i < lines; i++)
            edit.appendPlainText(QString("[12:00:00] entry %1").arg(i));
        QApplication::processEvents();
        QScrollBar* bar = edit.verticalScrollBar();
        bar->setValue(pick(0, qMax(0, bar->maximum())));
        QApplication::processEvents();
        printf("http lines=%d max=%d value=%d", lines, bar->maximum(), bar->value());
        edit.appendPlainText("[12:00:01] new entry");
        bar->setValue(bar->maximum());
        QApplication::processEvents();
        printf(" -> %d max=%d\n", bar->value(), bar->maximum());
    }
    // ScrollPerItem (the Library's media trees, QTreeWidget's default):
    // scrollTo with every hint, rows of one height (as the Library's) or
    // mixed. Values are row indexes. Last, so the cases above keep their
    // random numbers.
    for (int n = 0; n < 600; n++)
    {
        const int uniform = rng.bounded(2u) == 0 ? pick(13, 40) : 0;
        Tree t = makeTree(true, true, uniform);
        setStart(t);
        const int target = pick(0, t.heights.count() - 1);
        QAbstractItemView::ScrollHint hint = hints[rng.bounded(4u)];
        printf("item heights=%s viewport=%d max=%d page=%d value=%d row=%d",
               qPrintable(heightsText(t)), t.tree->viewport()->height(),
               t.tree->verticalScrollBar()->maximum(), t.tree->verticalScrollBar()->pageStep(),
               t.tree->verticalScrollBar()->value(), target);
        t.tree->scrollToItem(t.tree->topLevelItem(target), hint);
        printf(" hint=%s -> %d\n", hintName(hint), t.tree->verticalScrollBar()->value());
        delete t.tree;
    }

    return 0;
}
