// QVariant conversions caspar-settings' Value mirrors (item 365, mutation
// testing): toBool, toInt(&ok), toString, toByteArray and toStringList for
// each value of the list below. Writes
// crates/caspar-settings/tests/golden/mutants/variant_conversions.txt.
// Build: g++ -std=c++17 -fPIC variant_oracle.cpp $(pkg-config --cflags --libs Qt6Core)
// The Rust side (tests/mutants_golden.rs) builds the same list in the same order.
#include <QVariant>
#include <QStringList>
#include <QTextStream>
#include <cstdio>

static QString hex(const QByteArray& b) { return QString::fromLatin1(b.toHex()); }

int main() {
    QList<QVariant> values;
    values << QVariant() << QVariant(true) << QVariant(false)
           << QVariant(0) << QVariant(5) << QVariant(-1)
           << QVariant(uint(0)) << QVariant(uint(4000000000u))
           << QVariant(qlonglong(0)) << QVariant(qlonglong(-5)) << QVariant(qlonglong((1LL << 40) + 3))
           << QVariant(qulonglong(0)) << QVariant(qulonglong(1ULL << 63))
           << QVariant(0.0) << QVariant(2.5) << QVariant(-2.5) << QVariant(1e10) << QVariant(0.1) << QVariant(0.5) << QVariant(-0.4) << QVariant(-0.5) << QVariant(-3e9)
           << QVariant(0.0f) << QVariant(1.5f) << QVariant(0.4f) << QVariant(0.5f);
    for (const char* s : {"", "0", "false", "FALSE", "fAlse", "no", " 12 ", "0x10", "1.5", "true", "00"}) {
        values << QVariant(QString::fromUtf8(s));
        values << QVariant(QByteArray(s));
    }
    values << QVariant(QStringList()) << QVariant(QStringList{"a"}) << QVariant(QStringList{"a", "b"});
    values << QVariant(QVariantList()) << QVariant(QVariantList{QString("x")})
           << QVariant(QVariantList{QByteArray("y")}) << QVariant(QVariantList{1})
           << QVariant(QVariantList{QString("x"), 2});
    QTextStream out(stdout);
    for (const QVariant& v : values) {
        bool ok = false;
        int i = v.toInt(&ok);
        out << (v.toBool() ? 1 : 0) << ' ' << (ok ? QString::number(i) : QString("-")) << ' '
            << hex(v.toString().toUtf8()) << ' ' << hex(v.toByteArray()) << ' '
            << v.toStringList().size() << ':' << hex(v.toStringList().join(QChar(0x1f)).toUtf8()) << '\n';
    }
}
