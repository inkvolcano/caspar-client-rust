// Settings tooltip oracle (work item 402): the original SettingsDialog, built
// from the client's own sources, opened on a new database. For every input,
// the label beside it and every button, it prints the tooltip Qt would show
// on hover: the widget's own, else the nearest parent's (a QHelpEvent goes up
// until a widget has a tooltip), skipping widgets transparent for the mouse,
// and whether the widget is enabled (Qt shows tooltips on disabled widgets
// too).
//
// crates/caspar-ui/tests/settings_window.rs (settings_tooltips_match_the_original)
// hovers the same widgets in the Rust window and compares.
//
//   settings_tooltips > settings_tooltips.golden
//
// Built by oracle/tooltips/build.sh with the settings window oracle's helpers.

#define main settings_window_oracle_main
#include "../settings_window/settings_window_oracle.cpp"
#undef main

#include <QtWidgets/QAbstractButton>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QToolButton>

// What a hover over `w` shows.
static QString shownTip(QWidget* w)
{
    for (QWidget* p = w; p != nullptr; p = p->parentWidget())
    {
        if (p->testAttribute(Qt::WA_TransparentForMouseEvents) && p != w)
            continue;
        if (p == w && p->testAttribute(Qt::WA_TransparentForMouseEvents))
            continue;
        if (!p->toolTip().isEmpty())
            return p->toolTip();
        if (p->isWindow())
            break;
    }
    return QString();
}

// The label widget `labelOf` read the text from: the closest QLabel with that
// text on the same page.
static QLabel* labelWidget(QWidget* page, QWidget* w, const QString& text)
{
    QLabel* best = nullptr;
    int distance = 1 << 30;
    const QPoint at = w->mapTo(page, QPoint(0, w->height() / 2));
    for (QLabel* l : page->findChildren<QLabel*>())
    {
        if (plain(l->text()) != text)
            continue;
        const QPoint lp = l->mapTo(page, QPoint(l->width(), l->height() / 2));
        const int d = qAbs(lp.y() - at.y()) * 4 + qAbs(at.x() - lp.x());
        if (d < distance)
        {
            distance = d;
            best = l;
        }
    }
    return best;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    const QString folder = QDir::homePath() + "/.CasparCG/Client";
    QDir().mkpath(folder);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(folder + "/Database.s3db");
    database.open();
    DatabaseManager::getInstance().initialize();
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    SettingsDialog* dialog = new SettingsDialog(nullptr);
    dialog->resize(900, 700);
    dialog->show();
    QCoreApplication::processEvents();

    printf("# section | part | group | label | kind | enabled | tooltip | label tooltip\n");
    for (const Input& in : inputsOf(dialog))
    {
        showPart(dialog, in);
        QCoreApplication::processEvents();
        if (!in.widget->isVisibleTo(dialog))
            continue;
        QWidget* page = dialog->sectionStack->currentWidget();
        QLabel* label = in.kind == "check" || in.kind == "radio" ? nullptr : labelWidget(page, in.widget, in.label);
        printf("%s | %s | %s | %s | %s | %s | %s | %s\n", qPrintable(esc(in.section)), qPrintable(esc(in.part)),
               qPrintable(esc(in.group)), qPrintable(esc(in.label)), qPrintable(in.kind),
               in.widget->isEnabled() ? "enabled" : "disabled", qPrintable(esc(shownTip(in.widget))),
               label != nullptr ? qPrintable(esc(shownTip(label))) : "-");
    }

    // Buttons (not check boxes or radio buttons): by their text.
    for (int i = 0; i < dialog->sectionStack->count(); i++)
    {
        QWidget* page = dialog->sectionStack->widget(i);
        const QString section = dialog->sectionList->item(i)->text();
        dialog->sectionList->setCurrentRow(i);
        dialog->sectionStack->setCurrentIndex(i);
        QTabWidget* tabs = qobject_cast<QTabWidget*>(page);
        for (QAbstractButton* b : page->findChildren<QAbstractButton*>())
        {
            if (qobject_cast<QCheckBox*>(b) != nullptr || qobject_cast<QRadioButton*>(b) != nullptr)
                continue;
            QString part = section;
            if (tabs != nullptr)
            {
                for (int t = 0; t < tabs->count(); t++)
                {
                    if (tabs->widget(t)->isAncestorOf(b))
                    {
                        part = tabs->tabText(t);
                        tabs->setCurrentIndex(t);
                    }
                }
            }
            QCoreApplication::processEvents();
            if (!b->isVisibleTo(dialog) || plain(b->text()).isEmpty())
                continue;
            printf("%s | %s | %s | %s | button | %s | %s | -\n", qPrintable(esc(section)), qPrintable(esc(part)),
                   qPrintable(esc(groupOf(b))), qPrintable(esc(plain(b->text()))),
                   b->isEnabled() ? "enabled" : "disabled", qPrintable(esc(shownTip(b))));
        }
    }
    delete dialog;
    return 0;
}
