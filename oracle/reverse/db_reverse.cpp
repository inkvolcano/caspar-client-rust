// Reverse compatibility oracle for the database (work item 90).
//
// Built by oracle/reverse/build.sh against the client's own, unchanged
// src/Core/DatabaseManager.cpp and models, exactly as oracle/db builds
// compat_oracle (whose `open` mode this file reuses: it is what the current
// client reads on start).
//
//   db_reverse session <db> <session.txt>
//       initialize() a new database, then apply every call of the script
//       (crates/caspar-db/tests/reverse.rs writes it) through DatabaseManager
//   db_reverse open <db>
//       compat_oracle's `open`: the client starting on <db>
//
// Script: one call per line, tab-separated fields; in a field \\ \t \n \r
// stand for themselves and a lone ~ is a null QString.

#define main compat_oracle_main
#include "../db/compat_oracle.cpp"
#undef main

#include <QtCore/QTextStream>

static QString unesc(const QString& field)
{
    if (field == "~")
        return QString();
    QString out("");   // never null: the UI hands the manager empty, not null, strings
    for (int i = 0; i < field.size(); i++)
    {
        const QChar c = field.at(i);
        if (c != '\\' || i + 1 == field.size())
        {
            out += c;
            continue;
        }
        const QChar n = field.at(++i);
        if (n == 't') out += '\t';
        else if (n == 'n') out += '\n';
        else if (n == 'r') out += '\r';
        else out += n;
    }
    return out;
}

static DeviceModel deviceFrom(const QStringList& f, int at = 0)
{
    return DeviceModel(f[at].toInt(), f[at + 1], f[at + 2], f[at + 3].toInt(), f[at + 4], f[at + 5], f[at + 6], f[at + 7],
                       f[at + 8], f[at + 9].toInt(), f[at + 10], f[at + 11].toInt(), f[at + 12].toInt(), f[at + 13],
                       f[at + 14], f[at + 15]);
}

static LibraryModel libraryFrom(const QStringList& f, int at)
{
    return LibraryModel(f[at].toInt(), f[at + 1], f[at + 2], f[at + 3], f[at + 4], f[at + 5].toInt(), f[at + 6],
                        f[at + 7].toLongLong(), f[at + 8]);
}

static void session(const QString& scriptPath)
{
    DatabaseManager& db = DatabaseManager::getInstance();
    db.initialize();

    QFile file(scriptPath);
    if (!file.open(QFile::ReadOnly))
        qFatal("oracle: cannot read %s", qPrintable(scriptPath));
    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n');
    for (const QString& line : lines)
    {
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        QStringList raw = line.split('\t');
        const QString op = raw.takeFirst();
        QStringList f;
        for (const QString& r : raw)
            f << unesc(r);

        if (op == "config") db.updateConfiguration(ConfigurationModel(0, f[0], f[1]));
        else if (op == "device-insert") db.insertDevice(deviceFrom(f));
        else if (op == "device-update") db.updateDevice(deviceFrom(f));
        else if (op == "device-version") db.updateDeviceVersion(deviceFrom(f));
        else if (op == "device-channels") db.updateDeviceChannels(deviceFrom(f));
        else if (op == "device-channel-formats") db.updateDeviceChannelFormats(deviceFrom(f));
        else if (op == "device-delete") db.deleteDevice(f[0].toInt());
        else if (op.startsWith("library-") && op != "library-delete")
        {
            const QString address = f[0];
            const int deletes = f[1].toInt();
            QList<LibraryModel> del, ins;
            for (int at = 2, n = 0; at + 9 <= f.size(); at += 9, n++)
                (n < deletes ? del : ins) << libraryFrom(f, at);
            if (op == "library-media") db.updateLibraryMedia(address, del, ins);
            else if (op == "library-template") db.updateLibraryTemplate(address, del, ins);
            else if (op == "library-data") db.updateLibraryData(address, del, ins);
            else if (op == "library-details") db.updateLibraryMediaDetails(address, ins);
            else qFatal("oracle: unknown op %s", qPrintable(op));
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
        else qFatal("oracle: unknown op %s", qPrintable(op));
    }
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(handler);

    if (argc < 3)
    {
        std::fprintf(stderr, "usage: db_reverse session <db> <script> | open <db>\n");
        return 2;
    }
    const QString mode = argv[1];

    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(argv[2]);
    if (!database.open())
        qFatal("open: %s", qPrintable(database.lastError().text()));

    if (mode == "session" && argc >= 4)
        session(QString::fromLocal8Bit(argv[3]));
    else if (mode == "open")
        open();
    else
        return 2;
    return 0;
}
