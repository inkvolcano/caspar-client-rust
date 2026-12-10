# Writes crates/caspar-common/tests/golden/xml_edge/cases.txt (item 363); then
# xml_edge_probe (g++ -std=c++17 -fPIC xml_edge_probe.cpp $(pkg-config --cflags --libs Qt6Core))
# cases.txt > golden.txt gives what QXmlStreamReader 6.4 reads.
import sys

cases = [
 "<a:b xmlns:a='u'/>", "<a: xmlns:a='u'/>", "<a xmlns:p='u'><p:/></a>", "<a xmlns:p='u'><:b/></a>",
 "<a>\x01</a>", "<a \x01/>", "<a>\ufffe</a>",
 "<a><!-- x", "<a><!-- x\r\ny\rz --></a>", "<a><!-- x -- y --></a>", "<a><!-- x --",
 "<!DOCTYPE a [<!ENTITY x 'a>b'>]><a/>", "<!DOCTYPE a [<!ENTITY x \"a>b\">]><a/>", "<!DOCTYPE a><a/>",
 "<a ", "<a b='1' ", "<a b",
 # Not here: documents under 4 bytes ("<a\n", "<a\r"), where Qt reports a
 # premature end on line 1 although it has read the line break.
 "<a b='1'\n", "<a\n\n", "<a>\n", "<a>\n<b\n", "<a\nb='1'\n", "<a></a\n", "<a \n", "<a\r\n",
 "<?xml version='1.0'?>\n<a\n", "<!DOCTYPE\n",
 "<!DOCTYPE1", "<a><!DOCTYPE1", "<a><!DOCTYPE>", "<!DOCTYPE>",
 "<x:y:z/>", "<a p:/>", "<a xmlns:p='u'></p:>", "<a xmlns:p='u'><p:b></p:></a>",
 "<a xmlns:p='u'><b xmlns:p='v'/><p:c/></a>", "<a><b xmlns:p='u'/><p:c/></a>",
 "<a xmlns:p='u'><b xmlns:p='u'><p:c/></b><p:d/></a>", "<a><b xmlns:p='u'></b><b xmlns:p='v'><p:c/></b><p:d/></a>",
 "<a>x]]>y</a>", "<a>x]y]]z</a>", "<a>]]</a>",
 "<a><![CDATA[x\x01]]></a>", "<a><![CDATA[x\r\ny\rz]]></a>", "<a><![CDATA[x", "<a><![CDATA[]]]]></a>",
 "<?xml version='1.0' standalone='yes'?><a/>", "<?xml version='1.0' standalone='no'?><a/>", "<?xml version='1.0' standalone='maybe'?><a/>",
 "<a><!DOC", "<a><!DOCTYPEX", "<a><![CDATA", "<a><!x>", "<a><!", "<a><![CD", "<!DOCTYPE", "<!DOCTYPEa", "<!-",
 "<a>x", "<a>x&amp;", "<a>  ", "<a>x<",
 "<a\x7f:b/>", "<a:b\x7f/>", "<a\u00d7:b/>", "<a:\u00d7b/>", "<\u00e9:b/>", "<a:\u00e9/>",
 "<a>&1;</a>", "<a>&;</a>", "<a>& </a>", "<a>&-x;</a>", "<!DOCTYPE a [<!ENTITY 1 'x'>]><a/>",
 "<!DOCTYPE a [<!ENTITY -x 'x'>]><a/>", "<?xml version='1.0' 1='x'?><a/>", "<a>\x7f</a>",
 "<!DOCTYPE a [<!ENTITY % 1 'x'>]><a/>", "<a>&", "<a>&\n</a>", "<a b='&1;'/>",
 "<_a/>", "<a _b='1'/>", "<a\t/>", "<a>\r\n</a>",
]
with open(sys.argv[1] if len(sys.argv) > 1 else "cases.txt", "w") as f:
    for c in cases:
        f.write(c.encode("utf-8").hex() + "\n")
