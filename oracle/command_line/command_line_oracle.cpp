// Main.cpp's parseCommandLine (cut out of the file unchanged by build.sh) and
// the switch after it,
// printing what main would do next: "OK ..." with the parsed arguments, or
// "ERROR <errorText>" before the help that main shows.
#include <QtWidgets/QApplication>
#include <QtCore/QCommandLineParser>
#include <cstdio>
#include "parse_command_line.inc" // cut from src/Shell/Main.cpp by build.sh

int main(int argc, char* argv[])
{
    QApplication application(argc, argv);
    application.setApplicationName("CasparCG Client");
    application.setApplicationVersion("2.3.1.N/A");
    CommandLineArgs args;
    QCommandLineParser parser;
    switch (parseCommandLine(parser, &args))
    {
        case CommandLineOk: break;
        case CommandLineError:
            printf("ERROR %s\n", qPrintable(parser.errorText())); fflush(stdout);
            parser.showHelp(); return 0;
        case CommandLineVersionRequested: parser.showVersion(); return 0;
        case CommandLineHelpRequested: parser.showHelp(); return 0;
    }
    printf("OK rundown=[%s] sqlitepath=[%s] dbmemory=%d fullscreen=%d\n", qPrintable(args.rundown), qPrintable(args.sqlitepath), args.dbmemory, args.fullscreen);
    return 0;
}
