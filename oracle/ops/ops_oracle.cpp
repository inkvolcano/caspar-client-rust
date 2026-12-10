// Golden output for crates/caspar-ops, from the original C++ compiled against Qt 6.
//
// Each section is a "# name" line followed by its lines. The Rust tests read
// crates/caspar-ops/tests/golden/ops_oracle.txt (this program's output) and
// compare their own answers line for line.
//
// Built by build.sh against the client's real TemplateInstaller.cpp and the
// header-only rules it includes.

#include "Widgets/TemplateInstaller.h"
#include "Common/TimeTriggerRules.h"
#include "Common/RundownVersions.h"
#include "Common/ShotboxRules.h"

#include <QtCore/QChar>
#include <QtCore/QDateTime>
#include <QtCore/QTextStream>
#include <QtCore/QXmlStreamWriter>

static QTextStream out(stdout);

// Ranges of code units u (no surrogates) for which pred(u) holds, "lo-hi" in hex.
template <typename F>
static void ranges(const char* name, F pred)
{
    out << "# " << name << "\n";
    int start = -1;
    for (int u = 0; u <= 0x10000; u++)
    {
        bool on = u < 0x10000 && !(u >= 0xD800 && u <= 0xDFFF) && pred(QChar(char16_t(u)));
        if (on && start < 0)
            start = u;
        if (!on && start >= 0)
        {
            out << QString::number(start, 16) << "-" << QString::number(u - 1, 16) << "\n";
            start = -1;
        }
    }
}

int main()
{
    // Which characters a path segment may hold, one at a time between two letters.
    ranges("safe_segment_chars", [](QChar c) {
        return TemplateInstaller::isSafeSegment(QString("a") + c + "b");
    });
    ranges("letter_or_number", [](QChar c) { return c.isLetterOrNumber(); });
    ranges("is_space", [](QChar c) { return c.isSpace(); });

    out << "# time_trigger_parse\n";
    const char* times[] = { "19:59:50", "19:59", "9:05:00", "9:5:00", "9:05", "09:5", "19:5:1", "24:00:00",
                            "23:60", "7:00:00 ", "  7:00:00", "19:59:5", "1:2", "007:00", "19.59", "19:59:50.5",
                            "-1:00", "19:59:60", "+9:05", "19:59:50:1", "00:00", "0:00:00", "23:59:59", "" };
    for (const char* t : times)
        out << "[" << t << "] " << TimeTriggerRules::normalised(QString(t)) << "\n";

    out << "# time_trigger_countdown\n";
    const QDateTime now(QDate(2026, 12, 10), QTime(18, 56, 48));
    for (const char* t : { "19:00:00", "18:56:48", "18:56:49", "18:56:47", "00:00", "21:30" })
        out << t << " " << TimeTriggerRules::countdown(TimeTriggerRules::parse(t), now) << "\n";

    out << "# rundown_versions\n";
    const QDateTime when(QDate(2026, 11, 16), QTime(14, 32, 5));
    out << RundownVersions::versionName("/shows/Show.final.xml", when) << "\n";
    out << when.toString("ddd d MMM yyyy, HH:mm:ss") << "\n";
    for (const char* n : { "Show.final 2026-11-16 143205.xml", "Show.final 2026-11-16 143205.XML",
                           "Show.final 2026-11-16 14320.xml", "Show.final 2026-13-16 143205.xml",
                           "Show 2026-11-16 143205.xml", "Show.final 2026-11-16 143205.xml.bak" })
        out << n << " " << (RundownVersions::versionTime("/shows/Show.final.xml", n).isValid() ? "yes" : "no") << "\n";

    out << "# shotbox_xml_envelope\n";
    {
        QString xml;
        QXmlStreamWriter writer(&xml);
        writer.writeStartDocument();
        writer.writeStartElement("items");
        writer.writeStartElement("item");
        writer.writeTextElement("type", "MOVIE");
        writer.writeTextElement("devicename", "Main & <Backup>");
        writer.writeTextElement("label", "Café \"one\"");
        writer.writeTextElement("name", "AMB");
        writer.writeEndElement();
        writer.writeStartElement("item");
        writer.writeTextElement("type", "STILL");
        writer.writeTextElement("devicename", "");
        writer.writeEndElement();
        writer.writeEndElement();
        writer.writeEndDocument();
        out << xml << "\n";
    }

    out << "# shotbox_drop_notice\n";
    for (auto [o, a, r] : { std::tuple{3, 3, 0}, {1, 0, 1}, {3, 0, 3}, {2, 1, 0}, {5, 1, 0}, {4, 1, 1}, {6, 1, 2} })
        out << o << " " << a << " " << r << " [" << ShotboxRules::dropNotice(o, a, r) << "]\n";

    out << "# end\n";
    return 0;
}
