// Prints what the original client paints, for crates/caspar-ui/src/theme:
//
//   theme_oracle hsl                      QColor::fromHslF over a grid
//   theme_oracle channels                 ChannelColor / ChannelBadge from Global.h
//   theme_oracle semantic                 every Color:: constant in Global.h
//   theme_oracle paint <src> <Theme> <png>
//       applies <src>/Widgets/Stylesheets/<Theme>/{Default,Extended,Linux}.css
//       and the Open Sans faces exactly as Shell/Main.cpp does, renders a set of
//       widgets offscreen and prints the colour Qt painted at a known pixel of
//       each; also writes a gallery PNG for side-by-side comparison.
//
// Global.h and ChannelBadge.h are the original headers, unmodified.

#include "Global.h"
#include "ChannelBadge.h"

#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QImage>
#include <QtGui/QPainter>
#include <QtWidgets/QApplication>
#include <QtWidgets/QDialog>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMenu>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QTabBar>
#include <QtWidgets/QTreeWidget>
#include <QtWidgets/QVBoxLayout>
#include <QtWidgets/QHBoxLayout>
#include <QtWidgets/QLabel>

#include <cstdio>
#include <cstring>

static void hsl()
{
    // Hues as the client computes them (degrees / 360.0), and a spread of
    // saturations and lightnesses including the defaults and the caps.
    const double sats[] = {0.0, 0.2, 0.5, 0.65, 0.85, 1.0};
    const double lights[] = {0.0, 0.1, 0.3, 0.45, 0.5, 0.65, 0.9, 1.0};
    for (int i = 0; i <= 72; ++i)
    {
        double h = (i * 5.0) / 360.0;
        for (double s : sats)
            for (double l : lights)
            {
                QColor c = QColor::fromHslF(h, s, l);
                printf("%.17g %.17g %.17g %d %d %d\n", h, s, l, c.red(), c.green(), c.blue());
            }
    }
}

static void channels()
{
    struct Setting { double angle, offset, sat, light; };
    const Setting settings[] = {
        {ChannelColor::DEFAULT_ANGLE, ChannelColor::DEFAULT_OFFSET, ChannelColor::DEFAULT_SATURATION, ChannelColor::DEFAULT_LIGHTNESS},
        {90.0, 0.0, 0.5, 0.2},
        {100.0, 50.0, 0.95, 0.45},
        {222.5, 359.9, 1.0, 0.5},
    };
    for (const Setting& s : settings)
    {
        ChannelColor::setAngle(s.angle);
        ChannelColor::setOffset(s.offset);
        ChannelColor::setSaturation(s.sat);
        ChannelColor::setLightness(s.light);
        for (int ch = 0; ch < 64; ++ch)
        {
            QColor badge = QColor::fromHslF(ChannelColor::hue(ch) / 360.0, ChannelColor::saturation(), ChannelColor::lightness());
            QColor active = QColor::fromHslF(ChannelColor::hue(ch) / 360.0, ChannelColor::activeSaturation(), ChannelColor::activeLightness());
            printf("%.17g %.17g %.17g %.17g %d %.17g %s %s\n", s.angle, s.offset, s.sat, s.light, ch,
                   ChannelColor::hue(ch), qPrintable(badge.name()), qPrintable(active.name()));
            printf("style %d %s\n", ch, qPrintable(ChannelBadge::style(ch, ch % 2 == 1)));
        }
    }
}

#define C(name) printf("%s=%s\n", #name, qPrintable(Color::name));
static void semantic()
{
    C(DEFAULT_ACTIVE_COLOR) C(DEFAULT_CONSUMER_COLOR) C(DEFAULT_GPI_COLOR) C(DEFAULT_GROUP_COLOR)
    C(DEFAULT_AUDIO_COLOR) C(DEFAULT_STILL_COLOR) C(DEFAULT_MOVIE_COLOR) C(DEFAULT_PRINT_COLOR)
    C(DEFAULT_CLEAR_OUTPUT_COLOR) C(DEFAULT_COLOR_PRODUCER_COLOR) C(DEFAULT_MIXER_COLOR) C(DEFAULT_HTTP_COLOR)
    C(DEFAULT_PRODUCER_COLOR) C(DEFAULT_TEMPLATE_COLOR) C(DEFAULT_SEPARATOR_COLOR) C(DEFAULT_AUTOPLAYGATEWAY_COLOR)
    C(DEFAULT_FOCUSGATEWAY_COLOR) C(DEFAULT_COMMANDGATEWAY_COLOR) C(DEFAULT_STORED_DATA_COLOR)
    C(DEFAULT_SHELLCOMMAND_COLOR) C(DEFAULT_TRANSPARENT_COLOR)
    C(BRIGHT_RED_COLOR) C(DARK_RED_COLOR) C(SOFT_RED_COLOR) C(ROSE_COLOR)
    C(ORANGE_COLOR) C(BURNT_ORANGE_COLOR) C(PEACH_COLOR)
    C(GOLD_COLOR) C(YELLOW_COLOR) C(AMBER_COLOR)
    C(GREEN_COLOR) C(DARK_GREEN_COLOR) C(LIME_COLOR) C(OLIVE_COLOR) C(TEAL_COLOR) C(MINT_COLOR)
    C(BLUE_COLOR) C(DARK_BLUE_COLOR) C(LIGHT_BLUE_COLOR) C(SKY_BLUE_COLOR) C(NAVY_COLOR) C(CYAN_COLOR)
    C(PURPLE_COLOR) C(DARK_PURPLE_COLOR) C(LAVENDER_COLOR) C(MAGENTA_COLOR)
    C(BROWN_COLOR) C(WARM_GRAY_COLOR) C(COOL_GRAY_COLOR) C(CHARCOAL_COLOR)
    printf("Stylesheet::DEFAULT_BORDER_COLOR=%s\n", qPrintable(Stylesheet::DEFAULT_BORDER_COLOR));
}

static QString readAll(const QString& path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly))
        return QString();
    QTextStream s(&f);
    return s.readAll();
}

static void sample(const char* field, QWidget* w, QPoint at)
{
    w->ensurePolished();
    QImage img = w->grab().toImage();
    QRgb p = img.pixel(at);
    printf("%s %d %d %d\n", field, qRed(p), qGreen(p), qBlue(p));
}

static int paint(int argc, char** argv)
{
    QString src = argv[2];
    QString theme = argv[3];
    QApplication app(argc, argv);

    // Shell/Main.cpp loadFonts + loadStyleSheets, Linux branch, FontSize 12.
    for (const char* face : {"Bold", "BoldItalic", "ExtraBold", "ExtraBoldItalic", "Italic", "Light",
                             "LightItalic", "Regular", "Semibold", "SemiboldItalic"})
        QFontDatabase::addApplicationFont(QString("%1/Shell/Fonts/OpenSans-%2.ttf").arg(src, face));
    app.setFont(QFont("Open Sans"));
    QString dir = QString("%1/Widgets/Stylesheets/%2/").arg(src, theme);
    QString sheet = readAll(dir + "Default.css") + readAll(dir + "Extended.css") + readAll(dir + "Linux.css");
    sheet += QString("\nQWidget { font-size: %1px; }").arg(12);
    app.setStyleSheet(sheet);

    QWidget window;
    window.resize(60, 40);
    sample("window", &window, QPoint(30, 20));

    QDialog dialog;
    dialog.resize(60, 40);
    sample("dialog", &dialog, QPoint(30, 20));

    QTreeWidget tree;
    tree.setHeaderHidden(true);
    tree.resize(200, 120);
    auto* item = new QTreeWidgetItem(QStringList() << "");
    tree.addTopLevelItem(item);
    tree.show();
    item->setSelected(true);
    tree.setCurrentItem(item);
    QRect row = tree.visualItemRect(item);
    QPoint rowPoint = tree.viewport()->mapTo(&tree, QPoint(row.right() - 10, row.center().y()));
    sample("selection", &tree, rowPoint);
    sample("base", &tree, QPoint(100, 100));
    tree.hide();

    QLineEdit edit;
    edit.resize(120, 24);
    sample("line_edit", &edit, QPoint(60, 12));

    QPushButton button;
    button.resize(80, 22);
    sample("button", &button, QPoint(40, 11));

    QTabBar tabs;
    tabs.addTab("     ");
    tabs.addTab("     ");
    tabs.setCurrentIndex(0);
    tabs.resize(tabs.sizeHint());
    tabs.show();
    QRect t0 = tabs.tabRect(0), t1 = tabs.tabRect(1);
    sample("tab_selected", &tabs, QPoint(t0.center().x(), t0.center().y()));
    sample("tab", &tabs, QPoint(t1.center().x(), t1.center().y()));
    tabs.hide();

    QMenu menu;
    menu.addAction("");
    menu.resize(120, 40);
    sample("menu", &menu, QPoint(110, menu.height() / 2));

    QScrollBar bar(Qt::Vertical);
    bar.setRange(0, 10);
    bar.setPageStep(10);
    bar.resize(16, 200);
    sample("scroll_handle", &bar, QPoint(8, 60));

    // A gallery for eyes: a tab bar, a tree with a selected row, a button,
    // a line edit and a label, at FontSize 12.
    QWidget gallery;
    gallery.setObjectName("gallery");
    auto* v = new QVBoxLayout(&gallery);
    auto* gtabs = new QTabBar;
    gtabs->addTab("Library");
    gtabs->addTab("Inspector");
    v->addWidget(gtabs);
    auto* gtree = new QTreeWidget;
    gtree->setHeaderHidden(true);
    for (const char* name : {"AMB", "CG1080i50", "GO1080p25", "SPLIT"})
        gtree->addTopLevelItem(new QTreeWidgetItem(QStringList() << name));
    v->addWidget(gtree);
    auto* h = new QHBoxLayout;
    auto* gedit = new QLineEdit("Filter");
    h->addWidget(gedit);
    h->addWidget(new QPushButton("Refresh"));
    v->addLayout(h);
    v->addWidget(new QLabel("Open Sans 12px: The quick brown fox 0123456789"));
    gallery.resize(360, 240);
    gallery.show();
    gtree->topLevelItem(1)->setSelected(true);
    gallery.grab().save(argv[4]);
    return 0;
}

int main(int argc, char** argv)
{
    if (argc >= 2 && !strcmp(argv[1], "hsl")) { hsl(); return 0; }
    if (argc >= 2 && !strcmp(argv[1], "channels")) { channels(); return 0; }
    if (argc >= 2 && !strcmp(argv[1], "semantic")) { semantic(); return 0; }
    if (argc >= 5 && !strcmp(argv[1], "paint")) return paint(argc, argv);
    fprintf(stderr, "usage: theme_oracle hsl|channels|semantic|paint <src> <Theme> <png>\n");
    return 2;
}
