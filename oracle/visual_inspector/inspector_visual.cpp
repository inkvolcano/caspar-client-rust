// Renders the original Inspector (Widgets/Inspector/InspectorWidget) for every
// item of a rundown file, one PNG per item, the way the client shows it when the
// item is selected in the rundown.
//
//   inspector_visual <rundown.xml> <out-dir> [width] [theme] [scenes.txt]
//
// With a scenes file (tests/visual/inspector/scenes.txt), its @sql lines run on
// the fresh database first and each scene is one picture: a row selected, several
// rows selected, a Library row selected, or nothing selected.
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
#include "Events/Rundown/EmptyRundownEvent.h"
#include "Events/Library/LibraryItemSelectedEvent.h"
#include "DeviceManager.h"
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
#include <QtSql/QSqlQuery>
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

// One of the theme's style sheet files. The client's CMake build embeds the
// Curve and Flat style sheets only (Widgets/CMakeLists.txt; the qmake .qrc
// that Windows builds use has Light too), so without help Light comes up as
// unstyled Fusion. build.sh sets STYLESHEETS=<client>/src/Widgets/Stylesheets
// and the file is read from the source tree when the resource is missing, so
// the Light pictures show what the Light style sheets ask for.
QString readStyleSheet(const QString& theme, const QString& part)
{
    const QString resource = QString(":/Appearances/Stylesheets/%1/%2.css").arg(theme, part);
    if (QFile::exists(resource))
        return readFile(resource);
    const QString sheets = qEnvironmentVariable("STYLESHEETS");
    if (sheets.isEmpty())
        return QString();
    return readFile(QString("%1/%2/%3.css").arg(sheets, theme, part));
}

// Shell/Main.cpp loadStyleSheets, for one theme, on Linux.
void loadStyleSheets(QApplication& application, const QString& theme)
{
    QString stylesheet;
    stylesheet += readStyleSheet(theme, "Default");
    stylesheet += readStyleSheet(theme, "Extended");
    stylesheet += readStyleSheet(theme, "Linux");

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
        fprintf(stderr, "usage: inspector_visual <rundown.xml> <out-dir> [width] [theme] [scenes.txt]\n");
        return 2;
    }

    QApplication application(argc, argv);
    const QString rundownPath = QString::fromLocal8Bit(argv[1]);
    const QString outDir = QString::fromLocal8Bit(argv[2]);
    const int width = argc > 3 ? atoi(argv[3]) : 360;
    const QString theme = argc > 4 ? QString::fromLocal8Bit(argv[4]) : QString("Flat");
    const QString scenesPath = argc > 5 ? QString::fromLocal8Bit(argv[5]) : QString();
    QStringList scenes;
    QStringList statements;
    if (!scenesPath.isEmpty())
    {
        for (const QString& line : readFile(scenesPath).split('\n'))
        {
            if (line.startsWith("@sql "))
                statements.append(line.mid(5));
            else if (!line.trimmed().isEmpty() && !line.startsWith('#'))
                scenes.append(line);
        }
    }

    QTemporaryDir home;
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(home.filePath("Database.s3db"));
    database.open();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().updateConfiguration(ConfigurationModel(0, "Theme", theme));
    for (const QString& statement : statements)
    {
        QSqlQuery query;
        if (!query.exec(statement))
            qFatal("scene SQL failed: %s", qPrintable(statement));
    }

    loadStyleSheets(application, theme);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();
    AppearanceSettings::load();

    InspectorWidget inspector;
    inspector.resize(width, 6000);
    inspector.show();
    settle();
    // After the Inspector exists, as in the client: it hears deviceAdded.
    if (!statements.isEmpty())
        DeviceManager::getInstance().initialize();
    settle();

    // A tree to read the items with, as File > Open does.
    RundownTreeBaseWidget reader;

    std::wifstream stream(rundownPath.toStdString());
    stream.imbue(std::locale(std::locale(), new std::codecvt_utf8<wchar_t>));
    boost::property_tree::wptree pt;
    boost::property_tree::read_xml(stream, pt);

    QDir().mkpath(outDir);
    QList<AbstractRundownWidget*> rows;
    for (auto& value : pt.get_child(L"items"))
    {
        if (value.first != L"item")
            continue;
        AbstractRundownWidget* widget = reader.readProperties(value.second);
        if (widget != nullptr)
            rows.append(widget);
    }

    auto shoot = [&](const QString& file) {
        settle();
        inspector.findChild<QTreeWidget*>("treeWidgetInspector")->expandAll();
        settle();
        int bottom = contentBottom(inspector);
        if (qEnvironmentVariableIsSet("DUMP_GEOMETRY"))
        {
            // Every visible widget's place, for porting layouts by the pixel.
            for (QWidget* child : inspector.findChildren<QWidget*>())
            {
                if (!child->isVisibleTo(&inspector))
                    continue;
                const QRect r(child->mapTo(&inspector, QPoint(0, 0)), child->size());
                fprintf(stderr, "geometry %s %s %d %d %d %d min %d %d hint %d %d\n", child->metaObject()->className(),
                        qPrintable(child->objectName()), r.x(), r.y(), r.width(), r.height(), child->minimumSizeHint().width(),
                        child->minimumSizeHint().height(), child->sizeHint().width(), child->sizeHint().height());
            }
        }
        QPixmap picture = inspector.grab(QRect(0, 0, width, qMin(bottom + 2, inspector.height())));
        picture.save(file);
        printf("%s %d\n", qPrintable(file), bottom);
        fflush(stdout);
    };
    auto select = [&](const QList<int>& indexes) {
        AbstractRundownWidget* widget = rows[indexes.first() - 1];
        QList<AbstractCommand*> all;
        if (indexes.count() > 1)
            for (int index : indexes)
                all.append(rows[index - 1]->getCommand());
        EventManager::getInstance().fireRundownItemSelectedEvent(
            RundownItemSelectedEvent(widget->getCommand(), widget->getLibraryModel(), dynamic_cast<QWidget*>(widget), nullptr, all));
    };

    if (scenes.isEmpty())
    {
        for (int index = 1; index <= rows.count(); index++)
        {
            select({index});
            const QString type = rows[index - 1]->getLibraryModel()->getType().toLower();
            shoot(QString("%1/%2-%3.png").arg(outDir).arg(index, 2, 10, QChar('0')).arg(type));
        }
    }
    else
    {
        QList<LibraryModel*> keepModels;
        for (int n = 0; n < scenes.count(); n++)
        {
            const QStringList parts = scenes[n].split('|');
            const QString name = parts[0].trimmed();
            const QStringList action = parts[1].trimmed().split(' ');
            if (action[0] == "empty")
                EventManager::getInstance().fireEmptyRundownEvent(EmptyRundownEvent());
            else if (action[0] == "library")
            {
                LibraryModel* row = rows[action[1].toInt() - 1]->getLibraryModel();
                LibraryModel* model = new LibraryModel(0, row->getName(), row->getName(), row->getDeviceName(), row->getType(), 0, "");
                keepModels.append(model);
                EventManager::getInstance().fireLibraryItemSelectedEvent(LibraryItemSelectedEvent(nullptr, model));
            }
            else
            {
                QList<int> indexes;
                for (const QString& index : action[1].split(','))
                    indexes.append(index.toInt());
                select(indexes);
            }
            shoot(QString("%1/%2-%3.png").arg(outDir).arg(n + 1, 2, 10, QChar('0')).arg(name));
        }
    }

    // The pictures are written. Tearing the singletons down after the
    // widgets that listen to them crashes in the original's destructors, which
    // the client never meets (it quits through MainWindow), so leave without.
    fflush(stdout);
    std::_Exit(0);
}
