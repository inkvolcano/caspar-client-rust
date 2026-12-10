// The original DatabaseManager timed on the workloads of caspar-db's bench
// (crates/caspar-db/benches/db.rs), on a database file like the client's.
//
//   perf_db_oracle <fixtures dir> <scratch dir>
//
// Compiled unmodified from the original: DatabaseManager, Models, Playout,
// MediaListing.h, Timecode and the change scripts as Qt resources.

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QStringList>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>

#include "DatabaseManager.h"
#include "MediaListing.h"
#include "Timecode.h"

#include "bench.h"

static QString scratch;
static int generation = 0;

// A new, empty database file as the default connection: what the client has
// on a first start. DatabaseManager is a singleton, so it is pointed at each
// new file in turn; initialize() on a new file clears its caches.
static void freshDatabase()
{
    const QString old = QSqlDatabase::database().connectionName();
    if (QSqlDatabase::contains(QSqlDatabase::defaultConnection))
    {
        QSqlDatabase::database().close();
        QSqlDatabase::removeDatabase(QSqlDatabase::defaultConnection);
    }
    const QString path = QString("%1/db-%2.s3db").arg(scratch).arg(generation++);
    QFile::remove(path);
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(path);
    if (!database.open()) qFatal("open: %s", qPrintable(database.lastError().text()));
}

static void withServer()
{
    freshDatabase();
    DatabaseManager::getInstance().initialize();
    DatabaseManager::getInstance().insertDevice(DeviceModel(0, "Server A", "10.0.0.1", 5250, "", "", "Main", "2.4.0", "No", 2, "1080i5000,1080i5000", 1, 0));
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc < 3) { out << "usage: perf_db_oracle <fixtures dir> <scratch dir>" << Qt::endl; return 2; }
    const QString dir = QString::fromLocal8Bit(argv[1]);
    scratch = QString::fromLocal8Bit(argv[2]);
    QDir().mkpath(scratch);

    QFile file(dir + "/cls_library.bin");
    if (!file.open(QIODevice::ReadOnly)) return 2;
    QStringList lines = QString::fromUtf8(file.readAll()).split("\r\n");
    lines.removeFirst();
    while (!lines.isEmpty() && lines.last().isEmpty()) lines.removeLast();

    QList<LibraryModel> models;
    for (const QString& line : lines)
    {
        const MediaListing::Entry e = MediaListing::parseLine(line);
        if (!e.isValid()) continue;
        QString timecode;
        if (e.hasDuration() && e.fps > 0.0) timecode = Timecode::fromTime(e.durationMs / 1000.0, e.fps, false);
        models.append(LibraryModel(0, e.name, e.name, "Server A", e.type, 0, timecode, e.sizeBytes, e.timestamp));
    }

    DatabaseManager& db = DatabaseManager::getInstance();

    bench("db/create_database", 10, [&] { db.initialize(); }, freshDatabase);
    bench("db/update_library_media_10k", 10, [&] { db.updateLibraryMedia("10.0.0.1", {}, models); }, withServer);

    withServer();
    db.updateLibraryMedia("10.0.0.1", {}, models);
    if (db.getLibraryMedia().count() != models.count()) { out << "library count differs" << Qt::endl; return 1; }
    bench("db/get_library_media_10k", 20, [&] { sink += db.getLibraryMedia().count(); });

    const QStringList names = { "AutoPlay", "DelayType", "ShowThumbnails", "LibrarySortBy", "OscRefreshRate",
                                "Theme", "FontSize", "StartFullscreen", "MarkUsedItems", "DisableInAndOutPoints" };
    db.getConfigurationByName("Theme");
    bench("db/get_configuration_by_name_1000", 50, [&] {
        for (int i = 0; i < 1000; i++) sink += db.getConfigurationByName(names[i % names.size()]).getValue().size();
    });

    const ConfigurationModel unchanged(0, "AutoPlay", db.getConfigurationByName("AutoPlay").getValue());
    bench("db/update_configuration_unchanged", 200, [&] { db.updateConfiguration(unchanged); });
    return 0;
}
