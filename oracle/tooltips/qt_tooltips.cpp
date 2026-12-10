// Qt tooltip facts (work item 402), with no client code: what a hover shows
// on enabled and disabled widgets, children without a tooltip, widgets
// transparent for the mouse and menu entries; where the tooltip goes and
// how Fusion paints it under each theme's stylesheets. Run offscreen:
//
//   qt_tooltips <client>/src/Widgets/Stylesheets > qt_tooltips.golden
//
// caspar-common's tool_tip tests read the golden file.

#include <QtTest/QtTest>
#include <QtWidgets>

static void wait(int ms)
{
    QElapsedTimer t;
    t.start();
    while (t.elapsed() < ms)
        QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
}

static QString tip()
{
    return QToolTip::isVisible() ? QToolTip::text() : QString("-");
}

// Rests the pointer on `w` long enough for the wake-up delay.
static void hover(QWidget* w, int ms = 900)
{
    QToolTip::hideText();
    wait(50);
    const QPoint p = w->mapTo(w->window(), QPoint(5, 5));
    QTest::mouseMove(w->window(), p + QPoint(1, 0));
    wait(20);
    QTest::mouseMove(w->window(), p);
    wait(ms);
}

static QWidget* tipLabel()
{
    for (QWidget* w : QApplication::topLevelWidgets())
    {
        if (w->inherits("QTipLabel") && w->isVisible())
            return w;
    }
    return nullptr;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    const QString sheets = argc > 1 ? argv[1] : QString();
    printf("style %s\n", qPrintable(app.style()->name()));
    printf("wake_up_delay_ms %d\n", app.style()->styleHint(QStyle::SH_ToolTip_WakeUpDelay));
    printf("fall_asleep_ms %d\n", app.style()->styleHint(QStyle::SH_ToolTip_FallAsleepDelay));

    QMainWindow window;
    QWidget central;
    window.setCentralWidget(&central);
    window.statusBar()->hide();
    auto* layout = new QVBoxLayout(&central);
    auto* enabled = new QPushButton("enabled");
    enabled->setToolTip("enabled tip");
    layout->addWidget(enabled);
    auto* disabled = new QPushButton("disabled");
    disabled->setToolTip("disabled tip");
    disabled->setEnabled(false);
    layout->addWidget(disabled);
    auto* box = new QGroupBox("box");
    box->setToolTip("parent tip");
    auto* boxLayout = new QVBoxLayout(box);
    auto* child = new QLabel("child");
    boxLayout->addWidget(child);
    auto* see = new QLabel("transparent");
    see->setToolTip("transparent tip");
    see->setAttribute(Qt::WA_TransparentForMouseEvents);
    boxLayout->addWidget(see);
    layout->addWidget(box);
    QMenu* menu = window.menuBar()->addMenu("Menu");
    QAction* action = menu->addAction("Action");
    action->setToolTip("action tip");
    action->setStatusTip("action status tip");
    window.resize(400, 400);
    window.show();
    if (!QTest::qWaitForWindowExposed(&window))
        return 1;
    wait(200);

    hover(enabled, 600);
    printf("enabled_at_600ms %s\n", qPrintable(tip()));
    wait(300);
    printf("enabled_at_900ms %s\n", qPrintable(tip()));
    const QPoint cursor = enabled->mapToGlobal(QPoint(5, 5));
    if (QWidget* label = tipLabel())
        printf("offset_from_pointer %d %d\n", label->x() - cursor.x(), label->y() - cursor.y());
    hover(disabled);
    printf("disabled %s\n", qPrintable(tip()));
    hover(child);
    printf("child_without_tip %s\n", qPrintable(tip()));
    hover(see);
    printf("transparent_for_mouse %s\n", qPrintable(tip()));

    menu->popup(window.mapToGlobal(QPoint(0, 30)));
    if (!QTest::qWaitForWindowExposed(menu))
        return 1;
    wait(200);
    QToolTip::hideText();
    QTest::mouseMove(menu, menu->actionGeometry(action).center() + QPoint(1, 0));
    wait(20);
    QTest::mouseMove(menu, menu->actionGeometry(action).center());
    wait(900);
    printf("menu_action %s\n", qPrintable(tip()));
    printf("status_bar_visible %d\n", window.statusBar()->isVisible() ? 1 : 0);
    menu->hide();

    // The look, as each theme's stylesheets leave it (Fusion draws it).
    // FontSize in Settings appends `QWidget { font-size: Npx; }` (Main.cpp
    // loadStyleSheets); the stylesheets' own QToolTip size still wins.
    for (const QString& theme : {QString("Flat"), QString("Curve"), QString("Light")})
    {
        QString css;
        for (const QString& name : {QString("Default"), QString("Extended"), QString("Linux")})
        {
            QFile f(QString("%1/%2/%3.css").arg(sheets, theme, name));
            if (f.open(QFile::ReadOnly))
                css += QString::fromUtf8(f.readAll());
        }
        css += "\nQWidget { font-size: 12px; }";
        app.setStyleSheet(css);
        // Past the fall-asleep delay, so the tip is made anew.
        QToolTip::hideText();
        wait(2500);
        hover(enabled);
        QWidget* label = tipLabel();
        if (label == nullptr)
        {
            printf("look %s none\n", qPrintable(theme));
            continue;
        }
        const QImage image = label->grab().toImage();
        const QColor fill = image.pixelColor(2, 2);
        const QColor border = image.pixelColor(image.width() / 2, 0);
        QLabel* text = qobject_cast<QLabel*>(label);
        printf("look %s fill %s border %s text %s margin %d indent %d font_px %d\n", qPrintable(theme),
               qPrintable(fill.name()), qPrintable(border.name()),
               qPrintable(label->palette().color(QPalette::ToolTipText).name()), text->margin(), text->indent(),
               label->font().pixelSize());
    }
    return 0;
}
