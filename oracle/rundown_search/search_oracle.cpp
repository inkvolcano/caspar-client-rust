// The rundown search bar ("Find in all rundowns...") of the original client,
// driven by keys and clicks, writing what the operator sees after each step.
//
// The seven RundownWidget functions of the bar are cut out of the original
// RundownWidget.cpp unchanged (extract.py -> search_extract.inc) and compiled
// against stand-ins for the rundown widgets: a real QTreeWidget per tab
// (ExtendedSelection, itemsExpandable, no header, as RundownTreeWidget.ui)
// whose item widgets hold the row's LibraryModel label and name, in a real
// QTabWidget. Keys go through QTest to the focused widget, so QLineEdit,
// QShortcut and QPushButton decide as they do in the client.
//
// Reads a cases file (rundown_search.cases) and writes one line per step.

#include <QApplication>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QShortcut>
#include <QTabWidget>
#include <QTest>
#include <QTextStream>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>

#include <functional>

class LibraryModel
{
public:
    LibraryModel(const QString& label, const QString& name) : label(label), name(name) {}
    QString getLabel() const { return label; }
    QString getName() const { return name; }
    QString label;
    QString name;
};

class AbstractRundownWidget : public QWidget
{
public:
    AbstractRundownWidget(const QString& label, const QString& name) : model(label, name) {}
    LibraryModel* getLibraryModel() { return &model; }
    LibraryModel model;
};

class RundownTreeBaseWidget : public QTreeWidget
{
public:
    RundownTreeBaseWidget(QWidget* parent) : QTreeWidget(parent)
    {
        setObjectName("treeWidgetRundown");
        setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
        setSelectionMode(QAbstractItemView::ExtendedSelection);
        setRootIsDecorated(false);
        setItemsExpandable(true);
        setIndentation(20);
        setUniformRowHeights(false);
        header()->setVisible(false);
    }
};

class RundownTreeWidget : public QWidget
{
public:
    RundownTreeWidget()
    {
        auto* layout = new QVBoxLayout(this);
        layout->setContentsMargins(0, 0, 0, 0);
        tree = new RundownTreeBaseWidget(this);
        layout->addWidget(tree);
    }
    RundownTreeBaseWidget* treeWidget() { return tree; }
    RundownTreeBaseWidget* tree;
};

class RundownWidget : public QWidget
{
public:
    RundownWidget()
    {
        verticalLayout = new QVBoxLayout(this);
        verticalLayout->setContentsMargins(0, 0, 0, 0);
        tabWidgetRundown = new QTabWidget(this);
        verticalLayout->addWidget(tabWidgetRundown);
        focusedTabWidget = tabWidgetRundown;
        setupSearchBar();
    }

    // The original activates the pane's tabs and focuses its tree; one pane
    // here, so it is never called with another.
    void setFocusedPane(QTabWidget* pane) { focusedTabWidget = pane; }

    QVBoxLayout* verticalLayout = nullptr;
    QTabWidget* tabWidgetRundown = nullptr;
    QTabWidget* tabWidgetRundownSecondary = nullptr;
    QTabWidget* focusedTabWidget = nullptr;

    struct SearchResult {
        QTabWidget* pane;
        RundownTreeWidget* tab;
        QTreeWidgetItem* item;
    };
    QWidget* searchBar = nullptr;
    QLineEdit* searchLineEdit = nullptr;
    QLabel* searchCountLabel = nullptr;
    QPushButton* searchPrevButton = nullptr;
    QPushButton* searchNextButton = nullptr;
    QList<SearchResult> searchResults;
    int searchCurrentIndex = -1;

    void setupSearchBar();
    void navigateToSearchResult(int index);
    void showSearch();
    void hideSearch();
    void searchTextChanged(const QString& text);
    void searchNext();
    void searchPrev();
};

#include "search_extract.inc"

static QString labelOf(QTreeWidget* tree, QTreeWidgetItem* item)
{
    auto* w = dynamic_cast<AbstractRundownWidget*>(tree->itemWidget(item, 0));
    return w ? w->getLibraryModel()->getLabel() : QString("?");
}

struct Scene
{
    RundownWidget* rundown;
    QList<RundownTreeWidget*> tabs;
    QList<QString> tabNames;
    QWidget* other; // a widget outside the rundown that takes focus
    // MainWindow's panic clear (Settings: PanicDoubleEsc): an application
    // Esc shortcut on the window, counted when it fires.
    QShortcut* panic = nullptr;
    int panicFired = 0;

    RundownTreeWidget* currentTab() { return dynamic_cast<RundownTreeWidget*>(rundown->tabWidgetRundown->currentWidget()); }

    QString focusName()
    {
        QWidget* f = QApplication::focusWidget();
        if (f == nullptr) return "none";
        if (f == rundown->searchLineEdit) return "field";
        if (f == rundown->searchPrevButton) return "prev";
        if (f == rundown->searchNextButton) return "next";
        for (int i = 0; i < tabs.size(); i++)
            if (f == tabs[i]->tree) return "tree:" + tabNames[i];
        if (f == other) return "other";
        return "widget:" + QString(f->metaObject()->className());
    }

    QString state()
    {
        RundownTreeWidget* tab = currentTab();
        QTreeWidget* tree = tab->tree;
        QString current = tree->currentItem() ? labelOf(tree, tree->currentItem()) : "-";
        QStringList selected;
        std::function<void(QTreeWidgetItem*)> walk = [&](QTreeWidgetItem* parent) {
            for (int i = 0; i < parent->childCount(); i++) {
                QTreeWidgetItem* item = parent->child(i);
                if (item->isSelected()) selected << labelOf(tree, item);
                walk(item);
            }
        };
        walk(tree->invisibleRootItem());
        QStringList expanded;
        for (int t = 0; t < tabs.size(); t++) {
            QTreeWidget* tr = tabs[t]->tree;
            for (int i = 0; i < tr->topLevelItemCount(); i++) {
                QTreeWidgetItem* item = tr->topLevelItem(i);
                if (item->childCount() > 0)
                    expanded << labelOf(tr, item) + (item->isExpanded() ? "+" : "-");
            }
        }
        QString line = QString("text=\"%1\" count=\"%2\" focus=%3 tab=%4 current=%5 selected=[%6] groups=[%7]")
            .arg(rundown->searchLineEdit->text(), rundown->searchCountLabel->text(), focusName(),
                 tabNames[rundown->tabWidgetRundown->currentIndex()], current, selected.join(","),
                 expanded.join(","));
        if (panic != nullptr)
            line += QString(" panic=%1").arg(panicFired);
        return line;
    }
};

static QTreeWidgetItem* addRow(QTreeWidget* tree, QTreeWidgetItem* parent, const QString& label, const QString& name)
{
    auto* item = parent ? new QTreeWidgetItem(parent) : new QTreeWidgetItem(tree);
    auto* w = new AbstractRundownWidget(label, name);
    w->setMinimumHeight(37);
    auto* l = new QHBoxLayout(w);
    l->addWidget(new QLabel(label, w));
    item->setSizeHint(0, QSize(100, 37));
    tree->setItemWidget(item, 0, w);
    return item;
}

static bool pressKeys(const QString& spec)
{
    // "Shift+Return", "Ctrl+F", "KP_Enter", "Esc", "Tab", "F3", "Down"...
    QStringList parts = spec.split('+');
    QString keyName = parts.takeLast();
    Qt::KeyboardModifiers mods;
    for (const QString& m : parts) {
        if (m == "Shift") mods |= Qt::ShiftModifier;
        else if (m == "Ctrl") mods |= Qt::ControlModifier;
        else if (m == "Alt") mods |= Qt::AltModifier;
        else return false;
    }
    static const QMap<QString, Qt::Key> keys = {
        {"Return", Qt::Key_Return}, {"Esc", Qt::Key_Escape}, {"Tab", Qt::Key_Tab},
        {"F3", Qt::Key_F3}, {"Down", Qt::Key_Down}, {"Up", Qt::Key_Up}, {"Space", Qt::Key_Space},
        {"F", Qt::Key_F}, {"G", Qt::Key_G}, {"Home", Qt::Key_Home},
    };
    Qt::Key key;
    if (keyName == "KP_Enter") { key = Qt::Key_Enter; mods |= Qt::KeypadModifier; }
    else if (keys.contains(keyName)) key = keys[keyName];
    else return false;
    QWidget* target = QApplication::focusWidget();
    if (target == nullptr) target = QApplication::activeWindow();
    QTest::keyClick(target, key, mods);
    return true;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    QTextStream in(stdin);
    QTextStream out(stdout);
    QString caseName;
    Scene* scene = nullptr;
    QWidget* window = nullptr;

    auto start = [&]() {
        delete window;
        window = new QWidget;
        window->resize(600, 300);
        auto* layout = new QHBoxLayout(window);
        scene = new Scene;
        scene->rundown = new RundownWidget;
        layout->addWidget(scene->rundown, 1);
        scene->other = new QLineEdit(window);
        scene->other->setObjectName("other");
        layout->addWidget(scene->other);

        // The fixture (keep in step with the Rust test's rundowns).
        auto* a = new RundownTreeWidget;
        QTreeWidget* t = a->tree;
        addRow(t, nullptr, "One", "AMB");
        addRow(t, nullptr, "Two", "CG1080I50");
        QTreeWidgetItem* group = addRow(t, nullptr, "Opening", "");
        addRow(t, group, "Intro", "GO1080P25");
        addRow(t, group, "Café", "cafe_loop");
        group->setExpanded(false);
        addRow(t, nullptr, "Three", "amb_loop");
        auto* b = new RundownTreeWidget;
        addRow(b->tree, nullptr, "Ending", "SPLIT");
        addRow(b->tree, nullptr, "STRASSE", "straße_bg");
        scene->rundown->tabWidgetRundown->addTab(a, "A");
        scene->rundown->tabWidgetRundown->addTab(b, "B");
        scene->tabs = {a, b};
        scene->tabNames = {"A", "B"};
        window->show();
        window->activateWindow();
        QTest::qWaitForWindowActive(window);
        a->tree->setCurrentItem(t->topLevelItem(0));
        a->tree->setFocus();
        QApplication::processEvents();
    };

    while (!in.atEnd()) {
        QString line = in.readLine();
        if (line.trimmed().isEmpty() || line.startsWith('#'))
            continue;
        if (line.startsWith("case ")) {
            caseName = line.mid(5);
            start();
            out << "case " << caseName << "\n";
            out << "  start: " << scene->state() << "\n";
            continue;
        }
        QString step = line.trimmed();
        bool ok = true;
        if (step.startsWith("type ")) {
            // Non-ASCII letters go as text, as a keyboard layout sends them.
            for (QChar ch : step.mid(5)) {
                QWidget* target = QApplication::focusWidget();
                if (ch.unicode() < 128)
                    QTest::keyClick(target, ch.toLatin1());
                else {
                    QTest::sendKeyEvent(QTest::Press, target, Qt::Key_unknown, QString(ch), Qt::NoModifier);
                    QTest::sendKeyEvent(QTest::Release, target, Qt::Key_unknown, QString(ch), Qt::NoModifier);
                }
            }
        } else if (step.startsWith("key ")) {
            ok = pressKeys(step.mid(4));
        } else if (step == "click next") {
            QTest::mouseClick(scene->rundown->searchNextButton, Qt::LeftButton);
        } else if (step == "click prev") {
            QTest::mouseClick(scene->rundown->searchPrevButton, Qt::LeftButton);
        } else if (step == "click clear") {
            // QLineEdit's clear button (setClearButtonEnabled).
            QToolButton* clear = nullptr;
            for (QToolButton* b : scene->rundown->searchLineEdit->findChildren<QToolButton*>())
                if (b->isVisible()) clear = b;
            if (clear) QTest::mouseClick(clear, Qt::LeftButton);
            else ok = false;
        } else if (step == "click field") {
            QTest::mouseClick(scene->rundown->searchLineEdit, Qt::LeftButton);
        } else if (step == "click other") {
            QTest::mouseClick(scene->other, Qt::LeftButton);
        } else if (step.startsWith("click row ")) {
            QString label = step.mid(10);
            QTreeWidget* tree = scene->currentTab()->tree;
            QTreeWidgetItem* found = nullptr;
            std::function<void(QTreeWidgetItem*)> walk = [&](QTreeWidgetItem* p) {
                for (int i = 0; i < p->childCount(); i++) {
                    if (labelOf(tree, p->child(i)) == label) found = p->child(i);
                    walk(p->child(i));
                }
            };
            walk(tree->invisibleRootItem());
            if (found) {
                QRect r = tree->visualItemRect(found);
                QTest::mouseClick(tree->viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(5, r.center().y()));
            } else ok = false;
        } else if (step == "panic on") {
            // MainWindow: new QShortcut(Qt::Key_Escape, this), ApplicationShortcut.
            scene->panic = new QShortcut(Qt::Key_Escape, window);
            scene->panic->setContext(Qt::ApplicationShortcut);
            Scene* sc = scene;
            QObject::connect(scene->panic, &QShortcut::activated, [sc]() { sc->panicFired++; });
        } else if (step.startsWith("tab ")) {
            scene->rundown->tabWidgetRundown->setCurrentIndex(scene->tabNames.indexOf(step.mid(4)));
        } else {
            ok = false;
        }
        QApplication::processEvents();
        if (!ok) {
            out << "  " << step << ": UNKNOWN STEP\n";
            return 1;
        }
        out << "  " << step << ": " << scene->state() << "\n";
    }
    return 0;
}
