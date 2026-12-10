// QJsonValue(double) as Qt writes it in a compact document, its toInt(7) and
// toVariant().toString() (item 365, mutation testing). Writes
// crates/caspar-sheets/tests/golden/json_numbers.golden: one line per value,
// "<bits hex> <compact array> <toInt(7)> <variant string>".
// Build: g++ -std=c++17 -fPIC json_numbers_oracle.cpp $(pkg-config --cflags --libs Qt6Core)
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QTextStream>
#include <cstring>
#include <cstdint>
#include <cmath>
int main() {
    const double values[] = { 0.0, -0.0, 1.0, -1.0, 0.5, 1e-4, 1.5e-5, 123456.789, 1e21, 1e20, 1e15 + 0.5, 9.2e18, -9.3e18,
                              9223372036854775807.0, -9223372036854775808.0, 2147483647.0, 2147483648.0, -2147483648.0,
                              -2147483649.0, 2.5, -2.5, 1e100, 1.7976931348623157e308, 5e-324, 0.1, 100.0, 1e16, 1e17,
                              12345678901234567890.0, 0.000123, 123e-20, 1234567.0, 0.001, 1e-5, 3.0e-7, 4.25e10,
                              9007199254740991.0, 9007199254740992.0, 9007199254740994.0, -9007199254740992.0, -9007199254740994.0 };
    QTextStream out(stdout);
    for (double d : values) {
        uint64_t bits; std::memcpy(&bits, &d, 8);
        const QByteArray json = QJsonDocument(QJsonArray{ d }).toJson(QJsonDocument::Compact);
        out << QString::number(qulonglong(bits), 16) << ' ' << json << ' ' << QJsonValue(d).toInt(7) << ' '
            << QJsonValue(d).toVariant().toString() << '\n';
    }
}
