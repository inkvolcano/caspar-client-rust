// Reverse compatibility oracle for settings (work item 90).
//
// Built by oracle/reverse/build.sh from oracle/settings/settings_oracle.cpp,
// which drives Qt's own QSettings and the client's header-only
// Common/LayoutPreset.h.
//
//   settings_reverse ini-read <file.ini>    every key QSettings reads, typed
//   settings_reverse push-load <file.ini>   the rows PushWindow::loadSettings shows
//   settings_reverse native-read <org> <app>  as ini-read, from the platform's
//                                          native store (registry, plist)
//   settings_reverse layout-read <file>     LayoutPreset::deserialise of each
//                                          "<scope>\t<json>" line
//   settings_reverse preset-import <file>...  what LibraryWidget::importPreset
//                                          stores for each Export Preset file
//
// The files are written by the Rust client (crates/caspar-settings/tests/reverse.rs).

#define main settings_oracle_main
#include "../settings/settings_oracle.cpp"
#undef main

#include <QtCore/QFileInfo>

static int nativeRead(const QString& organization, const QString& application)
{
    QSettings settings(organization, application);
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    out << "status " << int(settings.status()) << "\n";
    QStringList keys = settings.allKeys();
    for (const QString& key : keys)
        out << esc(key) << "\t" << describe(settings.value(key)) << "\n";
    out << "groups";
    for (const QString& g : settings.childGroups())
        out << " " << esc(g);
    out << "\n";
    return 0;
}

static int layoutRead(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return 2;
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    for (const QByteArray& raw : file.readAll().split('\n'))
    {
        if (raw.isEmpty())
            continue;
        const QString line = QString::fromUtf8(raw);
        const QString scope = line.section('\t', 0, 0);
        const QString json = line.section('\t', 1);
        const QMap<QString, QString> values = LayoutPreset::deserialise(json, scope);
        out << scope << " " << values.count();
        for (auto it = values.constBegin(); it != values.constEnd(); ++it)
            out << "|" << esc(it.key()) << "=" << esc(it.value());
        out << "\n";
    }
    return 0;
}

// LibraryWidget::importPreset, without the dialog: the preset it inserts.
static int presetImport(const QStringList& paths)
{
    QTextStream out(stdout);
    out.setEncoding(QStringConverter::Utf8);
    for (const QString& path : paths)
    {
        QFile file(path);
        if (file.open(QFile::ReadOnly | QIODevice::Text))
        {
            const QString& data = file.readAll();
            if (!data.isEmpty())
            {
                QFileInfo info(path);
                out << "preset " << esc(info.baseName()) << "|" << esc(data) << "\n";
            }
            else
                out << "skipped " << esc(QFileInfo(path).fileName()) << "\n";
            file.close();
        }
        else
            out << "unreadable " << esc(QFileInfo(path).fileName()) << "\n";
    }
    return 0;
}

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    const QStringList args = app.arguments();
    if (args.size() >= 3 && args[1] == "ini-read")
        return iniRead(args[2]);
    if (args.size() >= 3 && args[1] == "push-load")
        return pushLoad(args[2]);
    if (args.size() >= 4 && args[1] == "native-read")
        return nativeRead(args[2], args[3]);
    if (args.size() >= 3 && args[1] == "layout-read")
        return layoutRead(args[2]);
    if (args.size() >= 3 && args[1] == "preset-import")
        return presetImport(args.mid(2));
    fprintf(stderr, "usage: settings_reverse ini-read <file> | push-load <file> | native-read <org> <app> | layout-read <file>\n");
    return 2;
}
