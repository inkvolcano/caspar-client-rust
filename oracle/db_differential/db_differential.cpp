// Differential oracle for the database (work item 169).
//
// Built by oracle/db_differential/build.sh against the client's own, unchanged
// src/Core/DatabaseManager.cpp and models, exactly as oracle/db builds
// compat_oracle (whose model printers this file reuses).
//
//   db_differential <db> <script>
//       initialize() a new database at <db>, then run every line of <script>
//       through DatabaseManager, printing a transcript on stdout
//
// crates/caspar-db/tests/differential.rs writes the scripts (random sequences
// of the calls the client makes) and runs the same script through caspar-db;
// the two transcripts must be the same, line for line.
//
// Script: one call per line, tab-separated fields; in a field \\ \t \n \r
// stand for themselves and a lone ~ is a null QString. A line `!full` makes
// every later step print the whole database instead of its sha256.
//
// Transcript, per call: `[<n>] <op>`, then what a read call answered, then,
// after a call that writes, `db <sha256>` of the dump below (or the dump).
// Every printed line has \\ \n \r escaped, so one value is one line.
//
// Dump: for each sqlite_master row by (type, name), `type name on tbl: sql`,
// then for each table `[name]` and its rows in rowid order, every column
// through SQLite's quote(), so 5 and '5' differ and NULL is NULL. Both sides
// build exactly the same SQL; only the engine and the manager differ.

#define main compat_oracle_main
#include "../db/compat_oracle.cpp"
#undef main

#include <QtCore/QCryptographicHash>

static QString escLine(const QString& line)
{
    QString o;
    for (const QChar c : line)
    {
        if (c == '\\') o += "\\\\";
        else if (c == '\n') o += "\\n";
        else if (c == '\r') o += "\\r";
        else o += c;
    }
    return o;
}

static void say(const QString& line) { out(escLine(line)); }

static QString unesc(const QString& field)
{
    if (field == "~")
        return QString();
    QString o("");   // never null: the UI hands the manager empty, not null, strings
    for (int i = 0; i < field.size(); i++)
    {
        const QChar c = field.at(i);
        if (c != '\\' || i + 1 == field.size())
        {
            o += c;
            continue;
        }
        const QChar n = field.at(++i);
        if (n == 't') o += '\t';
        else if (n == 'n') o += '\n';
        else if (n == 'r') o += '\r';
        else o += n;
    }
    return o;
}

static DeviceModel deviceFrom(const QStringList& f)
{
    return DeviceModel(f[0].toInt(), f[1], f[2], f[3].toInt(), f[4], f[5], f[6], f[7], f[8], f[9].toInt(), f[10],
                       f[11].toInt(), f[12].toInt(), f[13], f[14], f[15]);
}

static LibraryModel libraryFrom(const QStringList& f, int at)
{
    return LibraryModel(f[at].toInt(), f[at + 1], f[at + 2], f[at + 3], f[at + 4], f[at + 5].toInt(), f[at + 6],
                        f[at + 7].toLongLong(), f[at + 8]);
}

static QString quoteIdent(const QString& name) { return "\"" + QString(name).replace("\"", "\"\"") + "\""; }

static QStringList dumpLines()
{
    QStringList lines;
    QSqlQuery objects;
    if (!objects.exec("SELECT type, name, tbl_name, quote(sql) FROM sqlite_master ORDER BY type, name"))
        qFatal("oracle: dump: %s", qPrintable(objects.lastError().text()));
    QList<QString> tables;
    while (objects.next())
    {
        const QString type = objects.value(0).toString();
        const QString name = objects.value(1).toString();
        lines << type + " " + name + " on " + objects.value(2).toString() + ": " + objects.value(3).toString();
        if (type == "table")
            tables << name;
    }
    for (const QString& table : tables)
    {
        lines << "[" + table + "]";
        QSqlQuery info;
        if (!info.exec("PRAGMA table_info(" + quoteIdent(table) + ")"))
            qFatal("oracle: dump: %s", qPrintable(info.lastError().text()));
        QStringList cols { "quote(rowid)" };
        while (info.next())
            cols << "quote(" + quoteIdent(info.value(1).toString()) + ")";
        QSqlQuery rows;
        if (!rows.exec("SELECT " + cols.join(", ") + " FROM " + quoteIdent(table) + " ORDER BY rowid"))
            qFatal("oracle: dump: %s", qPrintable(rows.lastError().text()));
        while (rows.next())
        {
            QStringList values;
            for (int i = 0; i < cols.size(); i++)
                values << rows.value(i).toString();
            lines << values.join(" | ");
        }
    }
    return lines;
}

static bool full = false;

static void dumpStep()
{
    const QStringList lines = dumpLines();
    if (full)
    {
        for (const QString& l : lines)
            say("  " + l);
        return;
    }
    QByteArray all;
    for (const QString& l : lines)
        all += escLine(l).toUtf8() + "\n";
    say("db " + QString::fromLatin1(QCryptographicHash::hash(all, QCryptographicHash::Sha256).toHex()));
}

template <typename T> static void listOf(const QString& label, const QList<T>& models)
{
    say(label + " -> " + QString::number(models.count()));
    for (const T& m : models)
        say("  " + str(m));
}

static void run(const QString& scriptPath)
{
    DatabaseManager& db = DatabaseManager::getInstance();
    db.initialize();
    out("initialize");
    dumpStep();

    QFile file(scriptPath);
    if (!file.open(QFile::ReadOnly))
        qFatal("oracle: cannot read %s", qPrintable(scriptPath));
    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n');
    int n = 0;
    for (const QString& line : lines)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        if (line == "!full")
        {
            full = true;
            continue;
        }
        QStringList raw = line.split('\t');
        const QString op = raw.takeFirst();
        QStringList f;
        for (const QString& r : raw)
            f << unesc(r);
        out(QString("[%1] %2").arg(++n).arg(op));
        bool writes = true;

        // --- writes ---------------------------------------------------------
        if (op == "config") db.updateConfiguration(ConfigurationModel(0, f[0], f[1]));
        else if (op == "device-insert") say("insertDevice -> " + db.insertDevice(deviceFrom(f)));
        else if (op == "device-update") db.updateDevice(deviceFrom(f));
        else if (op == "device-version") db.updateDeviceVersion(deviceFrom(f));
        else if (op == "device-channels") db.updateDeviceChannels(deviceFrom(f));
        else if (op == "device-channel-formats") db.updateDeviceChannelFormats(deviceFrom(f));
        else if (op == "device-delete") db.deleteDevice(f[0].toInt());
        else if (op == "library-media" || op == "library-template" || op == "library-data" || op == "library-details")
        {
            const QString address = f[0];
            const int deletes = f[1].toInt();
            QList<LibraryModel> del, ins;
            for (int at = 2, k = 0; at + 9 <= f.size(); at += 9, k++)
                (k < deletes ? del : ins) << libraryFrom(f, at);
            if (op == "library-media") db.updateLibraryMedia(address, del, ins);
            else if (op == "library-template") db.updateLibraryTemplate(address, del, ins);
            else if (op == "library-data") db.updateLibraryData(address, del, ins);
            else db.updateLibraryMediaDetails(address, ins);
        }
        else if (op == "library-delete") db.deleteLibrary(f[0].toInt());
        else if (op == "thumbnail") db.updateThumbnail(ThumbnailModel(f[0].toInt(), f[1], f[2], f[3], f[4], f[5]));
        else if (op == "thumbnails-delete") db.deleteThumbnails();
        else if (op == "preset-insert") db.insertPreset(PresetModel(0, f[0], f[1]));
        else if (op == "preset-delete") db.deletePreset(f[0].toInt());
        else if (op == "layout-save") db.saveLayoutPreset(f[0], f[1], f[2]);
        else if (op == "layout-rename") db.renameLayoutPreset(f[0].toInt(), f[1]);
        else if (op == "layout-delete") db.deleteLayoutPreset(f[0].toInt());
        else if (op == "recent-insert") db.insertOpenRecent(f[0]);
        else if (op == "recent-clear") db.deleteOpenRecent();
        else if (op == "osc-insert") db.insertOscOutput(OscOutputModel(0, f[1], f[2], f[3].toInt(), f[4]));
        else if (op == "osc-update") db.updateOscOutput(OscOutputModel(f[0].toInt(), f[1], f[2], f[3].toInt(), f[4]));
        else if (op == "osc-delete") db.deleteOscOutput(f[0].toInt());
        else if (op == "gpi") db.updateGpiPort(GpiPortModel(f[0].toInt(), f[1] == "1", Playout::fromString(f[2])));
        else if (op == "gpo") db.updateGpoPort(GpoPortModel(f[0].toInt(), f[1] == "1", f[2].toInt()));
        else if (op == "sql")
        {
            // Another hand on the same file, behind the manager's caches.
            QSqlQuery sql;
            say(sql.exec(f[0]) ? "sql -> ok" : "sql -> failed");
        }
        else
        {
            writes = false;
            // --- reads ------------------------------------------------------
            if (op == "get-config") say(str(db.getConfigurationByName(f[0])));
            else if (op == "all-config")
            {
                const QMap<QString, QString> all = db.getAllConfigurations();
                say("getAllConfigurations -> " + QString::number(all.count()));
                for (auto it = all.constBegin(); it != all.constEnd(); ++it)
                    say("  " + it.key() + "=" + it.value());
            }
            else if (op == "get-format") say(str(db.getFormat(f[0])));
            else if (op == "layouts") listOf("getLayoutPresets", db.getLayoutPresets(f[0]));
            else if (op == "recent")
            {
                const QStringList recent = db.getOpenRecent();
                say("getOpenRecent -> " + QString::number(recent.count()));
                for (const QString& r : recent)
                    say("  " + r);
            }
            else if (op == "presets") listOf("getPreset", db.getPreset());
            else if (op == "preset") say(str(db.getPreset(f[0])));
            else if (op == "preset-filter") listOf("getPresetByFilter", db.getPresetByFilter(f[0]));
            else if (op == "osc") listOf("getOscOutput", db.getOscOutput());
            else if (op == "osc-name") say(str(db.getOscOutputByName(f[0])));
            else if (op == "osc-address") say(str(db.getOscOutputByAddress(f[0])));
            else if (op == "gpi-ports") listOf("getGpiPorts", db.getGpiPorts());
            else if (op == "gpo-ports") listOf("getGpoPorts", db.getGpoPorts());
            else if (op == "type-by-value") say(str(db.getTypeByValue(f[0])));
            else if (op == "devices") listOf("getDevice", db.getDevice());
            else if (op == "device-id") say(str(db.getDeviceById(f[0].toInt())));
            else if (op == "device-name") say(str(db.getDeviceByName(f[0])));
            else if (op == "device-address") say(str(db.getDeviceByAddress(f[0])));
            else if (op == "lib-media") listOf("getLibraryMedia", db.getLibraryMedia());
            else if (op == "lib-template") listOf("getLibraryTemplate", db.getLibraryTemplate());
            else if (op == "lib-data") listOf("getLibraryData", db.getLibraryData());
            else if (op == "lib-media-filter" || op == "lib-template-filter" || op == "lib-data-filter")
            {
                const QList<QString> devices = f.mid(1);
                if (op == "lib-media-filter") listOf("getLibraryMediaByFilter", db.getLibraryMediaByFilter(f[0], devices));
                else if (op == "lib-template-filter") listOf("getLibraryTemplateByFilter", db.getLibraryTemplateByFilter(f[0], devices));
                else listOf("getLibraryDataByFilter", db.getLibraryDataByFilter(f[0], devices));
            }
            else if (op == "lib-device") listOf("getLibraryByDeviceId", db.getLibraryByDeviceId(f[0].toInt()));
            else if (op == "lib-device-filter") listOf("getLibraryByDeviceIdAndFilter", db.getLibraryByDeviceIdAndFilter(f[0].toInt(), f[1]));
            else if (op == "lib-media-address") listOf("getLibraryMediaByDeviceAddress", db.getLibraryMediaByDeviceAddress(f[0]));
            else if (op == "lib-template-address") listOf("getLibraryTemplateByDeviceAddress", db.getLibraryTemplateByDeviceAddress(f[0]));
            else if (op == "lib-data-address") listOf("getLibraryDataByDeviceAddress", db.getLibraryDataByDeviceAddress(f[0]));
            else if (op == "lib-name-device") listOf("getLibraryByNameAndDeviceId", db.getLibraryByNameAndDeviceId(f[0], f[1].toInt()));
            else if (op == "thumbs-address") listOf("getThumbnailByDeviceAddress", db.getThumbnailByDeviceAddress(f[0]));
            else if (op == "thumb-name-device") say(str(db.getThumbnailByNameAndDeviceName(f[0], f[1])));
            else qFatal("oracle: unknown op %s", qPrintable(op));
        }
        if (writes)
            dumpStep();
    }
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);

    if (argc != 3)
    {
        std::fprintf(stderr, "usage: db_differential <db> <script>\n");
        return 2;
    }
    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(argv[1]);
    if (!database.open())
        qFatal("open: %s", qPrintable(database.lastError().text()));
    run(QString::fromLocal8Bit(argv[2]));
    return 0;
}
