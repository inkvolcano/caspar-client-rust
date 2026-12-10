//! Port of the parts of Qt 6.5 `QUrlQuery` that the HTTP GET/POST commands
//! use: `addQueryItem`, `isEmpty`, `toString()` and `query(FullyEncoded)`,
//! with the default '=' and '&' delimiters.

use super::recode::{self, decode, encode};

/// Key/value pairs held in Qt's PrettyDecoded internal form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlQuery {
    items: Vec<(String, Option<String>)>,
}

/// `QUrlQueryPrivate::recodeFromUser`.
fn recode_from_user(input: &str) -> String {
    recode::recoded(
        input,
        recode::DECODE_RESERVED,
        &[decode('&'), decode('='), decode('#')],
    )
}

impl UrlQuery {
    /// An empty query, as `QUrlQuery()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `QUrlQuery::addQueryItem(key, value)`. The original passes QStrings
    /// that are never null, so every item has a value (possibly empty) and
    /// is written `key=`.
    pub fn add_query_item(&mut self, key: &str, value: &str) {
        self.items
            .push((recode_from_user(key), Some(recode_from_user(value))));
    }

    /// `QUrlQuery::isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `QUrlQuery::query(encoding)`.
    pub fn query(&self, encoding: u32) -> String {
        let mut actions = vec![encode('&'), encode('=')];
        if encoding & recode::ENCODE_DELIMITERS != 0 {
            actions.push(encode('#'));
        }
        let mut result = String::new();
        let mut first = true;
        for (key, value) in &self.items {
            // Qt tests `result.isEmpty()`, so an item that encodes to nothing
            // (an empty key with no value) adds no '&' before the next one.
            if !first && !result.is_empty() {
                result.push('&');
            }
            first = false;
            result.push_str(&recode::recoded(key, encoding, &actions));
            if let Some(value) = value {
                result.push('=');
                result.push_str(&recode::recoded(value, encoding, &actions));
            }
        }
        result
    }

    /// `QUrlQuery::toString()` (PrettyDecoded).
    pub fn to_string_pretty(&self) -> String {
        self.query(recode::PRETTY_DECODED)
    }

    /// `QUrlQuery::toString(QUrl::FullyEncoded)`: the POST body.
    pub fn to_string_encoded(&self) -> String {
        self.query(recode::FULLY_ENCODED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_qurlquery() {
        let mut q = UrlQuery::new();
        q.add_query_item("name", "Hello World");
        q.add_query_item("x", "a&b=c+d%e");
        assert_eq!(
            q.to_string_encoded(),
            "name=Hello%20World&x=a%26b%3Dc+d%25e"
        );
        assert_eq!(q.to_string_pretty(), "name=Hello World&x=a%26b%3Dc+d%25e");
    }
}
