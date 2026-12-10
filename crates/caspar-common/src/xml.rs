//! `Common/Xml.{h,cpp}`: escaping text for the rundown and template data XML.

/// `Xml::encode`: the five XML entities plus newline, carriage return and tab
/// as character references, so they survive being an attribute value.
pub fn encode(data: &str) -> String {
    let mut out = String::with_capacity(data.len());
    for c in data.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
    out
}

/// `Xml::decode`: the replacements in the original's order.
///
/// `&amp;` is replaced first, so `&amp;lt;` decodes all the way to `<` rather
/// than to `&lt;`. That is how every rundown written so far has been read, so
/// it is kept: decoding differently would change what existing files load as.
pub fn decode(data: &str) -> String {
    data.replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&#9;", "\t")
}

#[cfg(test)]
mod tests {
    // Ported from src/Tests/XmlEncodeDecodeTest.cpp.
    use super::*;

    #[test]
    fn encode_ampersand() {
        assert_eq!(encode("a&b"), "a&amp;b");
    }
    #[test]
    fn encode_less_than() {
        assert_eq!(encode("a<b"), "a&lt;b");
    }
    #[test]
    fn encode_greater_than() {
        assert_eq!(encode("a>b"), "a&gt;b");
    }
    #[test]
    fn encode_quote() {
        assert_eq!(encode("a\"b"), "a&quot;b");
    }
    #[test]
    fn encode_apostrophe() {
        assert_eq!(encode("a'b"), "a&apos;b");
    }
    #[test]
    fn encode_newline() {
        assert_eq!(encode("a\nb"), "a&#10;b");
    }
    #[test]
    fn encode_carriage_return() {
        assert_eq!(encode("a\rb"), "a&#13;b");
    }
    #[test]
    fn encode_tab() {
        assert_eq!(encode("a\tb"), "a&#9;b");
    }
    #[test]
    fn roundtrip_simple() {
        assert_eq!(decode(&encode("Hello World")), "Hello World");
    }
    #[test]
    fn roundtrip_special_chars() {
        let original = "a&b<c>d\"e'f\ng\rh\ti";
        assert_eq!(decode(&encode(original)), original);
    }
    #[test]
    fn empty_string() {
        assert_eq!(encode(""), "");
        assert_eq!(decode(""), "");
    }
    #[test]
    fn no_special_chars() {
        let plain = "Hello World 123";
        assert_eq!(encode(plain), plain);
        assert_eq!(decode(plain), plain);
    }
    #[test]
    fn decoding_is_sequential_like_the_original() {
        assert_eq!(decode("&amp;lt;"), "<");
    }
}
