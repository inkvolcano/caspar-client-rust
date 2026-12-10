// The C++ half of tests/visual/whats-new: the original client's own splash
// screen (Shell/Main.cpp's QSplashScreen over :/Graphics/Images/SplashScreen.png)
// and its WhatsNewDialog, built from its libraries unchanged and started the
// way Shell/Main.cpp starts the client (Main.cpp is included with its main()
// renamed). One PNG per view, and each one's geometry on stdout.
//
//   HOME=<fixture home> visual_whats_new <out-dir>
//
// build.sh adds this to a checkout of the original and builds it.

#define main casparcg_client_main
#include "Main.cpp"
#undef main

#include "../Widgets/WhatsNewDialog.h"

#include <QtCore/QThread>
#include <QtGui/QScreen>
#include <QtWidgets/QScrollBar>
#include <QtWidgets/QSplashScreen>
#include <QtWidgets/QTextBrowser>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QPushButton>
#include <QtGui/QTextBlock>
#include <QtGui/QTextDocument>
#include <QtGui/QAbstractTextDocumentLayout>
#include <QtGui/QTextFrame>
#include <QtGui/QTextTable>
#include <QtGui/QTextList>

static QString outDir;

static void settle()
{
    for (int i = 0; i < 15; i++)
    {
        QCoreApplication::processEvents();
        QThread::msleep(20);
    }
}

static void save(QWidget* widget, const QString& name)
{
    settle();
    const QString path = QDir(outDir).filePath(name + ".png");
    const QPixmap pixmap = widget->grab();
    pixmap.save(path);
    const QRect frame = widget->frameGeometry();
    const QRect screen = widget->screen()->availableGeometry();
    printf("%s %dx%d at %d,%d on %dx%d translucent=%d\n", qPrintable(path), pixmap.width(), pixmap.height(),
           frame.x(), frame.y(), screen.width(), screen.height(),
           widget->testAttribute(Qt::WA_TranslucentBackground) ? 1 : 0);
    fflush(stdout);
}

int main(int argc, char* argv[])
{
    Application application(argc, argv);
    application.setApplicationName("CasparCG Client");
    application.setApplicationVersion(QString("%1.%2.%3.%4").arg(MAJOR_VERSION).arg(MINOR_VERSION).arg(REVISION_VERSION).arg(BUILD_VERSION));
    outDir = argc > 1 ? QString::fromLocal8Bit(argv[1]) : QString("visual-whats-new");
    QDir().mkpath(outDir);

    // Main.cpp's splash, at the moment Main.cpp shows it: before the
    // database and the style sheets.
    {
        QSplashScreen splashScreen(QPixmap(":/Graphics/Images/SplashScreen.png"));
        splashScreen.show();
        save(&splashScreen, "splash");
    }

    CommandLineArgs args;
    loadDatabase(&args);
    DatabaseManager::getInstance().initialize();
    loadStyleSheets(application);
    loadFonts(application);
    EventManager::getInstance().initialize();
    GpiManager::getInstance().initialize();

    {
        WhatsNewDialog dialog;
        dialog.show();
        save(&dialog, "whats-new");
        QTextBrowser* browser = dialog.findChild<QTextBrowser*>();
        if (qEnvironmentVariableIsSet("VISUAL_DUMP"))
        {
            settle();
            for (QWidget* w : dialog.findChildren<QWidget*>())
                if (w->parentWidget() == &dialog)
                    printf("widget %s %s %d,%d %dx%d\n", w->metaObject()->className(), qPrintable(w->objectName()),
                           w->x(), w->y(), w->width(), w->height());
            printf("viewport %d,%d %dx%d\n", browser->viewport()->x(), browser->viewport()->y(),
                   browser->viewport()->width(), browser->viewport()->height());
            QTextDocument* doc = browser->document();
            printf("doc margin %g textwidth %g size %gx%g font %s %d\n", doc->documentMargin(), doc->textWidth(),
                   doc->size().width(), doc->size().height(), qPrintable(doc->defaultFont().family()), doc->defaultFont().pixelSize());
            QAbstractTextDocumentLayout* lay = doc->documentLayout();
            for (QTextBlock b = doc->begin(); b.isValid(); b = b.next())
            {
                const QRectF r = lay->blockBoundingRect(b);
                const QTextBlockFormat f = b.blockFormat();
                const QTextCharFormat c = b.charFormat();
                QFont font = c.font();
                QTextLayout* tl = b.layout();
                QString lines;
                for (int i = 0; i < tl->lineCount(); i++)
                    lines += QString(" %1/%2").arg(tl->lineAt(i).y()).arg(tl->lineAt(i).height());
                printf("block %g,%g %gx%g tm=%g bm=%g lm=%g ind=%d lh=%g/%d list=%d table=%d fpx=%d fpt=%g w=%d [%s] lines:%s\n",
                       r.x(), r.y(), r.width(), r.height(), f.topMargin(), f.bottomMargin(), f.leftMargin(), f.indent(),
                       f.lineHeight(), f.lineHeightType(), b.textList() ? 1 : 0,
                       QTextCursor(b).currentTable() ? 1 : 0, font.pixelSize(), font.pointSizeF(), font.weight(),
                       qPrintable(b.text().left(50)), qPrintable(lines));
            }
            QFontInfo info(doc->defaultFont());
            printf("resolved family %s px %d\n", qPrintable(info.family()), info.pixelSize());
            return 0;
        }
        // Further down: lists, a table, code, a pre block, nested lists.
        for (const char* anchor : {"hotkeys", "dialog-positioning", "ograf", "reference-from-preview"})
        {
            browser->scrollToAnchor(anchor);
            save(&dialog, QString("whats-new-") + anchor);
        }
        browser->verticalScrollBar()->setValue(browser->verticalScrollBar()->maximum());
        save(&dialog, "whats-new-end");
    }

    GpiManager::getInstance().uninitialize();
    EventManager::getInstance().uninitialize();
    DatabaseManager::getInstance().uninitialize();
    return 0;
}
