// Qt 6.4 answers for crates/caspar-common/src/qt_json.rs mutants_tests (item 363):
// nesting limit, errors at the very end, a lone BOM, indented output.
// Build: g++ -std=c++17 -fPIC probe.cpp $(pkg-config --cflags --libs Qt6Core) -o probe && ./probe
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <cstdio>
static void p(const QByteArray& b){ QJsonParseError e; QJsonDocument d=QJsonDocument::fromJson(b,&e); printf("%d %lld|%s\n", int(e.error), (long long)e.offset, d.toJson(QJsonDocument::Compact).constData()); }
int main(){
  QByteArray a; for(int i=0;i<1024;i++) a+='['; for(int i=0;i<1024;i++) a+=']'; p(a);
  QByteArray b; for(int i=0;i<1025;i++) b+='['; for(int i=0;i<1025;i++) b+=']'; p(b);
  QByteArray o; for(int i=0;i<1024;i++) o+="{\"a\":"; o+="1"; for(int i=0;i<1024;i++) o+='}'; p(o);
  QByteArray o2; for(int i=0;i<1025;i++) o2+="{\"a\":"; o2+="1"; for(int i=0;i<1025;i++) o2+='}'; p(o2);
  QByteArray s="["; for(int i=0;i<1100;i++){ s+= i?",[]":"[]"; } s+=",{}"; s+="]"; QJsonParseError e; QJsonDocument::fromJson(s,&e); printf("siblings %d\n", int(e.error));
  QByteArray s2="{"; for(int i=0;i<1100;i++){ s2+= QByteArray(i?",":"")+"\"k"+QByteArray::number(i)+"\":{}"; } s2+="}"; QJsonDocument::fromJson(s2,&e); printf("osiblings %d\n", int(e.error));
  p("\xef\xbb\xbf");
  p("\"\\u0041");
  p("[\"\\u004");
  QJsonArray arr{1,2,QJsonArray{3,4},QJsonObject{{"k",QJsonArray{5}}}};
  printf("%s", QJsonDocument(arr).toJson(QJsonDocument::Indented).constData());
}
// Also: fromJson("[\"\\u0041") gives UnterminatedString (10) and
// fromJson("\xef\xbb\xbf") IllegalValue (5).
