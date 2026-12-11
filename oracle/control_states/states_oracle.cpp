// What the original client's stylesheets make Qt draw for every control kind
// in each of its states: normal, hover, pressed, disabled, checked/selected
// (item 410).
//
//   states_oracle <client src> <Theme> <png dir> [Widgets.rcc]
//
// Loads the fonts and <src>/Widgets/Stylesheets/<Theme>/{Default,Extended,Linux}.css
// plus "QWidget { font-size: 12px; }" the way Shell/Main.cpp does (Linux
// branch), puts each control in each state, grabs it and prints
//
//   <kind>.<state> bg R G B border R G B text R G B
//
// sampled from the picture (see sample()), which
// crates/caspar-ui/tests/control_states.rs compares with the colours the Rust
// theme paints each state with. A picture of every control in every state
// goes to <png dir>/<Theme>-<kind>.png.
//
// Scroll bars, tooltips and item-view rows are item 385's oracle/qt_chrome.

#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QHoverEvent>
#include <QtGui/QImage>
#include <QtGui/QMouseEvent>
#include <QtGui/QPainter>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QHeaderView>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMenu>
#include <QtWidgets/QMenuBar>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QRadioButton>
#include <QtWidgets/QSlider>
#include <QtWidgets/QSpinBox>
#include <QtWidgets/QStyle>
#include <QtWidgets/QStyleOptionSlider>
#include <QtWidgets/QStyleOptionSpinBox>
#include <QtWidgets/QTabBar>
#include <QtWidgets/QTableWidget>
#include <QtWidgets/QToolBox>
#include <QtWidgets/QToolButton>
#include <QtWidgets/QVBoxLayout>
#include <QtCore/QResource>
#include <QtTest/QTest>

#include <cmath>
#include <cstdio>
#include <vector>

static QString outDir;
static QString themeName;

static QString readAll(const QString& path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly))
        return QString();
    QTextStream s(&f);
    return s.readAll();
}

static void settle()
{
    for (int i = 0; i < 5; ++i)
        QApplication::processEvents();
}

static int dist(QRgb a, QRgb b)
{
    return std::abs(qRed(a) - qRed(b)) + std::abs(qGreen(a) - qGreen(b)) + std::abs(qBlue(a) - qBlue(b));
}

// The three colours of a control drawn in `r` of `img`:
// - border: the top edge, half way across;
// - bg: 3 px in from the left edge, half way down (a vertical gradient's
//   middle);
// - text: the pixel inside r (2 px in) furthest from bg: the darkest or
//   lightest point of the glyphs. Where nothing differs it is bg.
struct Sample
{
    QRgb bg, border, text;
    int height = 0, bgRow = 0;
};

static Sample sample(const QImage& img, QRect r, int bgX = 3, int textCut = 0)
{
    Sample s;
    s.height = r.height();
    s.bgRow = r.height() / 2;
    s.border = img.pixel(r.left() + r.width() / 2, r.top());
    s.bg = img.pixel(r.left() + bgX, r.top() + r.height() / 2);
    s.text = s.bg;
    int best = 0;
    QRect in = r.adjusted(2, 2, -2 - textCut, -2);
    for (int y = in.top(); y <= in.bottom(); ++y)
        for (int x = in.left(); x <= in.right(); ++x)
        {
            QRgb p = img.pixel(x, y);
            int d = dist(p, s.bg);
            if (d > best)
            {
                best = d;
                s.text = p;
            }
        }
    return s;
}

static void print(const QString& key, const Sample& s)
{
    printf("%s bg %d %d %d border %d %d %d text %d %d %d height %d bg_row %d\n", key.toLatin1().constData(),
           qRed(s.bg), qGreen(s.bg), qBlue(s.bg), qRed(s.border), qGreen(s.border), qBlue(s.border), qRed(s.text),
           qGreen(s.text), qBlue(s.text), s.height, s.bgRow);
}

// One strip picture per kind: each state's grab side by side.
struct Strip
{
    QString kind;
    std::vector<QImage> shots;
    void add(const QImage& i) { shots.push_back(i); }
    ~Strip()
    {
        int w = 0, h = 0;
        for (const QImage& i : shots)
        {
            w += i.width() + 4;
            h = std::max(h, i.height());
        }
        if (w == 0)
            return;
        QImage out(w, h, QImage::Format_RGB32);
        out.fill(Qt::magenta);
        QPainter p(&out);
        int x = 0;
        for (const QImage& i : shots)
        {
            p.drawImage(x, 0, i);
            x += i.width() + 4;
        }
        p.end();
        out.save(QString("%1/%2-%3.png").arg(outDir, themeName, kind));
    }
};

// Real pointer events through the window system (QTest), so Qt sets
// WA_UnderMouse and the hover/pressed sub-control the way a mouse does.
static QWidget* awayFrom = nullptr;

static void hover(QWidget* w, QPoint p)
{
    QTest::mouseMove(w, p);
    settle();
    // Widgets that track the hovered part (menu bar, slider, spin box)
    // read it from these; the offscreen platform does not always send them.
    QHoverEvent move(QEvent::HoverMove, p, w->mapToGlobal(p), p);
    QApplication::sendEvent(w, &move);
    QMouseEvent mm(QEvent::MouseMove, p, w->mapToGlobal(p), Qt::NoButton, Qt::NoButton, Qt::NoModifier);
    QApplication::sendEvent(w, &mm);
    settle();
}

static void unhover(QWidget*)
{
    if (awayFrom)
        QTest::mouseMove(awayFrom, QPoint(1, 1));
    settle();
}

static void press(QWidget* w, QPoint p)
{
    QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, p);
    settle();
}

static void release(QWidget* w, QPoint p)
{
    QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, p);
    settle();
}

// The bounding box of the pixels that differ between two pictures.
static QRect diffBox(const QImage& a, const QImage& b)
{
    QRect box;
    for (int y = 0; y < std::min(a.height(), b.height()); ++y)
        for (int x = 0; x < std::min(a.width(), b.width()); ++x)
            if (a.pixel(x, y) != b.pixel(x, y))
                box |= QRect(x, y, 1, 1);
    return box;
}

// A host window with the theme's QWidget background around one control.
struct Host
{
    QWidget box;
    QVBoxLayout* v;
    Host(QWidget* w, QSize size)
    {
        v = new QVBoxLayout(&box);
        v->setContentsMargins(6, 6, 6, 6);
        v->addWidget(w);
        w->setFixedSize(size);
        box.move(200, 200);
        box.show();
        box.activateWindow();
        (void)QTest::qWaitForWindowExposed(&box);
        awayFrom = &box;
        unhover(nullptr);
    }
    ~Host() { awayFrom = nullptr; }
    QImage grab() { return box.grab().toImage(); }
};

// A whole-widget control: QPushButton, QToolButton, QComboBox, QSpinBox,
// QLineEdit. Keyboard focus is kept off it (item 385 covers focus).
template <typename W>
static void whole(const char* kind, W* w, QSize size, bool checkable, bool pressable, int textCut = 0)
{
    Strip strip{kind};
    w->setFocusPolicy(Qt::NoFocus);
    Host host(w, size);
    QRect r = w->geometry();
    QPoint mid(w->width() / 2, w->height() / 2);
    auto shot = [&](const char* state) {
        w->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(r.adjusted(-2, -2, 2, 2)));
        // textCut leaves out the drop-down/arrow buttons at the right.
        print(QString("%1.%2").arg(kind, state), sample(img, r, 3, textCut));
    };
    shot("normal");
    hover(w, mid);
    shot("hover");
    if (pressable)
    {
        press(w, mid);
        shot("pressed");
        release(w, mid);
    }
    unhover(w);
    // A combo box with its list open is `:on` (Curve and Light style
    // `QComboBox:!editable:on`).
    if constexpr (std::is_same_v<W, QComboBox>)
    {
        w->showPopup();
        settle();
        shot("open");
        w->hidePopup();
        settle();
    }
    if (checkable)
    {
        if constexpr (std::is_base_of_v<QAbstractButton, W>)
        {
            w->setCheckable(true);
            w->setChecked(true);
            shot("checked");
            hover(w, mid);
            shot("checked_hover");
            unhover(w);
            w->setChecked(false);
        }
    }
    w->setEnabled(false);
    shot("disabled");
    hover(w, mid);
    shot("disabled_hover");
    unhover(w);
    w->setEnabled(true);
}

// A check box or radio button: the indicator, and the text beside it.
template <typename W>
static void indicator(const char* kind, W* w)
{
    Strip strip{kind};
    w->setText("Loop");
    w->setFocusPolicy(Qt::NoFocus);
    Host host(w, QSize(80, 22));
    QStyleOptionButton opt;
    opt.initFrom(w);
    QRect ind = w->style()->subElementRect(
        std::is_same_v<W, QCheckBox> ? QStyle::SE_CheckBoxIndicator : QStyle::SE_RadioButtonIndicator, &opt, w);
    QRect r = ind.translated(w->pos());
    QRect label = QRect(r.right() + 4, w->y(), w->width() - ind.width() - 4, w->height());
    printf("%s.indicator_rect %d %d %d %d\n", kind, ind.x(), ind.y(), ind.width(), ind.height());
    QPoint mid = ind.center();
    auto shot = [&](const QString& state) {
        w->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(w->geometry().adjusted(-2, -2, 2, 2)));
        // The indicator: bg 2 px in from its left edge, text = the tick.
        print(QString("%1.%2").arg(kind, state), sample(img, r, 2));
        Sample t = sample(img, label, label.width() - 3);
        printf("%s.%s label %d %d %d\n", kind, state.toLatin1().constData(), qRed(t.text), qGreen(t.text),
               qBlue(t.text));
    };
    for (bool checked : {false, true})
    {
        w->setChecked(checked);
        QString c = checked ? "checked" : "unchecked";
        shot(c + "_normal");
        hover(w, mid);
        shot(c + "_hover");
        // Held down but not released: the check state stays.
        press(w, mid);
        shot(c + "_pressed");
        // Release outside so the click does not toggle it.
        QTest::mouseMove(w, QPoint(w->width() + 4, mid.y()));
        release(w, QPoint(w->width() + 4, mid.y()));
        w->setChecked(checked);
        unhover(w);
        w->setEnabled(false);
        shot(c + "_disabled");
        w->setEnabled(true);
    }
}

static void spinButtons()
{
    Strip strip{"spin_button"};
    QSpinBox* s = new QSpinBox;
    s->setRange(0, 100);
    s->setValue(50);
    s->setFocusPolicy(Qt::NoFocus);
    Host host(s, QSize(80, 22));
    QStyleOptionSpinBox opt;
    opt.initFrom(s);
    opt.subControls = QStyle::SC_SpinBoxUp | QStyle::SC_SpinBoxDown | QStyle::SC_SpinBoxFrame | QStyle::SC_SpinBoxEditField;
    opt.stepEnabled = QAbstractSpinBox::StepUpEnabled | QAbstractSpinBox::StepDownEnabled;
    QRect up = s->style()->subControlRect(QStyle::CC_SpinBox, &opt, QStyle::SC_SpinBoxUp, s);
    QRect r = up.translated(s->pos());
    printf("spin_button.up_rect %d %d %d %d\n", up.x(), up.y(), up.width(), up.height());
    auto shot = [&](const char* state) {
        s->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(s->geometry().adjusted(-2, -2, 2, 2)));
        print(QString("spin_button.%1").arg(state), sample(img, r, 3));
    };
    shot("normal");
    hover(s, up.center());
    shot("hover");
    press(s, up.center());
    shot("pressed");
    release(s, up.center());
    unhover(s);
    s->setEnabled(false);
    shot("disabled");
}

static void tabs()
{
    Strip strip{"tab"};
    QTabBar* bar = new QTabBar;
    bar->addTab("Library");
    bar->addTab("Inspector");
    bar->addTab("Rundown");
    bar->setCurrentIndex(0);
    Host host(bar, QSize(260, 30));
    bar->setFixedSize(bar->sizeHint());
    settle();
    auto shot = [&](const char* state, int i) {
        bar->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(bar->geometry().adjusted(-2, -2, 2, 2)));
        print(QString("tab.%1").arg(state), sample(img, bar->tabRect(i).translated(bar->pos())));
    };
    shot("selected", 0);
    shot("normal", 1);
    hover(bar, bar->tabRect(1).center());
    shot("hover", 1);
    hover(bar, bar->tabRect(0).center());
    shot("selected_hover", 0);
    unhover(bar);
    bar->setTabEnabled(2, false);
    shot("disabled", 2);
    bar->setTabEnabled(2, true);
    bar->setEnabled(false);
    shot("selected_disabled", 0);
}

static void toolBox()
{
    Strip strip{"toolbox_tab"};
    QToolBox* box = new QToolBox;
    box->addItem(new QLabel("one"), "Servers");
    box->addItem(new QLabel("two"), "Channels");
    box->addItem(new QLabel("three"), "Layers");
    box->setCurrentIndex(0);
    Host host(box, QSize(200, 160));
    QList<QAbstractButton*> buttons;
    for (QObject* o : box->children())
        if (o->inherits("QAbstractButton"))
            buttons << static_cast<QAbstractButton*>(o);
    std::sort(buttons.begin(), buttons.end(), [](QAbstractButton* a, QAbstractButton* b) { return a->y() < b->y(); });
    auto shot = [&](const char* state, int i) {
        QAbstractButton* b = buttons[i];
        b->update();
        settle();
        QImage img = host.grab();
        QRect r(b->mapTo(&host.box, QPoint(0, 0)), b->size());
        strip.add(img.copy(r.adjusted(-2, -2, 2, 2)));
        print(QString("toolbox_tab.%1").arg(state), sample(img, r));
    };
    shot("selected", 0);
    shot("normal", 1);
    hover(buttons[1], QPoint(buttons[1]->width() / 2, buttons[1]->height() / 2));
    shot("hover", 1);
    unhover(buttons[1]);
    box->setItemEnabled(2, false);
    shot("disabled", 2);
    box->setItemEnabled(2, true);
    box->setEnabled(false);
    shot("selected_disabled", 0);
}

static void menu()
{
    Strip strip{"menu_item"};
    QMenu m;
    QAction* a = m.addAction("Play");
    QAction* b = m.addAction("Stop");
    QAction* c = m.addAction("Loop");
    c->setCheckable(true);
    c->setChecked(true);
    QAction* d = m.addAction("Clear");
    d->setEnabled(false);
    m.popup(QPoint(20, 20));
    settle();
    auto shot = [&](const char* state, QAction* act) {
        m.update();
        settle();
        QImage img = m.grab().toImage();
        strip.add(img);
        print(QString("menu_item.%1").arg(state), sample(img, m.actionGeometry(act), 3));
    };
    shot("normal", b);
    m.setActiveAction(a);
    shot("selected", a);
    shot("checked", c);
    m.setActiveAction(c);
    shot("checked_selected", c);
    shot("disabled", d);
    m.setActiveAction(d);
    shot("disabled_selected", d);
    m.hide();
}

static void menuBar()
{
    Strip strip{"menubar_item"};
    QMenuBar* bar = new QMenuBar;
    bar->setNativeMenuBar(false);
    QMenu* file = bar->addMenu("File");
    file->addAction("Open");
    QMenu* edit = bar->addMenu("Edit");
    edit->addAction("Undo");
    QMenu* view = bar->addMenu("View");
    view->addAction("Zoom");
    view->menuAction()->setEnabled(false);
    Host host(bar, QSize(200, 24));
    auto shot = [&](const char* state, QMenu* which) {
        bar->update();
        settle();
        QImage img = host.grab();
        QRect r = bar->actionGeometry(which->menuAction()).translated(bar->pos());
        strip.add(img.copy(bar->geometry().adjusted(-2, -2, 2, 2)));
        print(QString("menubar_item.%1").arg(state), sample(img, r));
    };
    shot("normal", edit);
    QRect er = bar->actionGeometry(edit->menuAction());
    hover(bar, er.center());
    shot("hover", edit);
    hover(bar, bar->actionGeometry(view->menuAction()).center());
    shot("disabled_hover", view);
    unhover(bar);
    shot("disabled", view);
}

static void header()
{
    Strip strip{"header_section"};
    QTableWidget* table = new QTableWidget(2, 3);
    table->setHorizontalHeaderLabels({"Name", "Type", "Size"});
    Host host(table, QSize(420, 90));
    QHeaderView* h = table->horizontalHeader();
    auto shot = [&](const char* state, int i) {
        h->viewport()->update();
        h->update();
        settle();
        QImage img = host.grab();
        QRect r(h->mapTo(&host.box, QPoint(h->sectionViewportPosition(i), 0)), QSize(h->sectionSize(i), h->height()));
        strip.add(img.copy(r.adjusted(-2, -2, 2, 2)));
        print(QString("header_section.%1").arg(state), sample(img, r));
    };
    shot("normal", 1);
    QPoint p(h->sectionViewportPosition(1) + h->sectionSize(1) / 2, h->height() / 2);
    hover(h->viewport(), p);
    shot("hover", 1);
    press(h->viewport(), p);
    shot("pressed", 1);
    release(h->viewport(), p);
    unhover(h->viewport());
    // Section 1 is now the clicked (selected) column: show another one.
    table->setEnabled(false);
    shot("disabled", 2);
}

static void slider()
{
    Strip strip{"slider_handle"};
    QSlider* s = new QSlider(Qt::Horizontal);
    s->setRange(0, 100);
    s->setValue(50);
    s->setFocusPolicy(Qt::NoFocus);
    Host host(s, QSize(160, 22));
    QStyleOptionSlider opt;
    opt.initFrom(s);
    opt.orientation = Qt::Horizontal;
    opt.minimum = 0;
    opt.maximum = 100;
    opt.sliderPosition = 50;
    opt.sliderValue = 50;
    opt.subControls = QStyle::SC_SliderGroove | QStyle::SC_SliderHandle;
    QRect handle = s->style()->subControlRect(QStyle::CC_Slider, &opt, QStyle::SC_SliderHandle, s);
    // The handle as drawn: what changes between a plain and a disabled
    // slider (every theme makes the disabled handle transparent).
    s->update();
    settle();
    QImage plain = host.grab();
    s->setEnabled(false);
    settle();
    QImage off = host.grab();
    s->setEnabled(true);
    settle();
    QRect r = diffBox(plain, off) & s->geometry();
    if (r.isEmpty())
        r = handle.translated(s->pos());
    else
    {
        // That is the part over the groove: grow it to the handle's border
        // (the column left of it), up and down while the border goes on.
        int x = r.left() - 1, cy = r.center().y();
        QRgb line = plain.pixel(x, cy);
        int top = cy, bottom = cy;
        while (top > s->y() && plain.pixel(x, top - 1) == line)
            --top;
        while (bottom < s->y() + s->height() - 1 && plain.pixel(x, bottom + 1) == line)
            ++bottom;
        r = QRect(QPoint(x, top), QPoint(r.right() + 1, bottom));
    }
    printf("slider_handle.rect %d %d %d %d\n", r.x() - s->x(), r.y() - s->y(), r.width(), r.height());
    auto shot = [&](const char* state) {
        s->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(s->geometry().adjusted(-2, -2, 2, 2)));
        // bg: inside the handle above the groove; border: its top edge.
        Sample m = sample(img, QRect(r.left(), r.top(), r.width(), 6), r.width() / 2);
        m.bg = img.pixel(r.center().x(), r.top() + 2);
        m.height = r.height();
        m.bgRow = 2;
        print(QString("slider_handle.%1").arg(state), m);
    };
    QPoint mid = r.center() - s->pos();
    shot("normal");
    hover(s, mid);
    shot("hover");
    press(s, mid);
    shot("pressed");
    release(s, mid);
    unhover(s);
    s->setEnabled(false);
    shot("disabled");
}

static void link()
{
    Strip strip{"link"};
    QLabel* l = new QLabel("<a href=\"https://casparcg.com\">casparcg.com</a>");
    Host host(l, QSize(120, 20));
    auto shot = [&](const char* state) {
        l->update();
        settle();
        QImage img = host.grab();
        strip.add(img.copy(l->geometry().adjusted(-2, -2, 2, 2)));
        print(QString("link.%1").arg(state), sample(img, l->geometry(), l->width() - 3));
    };
    shot("normal");
    hover(l, QPoint(20, l->height() / 2));
    shot("hover");
    unhover(l);
    l->setEnabled(false);
    shot("disabled");
    QLabel* plain = new QLabel("Channel");
    host.v->addWidget(plain);
    plain->setFixedSize(120, 20);
    settle();
    QImage img = host.grab();
    print("label.normal", sample(img, plain->geometry(), plain->width() - 3));
    plain->setEnabled(false);
    settle();
    img = host.grab();
    print("label.disabled", sample(img, plain->geometry(), plain->width() - 3));
}

int main(int argc, char** argv)
{
    if (argc < 4)
    {
        fprintf(stderr, "usage: states_oracle <client src> <Theme> <png dir>\n");
        return 2;
    }
    QString src = argv[1];
    themeName = argv[2];
    outDir = argv[3];
    QApplication app(argc, argv);
    // The client's images (ticks, arrows), as the .qrc compiled by build.sh.
    if (argc > 4)
        QResource::registerResource(argv[4]);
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
    {
        QWidget probe;
        probe.resize(10, 10);
        probe.show();
        settle();
        QRgb p = probe.grab().toImage().pixel(5, 5);
        printf("window %d %d %d\n", qRed(p), qGreen(p), qBlue(p));
    }
    whole("push_button", new QPushButton("Play"), QSize(80, 23), true, true);
    {
        QToolButton* t = new QToolButton;
        t->setText("Mix");
        whole("tool_button", t, QSize(40, 22), true, true);
    }
    {
        QComboBox* c = new QComboBox;
        c->addItem("Mix");
        whole("combo_box", c, QSize(100, 22), false, false, 20);
    }
    {
        QSpinBox* s = new QSpinBox;
        s->setRange(0, 100);
        s->setValue(50);
        whole("spin_box", s, QSize(80, 22), false, false, 20);
    }
    whole("line_edit", new QLineEdit("Filter"), QSize(100, 22), false, false);
    indicator("check_box", new QCheckBox);
    indicator("radio_button", new QRadioButton);
    spinButtons();
    tabs();
    toolBox();
    menu();
    menuBar();
    header();
    slider();
    link();
    return 0;
}
