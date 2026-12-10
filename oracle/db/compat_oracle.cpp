// Compatibility oracle for caspar-db (work item 31).
//
// Builds databases the way the C++ client left them in the field, at every
// schema version from 208 to 262, puts data in every table, and records what
// the current C++ client does when it opens each one. caspar-db's
// tests/compat.rs opens the same databases with the Rust port and compares.
//
// Compiled by oracle/db/build.sh against the client's own, unchanged
// src/Core/DatabaseManager.cpp, src/Core/Models/*.cpp and src/Common/Playout.cpp,
// with the change scripts compiled in as Qt resources exactly as the client
// does. The one change is that DATABASE_VERSION is read from the environment
// (ORACLE_DATABASE_VERSION, default 262), so the same manager can stand in for
// the client at an earlier version: the change scripts 208..262 have not been
// edited since they were written, so the client at version <v> ran exactly
// these scripts.
//
//   compat_oracle fresh <db> <Schema.sql> <stamp> <strip> [<extra statement>]
//       a new database as createDatabase() made it at a past release: the
//       release's Schema.sql split on ';', AUTO_INCREMENT removed when <strip>
//       is 1 (2015-2020 releases did that for SQLite), the release's Linux
//       extra statement, then DatabaseVersion set to <stamp>
//   compat_oracle upgrade <db>
//       upgradeDatabase() of the client at ORACLE_DATABASE_VERSION
//   compat_oracle fill <db>
//       data in every table, shaped to whatever columns the table has
//   compat_oracle open <db>
//       what the current client does on start: initialize(), then reads
//       every list the client reads, printed one model per line
//
// A qFatal prints "FATAL: <message>" and exits 3 instead of aborting.

#define private public
#include "DatabaseManager.h"
#undef private

#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QMap>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlDriver>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtSql/QSqlRecord>

#include <cstdio>
#include <cstdlib>
#include <unistd.h>

QString oracleDatabaseVersion()
{
    const char* v = std::getenv("ORACLE_DATABASE_VERSION");
    return QString(v && *v ? v : "262");
}

static void handler(QtMsgType type, const QMessageLogContext&, const QString& message)
{
    if (type == QtFatalMsg)
    {
        std::printf("FATAL: %s\n", qPrintable(message));
        std::fflush(stdout);
        _exit(3);
    }
}

static void out(const QString& line) { std::printf("%s\n", line.toUtf8().constData()); }

static void exec(QSqlQuery& sql, const QString& query)
{
    if (!sql.exec(query))
        qFatal("oracle: %s: %s", qPrintable(query), qPrintable(sql.lastError().text()));
}

// --- fresh -----------------------------------------------------------------

static void fresh(const QString& schemaPath, const QString& stamp, bool strip, const QString& extra)
{
    QFile file(schemaPath);
    if (!file.open(QFile::ReadOnly))
        qFatal("oracle: cannot read %s", qPrintable(schemaPath));
    const QStringList queries = QString(file.readAll()).split(";");

    QSqlQuery sql;
    for (QString query : queries)
    {
        if (query.trimmed().isEmpty())
            continue;
        if (strip)
            query.remove("AUTO_INCREMENT");
        exec(sql, query);
    }
    if (!extra.isEmpty())
        exec(sql, extra);

    sql.prepare("UPDATE Configuration SET Value = :Value WHERE Name = 'DatabaseVersion'");
    sql.bindValue(":Value", stamp);
    if (!sql.exec())
        qFatal("oracle: %s", qPrintable(sql.lastError().text()));
}

// --- fill ------------------------------------------------------------------

static QStringList columns(const QString& table)
{
    QStringList names;
    QSqlQuery sql;
    exec(sql, QString("PRAGMA table_info(\"%1\")").arg(table));
    while (sql.next())
        names << sql.value(1).toString();
    return names;
}

static QString quote(const QString& text) { return "'" + QString(text).replace("'", "''") + "'"; }

static QString lookupId(const QString& table, const QString& valueColumn, const QString& value)
{
    return QString("(SELECT Id FROM %1 WHERE %2 = %3)").arg(table, valueColumn, quote(value));
}

// The value of <column> in the <row>th (from 0) row of <table>, as SQL.
static int fillVersion = 0;

static QString value(const QString& table, const QString& column, int row, const QStringList& tableColumns)
{
    static const QStringList clips = { "AMB", "Bühne/intro", "it's 100% live", "logo", "CG1080i50" };
    static const QStringList types = { "MOVIE", "STILL", "AUDIO", "TEMPLATE", "DATA" };
    static const QStringList actions = { "Stop", "Play Now", "Clear Channel" };

    if (table == "Device")
    {
        if (column == "Name") return quote(QStringList { "Main 'A'", "Backup", "Ü-Wagen" }.at(row));
        if (column == "Address") return quote(QString("10.1.0.%1").arg(row + 1));
        if (column == "Port") return QString::number(5250 + row);
        if (column == "Username") return quote(row == 1 ? "admin" : "");
        if (column == "Password") return quote(row == 1 ? "s3cr;et" : "");
        if (column == "Description") return row == 2 ? "NULL" : quote("Studio " + QString::number(row + 1));
        if (column == "Version") return quote(row == 0 ? "2.3.3" : "");
        if (column == "Shadow") return quote(row == 1 ? "Yes" : "No");
        if (column == "Channels") return QString::number(row + 1);
        if (column == "ChannelFormats") return quote(row == 0 ? "1080i5000" : "1080i5000,720p5000");
        if (column == "PreviewChannel") return QString::number(row);
        if (column == "LockedChannel") return QString::number(row == 2 ? 1 : 0);
        if (column == "TemplatePath") return quote(row == 0 ? "C:\\caspar\\template" : "");
        if (column == "MediaPath") return quote(row == 0 ? "C:\\caspar\\media" : "");
        if (column == "ServerPath") return quote(row == 0 ? "C:\\caspar\\casparcg.exe" : "");
    }
    if (table == "Library")
    {
        if (column == "Name") return quote(clips.at(row));
        if (column == "DeviceId") return QString("(SELECT Id FROM Device ORDER BY Id LIMIT 1 OFFSET %1)").arg(row % 2);
        if (column == "TypeId") return lookupId("Type", "Value", types.at(row));
        if (column == "ThumbnailId") return row < 2 ? QString("(SELECT Id FROM Thumbnail ORDER BY Id LIMIT 1 OFFSET %1)").arg(row) : "0";
        if (column == "Timecode") return quote(QString("00:00:%1:00").arg(10 + row));
        if (column == "Size") return row == 4 ? "-1" : QString::number(1000000 * (row + 1));
        if (column == "Timestamp") return row == 4 ? "NULL" : quote(QString("2026091%1120000").arg(row));
    }
    if (table == "Thumbnail")
    {
        if (column == "Data") return quote(QString("iVBORw0KGgo%1=").arg(row));
        if (column == "Timestamp") return quote(QString("2026091%1120000").arg(row));
        if (column == "Size") return quote("256x144");
    }
    if (table == "GpiPort")
    {
        if (column == "RisingEdge") return QString::number(row % 2);
        if (column == "Action") return quote(actions.at(row % actions.count()));
    }
    if (table == "GpoPort")
    {
        if (column == "RisingEdge") return QString::number(row % 2);
        if (column == "PulseLengthMillis") return QString::number(100 * (row + 1));
    }
    if (table == "OpenRecent" && column == "Value")
        return quote(QString("C:/Rundowns/v%1/show %2 'final'.xml").arg(fillVersion).arg(row + 1));
    if (table == "LayoutPreset")
    {
        if (column == "Name") return quote(QStringList { "Morning", "Evening", "Morning" }.at(row) + QString(" %1").arg(fillVersion));
        if (column == "Scope") return quote(row == 2 ? "simple" : "panel");
        if (column == "Data") return quote(QString("{\"columns\":%1}").arg(row + 2));
    }
    if (table == "Preset")
    {
        if (column == "Name") return quote(QStringList { "Lower third", "Bug", "lower 100%_x" }.at(row));
        if (column == "Value") return quote(QString("<items><item n=\"%1\"/></items>").arg(row));
    }
    if (table == "OscOutput")
    {
        if (column == "Name") return quote(QString("Desk %1").arg(row + 1));
        if (column == "Address") return quote(QString("10.2.0.%1").arg(row + 1));
        if (column == "Port") return QString::number(7250 + row);
        if (column == "Description") return quote(row == 1 ? "" : "Lighting");
    }

    // Any other table: lookups, ATEM and TriCaster tables.
    const int index = tableColumns.indexOf(column);
    if (column.endsWith("Id") || column == "Port" || column == "Width" || column == "Height")
        return QString::number(100 + 10 * row + index);
    return quote(QString("%1 %2 %3").arg(table, column).arg(row + 1));
}

static int rowsFor(const QString& table)
{
    if (table == "Device")
        return 3;
    if (table == "Library")
        return 5;
    return 3;
}

// Settings the change scripts rename, rewrite or delete, given the value that
// makes them act. Set where the row exists; never inserted, so a database
// only has the settings its version had.
static const QList<QPair<QString, QString>> scriptTargets = {
    { "EnableOscInput", "true" }, { "OscPort", "5253" }, { "HotkeyPlayNow", "Shift+F2" },
    { "ShowPreviewPanel", "true" }, { "ShowLivePanel", "true" }, { "PreviewOnAutoStep", "true" },
    { "ClearDelayedCommandsOnAutoStep", "true" }, { "LibraryTabLineColor", "#ff8800" },
    { "TabColorMaster", "#00ff00" }, { "TabColorRundown", "#0000ff" }, { "TabColorEnabled", "true" },
    { "PanelSizeMode_Preview", "expanding" }, { "PanelSizeMode_AudioLevels", "expanding" },
    { "HeaderLine_Ndi", "#abcdef" }, { "HeaderBlock_Ndi", "#123456" }, { "NdiPanelHeight", "240" },
    { "NetworkCache", "1000" }, { "PreviewLegacyMode", "false" }, { "ShowAudioLevelsPanel", "true" },
    { "TriCasterPort", "5951" }, { "FontSize", "13" }, { "AutoSaveMinutes", "7" },
};

// Settings an operator's client writes (updateConfiguration inserts a missing
// name), in a database of the client that writes them: version 218 and up.
static const QList<QPair<QString, QString>> operatorSettings = {
    { "LayoutPanel1", "Library,StatusPanel,Inspector" }, { "LayoutPanel2", "Rundown" },
    { "PanelExpanding_Preview", "true" }, { "PanelExpanding_AudioLevels", "false" },
    { "WidgetHeader_Library", "#336699" }, { "ClockTimezone1", "Europe/Amsterdam" },
};

static void fill()
{
    QSqlQuery sql;
    exec(sql, "SELECT Value FROM Configuration WHERE Name = 'DatabaseVersion'");
    const int version = sql.first() ? sql.value(0).toInt() : 0;
    fillVersion = version;

    QStringList tables;
    exec(sql, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name");
    while (sql.next())
        tables << sql.value(0).toString();

    // Rows that others point at go in first.
    QStringList order = { "Device", "Thumbnail" };
    for (const QString& t : tables)
        if (!order.contains(t))
            order << t;

    QSqlDatabase::database().transaction();
    for (const QString& table : order)
    {
        if (!tables.contains(table) || table == "Configuration")
            continue;
        const QStringList cols = columns(table);
        QStringList names;
        for (const QString& c : cols)
            if (c != "Id")
                names << c;
        for (int row = 0; row < rowsFor(table); row++)
        {
            QStringList values;
            for (const QString& c : names)
                values << value(table, c, row, cols);
            exec(sql, QString("INSERT INTO %1 (%2) VALUES(%3)").arg(table, names.join(", "), values.join(", ")));
        }
    }

    for (const auto& setting : scriptTargets)
        exec(sql, QString("UPDATE Configuration SET Value = %1 WHERE Name = %2").arg(quote(setting.second), quote(setting.first)));
    if (version >= 218)
        for (const auto& setting : operatorSettings)
            exec(sql, QString("INSERT INTO Configuration (Name, Value) SELECT %1, %2 WHERE NOT EXISTS "
                              "(SELECT 1 FROM Configuration WHERE Name = %1)").arg(quote(setting.first), quote(setting.second)));
    // Written by hand or by an older client: odd values, and a name twice.
    exec(sql, "INSERT INTO Configuration (Name, Value) VALUES('Operator''s note', 'Bühne ☺ 100%')");
    exec(sql, "INSERT INTO Configuration (Name, Value) VALUES('EmptySetting', NULL)");
    exec(sql, "INSERT INTO Configuration (Name, Value) VALUES('TwiceStored', 'first')");
    exec(sql, "INSERT INTO Configuration (Name, Value) VALUES('TwiceStored', 'second')");
    QSqlDatabase::database().commit();
}

// --- open --------------------------------------------------------------------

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

static QString str(const PresetModel& m) { return "Preset{" + QString::number(m.getId()) + "|" + m.getName() + "|" + m.getValue() + "}"; }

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
        out("  " + QString(name) + "{" + QString::number(m.getId()) + "|" + m.getValue() + "}");
}

static void open()
{
    DatabaseManager& db = DatabaseManager::getInstance();
    db.initialize();
    out("OK");

    out("DatabaseVersion = " + str(db.getConfigurationByName("DatabaseVersion")));
    for (const QString& name : { "TwiceStored", "EmptySetting", "PreviewLegacyMode", "MeterPeakHold", "NetworkCache" })
        out(name + " = " + str(db.getConfigurationByName(name)));
    {
        const QMap<QString, QString> all = db.getAllConfigurations();
        out("getAllConfigurations -> " + QString::number(all.count()));
        for (auto it = all.constBegin(); it != all.constEnd(); ++it)
            out("  " + it.key() + "=" + it.value());
    }
    list("getDevice()", db.getDevice());
    list("getFormat()", db.getFormat());
    list("getPreset()", db.getPreset());
    list("getLayoutPresets(panel)", db.getLayoutPresets("panel"));
    list("getLayoutPresets(simple)", db.getLayoutPresets("simple"));
    {
        const QStringList recent = db.getOpenRecent();
        out("getOpenRecent() -> " + QString::number(recent.count()));
        for (const QString& r : recent)
            out("  " + r);
    }
    listIdValue("BlendMode", "getBlendMode()", db.getBlendMode());
    listIdValue("Chroma", "getChroma()", db.getChroma());
    listIdValue("Direction", "getDirection()", db.getDirection());
    listIdValue("Transition", "getTransition()", db.getTransition());
    listIdValue("Tween", "getTween()", db.getTween());
    list("getType()", db.getType());
    list("getOscOutput()", db.getOscOutput());
    list("getGpiPorts()", db.getGpiPorts());
    list("getGpoPorts()", db.getGpoPorts());
    list("getLibraryMedia()", db.getLibraryMedia());
    list("getLibraryTemplate()", db.getLibraryTemplate());
    list("getLibraryData()", db.getLibraryData());
    for (const DeviceModel& d : db.getDevice())
    {
        list("getLibraryByDeviceId(" + d.getName() + ")", db.getLibraryByDeviceId(d.getId()));
        list("getThumbnailByDeviceAddress(" + d.getAddress() + ")", db.getThumbnailByDeviceAddress(d.getAddress()));
    }
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);

    if (argc < 3)
    {
        std::fprintf(stderr, "usage: compat_oracle fresh|upgrade|fill|open <db> ...\n");
        return 2;
    }
    const QString mode = argv[1];

    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(argv[2]);
    if (!database.open())
        qFatal("open: %s", qPrintable(database.lastError().text()));

    if (mode == "fresh" && argc >= 6)
        fresh(argv[3], argv[4], QString(argv[5]) == "1", argc >= 7 ? QString::fromUtf8(argv[6]) : QString());
    else if (mode == "upgrade")
        DatabaseManager::getInstance().upgradeDatabase();
    else if (mode == "fill")
        fill();
    else if (mode == "open")
        open();
    else
        return 2;
    return 0;
}
