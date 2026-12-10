// Qt 6.4 QXmlStreamReader answers for crates/caspar-common/src/xml_stream.rs mutants_tests (item 363).
// Build: g++ -std=c++17 -fPIC xml_probe.cpp $(pkg-config --cflags --libs Qt6Core) -o xml_probe && ./xml_probe
#include <QXmlStreamReader>
#include <cstdio>
static void p(const char* s){ QByteArray in(s); QXmlStreamReader r(in); QString out; while(!r.atEnd()){ r.readNext(); out += r.tokenString()+"("+r.name().toString()+")"; for (auto& a : r.attributes()) out += "["+a.qualifiedName().toString()+"="+a.value().toString()+"]"; out+=" "; } printf("%s -> %s | %s\n", s, qPrintable(out), qPrintable(r.errorString())); }
int main(){ p("<_a/>"); p("<a _b='1'/>"); p("<a :b='1'/>"); p("<:a/>"); p("<a><_b/></a>"); }
