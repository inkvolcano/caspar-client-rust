// Qt's number formatting and parsing per locale, as QSpinBox and
// QDoubleSpinBox reach it: the data of every locale Qt knows (for the table
// in crates/qtcompat/src/locale_data.rs) and QLocale::toInt, toDouble and
// toString on the cases in a file (one locale, kind and input per line).
//
//   locale_oracle table            > locales.tsv
//   locale_oracle cases cases.txt  > cases.golden
//
// Built and run by oracle/number_fields/build.sh.
#include <QtCore/QCoreApplication>
#include <QtCore/QFile>
#include <QtCore/QLocale>
#include <QtCore/QTextStream>
#include <cmath>
#include <cstdio>

static QString esc(const QString& s)
{
    QString out;
    for (QChar c : s)
    {
        if (c.unicode() < 0x20 || c.unicode() >= 0x7f || c == '\\' || c == '|')
            out += QString("\\u%1").arg(c.unicode(), 4, 16, QChar('0'));
        else
            out += c;
    }
    return out;
}

// m_grouping_top, _higher and _least, read off toString: the digits after the
// last separator, between two separators, and the fewest digits a number
// needs before its first separator appears.
static void grouping(QLocale l, int& top, int& higher, int& least)
{
    l.setNumberOptions(QLocale::DefaultNumberOptions);
    const QString g = l.groupSeparator();
    top = higher = least = 0;
    const QString nines = "123456789012345678";
    for (int n = 1; n <= 18; n++)
    {
        QString s = l.toString(nines.left(n).toLongLong());
        if (g.isEmpty() || !s.contains(g))
            continue;
        QStringList parts = s.split(g);
        least = parts.last().toUcs4().size();
        top = n - least;
        higher = parts.size() > 2 ? parts[parts.size() - 2].toUcs4().size() : 0;
        break;
    }
    if (higher == 0)
    {
        // Higher groups show only on longer numbers.
        QString s = l.toString(nines.toLongLong());
        QStringList parts = s.split(g);
        higher = parts.size() > 2 ? parts[parts.size() - 2].toUcs4().size() : least;
    }
}

static void table()
{
    QTextStream out(stdout);
    QList<QLocale> all = QLocale::matchingLocales(QLocale::AnyLanguage, QLocale::AnyScript, QLocale::AnyTerritory);
    // A language alone resolves to its likely territory: print those names too.
    QMap<QString, QString> rows;
    auto row = [&](const QString& key, const QLocale& l) {
        int top, higher, least;
        grouping(l, top, higher, least);
        rows.insert(key, QStringList{ key, l.name(), esc(l.decimalPoint()), esc(l.groupSeparator()),
                                      esc(l.negativeSign()), esc(l.positiveSign()), esc(l.exponential()),
                                      esc(l.zeroDigit()), QString::number(top), QString::number(higher),
                                      QString::number(least), QString::number(int(l.numberOptions())) }
                             .join('|'));
    };
    for (const QLocale& l : all)
    {
        row(l.bcp47Name().replace('-', '_'), l);
        row(l.name(), l);
        row(QLocale::languageToCode(l.language()), QLocale(QLocale::languageToCode(l.language())));
    }
    for (const QString& r : rows)
        out << r << "\n";
}

static void cases(const QString& path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly | QFile::Text))
        qFatal("cannot read %s", qPrintable(path));
    QTextStream out(stdout);
    for (const QString& raw : QString::fromUtf8(f.readAll()).split('\n'))
    {
        if (raw.isEmpty() || raw.startsWith('#'))
            continue;
        // locale | kind | input (escaped as \uXXXX)
        const QStringList p = raw.split('|');
        QLocale l(p[0]);
        QString in = p[2];
        // unescape
        QString text;
        for (int i = 0; i < in.size(); i++)
        {
            if (in[i] == '\\' && i + 5 < in.size() + 0 && in[i + 1] == 'u')
            {
                text += QChar(in.mid(i + 2, 4).toUShort(nullptr, 16));
                i += 5;
            }
            else
                text += in[i];
        }
        QString result;
        if (p[1] == "int")
        {
            bool ok = false;
            int v = l.toInt(text, &ok);
            result = ok ? QString::number(v) : "fail";
        }
        else if (p[1] == "double")
        {
            bool ok = false;
            double v = l.toDouble(text, &ok);
            if (!ok)
                result = "fail";
            else if (std::isnan(v))
                result = "nan";
            else
                result = QString::number(v, 'g', 17);
        }
        else if (p[1] == "name")
            result = QLocale(text).name();
        else if (p[1] == "fmt_int")
            result = esc(l.toString(text.toInt()));
        else if (p[1].startsWith("fmt_f"))
            result = esc(l.toString(text.toDouble(), 'f', p[1].mid(5).toInt()));
        out << raw << "|" << result << "\n";
    }
}

int main(int argc, char** argv)
{
    QCoreApplication app(argc, argv);
    if (argc >= 2 && QString(argv[1]) == "table")
        table();
    else if (argc >= 3 && QString(argv[1]) == "cases")
        cases(argv[2]);
    else
    {
        fprintf(stderr, "usage: %s table | cases <file>\n", argv[0]);
        return 2;
    }
    return 0;
}
