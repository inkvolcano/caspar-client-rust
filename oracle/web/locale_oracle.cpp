// QLocale(name).name() for each argument (caspar-web http::qlocale_name, item 364).
// Built and run by oracle/web/build.sh; writes crates/caspar-web/tests/data/locale_golden.txt.
#include <QLocale>
#include <QTextStream>
#include <cstdio>
int main(int argc, char** argv) {
    QTextStream out(stdout);
    for (int i = 1; i < argc; ++i) out << argv[i] << '\t' << QLocale(QString::fromUtf8(argv[i])).name() << '\n';
}
