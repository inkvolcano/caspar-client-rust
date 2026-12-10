// Oracle for caspar-db: runs the original DatabaseManager against Qt 6's SQLite
// driver and prints what it does, so the Rust port can be compared with it.
//
// Built and run by oracle/db_oracle.sh, which compiles the C++ client's own
// src/Core/DatabaseManager.cpp, src/Core/Models/*.cpp and src/Common/Playout.cpp
// unchanged, with the change scripts compiled in as Qt resources exactly as the
// client does.
//
//   db_oracle seed <db> <version>   build a database from Schema.sql that says
//                                   it is <version>, without running anything else
//   db_oracle init <db>             DatabaseManager::initialize() on <db>
//   db_oracle api <db>              initialize, then the call script below
//
// A qFatal (a change script that fails) prints "FATAL: <message>" and exits 3,
// instead of aborting, so the database it leaves behind can be inspected.

#include "DatabaseManager.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>

#include <cstdio>
#include <unistd.h>

static void handler(QtMsgType type, const QMessageLogContext&, const QString& message)
{
    if (type == QtFatalMsg)
    {
        std::printf("FATAL: %s\n", qPrintable(message));
        std::fflush(stdout);
        _exit(3);
    }
}

static void out(const QString& line)
{
    std::printf("%s\n", line.toUtf8().constData());
}

static QString str(const DeviceModel& m)
{
    return QString("Device{%1|%2|%3|%4|%5|%6|%7|%8|%9|%10|%11|%12|%13|%14|%15|%16}")
        .arg(m.getId()).arg(m.getName()).arg(m.getAddress()).arg(m.getPort()).arg(m.getUsername())
        .arg(m.getPassword()).arg(m.getDescription()).arg(m.getVersion()).arg(m.getShadow())
        .arg(m.getChannels()).arg(m.getChannelFormats()).arg(m.getPreviewChannel()).arg(m.getLockedChannel())
        .arg(m.getTemplatePath()).arg(m.getMediaPath()).arg(m.getServerPath());
}

static QString str(const LibraryModel& m)
{
    return "Library{" + QString::number(m.getId()) + "|" + m.getLabel() + "|" + m.getName() + "|" + m.getDeviceName()
        + "|" + m.getType() + "|" + QString::number(m.getThumbnailId()) + "|" + m.getTimecode() + "|"
        + QString::number(m.getSize()) + "|" + m.getTimestamp() + "}";
}

static QString str(const ThumbnailModel& m)
{
    return "Thumbnail{" + QString::number(m.getId()) + "|" + m.getData() + "|" + m.getTimestamp() + "|" + m.getSize()
        + "|" + m.getName() + "|" + m.getAddress() + "}";
}

static QString str(const FormatModel& m)
{
    return "Format{" + QString::number(m.getId()) + "|" + m.getName() + "|" + QString::number(m.getWidth()) + "|"
        + QString::number(m.getHeight()) + "|" + m.getFramesPerSecond() + "}";
}

static QString str(const PresetModel& m)
{
    return "Preset{" + QString::number(m.getId()) + "|" + m.getName() + "|" + m.getValue() + "}";
}

static QString str(const LayoutPresetModel& m)
{
    return "LayoutPreset{" + QString::number(m.getId()) + "|" + m.getName() + "|" + m.getScope() + "|" + m.getData() + "}";
}

static QString str(const OscOutputModel& m)
{
    return "OscOutput{" + QString::number(m.getId()) + "|" + m.getName() + "|" + m.getAddress() + "|"
        + QString::number(m.getPort()) + "|" + m.getDescription() + "}";
}

static QString str(const ConfigurationModel& m)
{
    return "Configuration{" + QString::number(m.getId()) + "|" + m.getName() + "|" + m.getValue() + "}";
}

static QString str(const GpiPortModel& m)
{
    return "GpiPort{" + QString::number(m.getPort()) + "|" + (m.isRisingEdge() ? "1" : "0") + "|"
        + Playout::toString(m.getAction()) + "}";
}

static QString str(const GpoPortModel& m)
{
    return "GpoPort{" + QString::number(m.getPort()) + "|" + (m.isRisingEdge() ? "1" : "0") + "|"
        + QString::number(m.getPulseLengthMillis()) + "}";
}

static QString str(const TypeModel& m) { return "Type{" + QString::number(m.getId()) + "|" + m.getName() + "}"; }

template <typename T> static QString idValue(const char* name, const T& m)
{
    return QString(name) + "{" + QString::number(m.getId()) + "|" + m.getValue() + "}";
}

template <typename T> static void list(const QString& label, const QList<T>& models)
{
    out(label + " -> " + QString::number(models.count()));
    for (const T& m : models)
        out("  " + str(m));
}

template <typename T> static void listIdValue(const char* name, const QString& label, const QList<T>& models)
{
    out(label + " -> " + QString::number(models.count()));
    for (const T& m : models)
        out("  " + idValue(name, m));
}

static void strings(const QString& label, const QList<QString>& values)
{
    out(label + " -> " + QString::number(values.count()));
    for (const QString& v : values)
        out("  " + v);
}

static LibraryModel lib(const QString& name, const QString& type, qint64 size = -1, const QString& timestamp = QString())
{
    return LibraryModel(0, name, name, "", type, 0, "00:00:01:00", size, timestamp);
}

static void seed(const QString& version)
{
    QFile file(":/Scripts/Sql/Schema.sql");
    file.open(QFile::ReadOnly);
    const QStringList queries = QString(file.readAll()).split(";");

    QSqlDatabase::database().transaction();
    QSqlQuery sql;
    for (const QString& query : queries)
    {
        if (query.trimmed().isEmpty())
            continue;
        if (!sql.exec(query))
            qFatal("seed: %s", qPrintable(sql.lastError().text()));
    }
    sql.prepare("UPDATE Configuration SET Value = :Value WHERE Name = 'DatabaseVersion'");
    sql.bindValue(":Value", version);
    if (!sql.exec())
        qFatal("seed: %s", qPrintable(sql.lastError().text()));
    QSqlDatabase::database().commit();
}

// The call script. caspar-db/tests/api.rs makes the same calls in the same order
// and prints them the same way; the two outputs must be identical.
static void api()
{
    DatabaseManager& db = DatabaseManager::getInstance();

    // Configuration
    out("config DatabaseVersion = " + str(db.getConfigurationByName("DatabaseVersion")));
    out("config NoSuchSetting = " + str(db.getConfigurationByName("NoSuchSetting")));
    db.updateConfiguration(ConfigurationModel(0, "AutoSaveMinutes", "5"));
    db.updateConfiguration(ConfigurationModel(0, "BrandNewSetting", "fresh"));
    out("config AutoSaveMinutes = " + str(db.getConfigurationByName("AutoSaveMinutes")));
    out("config BrandNewSetting = " + str(db.getConfigurationByName("BrandNewSetting")));
    db.updateConfiguration(ConfigurationModel(0, "BrandNewSetting", "changed"));
    out("config BrandNewSetting = " + str(db.getConfigurationByName("BrandNewSetting")));
    {
        const QMap<QString, QString> all = db.getAllConfigurations();
        out("getAllConfigurations -> " + QString::number(all.count()));
        for (auto it = all.constBegin(); it != all.constEnd(); ++it)
            out("  " + it.key() + "=" + it.value());
    }

    // Formats
    list("getFormat()", db.getFormat());
    out("getFormat(1080i5000) = " + str(db.getFormat("1080i5000")));
    out("getFormat(nope) = " + str(db.getFormat("nope")));
    out("getFormat(nope) = " + str(db.getFormat("nope")));

    // Layout presets
    db.saveLayoutPreset("Morning", "panel", "{\"a\":1}");
    db.saveLayoutPreset("evening", "panel", "{\"b\":2}");
    db.saveLayoutPreset("MORNING", "panel", "{\"a\":3}");
    db.saveLayoutPreset("Morning", "simple", "{\"s\":1}");
    list("getLayoutPresets(panel)", db.getLayoutPresets("panel"));
    list("getLayoutPresets(simple)", db.getLayoutPresets("simple"));
    db.renameLayoutPreset(2, "Afternoon");
    db.deleteLayoutPreset(3);
    list("getLayoutPresets(panel)", db.getLayoutPresets("panel"));
    list("getLayoutPresets(simple)", db.getLayoutPresets("simple"));

    // Open recent
    for (int i = 1; i <= 12; i++)
        db.insertOpenRecent(QString("C:/Rundowns/show-%1.xml").arg(i));
    db.insertOpenRecent("C:/Rundowns/show-12.xml");
    strings("getOpenRecent()", db.getOpenRecent());
    db.deleteOpenRecent();
    strings("getOpenRecent()", db.getOpenRecent());

    // Presets
    db.insertPreset(PresetModel(0, "Lower third", "<items/>"));
    db.insertPreset(PresetModel(0, "Bug", "<bug/>"));
    db.insertPreset(PresetModel(0, "lower 100%_x", "<x/>"));
    list("getPreset()", db.getPreset());
    out("getPreset(Bug) = " + str(db.getPreset("Bug")));
    out("getPreset(none) = " + str(db.getPreset("none")));
    list("getPresetByFilter(lower)", db.getPresetByFilter("lower"));
    list("getPresetByFilter(%)", db.getPresetByFilter("%"));
    list("getPresetByFilter()", db.getPresetByFilter(""));
    db.deletePreset(2);
    list("getPreset()", db.getPreset());

    // Lookup tables
    listIdValue("BlendMode", "getBlendMode()", db.getBlendMode());
    listIdValue("Chroma", "getChroma()", db.getChroma());
    listIdValue("Direction", "getDirection()", db.getDirection());
    listIdValue("Transition", "getTransition()", db.getTransition());
    listIdValue("Tween", "getTween()", db.getTween());
    list("getType()", db.getType());
    out("getTypeByValue(MOVIE) = " + str(db.getTypeByValue("MOVIE")));

    // OSC outputs
    db.insertOscOutput(OscOutputModel(0, "Desk", "10.0.0.9", 6250, "Lighting desk"));
    out("getOscOutputByName(Desk) = " + str(db.getOscOutputByName("Desk")));
    out("getOscOutputByAddress(10.0.0.9) = " + str(db.getOscOutputByAddress("10.0.0.9")));
    out("getOscOutputByName(none) = " + str(db.getOscOutputByName("none")));
    {
        const OscOutputModel desk = db.getOscOutputByName("Desk");
        db.updateOscOutput(OscOutputModel(desk.getId(), "Desk 2", "10.0.0.10", 7250, ""));
    }
    list("getOscOutput()", db.getOscOutput());
    db.deleteOscOutput(db.getOscOutputByName("Desk 2").getId());
    list("getOscOutput()", db.getOscOutput());

    // GPI / GPO
    list("getGpiPorts()", db.getGpiPorts());
    list("getGpoPorts()", db.getGpoPorts());
    db.updateGpiPort(GpiPortModel(0, false, Playout::PlayoutType::ClearChannel));
    db.updateGpoPort(GpoPortModel(1, true, 250));
    list("getGpiPorts()", db.getGpiPorts());
    list("getGpoPorts()", db.getGpoPorts());

    // Devices
    out("insertDevice(A) = [" + db.insertDevice(DeviceModel(0, "Server A", "10.0.0.1", 5250, "", "", "Main", "2.3.0", "No", 2, "1080i5000,1080i5000", 1, 0, "/tpl", "/media", "")) + "]");
    out("insertDevice(B) = [" + db.insertDevice(DeviceModel(0, "Server B", "10.0.0.2", 5251, "u", "p", "", "", "Yes", 0, "", 0, 0)) + "]");
    list("getDevice()", db.getDevice());
    out("getDeviceByName(Server A) = " + str(db.getDeviceByName("Server A")));
    out("getDeviceByName(none) = " + str(db.getDeviceByName("none")));
    const int idA = db.getDeviceByName("Server A").getId();
    const int idB = db.getDeviceByName("Server B").getId();
    out("getDeviceById(B) = " + str(db.getDeviceById(idB)));
    out("getDeviceByAddress(10.0.0.2) = " + str(db.getDeviceByAddress("10.0.0.2")));
    {
        const DeviceModel a = db.getDeviceById(idA);
        db.updateDeviceVersion(DeviceModel(0, "", "10.0.0.1", 0, "", "", "", "2.4.0", "", 0, "", 0, 0));
        db.updateDeviceChannels(DeviceModel(0, "", "10.0.0.1", 0, "", "", "", "", "", 3, "", 0, 0));
        db.updateDeviceChannelFormats(DeviceModel(0, "", "10.0.0.1", 0, "", "", "", "", "", 0, "PAL,NTSC,1080p5000", 0, 0));
        out("getDeviceByName(Server A) = " + str(db.getDeviceByName("Server A")));
        db.updateDevice(DeviceModel(a.getId(), "Server A1", a.getAddress(), 5252, "x", "y", "Renamed", "2.4.0", "No", 3, "PAL", 2, 1, "/t2", "/m2", "/srv"));
        out("getDeviceByName(Server A) = " + str(db.getDeviceByName("Server A")));
        out("getDeviceByName(Server A1) = " + str(db.getDeviceByName("Server A1")));
    }

    // Library
    db.updateLibraryMedia("10.0.0.1", {}, { lib("AMB", "MOVIE", 1234567, "20260910120000"), lib("logo", "STILL"),
                                            lib("music/bed", "AUDIO", 99), lib("odd", "SOMETHING"), lib("CG1080i50", "MOVIE", 0, "") });
    db.updateLibraryMedia("10.0.0.2", {}, { lib("amb", "MOVIE"), lib("Logo_2", "STILL") });
    db.updateLibraryTemplate("10.0.0.1", {}, { lib("lower/third", "TEMPLATE"), lib("bug", "TEMPLATE") });
    db.updateLibraryData("10.0.0.1", {}, { lib("dataset1", "DATA"), lib("dataset2", "NOTDATA") });
    list("getLibraryMedia()", db.getLibraryMedia());
    list("getLibraryTemplate()", db.getLibraryTemplate());
    list("getLibraryData()", db.getLibraryData());
    list("getLibraryMediaByFilter(amb, [])", db.getLibraryMediaByFilter("amb", {}));
    list("getLibraryMediaByFilter(o, [10.0.0.2])", db.getLibraryMediaByFilter("o", { "10.0.0.2" }));
    list("getLibraryMediaByFilter(, [10.0.0.1, 10.0.0.2])", db.getLibraryMediaByFilter("", { "10.0.0.1", "10.0.0.2" }));
    list("getLibraryMediaByFilter(, [])", db.getLibraryMediaByFilter("", {}));
    list("getLibraryMediaByFilter(_, [])", db.getLibraryMediaByFilter("_", {}));
    list("getLibraryTemplateByFilter(third, [])", db.getLibraryTemplateByFilter("third", {}));
    list("getLibraryTemplateByFilter(b, [10.0.0.1])", db.getLibraryTemplateByFilter("b", { "10.0.0.1" }));
    list("getLibraryTemplateByFilter(, [10.0.0.2])", db.getLibraryTemplateByFilter("", { "10.0.0.2" }));
    list("getLibraryDataByFilter(set, [])", db.getLibraryDataByFilter("set", {}));
    list("getLibraryDataByFilter(2, [10.0.0.1])", db.getLibraryDataByFilter("2", { "10.0.0.1" }));
    list("getLibraryDataByFilter(, [10.0.0.1])", db.getLibraryDataByFilter("", { "10.0.0.1" }));
    list("getLibraryByDeviceId(A)", db.getLibraryByDeviceId(idA));
    list("getLibraryByDeviceIdAndFilter(A, )", db.getLibraryByDeviceIdAndFilter(idA, ""));
    list("getLibraryByDeviceIdAndFilter(A, L)", db.getLibraryByDeviceIdAndFilter(idA, "L"));
    list("getLibraryMediaByDeviceAddress(10.0.0.2)", db.getLibraryMediaByDeviceAddress("10.0.0.2"));
    list("getLibraryTemplateByDeviceAddress(10.0.0.1)", db.getLibraryTemplateByDeviceAddress("10.0.0.1"));
    list("getLibraryDataByDeviceAddress(10.0.0.1)", db.getLibraryDataByDeviceAddress("10.0.0.1"));
    list("getLibraryByNameAndDeviceId(logo, A)", db.getLibraryByNameAndDeviceId("logo", idA));
    db.updateLibraryMediaDetails("10.0.0.1", { lib("logo", "STILL", 4096, "20261201080000"), lib("absent", "STILL", 1, "x") });
    db.updateLibraryMediaDetails("10.0.0.1", {});
    list("getLibraryByNameAndDeviceId(logo, A)", db.getLibraryByNameAndDeviceId("logo", idA));

    // Thumbnails
    db.updateThumbnail(ThumbnailModel(0, "iVBORw0KGgo=", "20261201", "256x144", "AMB", "10.0.0.1"));
    db.updateThumbnail(ThumbnailModel(0, "iVBORw0KGgoAAA=", "20261202", "256x144", "AMB", "10.0.0.1"));
    db.updateThumbnail(ThumbnailModel(0, "data-logo", "20261203", "64x64", "logo", "10.0.0.1"));
    db.updateThumbnail(ThumbnailModel(0, "data-none", "20261203", "64x64", "missing", "10.0.0.1"));
    list("getThumbnailByDeviceAddress(10.0.0.1)", db.getThumbnailByDeviceAddress("10.0.0.1"));
    out("getThumbnailByNameAndDeviceName(AMB, Server A1) = " + str(db.getThumbnailByNameAndDeviceName("AMB", "Server A1")));
    out("getThumbnailByNameAndDeviceName(AMB, none) = " + str(db.getThumbnailByNameAndDeviceName("AMB", "none")));
    list("getLibraryMedia()", db.getLibraryMedia());

    // Data rows take their thumbnail with them
    db.updateThumbnail(ThumbnailModel(0, "data-thumb", "1", "1x1", "dataset1", "10.0.0.1"));
    {
        const QList<LibraryModel> data = db.getLibraryDataByDeviceAddress("10.0.0.1");
        db.updateLibraryData("10.0.0.1", { data.first() }, {});
    }
    list("getLibraryData()", db.getLibraryData());
    list("getThumbnailByDeviceAddress(10.0.0.1)", db.getThumbnailByDeviceAddress("10.0.0.1"));

    db.deleteThumbnails();
    list("getThumbnailByDeviceAddress(10.0.0.1)", db.getThumbnailByDeviceAddress("10.0.0.1"));
    list("getLibraryMedia()", db.getLibraryMedia());

    // Refresh: delete some, insert others
    {
        const QList<LibraryModel> media = db.getLibraryMediaByDeviceAddress("10.0.0.1");
        db.updateLibraryMedia("10.0.0.1", { media.at(0), media.at(1) }, { lib("NEWCLIP", "MOVIE", 5, "20261210") });
        const QList<LibraryModel> templates = db.getLibraryTemplateByDeviceAddress("10.0.0.1");
        db.updateLibraryTemplate("10.0.0.1", { templates.at(1) }, {});
    }
    list("getLibraryByDeviceId(A)", db.getLibraryByDeviceId(idA));

    // Removing a device
    db.updateThumbnail(ThumbnailModel(0, "b-thumb", "1", "1x1", "amb", "10.0.0.2"));
    db.deleteLibrary(idA);
    list("getLibraryByDeviceId(A)", db.getLibraryByDeviceId(idA));
    db.deleteDevice(idB);
    list("getDevice()", db.getDevice());
    list("getLibraryMedia()", db.getLibraryMedia());
    out("getDeviceByName(Server B) = " + str(db.getDeviceByName("Server B")));
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);

    if (argc < 3)
    {
        std::fprintf(stderr, "usage: db_oracle seed|init|api <db> [version]\n");
        return 2;
    }

    const QString mode = argv[1];

    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(argv[2]);
    if (!database.open())
        qFatal("open: %s", qPrintable(database.lastError().text()));

    if (mode == "seed")
    {
        seed(argv[3]);
        return 0;
    }

    DatabaseManager::getInstance().initialize();
    out("OK");

    if (mode == "api")
        api();

    return 0;
}
