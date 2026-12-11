//! Compares the QUrl/QUrlQuery port with Qt 6 itself.
//!
//! `tests/data/url_golden.txt` is written by `oracle/web_url_oracle.cpp` from
//! the corpus `oracle/web_url_corpus.py` generates (hand-picked URLs plus
//! seeded random ones). Each line holds the case and what Qt produced for
//! HttpRequest::sendGet (QUrl(url) + setQuery), sendPost (QUrl(url) and the
//! FullyEncoded body) or a redirect (QUrl::fromEncoded + resolved).

use qtcompat::url::idna::to_ace;
use qtcompat::url::query::UrlQuery;
use qtcompat::url::qurl::QUrl;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn unhex_str(s: &str) -> String {
    String::from_utf8(unhex(s)).unwrap()
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn describe(tag: &str, u: &QUrl) -> String {
    format!(
        " {tag}={},{},{},{},{},{},{},{}",
        u.is_valid() as i32,
        hex(&u.to_qstring()),
        hex(&u.to_encoded()),
        if u.scheme() == "http" || u.scheme() == "https" {
            hex(&u.request_uri())
        } else {
            "-".to_string()
        },
        hex(&u.host()),
        u.port(),
        hex(u.scheme()),
        hex(&to_ace(&u.host())),
    )
}

// difference: web/unicode-host-names
#[test]
fn qurl_matches_qt() {
    // CASPAR_WEB_URL_GOLDEN points at a larger oracle run when fuzzing:
    //   python3 oracle/web_url_corpus.py 50000 7 | ./web_url_oracle > /tmp/g.txt
    let extra = std::env::var("CASPAR_WEB_URL_GOLDEN")
        .ok()
        .map(|p| std::fs::read_to_string(p).unwrap());
    let golden = extra
        .as_deref()
        .unwrap_or(include_str!("data/url_golden.txt"));
    let mut failures = Vec::new();
    let mut count = 0;
    for line in golden.lines() {
        let Some(split) = line.find(' ') else {
            continue;
        };
        let (case, expected) = (&line[..split], &line[split..]);
        let f: Vec<&str> = case.split('\t').collect();
        let mut actual = String::new();
        if f[0] == "q" {
            let mut query = UrlQuery::new();
            let mut i = 2;
            while i + 1 < f.len() {
                query.add_query_item(&unhex_str(f[i]), &unhex_str(f[i + 1]));
                i += 2;
            }
            let mut get = QUrl::parse(&unhex_str(f[1]));
            get.set_url_query(&query);
            actual += &describe("get", &get);
            let post = QUrl::parse(&unhex_str(f[1]));
            actual += &describe("post", &post);
            actual += &format!(" body={}", hex(&query.to_string_encoded()));
        } else {
            let base = QUrl::parse(&unhex_str(f[1]));
            let location = QUrl::from_encoded(&unhex(f.get(2).copied().unwrap_or("")));
            actual += &format!(
                " locvalid={} rel={}",
                location.is_valid() as i32,
                location.is_relative() as i32
            );
            let resolved = if location.is_relative() {
                base.resolved(&location)
            } else {
                location
            };
            actual += &describe("res", &resolved);
        }
        count += 1;
        if actual != expected {
            failures.push(format!(
                "case {:?}\n  qt:   {expected}\n  rust: {actual}",
                f[1..].iter().map(|x| unhex_str(x)).collect::<Vec<_>>()
            ));
        }
    }
    assert!(
        count > 2000 || extra.is_some(),
        "golden file has {count} cases"
    );
    assert!(
        failures.is_empty(),
        "{} of {count} cases differ from Qt:\n{}",
        failures.len(),
        failures
            .iter()
            .take(15)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
