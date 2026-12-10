// Named layouts (Common/LayoutPreset.h) across builds (work item 293).
//
//   layout_preset write          the layouts this build's LayoutPreset writes
//   layout_preset read           what this build makes of layouts on stdin
//
// A named layout is a row of the database's LayoutPreset table whose Value is
// LayoutPreset::serialise of the settings its scope owns. build.sh compiles
// this once against an older build's header and once against the current
// client's. `write` prints "<scope>\t<json>" for both scopes, every owned key
// set to "<key> value"; `read` reads those lines and prints
// "<scope>\t<json>\t<key>=<value>|..." with what deserialise returns.

#include "LayoutPreset.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QTextStream>

#include <cstdio>

int main(int argc, char* argv[])
{
    QCoreApplication app(argc, argv);
    const QString mode = argc > 1 ? argv[1] : QString();
    QTextStream out(stdout);
    if (mode == "write")
    {
        for (const QString& scope : { LayoutPreset::scopePanel(), LayoutPreset::scopeSimple() })
        {
            QMap<QString, QString> values;
            for (const QString& key : LayoutPreset::keysFor(scope))
                values.insert(key, key + " value");
            out << scope << "\t" << LayoutPreset::serialise(values) << "\n";
        }
        return 0;
    }
    if (mode == "read")
    {
        QTextStream in(stdin);
        while (!in.atEnd())
        {
            const QString line = in.readLine();
            const QStringList parts = line.split('\t');
            if (parts.size() < 2)
                continue;
            const QMap<QString, QString> values = LayoutPreset::deserialise(parts[1], parts[0]);
            QStringList pairs;
            for (auto it = values.constBegin(); it != values.constEnd(); ++it)
                pairs << it.key() + "=" + it.value();
            out << parts[0] << "\t" << parts[1] << "\t" << pairs.join('|') << "\n";
        }
        return 0;
    }
    std::fprintf(stderr, "usage: layout_preset write | read\n");
    return 2;
}
