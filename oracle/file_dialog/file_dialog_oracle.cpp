// Qt's own widget QFileDialog as the C++ client shows it where Qt has no
// native file dialog (Plasma 5 with Qt 6, sway, ...): work item 390.
//
//   file_dialog_oracle <src> <theme> <open|save|folder> <directory> <out-dir> [file-name] [font-px]
//
// Sets the application up as src/Shell/Main.cpp does (Open Sans, the theme's
// Default/Extended/Linux stylesheets), opens the dialog getOpenFileName /
// getSaveFileName / getExistingDirectory would, and writes facts.txt
// (geometry of every part, texts, rows, header sections) and PNGs of the
// dialog and its icons into <out-dir>.
#include <QApplication>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFontDatabase>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QListView>
#include <QListWidget>
#include <QPushButton>
#include <QSplitter>
#include <QTextStream>
#include <QTimer>
#include <QToolButton>
#include <QTreeView>
#include <cstdio>

static QTextStream out(stdout);

static QString esc(QString s) { return s.replace('\n', "\\n"); }

static void rect(const char* name, QWidget* w, QWidget* dialog)
{
    if (!w) { out << "widget " << name << " missing\n"; return; }
    QPoint p = w->mapTo(dialog, QPoint(0, 0));
    out << "widget " << name << " " << p.x() << " " << p.y() << " " << w->width() << " " << w->height()
        << " visible=" << w->isVisible() << " enabled=" << w->isEnabled() << "\n";
}

static void icon(const QString& dir, const QString& name, const QIcon& icon, QSize size, QIcon::Mode mode = QIcon::Normal)
{
    if (icon.isNull()) { out << "icon " << name << " null\n"; return; }
    QPixmap pm = icon.pixmap(size, 1.0, mode);
    pm.save(dir + "/icon-" + name + ".png");
    out << "icon " << name << " " << pm.width() << "x" << pm.height() << " theme=" << icon.name() << "\n";
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    if (argc < 6) { fprintf(stderr, "usage\n"); return 2; }
    const QString src = argv[1], theme = argv[2], mode = argv[3], directory = argv[4], outDir = argv[5];
    const QString fileName = argc > 6 ? argv[6] : QString();
    const QString fontPx = argc > 7 ? argv[7] : QString();
    QDir().mkpath(outDir);

    for (const QString& f : QDir(src + "/Shell/Fonts").entryList({"*.ttf"}))
        QFontDatabase::addApplicationFont(src + "/Shell/Fonts/" + f);
    app.setFont(QFont("Open Sans"));
    QString sheet;
    for (const char* part : {"Default", "Extended", "Linux"}) {
        QFile f(QString("%1/Widgets/Stylesheets/%2/%3.css").arg(src, theme, part));
        if (f.open(QFile::ReadOnly)) sheet += QString::fromUtf8(f.readAll());
    }
    if (!fontPx.isEmpty()) sheet += QString("\nQWidget { font-size: %1px; }").arg(fontPx.toInt());
    // The stylesheets name images by resource path; without the client's
    // resources those rules draw nothing, which only touches tick marks here.
    app.setStyleSheet(sheet);

    QWidget parent;
    parent.resize(1200, 800);
    parent.show();

    QFileDialog dialog(&parent, mode == "open" ? "Open Rundown" : mode == "save" ? "Save Rundown" : "Select Media Folder",
                       directory, mode == "folder" ? QString() : "Rundown (*.xml)");
    if (mode == "open") dialog.setFileMode(QFileDialog::ExistingFile);
    if (mode == "save") { dialog.setAcceptMode(QFileDialog::AcceptSave); dialog.setFileMode(QFileDialog::AnyFile); }
    if (mode == "folder") { dialog.setFileMode(QFileDialog::Directory); dialog.setOption(QFileDialog::ShowDirsOnly, true); }
    if (!fileName.isEmpty() && fileName != "-") dialog.selectFile(fileName);
    dialog.open();

    QTimer::singleShot(1500, [&]() {
        out << "qt " << qVersion() << "\n";
        out << "platformtheme " << QGuiApplication::platformName() << "\n";
        out << "icontheme " << QIcon::themeName() << " fallback=" << QIcon::fallbackThemeName() << "\n";
        out << "font " << dialog.font().family() << " " << dialog.font().pixelSize() << " " << dialog.font().pointSizeF() << "\n";
        out << "dialog " << dialog.width() << " " << dialog.height() << " title=" << dialog.windowTitle() << "\n";
        out << "sizehint " << dialog.sizeHint().width() << " " << dialog.sizeHint().height() << "\n";
        out << "viewmode " << dialog.viewMode() << "\n";
        QWidget* d = &dialog;
        for (const char* n : {"lookInLabel", "lookInCombo", "backButton", "forwardButton", "toParentButton",
                              "newFolderButton", "listModeButton", "detailModeButton", "splitter", "sidebar",
                              "frame", "stackedWidget", "listView", "treeView", "fileNameLabel", "fileNameEdit",
                              "buttonBox", "fileTypeLabel", "fileTypeCombo"})
            rect(n, d->findChild<QWidget*>(n), d);
        for (QLabel* l : d->findChildren<QLabel*>())
            out << "label " << l->objectName() << " text=" << esc(l->text()) << "\n";
        for (QToolButton* b : d->findChildren<QToolButton*>()) {
            out << "tool " << b->objectName() << " tip=" << b->toolTip() << " iconsize=" << b->iconSize().width()
                << " autoraise=" << b->autoRaise() << " shortcut=" << b->shortcut().toString() << "\n";
            icon(outDir, b->objectName(), b->icon(), b->iconSize());
        }
        auto* box = d->findChild<QDialogButtonBox*>("buttonBox");
        for (QAbstractButton* b : box->buttons()) {
            rect(qPrintable("button:" + b->text()), b, d);
            out << "button " << esc(b->text()) << " enabled=" << b->isEnabled() << " default=" << qobject_cast<QPushButton*>(b)->isDefault()
                << " iconsize=" << b->iconSize().width() << "\n";
            icon(outDir, "button-" + QString(b->text()).remove('&'), b->icon(), b->iconSize());
            icon(outDir, "button-" + QString(b->text()).remove('&') + "-disabled", b->icon(), b->iconSize(), QIcon::Disabled);
        }
        for (const char* n : {"lookInCombo", "fileTypeCombo"}) {
            auto* c = d->findChild<QComboBox*>(n);
            out << "combo " << n << " current=" << c->currentIndex() << " count=" << c->count() << " iconsize=" << c->iconSize().width() << "\n";
            for (int i = 0; i < c->count(); ++i) {
                out << "  item " << i << " " << esc(c->itemText(i)) << " data=" << c->itemData(i).toString() << "\n";
                icon(outDir, QString("%1-%2").arg(n).arg(i), c->itemIcon(i), c->iconSize());
            }
        }
        auto* edit = d->findChild<QLineEdit*>("fileNameEdit");
        out << "filename text=" << edit->text() << " selected=" << edit->selectedText() << " focus=" << edit->hasFocus() << "\n";
        out << "focus " << (QApplication::focusWidget() ? QApplication::focusWidget()->objectName() : QString("none")) << "\n";
        auto* side = d->findChild<QListView*>("sidebar");
        out << "sidebar iconsize=" << side->iconSize().width() << " rows=" << side->model()->rowCount() << "\n";
        for (int i = 0; i < side->model()->rowCount(); ++i) {
            QModelIndex ix = side->model()->index(i, 0);
            QRect r = side->visualRect(ix);
            out << "  side " << i << " " << ix.data().toString() << " flags=" << int(side->model()->flags(ix))
                << " rect=" << r.x() << "," << r.y() << "," << r.width() << "," << r.height()
                << " tip=" << ix.data(Qt::ToolTipRole).toString()
                << " valid=" << ix.data(Qt::UserRole + 2).toBool() << "\n";
            icon(outDir, QString("side-%1").arg(i), qvariant_cast<QIcon>(ix.data(Qt::DecorationRole)), side->iconSize());
        }
        auto* tree = d->findChild<QTreeView*>("treeView");
        QHeaderView* h = tree->header();
        out << "header height=" << h->height() << " stretchlast=" << h->stretchLastSection()
            << " sortcol=" << h->sortIndicatorSection() << " sortorder=" << h->sortIndicatorOrder()
            << " indent=" << tree->indentation() << " rootdecorated=" << tree->rootIsDecorated()
            << " iconsize=" << tree->iconSize().width() << "\n";
        for (int i = 0; i < h->count(); ++i)
            out << "  section " << i << " " << tree->model()->headerData(i, Qt::Horizontal).toString()
                << " pos=" << h->sectionPosition(i) << " size=" << h->sectionSize(i) << " hidden=" << h->isSectionHidden(i) << "\n";
        QModelIndex root = tree->rootIndex();
        out << "rows " << tree->model()->rowCount(root) << "\n";
        for (int r = 0; r < tree->model()->rowCount(root); ++r) {
            QModelIndex ix = tree->model()->index(r, 0, root);
            QRect vr = tree->visualRect(ix);
            out << "  row " << r;
            for (int c = 0; c < 4; ++c)
                out << " | " << tree->model()->index(r, c, root).data().toString();
            out << " | rect=" << vr.x() << "," << vr.y() << "," << vr.width() << "," << vr.height()
                << " enabled=" << bool(tree->model()->flags(ix) & Qt::ItemIsEnabled)
                << " selected=" << tree->selectionModel()->isSelected(ix) << " align1=" << tree->model()->index(r, 1, root).data(Qt::TextAlignmentRole).toInt() << "\n";
            icon(outDir, QString("row-%1").arg(r), qvariant_cast<QIcon>(ix.data(Qt::DecorationRole)), tree->iconSize().isValid() ? tree->iconSize() : QSize(16, 16));
        }
        auto* list = d->findChild<QListView*>("listView");
        out << "list iconsize=" << list->iconSize().width() << " flow=" << list->flow() << " wrapping=" << list->isWrapping()
            << " resize=" << list->resizeMode() << " spacing=" << list->spacing() << "\n";
        out << "history " << dialog.history().join(";") << "\n";
        dialog.grab().save(outDir + "/dialog.png");
        out.flush();
        app.quit();
    });
    return app.exec();
}
