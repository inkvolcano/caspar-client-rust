//! `qtcompat::proxy::EnvRules` against Qt 6 with libproxy (Linux): every
//! line of `golden/proxy.txt` is an environment, a URL and the proxy Qt chose
//! for a request to that URL (`url=`) and for a `QTcpSocket` to its host
//! (`tcp=`). Regenerate with `oracle/network_env/build.sh`.

use qtcompat::proxy::{is_local, split_url, EnvRules, Proxy, ProxyKind, Query};

fn text(proxy: Option<Proxy>) -> String {
    match proxy {
        None => "none".into(),
        Some(proxy) => {
            let kind = match proxy.kind {
                ProxyKind::Http => "http",
                ProxyKind::Socks5 => "socks5",
            };
            let credentials = if proxy.has_credentials() {
                format!("{}:{}@", proxy.user, proxy.password)
            } else {
                String::new()
            };
            format!("{kind} {credentials}{}:{}", proxy.host, proxy.port)
        }
    }
}

fn env_of(text: &str) -> Vec<(String, String)> {
    if text == "-" {
        return Vec::new();
    }
    // NAME=value pairs separated by spaces; "\ " is a space inside a value.
    let mut pairs = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&' ') {
            current.push(' ');
            chars.next();
        } else if c == ' ' {
            pairs.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    pairs.push(current);
    pairs
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (name, value) = p.split_once('=').unwrap();
            (name.to_string(), value.to_string())
        })
        .collect()
}

#[test]
fn env_rules_match_qt_with_libproxy() {
    let golden = include_str!("golden/proxy.txt");
    let mut checked = 0;
    for line in golden.lines() {
        let (case, answer) = line.split_once(" -> ").unwrap();
        let (env_text, url) = case.split_once(" | ").unwrap();
        let env = env_of(env_text);
        let rules =
            EnvRules::from_env(|name| env.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()));
        let (scheme, host, port) = split_url(url).unwrap();
        let pick = |query: Query<'_>| {
            if is_local(&host) {
                None
            } else {
                rules.proxy_for(query)
            }
        };
        let got_url = text(pick(Query::Url {
            scheme: &scheme,
            host: &host,
            port,
        }));
        let got_tcp = text(pick(Query::Tcp {
            host: &host,
            port: port.unwrap_or(5250),
        }));
        assert_eq!(format!("url={got_url} tcp={got_tcp}"), answer, "{case}");
        checked += 1;
    }
    assert!(checked >= 60, "{checked} cases");
}
