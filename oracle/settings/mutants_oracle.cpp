// Writes crates/caspar-settings/tests/golden/mutants/qt_written.ini (item 365,
// mutation testing): values whose encodings the random differential rarely
// reaches; with two arguments, reads the first (raw.ini) and writes what it read to the second
// (raw_read_by_qt.ini). Build: g++ -std=c++17 -fPIC mutants_oracle.cpp $(pkg-config --cflags --libs Qt6Core)
#include <QDataStream>
#include <QVariant>
#include <QPoint>
#include <QSettings>
#include <QFile>
#include <QTextStream>
#include <cstdio>
int main(int argc, char** argv) {
    QSettings s("/tmp/ds.ini", QSettings::IniFormat);
    s.clear();
    s.setValue("list", QVariantList{QVariant(uint(4000000000u)), QVariant(QPoint(-3, 7)), QVariant(), QVariant(QString("x"))});
    s.setValue("esc", QString::fromUtf16(u"a\x1f" "1\x7f" "2 \"q\" \\ \t;=") );
    s.setValue("keys/tab\tkey", 1);
    s.setValue("map", QVariantMap{{"u", QVariant(uint(4000000000u))}, {"p", QVariant(QPoint(-3, 7))}, {"n", QVariant()}});
    s.setValue("l2", QVariantList{QVariantList{QVariant(uint(5)), QVariant(QPoint(1, 2))}});
    s.setValue("bytes", QByteArray("\x01\x7f\x80\xff" "a", 5));
    s.setValue("emoji", QString::fromUtf8("\xf0\x9f\x98\x80\xc3\xa9"));
    s.sync();
    if (argc > 2) {
        // Read a hand-written file, write what was read to another one.
        QSettings raw(argv[1], QSettings::IniFormat);
        QFile::remove(argv[2]);
        QSettings out(argv[2], QSettings::IniFormat);
        for (const QString& k : raw.allKeys()) out.setValue(k, raw.value(k));
        out.sync();
        return 0;
    }
    QFile f("/tmp/ds.ini"); f.open(QIODevice::ReadOnly);
    fwrite(f.readAll().constData(), 1, f.size(), stdout);
}
