// Records what Qt's item views do with keys and clicks (work item 395).
//
// Builds a QTreeWidget or QListWidget the way the C++ client sets up its
// lists (see README.md for which list is which), fills it with random rows,
// drives it with random key presses and clicks, and writes the rows, the
// steps and the view's state after each step. crates/caspar-common/tests/
// item_view.rs replays every step on caspar_common::item_view and compares.
//
//   item_view_oracle <cases> <steps> <seed>   (stdout: the golden file)
//
// Keys go through the QWindow (QWindowSystemInterface), as a real keyboard's
// do, so QGuiApplication::keyboardModifiers() holds Shift while a letter is
// typed: type-ahead reads it.

#include <QtCore/QTimer>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>

#include <cstdio>
#include <random>

namespace {

struct Row
{
    int depth;
    bool enabled;
    int checked; // -1 not checkable, 0/1
    bool expanded;
    QString text;
};

// The parent sees the keys the view ignored.
class Parent : public QWidget
{
public:
    bool propagated = false;

protected:
    void keyPressEvent(QKeyEvent* e) override
    {
        // QTest presses the modifier keys on their own first; the view
        // ignores those.
        const int k = e->key();
        if (k != Qt::Key_Shift && k != Qt::Key_Control && k != Qt::Key_Alt && k != Qt::Key_Meta)
            propagated = true;
        e->ignore();
    }
};

const char* WORDS[] = {"Alpha", "alpha", "AMB", "Beta", "bravo", "Bumper", "Clip", "clip2", "CLOCK", "Delta",
                       "ÉCLAIR", "éclair", "Echo", "+plus", "-minus", " space", "*star", "Zulu", "zoom", "Øre",
                       "a", "aa", "ab", "b", "Library", "Tools"};

std::mt19937* rng;
int rnd(int n) { return int((*rng)() % unsigned(n)); }

QString cfgName(bool tree, int mode, bool drag)
{
    return QString("kind=%1 mode=%2 drag=%3")
        .arg(tree ? "tree" : "list")
        .arg(mode == QAbstractItemView::ExtendedSelection ? "extended" : "single")
        .arg(drag ? 1 : 0);
}

} // namespace

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication::setStyle("Fusion");
    QApplication app(argc, argv);
    // Shorter than the platform's 400 ms so a pause costs less; the steps
    // themselves come within a few milliseconds of each other, well inside
    // it even on a slow CI machine.
    QApplication::setKeyboardInputInterval(250);
    const int cases = argc > 1 ? atoi(argv[1]) : 200;
    const int steps = argc > 2 ? atoi(argv[2]) : 40;
    std::mt19937 gen(argc > 3 ? atoi(argv[3]) : 395);
    rng = &gen;

    printf("# interval %d\n", QApplication::keyboardInputInterval());
    for (int c = 0; c < cases; ++c)
    {
        // Library trees: extended + drag; Settings/Find/Open Rundown: single
        // tree; Settings section/search/relay lists: single list.
        const int shape = c % 4;
        const bool tree = shape != 3;
        const int mode = shape == 0 ? QAbstractItemView::ExtendedSelection : QAbstractItemView::SingleSelection;
        const bool drag = shape == 0;
        const bool flat = shape == 2 || shape == 3;

        QList<Row> rows;
        const int n = 1 + rnd(14);
        int depth = 0;
        for (int i = 0; i < n; ++i)
        {
            if (!flat && i > 0)
            {
                const int r = rnd(4);
                if (r == 0 && depth < 2)
                    ++depth;
                else if (r == 1 && depth > 0)
                    depth = rnd(depth + 1);
            }
            Row row;
            row.depth = flat ? 0 : depth;
            row.enabled = rnd(8) != 0;
            row.checked = (!tree && rnd(3) == 0) ? rnd(2) : -1;
            row.expanded = rnd(3) != 0;
            row.text = QString::fromUtf8(WORDS[rnd(int(sizeof WORDS / sizeof *WORDS))]);
            if (rnd(3) == 0)
                row.text += QString::number(rnd(10));
            rows.append(row);
        }
        if (!rows.isEmpty())
            rows[0].depth = 0;

        Parent parent;
        auto* layout = new QVBoxLayout(&parent);
        QAbstractItemView* view = nullptr;
        QTreeWidget* tw = nullptr;
        QListWidget* lw = nullptr;
        QList<QTreeWidgetItem*> titems;
        QList<QListWidgetItem*> litems;
        if (tree)
        {
            tw = new QTreeWidget(&parent);
            tw->setHeaderHidden(true);
            tw->setRootIsDecorated(!flat);
            tw->setUniformRowHeights(true);
            QList<QTreeWidgetItem*> stack;
            for (const Row& r : rows)
            {
                while (stack.size() > r.depth)
                    stack.removeLast();
                QTreeWidgetItem* it = stack.isEmpty() ? new QTreeWidgetItem(tw) : new QTreeWidgetItem(stack.last());
                it->setText(0, r.text);
                if (!r.enabled)
                    it->setFlags(it->flags() & ~Qt::ItemIsEnabled);
                titems.append(it);
                stack.append(it);
            }
            for (int i = 0; i < rows.size(); ++i)
                titems[i]->setExpanded(rows[i].expanded && titems[i]->childCount() > 0);
            view = tw;
        }
        else
        {
            lw = new QListWidget(&parent);
            for (const Row& r : rows)
            {
                auto* it = new QListWidgetItem(r.text, lw);
                if (!r.enabled)
                    it->setFlags(r.checked >= 0 ? Qt::NoItemFlags : it->flags() & ~Qt::ItemIsEnabled);
                if (r.checked >= 0)
                {
                    if (r.enabled)
                        it->setFlags(it->flags() | Qt::ItemIsUserCheckable);
                    it->setCheckState(r.checked ? Qt::Checked : Qt::Unchecked);
                }
                litems.append(it);
            }
            view = lw;
        }
        view->setSelectionMode(QAbstractItemView::SelectionMode(mode));
        view->setDragEnabled(drag);
        layout->addWidget(view);
        parent.resize(400, 40 + 30 * n);
        parent.show();
        QTest::qWaitForWindowExposed(&parent);
        view->setFocus();
        QApplication::processEvents();

        auto index = [&](const QModelIndex& ix) -> int {
            if (!ix.isValid())
                return -1;
            if (tw)
                return titems.indexOf(tw->itemFromIndex(ix));
            return ix.row();
        };
        int activated = -1;
        QObject::connect(view, &QAbstractItemView::activated, [&](const QModelIndex& ix) { activated = index(ix); });

        printf("case %d %s\n", c, qPrintable(cfgName(tree, mode, drag)));
        for (int i = 0; i < rows.size(); ++i)
            printf("row %d %d %d %d %s\n", rows[i].depth, rows[i].enabled ? 1 : 0, rows[i].checked,
                   tw && titems[i]->isExpanded() ? 1 : 0, rows[i].text.toUtf8().constData());

        auto state = [&]() {
            QString sel, exp, chk;
            for (int i = 0; i < rows.size(); ++i)
            {
                bool s = tw ? titems[i]->isSelected() : litems[i]->isSelected();
                if (s)
                    sel += QString::number(i) + ",";
                if (tw && titems[i]->isExpanded())
                    exp += QString::number(i) + ",";
                if (lw && (lw->item(i)->flags() & Qt::ItemIsUserCheckable) && lw->item(i)->checkState() == Qt::Checked)
                    chk += QString::number(i) + ",";
            }
            printf("state cur=%d sel=%s exp=%s chk=%s act=%d acc=%d\n", index(view->currentIndex()),
                   sel.isEmpty() ? "-" : qPrintable(sel), exp.isEmpty() ? "-" : qPrintable(exp),
                   chk.isEmpty() ? "-" : qPrintable(chk), activated, parent.propagated ? 0 : 1);
        };

        struct K
        {
            Qt::Key key;
            const char* name;
        };
        const K keys[] = {{Qt::Key_Up, "Up"},       {Qt::Key_Down, "Down"},  {Qt::Key_Left, "Left"},
                          {Qt::Key_Right, "Right"}, {Qt::Key_Home, "Home"},  {Qt::Key_End, "End"},
                          {Qt::Key_Space, "Space"}, {Qt::Key_Return, "Enter"}};
        const char letters[] = "aAbBcCdeEzZ+-* 2";

        for (int s = 0; s < steps; ++s)
        {
            activated = -1;
            parent.propagated = false;
            const int kind = rnd(20);
            Qt::KeyboardModifiers mods = Qt::NoModifier;
            const int m = rnd(6);
            if (m == 0)
                mods = Qt::ShiftModifier;
            else if (m == 1)
                mods = Qt::ControlModifier;
            QString mname = mods == Qt::ShiftModifier ? "S" : mods == Qt::ControlModifier ? "C" : "-";
            if (kind < 9)
            {
                const K& k = keys[rnd(int(sizeof keys / sizeof *keys))];
                printf("key %s %s\n", k.name, qPrintable(mname));
                QTest::keyClick(parent.windowHandle(), k.key, mods);
            }
            else if (kind < 16)
            {
                char ch = letters[rnd(int(sizeof letters) - 1)];
                // Shift is what makes a capital; Ctrl+letter types nothing.
                if (ch >= 'A' && ch <= 'Z')
                    mods = Qt::ShiftModifier;
                else if (mods == Qt::ShiftModifier)
                    mods = Qt::NoModifier;
                mname = mods == Qt::ShiftModifier ? "S" : mods == Qt::ControlModifier ? "C" : "-";
                printf("text %s %s\n", ch == ' ' ? "_" : QByteArray(1, ch).constData(), qPrintable(mname));
                QTest::keyClick(parent.windowHandle(), ch, mods);
            }
            else if (kind < 17)
            {
                printf("key SelectAll C\n");
                QTest::keyClick(parent.windowHandle(), Qt::Key_A, Qt::ControlModifier);
            }
            else if (kind < 18)
            {
                printf("pause\n");
                QTest::qWait(QApplication::keyboardInputInterval() + 150);
            }
            else
            {
                // A click on a row shown (or below the last one).
                const int target = rnd(n + 1);
                QRect rect;
                bool shown = target < n;
                if (shown)
                {
                    rect = tw ? tw->visualItemRect(titems[target]) : lw->visualItemRect(litems[target]);
                    shown = rect.isValid() && rect.height() > 0;
                    // A collapsed row's children still answer a rect.
                    for (QTreeWidgetItem* p = tw ? titems[target]->parent() : nullptr; p && shown; p = p->parent())
                        shown = p->isExpanded();
                }
                if (!shown)
                {
                    printf("click - %s\n", qPrintable(mname));
                    QPoint below(200, view->viewport()->height() - 2);
                    QTest::mouseClick(view->viewport(), Qt::LeftButton, mods, below);
                }
                else
                {
                    printf("click %d %s\n", target, qPrintable(mname));
                    // Right of the check box and the branch arrow.
                    QPoint at(rect.right() - 20, rect.center().y());
                    QTest::mouseClick(view->viewport(), Qt::LeftButton, mods, at);
                }
                // QTest's widget clicks never make a double click.
            }
            QApplication::processEvents();
            state();
        }
        printf("end\n");
        parent.hide();
    }
    fflush(stdout);
    return 0;
}
