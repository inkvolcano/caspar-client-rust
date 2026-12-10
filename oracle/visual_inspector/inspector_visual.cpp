// Renders the original Inspector (Widgets/Inspector/InspectorWidget) for every
// item of a rundown file, one PNG per item, the way the client shows it when the
// item is selected in the rundown.
//
//   inspector_visual <rundown.xml> <out-dir> [width] [theme]
//
// Built with the original's own CMake (see build.sh): the Inspector, its
// sections, the rundown widgets that read each item and the stylesheets are the
// original's, unchanged. What this file does is what Shell/Main.cpp does before
// the main window exists - open a fresh database, load the theme's stylesheets
// and the fonts - and then what RundownTreeWidget does when an item is selected:
// make the item's rundown widget from its XML and fire RundownItemSelectedEvent.
//
// Every section is expanded (Embedded Transform, Simple Mode and Template
// Settings start collapsed in the client) so one picture holds all of an item's
// pages, and the picture is as tall as the expanded sections.

#include "DatabaseManager.h"
#include "EventManager.h"
#include "GpiManager.h"
#include "Events/Rundown/RundownItemSelectedEvent.h"
#include "Global.h"
#include "Models/LibraryModel.h"
#include "Rundown/AbstractRundownWidget.h"
#include "Rundown/RundownGroupWidget.h"
#include "Rundown/RundownItemFactory.h"
#include "Rundown/RundownTreeBaseWidget.h"
#include "Inspector/InspectorWidget.h"
#include "AppearanceSettings.h"

#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QTemporaryDir>
#include <QtCore/QTextStream>
#include <QtGui/QFontDatabase>
#include <QtGui/QPixmap>
#include <QtSql/QSqlDatabase>
#include <QtWidgets/QApplication>
#include <QtWidgets/QScrollArea>
#include <QtWidgets/QTreeWidget>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdlib>
#include <fstream>
#include <locale>
#include <sstream>

namespace {

QString readFile(const QString& path)
{
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        return QString();
    QTextStream stream(&file);
    return stream.readAll();
}

// Shell/Main.cpp loadStyleSheets, for one theme, on Linux.
void loadStyleSheets(QApplication& application, const QString& theme)
{
    QString stylesheet;
    stylesheet += readFile(QString(":/Appearances/Stylesheets/%1/Default.css").arg(theme));
    stylesheet += readFile(QString(":/Appearances/Stylesheets/%1/Extended.css").arg(theme));
    stylesheet += readFile(QString(":/Appearances/Stylesheets/%1/Linux.css").arg(theme));

    QMap<QString, QString> cfg = DatabaseManager::getInstance().getAllConfigurations();
    auto cfgVal = [&cfg](const QString& key) -> QString { return cfg.value(key, QString()); };
    ColorCache::setHeaderLineMaster(cfgVal("HeaderLineMaster"));
    ColorCache::setHeaderBlockMaster(cfgVal("HeaderBlockMaster"));
    ColorCache::setHeaderTextMaster(cfgVal("HeaderTextMaster"));
    ColorCache::setCustomizeHeaders(cfgVal("CustomizeWidgetHeaders") == "true");
    QString headerCSS = WidgetHeaderCSS::generate();
    if (!headerCSS.isEmpty())
        stylesheet += headerCSS;
    QString fontSize = cfgVal("FontSize");
    if (!fontSize.isEmpty())
        stylesheet += QString("\nQWidget { font-size: %1px; }").arg(fontSize.toInt());

    application.setStyleSheet(stylesheet);
}

// Shell/Main.cpp loadFonts.
void loadFonts(QApplication& application)
{
    for (const QString& name : QDir(":/Appearances/Fonts").entryList())
        QFontDatabase::addApplicationFont(":/Appearances/Fonts/" + name);
    application.setFont(QFont("Open Sans"));
}

// The bottom of the last visible row of the Inspector's tree, in the Inspector's
// own coordinates.
int contentBottom(InspectorWidget& inspector)
{
    QTreeWidget* tree = inspector.findChild<QTreeWidget*>("treeWidgetInspector");
    int bottom = 0;
    QTreeWidgetItemIterator it(tree);
    while (*it)
    {
        QTreeWidgetItem* item = *it;
        if (!item->isHidden() && (item->parent() == nullptr || (!item->parent()->isHidden() && item->parent()->isExpanded())))
        {
            QRect rect = tree->visualItemRect(item);
            if (rect.isValid())
            {
                QPoint p = tree->viewport()->mapTo(&inspector, rect.bottomLeft());
                bottom = qMax(bottom, p.y() + 1);
            }
        }
        ++it;
    }
    return bottom;
}

void settle()
{
    for (int i = 0; i < 6; i++)
        QApplication::processEvents();
}

} // namespace

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: inspector_visual <rundown.xml> <out-dir> [width] [theme]\n");
        return 2;
    }

    QApplication application(argc, argv);
    const QString rundownPath = QString::fromLocal8Bit(argv[1]);
    const QString outDir = QString::fromLocal8Bit(argv[2]);
    const int width = argc > 3 ? atoi(argv[3]) : 360;
    const QString theme = argc > 4 ? QString::fromLocal8Bit(argv[4]) : QString("Flat");

    QTemporaryDir home;
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(home.filePath("Database.s3db"));
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "Theme", theme));

    loadStyleSheets(application, theme);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    AppearanceSettings::load();

    InspectorWidget inspector;
    inspector.resize(width, 6000);
    inspector.show();
    settle();

    // A tree to read the items with, as File > Open does.
    RundownTreeBaseWidget reader;

    std::wifstream stream(rundownPath.toStdString());
    stream.imbue(std::locale(std::locale(), new std::codecvt_utf8<wchar_t>));
    boost::property_tree::wptree pt;
    boost::property_tree::read_xml(stream, pt);

    QDir().mkpath(outDir);
    int index = 0;
    QList<AbstractRundownWidget*> keep;
    for (auto& value : pt.get_child(L"items"))
    {
        if (value.first != L"item")
            continue;
        boost::property_tree::wptree& item = value.second;
        AbstractRundownWidget* widget = reader.readProperties(item);
        if (widget == nullptr)
            continue;
        keep.append(widget);
        index++;

        EventManager::getInstance().fireRundownItemSelectedEvent(
            RundownItemSelectedEvent(widget->getCommand(), widget->getLibraryModel(), dynamic_cast<QWidget*>(widget), nullptr));
        settle();
        inspector.findChild<QTreeWidget*>("treeWidgetInspector")->expandAll();
        settle();

        int bottom = contentBottom(inspector);
        QPixmap picture = inspector.grab(QRect(0, 0, width, qMin(bottom + 2, inspector.height())));
        const QString type = widget->getLibraryModel()->getType().toLower();
        const QString file = QString("%1/%2-%3.png").arg(outDir).arg(index, 2, 10, QChar('0')).arg(type);
        picture.save(file);
        printf("%s %d\n", qPrintable(file), bottom);
        fflush(stdout);
    }

    // The pictures are written. Tearing the singletons down after the
    // widgets that listen to them crashes in the original's destructors, which
    // the client never meets (it quits through MainWindow), so leave without.
    fflush(stdout);
    std::_Exit(0);
}
