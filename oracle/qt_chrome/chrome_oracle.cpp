// What the original client's stylesheets make Qt draw for scroll bars,
// tooltips, item-view hover/selection and keyboard focus (item 385).
//
//   chrome_oracle <client src> <Theme> <png dir>
//
// Loads the fonts and <src>/Widgets/Stylesheets/<Theme>/{Default,Extended,Linux}.css
// plus "QWidget { font-size: 12px; }" the way Shell/Main.cpp does (Linux
// branch), then prints "key value..." lines that
// crates/caspar-common/tests/qt_chrome.rs compares with caspar_common::qt_chrome,
// and writes pictures of each control into <png dir>.

#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtGui/QFontDatabase>
#include <QtGui/QImage>
#include <QtGui/QMouseEvent>
#include <QtGui/QHoverEvent>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QStyle>
#include <QtWidgets/QStyleOptionSlider>
#include <QtWidgets/QTableWidget>
#include <QtWidgets/QToolButton>
#include <QtWidgets/QToolTip>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>
#include <QtTest/QTest>

#include <cstdio>

static QString readAll(const QString& path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly))
        return QString();
    QTextStream s(&f);
    return s.readAll();
}

static QString outDir;
static QString themeName;

static void save(QWidget* w, const QString& name)
{
    w->grab().toImage().save(QString("%1/%2-%3.png").arg(outDir, themeName, name));
}

static void rect(const char* key, const QRect& r)
{
    printf("%s %d %d %d %d\n", key, r.x(), r.y(), r.width(), r.height());
}

static void rgb(const char* key, QRgb p)
{
    printf("%s %d %d %d\n", key, qRed(p), qGreen(p), qBlue(p));
}

static void settle()
{
    for (int i = 0; i < 5; ++i)
        QApplication::processEvents();
}

// One row (or column) of pixels across a scroll bar, as "r,g,b" triples.
static void line(const char* key, const QImage& img, bool row, int at)
{
    printf("%s", key);
    int n = row ? img.width() : img.height();
    for (int i = 0; i < n; ++i)
    {
        QRgb p = row ? img.pixel(i, at) : img.pixel(at, i);
        printf(" %d,%d,%d", qRed(p), qGreen(p), qBlue(p));
    }
    printf("\n");
}

static void scrollbars()
{
    QStyle* style = qApp->style();
    for (Qt::Orientation o : {Qt::Vertical, Qt::Horizontal})
    {
        const char* od = o == Qt::Vertical ? "v" : "h";
        QScrollBar probe(o);
        probe.ensurePolished();
        printf("scroll.%s.extent %d\n", od,
               o == Qt::Vertical ? probe.sizeHint().width() : probe.sizeHint().height());
        // (min, max, page, value) as QAbstractScrollArea sets them: max is
        // content - viewport, page is the viewport length.
        struct Case { int length, max, page, value; } cases[] = {
            {200, 100, 200, 0}, {200, 100, 200, 50}, {200, 100, 200, 100},
            {200, 2000, 200, 0}, {200, 2000, 200, 777}, {200, 2000, 200, 2000},
            {100, 50000, 100, 25000}, {300, 1, 300, 1}, {57, 300, 57, 120},
        };
        for (const Case& c : cases)
        {
            QScrollBar bar(o);
            bar.setRange(0, c.max);
            bar.setPageStep(c.page);
            bar.setSingleStep(20);
            bar.setValue(c.value);
            int extent = o == Qt::Vertical ? probe.sizeHint().width() : probe.sizeHint().height();
            if (o == Qt::Vertical)
                bar.resize(extent, c.length);
            else
                bar.resize(c.length, extent);
            bar.ensurePolished();
            QStyleOptionSlider opt;
            opt.initFrom(&bar);
            opt.subControls = QStyle::SC_All;
            opt.orientation = o;
            opt.minimum = bar.minimum();
            opt.maximum = bar.maximum();
            opt.sliderPosition = bar.sliderPosition();
            opt.sliderValue = bar.value();
            opt.singleStep = bar.singleStep();
            opt.pageStep = bar.pageStep();
            opt.upsideDown = false;
            if (o == Qt::Horizontal)
                opt.state |= QStyle::State_Horizontal;
            printf("scroll.%s.case %d %d %d %d\n", od, c.length, c.max, c.page, c.value);
            rect("  groove", style->subControlRect(QStyle::CC_ScrollBar, &opt, QStyle::SC_ScrollBarGroove, &bar));
            rect("  handle", style->subControlRect(QStyle::CC_ScrollBar, &opt, QStyle::SC_ScrollBarSlider, &bar));
            rect("  sub_line", style->subControlRect(QStyle::CC_ScrollBar, &opt, QStyle::SC_ScrollBarSubLine, &bar));
            rect("  add_line", style->subControlRect(QStyle::CC_ScrollBar, &opt, QStyle::SC_ScrollBarAddLine, &bar));
        }

        // Pixels: one bar, normal, handle hovered, handle pressed, page pressed.
        QScrollBar bar(o);
        bar.setRange(0, 400);
        bar.setPageStep(200);
        bar.setSingleStep(20);
        bar.setValue(100);
        int extent = o == Qt::Vertical ? probe.sizeHint().width() : probe.sizeHint().height();
        if (o == Qt::Vertical)
            bar.resize(extent, 200);
        else
            bar.resize(200, extent);
        bar.show();
        settle();
        QImage img = bar.grab().toImage();
        save(&bar, QString("scroll-%1").arg(od));
        // across the handle (its middle) and across the page above/left of it
        int handleMid = 100 * 200 / 600 + (200 * 200 / 600) / 2; // ~ middle of the handle
        int pageMid = 10;
        line(QString("scroll.%1.across_handle").arg(od).toLatin1(), img, o == Qt::Horizontal ? false : true,
             handleMid);
        line(QString("scroll.%1.across_page").arg(od).toLatin1(), img, o == Qt::Horizontal ? false : true, pageMid);
        line(QString("scroll.%1.along_middle").arg(od).toLatin1(), img, o == Qt::Horizontal, extent / 2);

        QPoint onHandle = o == Qt::Vertical ? QPoint(extent / 2, handleMid) : QPoint(handleMid, extent / 2);
        QTest::mouseMove(&bar, onHandle);
        settle();
        QImage hov = bar.grab().toImage();
        save(&bar, QString("scroll-%1-hover").arg(od));
        printf("scroll.%s.hover_same %d\n", od, hov == img ? 1 : 0);
        QTest::mousePress(&bar, Qt::LeftButton, Qt::NoModifier, onHandle);
        settle();
        QImage prs = bar.grab().toImage();
        save(&bar, QString("scroll-%1-pressed").arg(od));
        printf("scroll.%s.pressed_same %d\n", od, prs == img ? 1 : 0);
        QTest::mouseRelease(&bar, Qt::LeftButton, Qt::NoModifier, onHandle);
        settle();
        // Clicks: in the page below/right of the handle (150), and in the
        // last pixels (195), where the hidden add-line arrow still takes clicks.
        for (int at : {150, 195})
        {
            QPoint p = o == Qt::Vertical ? QPoint(extent / 2, at) : QPoint(at, extent / 2);
            struct Click { const char* name; Qt::MouseButton b; Qt::KeyboardModifiers m; } clicks[] = {
                {"left", Qt::LeftButton, Qt::NoModifier},
                {"shift_left", Qt::LeftButton, Qt::ShiftModifier},
                {"middle", Qt::MiddleButton, Qt::NoModifier},
            };
            for (const Click& c : clicks)
            {
                bar.setValue(100);
                settle();
                QTest::mousePress(&bar, c.b, c.m, p);
                QTest::mouseRelease(&bar, c.b, c.m, p);
                settle();
                printf("scroll.%s.click %s at %d: 100 -> %d\n", od, c.name, at, bar.value());
            }
        }
        // Holding the button in the page repeats: value after 1 s held.
        {
            QPoint p = o == Qt::Vertical ? QPoint(extent / 2, 150) : QPoint(150, extent / 2);
            bar.setRange(0, 100000);
            bar.setValue(0);
            settle();
            QTest::mousePress(&bar, Qt::LeftButton, Qt::NoModifier, p);
            int v0 = bar.value();
            QTest::qWait(1000);
            int v1 = bar.value();
            QTest::mouseRelease(&bar, Qt::LeftButton, Qt::NoModifier, p);
            printf("scroll.%s.hold_page after_press %d after_1s %d\n", od, v0, v1);
        }
        bar.hide();
    }
    printf("hint.scroll_left_click_absolute %d\n",
           style->styleHint(QStyle::SH_ScrollBar_LeftClickAbsolutePosition));
    printf("hint.scroll_middle_click_absolute %d\n",
           style->styleHint(QStyle::SH_ScrollBar_MiddleClickAbsolutePosition));
    printf("hint.scroll_transient %d\n", style->styleHint(QStyle::SH_ScrollBar_Transient));
    printf("hint.scroll_context_menu %d\n", style->styleHint(QStyle::SH_ScrollBar_ContextMenu));
    printf("hint.wheel_scroll_lines %d\n", QApplication::wheelScrollLines());
    printf("hint.initial_repeat_ms %d\n", style->styleHint(QStyle::SH_ScrollBar_RollBetweenButtons));
}

static QWidget* tipLabel()
{
    for (QWidget* w : QApplication::topLevelWidgets())
        if (w->inherits("QTipLabel") && w->isVisible())
            return w;
    return nullptr;
}

static void tooltips()
{
    QStyle* style = qApp->style();
    printf("hint.tooltip_wake_up_ms %d\n", style->styleHint(QStyle::SH_ToolTip_WakeUpDelay));
    printf("hint.tooltip_fall_asleep_ms %d\n", style->styleHint(QStyle::SH_ToolTip_FallAsleepDelay));
    printf("hint.tooltip_frame_width %d\n", style->pixelMetric(QStyle::PM_ToolTipLabelFrameWidth));
    printf("hint.tooltip_opacity %d\n", style->styleHint(QStyle::SH_ToolTipLabel_Opacity));
    QPalette tp = QToolTip::palette();
    rgb("tooltip.palette_base", tp.color(QPalette::ToolTipBase).rgb());
    rgb("tooltip.palette_text", tp.color(QPalette::ToolTipText).rgb());

    QWidget host;
    host.resize(400, 300);
    host.move(0, 0);
    host.show();
    settle();
    const char* texts[] = {
        "Play",
        "Restart the selected item",
        "Line one\nLine two is longer",
        "A very long plain tooltip that goes on and on, describing more than any operator wants to read in a tooltip, past eighty characters",
        "<b>Bold</b> rich text that is long enough to be wrapped by the QLabel word wrap heuristic of the tool tip label in Qt",
    };
    int n = 0;
    for (const char* t : texts)
    {
        QPoint at(500, 400);
        QToolTip::showText(at, QString::fromUtf8(t), &host);
        settle();
        QWidget* tip = tipLabel();
        if (!tip)
        {
            printf("tooltip.%d missing\n", n++);
            continue;
        }
        QFont f = tip->font();
        printf("tooltip.%d pos_from_cursor %d %d size %d %d font_px %d family %s\n", n,
               tip->pos().x() - at.x(), tip->pos().y() - at.y(), tip->width(), tip->height(),
               f.pixelSize(), f.family().toLatin1().constData());
        QLabel* label = qobject_cast<QLabel*>(tip);
        if (label)
        {
            QMargins m = label->contentsMargins();
            printf("tooltip.%d margin %d indent %d contents %d %d %d %d wrap %d\n", n, label->margin(),
                   label->indent(), m.left(), m.top(), m.right(), m.bottom(), label->wordWrap() ? 1 : 0);
        }
        QImage img = tip->grab().toImage();
        img.save(QString("%1/%2-tooltip-%3.png").arg(outDir, themeName).arg(n));
        rgb("  corner", img.pixel(0, 0));
        rgb("  edge_mid_top", img.pixel(img.width() / 2, 0));
        rgb("  inside", img.pixel(1, img.height() / 2));
        rgb("  inside2", img.pixel(2, 2));
        // find the text colour: darkest/lightest pixel most unlike the fill
        QRgb fill = img.pixel(2, 2);
        int best = -1;
        QRgb text = fill;
        for (int y = 0; y < img.height(); ++y)
            for (int x = 2; x < img.width() - 2; ++x)
            {
                QRgb p = img.pixel(x, y);
                int d = abs(qRed(p) - qRed(fill)) + abs(qGreen(p) - qGreen(fill)) + abs(qBlue(p) - qBlue(fill));
                if (d > best && y > 1 && y < img.height() - 2)
                {
                    best = d;
                    text = p;
                }
            }
        rgb("  text", text);
        QToolTip::hideText();
        settle();
        ++n;
    }
    // A tooltip shown near the right/bottom screen edge flips to stay on screen.
    printf("tooltip.screen %d %d\n", QGuiApplication::primaryScreen()->geometry().width(),
           QGuiApplication::primaryScreen()->geometry().height());
}

static void hoverRow(QAbstractItemView* view, const QPoint& p)
{
    QWidget* vp = view->viewport();
    QHoverEvent enter(QEvent::HoverEnter, p, vp->mapToGlobal(p), QPointF(-1, -1));
    QApplication::sendEvent(vp, &enter);
    QHoverEvent move(QEvent::HoverMove, p, vp->mapToGlobal(p), QPointF(-1, -1));
    QApplication::sendEvent(vp, &move);
    QMouseEvent mm(QEvent::MouseMove, p, vp->mapToGlobal(p), Qt::NoButton, Qt::NoButton, Qt::NoModifier);
    QApplication::sendEvent(vp, &mm);
    settle();
}

static void views()
{
    // QTreeWidget (Library, rundown), QListWidget (Action panel), QTableWidget
    // (Settings lists): plain row, hovered row, selected row, selected+focus.
    QTreeWidget tree;
    tree.setHeaderHidden(true);
    tree.setRootIsDecorated(false);
    for (const char* name : {"AMB", "CG1080i50", "GO1080p25", "SPLIT", "TESTPATTERN"})
        tree.addTopLevelItem(new QTreeWidgetItem(QStringList() << name));
    tree.resize(200, 140);
    tree.show();
    tree.activateWindow();
    tree.setFocus();
    settle();
    QRect r0 = tree.visualItemRect(tree.topLevelItem(0));
    rect("tree.row0", r0);
    QImage plain = tree.viewport()->grab().toImage();
    rgb("tree.base", plain.pixel(150, r0.center().y()));
    tree.topLevelItem(2)->setSelected(true);
    tree.setCurrentItem(tree.topLevelItem(2));
    settle();
    QRect r2 = tree.visualItemRect(tree.topLevelItem(2));
    hoverRow(&tree, r0.center());
    QImage img = tree.viewport()->grab().toImage();
    save(&tree, "tree");
    rgb("tree.hover", img.pixel(150, r0.center().y()));
    rgb("tree.selected", img.pixel(150, r2.center().y()));
    rgb("tree.selected_top_edge", img.pixel(150, r2.top()));
    rgb("tree.selected_left_edge", img.pixel(0, r2.center().y()));
    hoverRow(&tree, r2.center());
    img = tree.viewport()->grab().toImage();
    rgb("tree.selected_hover", img.pixel(150, r2.center().y()));
    printf("tree.has_focus %d\n", tree.hasFocus() ? 1 : 0);
    tree.clearFocus();
    settle();
    QImage nofocus = tree.viewport()->grab().toImage();
    rgb("tree.selected_unfocused", nofocus.pixel(150, r2.center().y()));
    tree.setFocus();
    settle();
    // current item without selection: does a focus rectangle show?
    tree.clearSelection();
    tree.setCurrentItem(tree.topLevelItem(3), 0, QItemSelectionModel::NoUpdate);
    settle();
    QImage cur = tree.viewport()->grab().toImage();
    save(&tree, "tree-current");
    QRect r3 = tree.visualItemRect(tree.topLevelItem(3));
    printf("tree.focus_rect_pixels");
    for (int x : {0, 1, 2, 100})
        printf(" %d,%d,%d", qRed(cur.pixel(x, r3.top())), qGreen(cur.pixel(x, r3.top())), qBlue(cur.pixel(x, r3.top())));
    printf("\n");
    rgb("tree.current_unselected_middle", cur.pixel(150, r3.center().y()));
    tree.hide();

    {
        // A fresh tree, no pointer events: the current row alone, focused and not.
        QTreeWidget t2;
        t2.setHeaderHidden(true);
        t2.setRootIsDecorated(false);
        for (const char* name : {"AMB", "CG1080i50", "GO1080p25", "SPLIT"})
            t2.addTopLevelItem(new QTreeWidgetItem(QStringList() << name));
        t2.resize(200, 100);
        t2.show();
        t2.activateWindow();
        t2.setFocus();
        t2.setCurrentItem(t2.topLevelItem(1), 0, QItemSelectionModel::NoUpdate);
        settle();
        QRect c1 = t2.visualItemRect(t2.topLevelItem(1));
        QImage f = t2.viewport()->grab().toImage();
        save(&t2, "tree-current-only");
        rgb("tree.current_focused_middle", f.pixel(150, c1.center().y()));
        rgb("tree.current_focused_top", f.pixel(150, c1.top()));
        printf("tree.focus_panel_column");
        for (int y = c1.top(); y <= c1.bottom(); ++y)
            printf(" %d,%d,%d", qRed(f.pixel(150, y)), qGreen(f.pixel(150, y)), qBlue(f.pixel(150, y)));
        printf("\n");
        t2.clearFocus();
        settle();
        QImage u = t2.viewport()->grab().toImage();
        rgb("tree.current_unfocused_middle", u.pixel(150, c1.center().y()));
        rgb("tree.current_unfocused_top", u.pixel(150, c1.top()));
        t2.hide();
    }

    QListWidget list;
    for (const char* name : {"Clear", "Clear Output", "Play"})
        list.addItem(name);
    list.resize(200, 100);
    list.show();
    list.setFocus();
    list.item(1)->setSelected(true);
    settle();
    QRect l0 = list.visualItemRect(list.item(0));
    QRect l1 = list.visualItemRect(list.item(1));
    hoverRow(&list, l0.center());
    img = list.viewport()->grab().toImage();
    save(&list, "list");
    rgb("list.base", img.pixel(150, list.visualItemRect(list.item(2)).center().y()));
    rgb("list.hover", img.pixel(150, l0.center().y()));
    rgb("list.selected", img.pixel(150, l1.center().y()));
    list.hide();

    QTableWidget table(3, 2);
    for (int r = 0; r < 3; ++r)
        for (int c = 0; c < 2; ++c)
            table.setItem(r, c, new QTableWidgetItem(QString("r%1c%2").arg(r).arg(c)));
    table.resize(240, 140);
    table.show();
    table.setFocus();
    table.selectRow(1);
    settle();
    QRect t0 = table.visualItemRect(table.item(0, 0));
    QRect t1 = table.visualItemRect(table.item(1, 0));
    hoverRow(&table, t0.center());
    img = table.viewport()->grab().toImage();
    save(&table, "table");
    rgb("table.base", img.pixel(t0.right() - 3, table.visualItemRect(table.item(2, 0)).center().y()));
    rgb("table.hover", img.pixel(t0.right() - 3, t0.center().y()));
    rgb("table.selected", img.pixel(t1.right() - 3, t1.center().y()));
    table.hide();
}

// Does keyboard focus change how a control is drawn?
static void focusOf(const char* key, QWidget* w, QWidget* other)
{
    QWidget box;
    auto* v = new QVBoxLayout(&box);
    v->addWidget(w);
    v->addWidget(other);
    box.show();
    box.activateWindow();
    settle();
    other->setFocus(Qt::TabFocusReason);
    settle();
    QImage a = w->grab().toImage();
    w->setFocus(Qt::TabFocusReason);
    settle();
    QImage b = w->grab().toImage();
    int changed = 0;
    QRect bbox;
    for (int y = 0; y < a.height(); ++y)
        for (int x = 0; x < a.width(); ++x)
            if (a.pixel(x, y) != b.pixel(x, y))
            {
                ++changed;
                bbox |= QRect(x, y, 1, 1);
            }
    printf("focus.%s has_focus %d changed_pixels %d", key, w->hasFocus() ? 1 : 0, changed);
    if (changed)
    {
        printf(" bbox %d %d %d %d", bbox.x(), bbox.y(), bbox.width(), bbox.height());
        QRgb p = b.pixel(bbox.x() + bbox.width() / 2, bbox.y());
        printf(" colour %d %d %d", qRed(p), qGreen(p), qBlue(p));
    }
    printf("\n");
    b.save(QString("%1/%2-focus-%3.png").arg(outDir, themeName, key));
    a.save(QString("%1/%2-nofocus-%3.png").arg(outDir, themeName, key));
    box.hide();
    v->removeWidget(w);
    v->removeWidget(other);
    w->setParent(nullptr);
    other->setParent(nullptr);
}

static void focus()
{
    QPushButton* b = new QPushButton("Play");
    QCheckBox* c = new QCheckBox("Loop");
    QComboBox* combo = new QComboBox;
    combo->addItem("Mix");
    QLineEdit* e = new QLineEdit("Filter");
    QToolButton* t = new QToolButton;
    t->setText("T");
    QPushButton* other = new QPushButton("Other");
    focusOf("push_button", b, other);
    focusOf("check_box", c, other);
    focusOf("combo_box", combo, other);
    focusOf("line_edit", e, other);
    focusOf("tool_button", t, other);
}

int main(int argc, char** argv)
{
    if (argc < 4)
    {
        fprintf(stderr, "usage: chrome_oracle <client src> <Theme> <png dir>\n");
        return 2;
    }
    QString src = argv[1];
    themeName = argv[2];
    outDir = argv[3];
    QApplication app(argc, argv);
    for (const char* face : {"Bold", "BoldItalic", "ExtraBold", "ExtraBoldItalic", "Italic", "Light",
                             "LightItalic", "Regular", "Semibold", "SemiboldItalic"})
        QFontDatabase::addApplicationFont(QString("%1/Shell/Fonts/OpenSans-%2.ttf").arg(src, face));
    app.setFont(QFont("Open Sans"));
    QString dir = QString("%1/Widgets/Stylesheets/%2/").arg(src, themeName);
    QString sheet = readAll(dir + "Default.css") + readAll(dir + "Extended.css") + readAll(dir + "Linux.css");
    sheet += QString("\nQWidget { font-size: %1px; }").arg(12);
    app.setStyleSheet(sheet);
    printf("style %s\n", app.style()->name().toLatin1().constData());
    printf("qt %s\n", qVersion());
    scrollbars();
    tooltips();
    views();
    focus();
    return 0;
}
