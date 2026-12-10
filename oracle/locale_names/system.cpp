// QLocale(raw).name() for each argument, or with no arguments
// QLocale::system().name() for the environment it runs in.
#include <QCoreApplication>
#include <QLocale>
#include <cstdio>
int main(int argc, char** argv) {
    if (argc == 1) { printf("%s\n", qPrintable(QLocale::system().name())); return 0; }
    for (int i = 1; i < argc; ++i) printf("%s\n", qPrintable(QLocale(QString::fromUtf8(argv[i])).name()));
    return 0;
}
