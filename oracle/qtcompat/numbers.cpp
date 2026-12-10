// Qt's number formats over a fixed corpus, for crates/qtcompat/tests/numbers.rs.
// One line per double: its bits in hex, then
//   arg(d) | arg(float(d)) | number(d,'f',0) | 'f',1 | 'f',2 | arg(d,0,'f',3) | number(d,'g',3) | number(d,'f',9)
// The corpus leans on exact ties (Qt rounds them away from zero, Rust's
// format! to even), negatives that round to zero, and digit carries.
#include <QtCore/QString>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

static uint64_t state = 0x5DEECE66DULL;
static uint64_t next() { state = state * 6364136223846793005ULL + 1442695040888963407ULL; return state >> 11; }

int main() {
    std::vector<double> v = {0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, 2.5, -2.5, 999999.5, 9999995.0,
                             0.00001, 0.0001, 0.00015, 123456789.0, 1e21, 1e-300, 5e-324,
                             1.0 / 0.0, -1.0 / 0.0};
    // Ties at 0 to 3 decimals: k / 2^n for small n are exact.
    for (int k = -4000; k <= 4000; ++k) {
        v.push_back(k / 2.0);
        v.push_back(k / 4.0);
        v.push_back(k / 8.0);
        if (k % 7 == 0) v.push_back(k / 16.0);
    }
    // Ties at six significant digits: n.5 for six-digit n, and scaled forms.
    for (int i = 0; i < 1500; ++i) {
        double n = 100000 + (double)(next() % 900000);
        v.push_back(n + 0.5);
        v.push_back(-(n + 0.5));
        v.push_back((n + 0.5) * 1024.0);
        v.push_back((n * 2 + 1) / 64.0);
    }
    // Negatives that round to zero, and carries.
    for (int i = 1; i < 100; ++i) {
        v.push_back(-i / 1000.0);
        v.push_back(-i / 100000.0);
        v.push_back(9.95 + i * 0.0001);
        v.push_back(0.95 + i * 0.001);
    }
    // Random doubles across magnitudes.
    for (int i = 0; i < 3000; ++i) {
        uint64_t m = next();
        double d = (double)(m % 100000000) / 1000.0;
        int e = (int)(next() % 30) - 15;
        for (; e > 0; --e) d *= 10;
        for (; e < 0; ++e) d /= 10;
        v.push_back((next() & 1) ? -d : d);
    }
    for (double d : v) {
        uint64_t bits;
        std::memcpy(&bits, &d, 8);
        float f = (float)d;
        printf("%016llx\t%s|%s|%s|%s|%s|%s|%s|%s\n", (unsigned long long)bits,
               qPrintable(QString("%1").arg(d)), qPrintable(QString("%1").arg(f)),
               qPrintable(QString::number(d, 'f', 0)), qPrintable(QString::number(d, 'f', 1)),
               qPrintable(QString::number(d, 'f', 2)), qPrintable(QString("%1").arg(d, 0, 'f', 3)),
               qPrintable(QString::number(d, 'g', 3)), qPrintable(QString::number(d, 'f', 9)));
    }
}
