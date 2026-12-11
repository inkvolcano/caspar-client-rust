//! Differential test against Qt itself (work item 170): random inputs through
//! qtcompat and through `oracle/qtcompat/differential.cpp`, compared case by case.
//!
//! Covers `QString::arg`/`number` for doubles and floats ('f' and 'g' at many
//! precisions, ties, -0, inf, nan, shortest), `toDouble`/`toInt`/`toLongLong`
//! with whitespace and locale-shaped text, `QUrl` parsing and output,
//! `resolved`, `QUrlQuery`, `QUrl::toAce`, percent encoding and `QHostAddress`.
//!
//! Two tests:
//!
//! * `replays_recorded_qt_answers` replays `tests/golden/differential.txt.gz`,
//!   a fixed-seed run recorded under Qt, so it runs everywhere without Qt.
//! * `matches_qt_on_fresh_random_inputs` makes new cases each run and asks the
//!   oracle. It builds the oracle with g++ and `pkg-config Qt6Network` (apt
//!   qt6-base-dev), or uses the program in `QTCOMPAT_DIFF_ORACLE`. Without
//!   either it says so and passes, unless `QTCOMPAT_DIFF_REQUIRE=1`.
//!
//! Knobs: `QTCOMPAT_DIFF_SEED` (default: from the clock, printed on failure),
//! `QTCOMPAT_DIFF_SCALE` (case count multiplier, default 1, about 25,000
//! cases), `QTCOMPAT_DIFF_SHOW` (differences listed per operation, default 8), `QTCOMPAT_DIFF_BLESS=1` (rewrite the golden file from seed 170 with
//! the oracle; record which Qt in `tests/golden/differential.QT_VERSION`).
//!
//! Every Qt version the oracle is built against must give the same answers:
//! run the live test once under each (6.4.2 from apt, 6.5.3 from aqt with
//! `QTCOMPAT_DIFF_ORACLE` pointing at a build against it).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use qtcompat::ip::HostAddress;
use qtcompat::percent;
use qtcompat::{fmt_f, fmt_g, fmt_g_precision, fmt_shortest};

/// The precisions the oracle writes 'f' and 'g' at, in its order.
const PRECISIONS: [usize; 19] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15, 16, 17, 18, 20, 25, 30,
];

// --- random inputs ----------------------------------------------------------

/// SplitMix64: small, seedable, same sequence everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }
    /// `n` picks from `pool`, concatenated.
    fn string(&mut self, pool: &[&str], max: usize) -> String {
        let n = self.below(max + 1);
        (0..n).map(|_| self.pick(pool)).collect()
    }
}

fn double(rng: &mut Rng) -> f64 {
    const SPECIAL: [f64; 22] = [
        0.0,
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        999_999.5,
        9_999_995.0,
        0.5,
        -0.5,
        1e21,
        1e-5,
        0.000_099_999_5,
        1e16,
        9.007_199_254_740_993e15,
        29.97,
        59.94,
        0.1,
    ];
    match rng.below(9) {
        0 => f64::from_bits(rng.next()),
        1 => {
            // k / 2^n: exact binary fractions, ties at many places.
            let k = rng.next() as i64 % 20_000_000;
            k as f64 / (1u64 << rng.below(31)) as f64
        }
        2 | 3 => {
            // Decimal-looking values, as a user types them.
            let digits = 1 + rng.below(17);
            let mantissa: String = (0..digits)
                .map(|_| char::from(b'0' + rng.below(10) as u8))
                .collect();
            let exp = rng.below(61) as i32 - 30;
            let sign = if rng.chance(2) { "-" } else { "" };
            format!("{sign}{mantissa}e{exp}").parse().unwrap()
        }
        4 => {
            // A decimal tie (…5 in the last place) nudged by a few ulps.
            let digits = 1 + rng.below(8);
            let mantissa: String = (0..digits)
                .map(|_| char::from(b'0' + rng.below(10) as u8))
                .chain(std::iter::once('5'))
                .collect();
            let exp = rng.below(21) as i32 - 12;
            let d: f64 = format!("{mantissa}e{exp}").parse().unwrap();
            let nudge = rng.below(5) as i64 - 2;
            let d = f64::from_bits((d.to_bits() as i64 + nudge) as u64);
            if rng.chance(2) {
                -d
            } else {
                d
            }
        }
        5 => f32::from_bits(rng.next() as u32) as f64,
        6 => {
            // A float as an f32 holds a typed value, read back as double.
            let d: f32 = format!("{}.{}", rng.below(100_000), rng.below(1000))
                .parse()
                .unwrap();
            d as f64
        }
        7 => {
            let d = rng.next() as f64 / (1u64 << rng.below(64)) as f64;
            if rng.chance(2) {
                -d.trunc()
            } else {
                d.trunc() + 0.5
            }
        }
        _ => SPECIAL[rng.below(SPECIAL.len())],
    }
}

const SPACES: [&str; 14] = [
    " ", " ", "\t", "\n", "\r", "\u{b}", "\u{c}", "\u{a0}", "\u{85}", "\u{3000}", "\u{2028}",
    "\u{200b}", "\u{feff}", "\u{1680}",
];

fn number_text(rng: &mut Rng, float: bool) -> String {
    let mut s = String::new();
    if rng.chance(3) {
        s += &rng.string(&SPACES, 2);
    }
    match rng.below(12) {
        0 => s += rng.pick(&["+", "-", "--", "+-", "\u{2212}", ""]),
        1 | 2 => s += "-",
        3 => s += "+",
        _ => {}
    }
    if rng.chance(10) {
        // Values next to the integer limits.
        s += rng.pick(&[
            "2147483647",
            "2147483648",
            "2147483646",
            "4294967296",
            "9223372036854775807",
            "9223372036854775808",
            "18446744073709551616",
            "99999999999999999999999",
            "1.7976931348623157e308",
            "1.7976931348623159e308",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "4.9406564584124654e-324",
            "2.2250738585072011e-308",
        ]);
    } else if rng.chance(8) {
        s += rng.pick(&[
            "inf", "INF", "Inf", "nan", "NaN", "NAN", "infinity", "Infinity", "0x10", "0X1p3",
            "0b1", "1,000", "1,5", "1.000,5", "1'000", "1_000", "1 000", "١٢٣", "１２", "٫5", "e5",
            ".", "..", ".e1", "1e", "1e+", "1.", ".5", "00", "0", "-0", "0e0", "1d", "1f",
        ]);
    } else {
        let lead = rng.below(4);
        s += &"0".repeat(if rng.chance(4) { lead } else { 0 });
        let digits = if rng.chance(30) {
            300 + rng.below(200)
        } else {
            rng.below(12)
        };
        for _ in 0..digits {
            s.push(char::from(b'0' + rng.below(10) as u8));
        }
        if float && rng.chance(2) {
            s.push('.');
            for _ in 0..rng.below(10) {
                s.push(char::from(b'0' + rng.below(10) as u8));
            }
        }
        if float && rng.chance(4) {
            s += rng.pick(&["e", "E"]);
            s += rng.pick(&["", "+", "-"]);
            let max = if rng.chance(5) { 100_000 } else { 400 };
            s += &rng.below(max).to_string();
        }
    }
    if rng.chance(10) {
        s += rng.pick(&["x", " 1", ",", ".", "e", "%", "\u{0}", "\u{301}"]);
    }
    if rng.chance(3) {
        s += &rng.string(&SPACES, 2);
    }
    s
}

const URL_CHARS: [&str; 52] = [
    "a",
    "b",
    "Z",
    "0",
    "9",
    "-",
    ".",
    "_",
    "~",
    "!",
    "$",
    "&",
    "'",
    "(",
    ")",
    "*",
    "+",
    ",",
    ";",
    "=",
    ":",
    "@",
    "/",
    "?",
    "#",
    "[",
    "]",
    "%",
    "%20",
    "%2F",
    "%2f",
    "%25",
    "%zz",
    "%e2%82%ac",
    "%C3%A9",
    "%00",
    " ",
    "\t",
    "\n",
    "é",
    "€",
    "😀",
    "\u{7f}",
    "\u{0}",
    "<",
    ">",
    "\"",
    "{",
    "|",
    "\\",
    "^",
    "`",
];

fn url_part(rng: &mut Rng, max: usize) -> String {
    rng.string(&URL_CHARS, max)
}

fn url_text(rng: &mut Rng) -> String {
    if rng.chance(8) {
        return url_part(rng, 20);
    }
    if rng.chance(8) {
        return rng
            .pick(&[
                "",
                "mailto:a@b.c",
                "file:///C:/x%20y.mov",
                "file:/tmp/x",
                "file://server/share/x",
                "C:/x",
                "c:\\x",
                "//host/path",
                "/abs/path",
                "rel/path",
                "?q",
                "#f",
                "urn:isbn:0451450523",
                "http:",
                "http:/",
                "http://",
                "http:///x",
                "http://[",
                "http://]",
                "data:text/plain,hi",
                ":",
                "a:b:c",
                "localhost:5250",
                "127.0.0.1:8000/x",
            ])
            .to_string();
    }
    let mut s = String::new();
    s += rng.pick(&[
        "http:", "https:", "HTTP:", "Https:", "ftp:", "file:", "ws:", "a+b.c-d:", "1x:", "x y:",
        "", "é:", "http",
    ]);
    if !rng.chance(6) {
        s += "//";
        s += &match rng.below(8) {
            0 => url_part(rng, 4) + "@",
            1 => format!("{}:{}@", url_part(rng, 3), url_part(rng, 3)),
            2 => rng
                .pick(&[
                    "user@",
                    "user:pass@",
                    ":pass@",
                    "@",
                    "u%40x:p%3Ax@",
                    "a@b@",
                    "u:@",
                ])
                .to_string(),
            _ => String::new(),
        };
        s += &match rng.below(6) {
            0 => url_part(rng, 6),
            _ => rng
                .pick(&[
                    "example.com",
                    "Example.COM",
                    "127.0.0.1",
                    "[::1]",
                    "[fe80::1%25eth0]",
                    "[fe80::1%eth0]",
                    "[FE80::A:B%251]",
                    "[v1.x]",
                    "[v1F.a:b]",
                    "[::ffff:1.2.3.4]",
                    "[1:2:3:4:5:6:7:8]",
                    "[1:2:3:4:5:6:7:8:9]",
                    "[::1",
                    "[]",
                    "xn--bcher-kva.de",
                    "XN--BCHER-KVA.de",
                    "bücher.de",
                    "ÄÖÜ.DE",
                    "straße.de",
                    "a_b.com",
                    "",
                    "..",
                    "a..b",
                    ".com",
                    "com.",
                    "%41.com",
                    "host%20name",
                    "localhost",
                    "256.1.1.1",
                    "0x7f.1",
                    "1.2.3",
                    "1.2.3.4.5",
                    "::1",
                    "server",
                    "a b",
                    "例え.テスト",
                    "😀.com",
                    "x\u{ad}y.com",
                ])
                .to_string(),
        };
        s += rng.pick(&[
            "",
            "",
            "",
            ":80",
            ":0",
            ":65535",
            ":65536",
            ":-1",
            ":abc",
            ":",
            ":080",
            ":99999999999",
            ":5250",
        ]);
    }
    let segments = rng.below(5);
    for i in 0..segments {
        if i > 0 || rng.chance(3) || !s.is_empty() {
            s.push('/');
        }
        s += &match rng.below(4) {
            0 => url_part(rng, 4),
            _ => rng
                .pick(&[
                    "", ".", "..", "a", "b c", "%2e%2e", "%2E", "x;y", "€", "...", "C:", "a%2Fb",
                ])
                .to_string(),
        };
    }
    if rng.chance(3) {
        s.push('?');
        s += &url_part(rng, 6);
    }
    if rng.chance(4) {
        s.push('#');
        s += &url_part(rng, 4);
    }
    s
}

fn relative_url(rng: &mut Rng) -> String {
    if rng.chance(3) {
        return url_text(rng);
    }
    let mut s: String = rng
        .pick(&[
            "",
            "x",
            "../x",
            "../../..",
            "../../../../g",
            "/x",
            "//h/x",
            "?q",
            "#f",
            "g;x?y#s",
            "./",
            ".",
            "..",
            "../",
            "http:g",
            "g/./h/../i",
            "/./g",
            "/../g",
            "g.",
            ".g",
            "g..",
            "..g",
            "./../g",
            "g/",
            "//",
            "///x",
            "x:y",
            "%2e%2e/x",
        ])
        .to_string();
    if rng.chance(4) {
        s += &url_part(rng, 4);
    }
    s
}

fn host_text(rng: &mut Rng) -> String {
    let mut s = String::new();
    if rng.chance(5) {
        s += &rng.string(&SPACES, 2);
    }
    let number = |rng: &mut Rng| -> String {
        let v = match rng.below(5) {
            0 => rng.below(256) as u64,
            1 => rng.below(10) as u64,
            2 => rng.next() % 0x1_0000_0000,
            3 => 255 + rng.below(3) as u64,
            _ => rng.next() % 100_000_000_000,
        };
        match rng.below(6) {
            0 => format!("0x{v:x}"),
            1 => format!("0X{v:X}"),
            2 => format!("0{v:o}"),
            _ => v.to_string(),
        }
    };
    match rng.below(10) {
        0..=3 => {
            let parts = if rng.chance(4) { 1 + rng.below(5) } else { 4 };
            for i in 0..parts {
                if i > 0 {
                    s.push('.');
                }
                s += &number(rng);
            }
            if rng.chance(15) {
                s.push('.');
            }
        }
        4..=8 => {
            let groups = rng.below(10);
            let gap = if rng.chance(2) {
                Some(rng.below(groups + 1))
            } else {
                None
            };
            let mut parts = Vec::new();
            for i in 0..groups {
                if Some(i) == gap {
                    parts.push(String::new());
                }
                let n = if rng.chance(15) { 5 } else { 1 + rng.below(4) };
                let g: String = (0..n)
                    .map(|_| char::from(*b"0123456789abcdefABCDEF".get(rng.below(22)).unwrap()))
                    .collect();
                parts.push(g);
            }
            if gap == Some(groups) {
                parts.push(String::new());
            }
            let mut text = parts.join(":");
            if text.starts_with(':') || text.is_empty() {
                text.insert(0, ':');
            }
            if text.ends_with(':') && !text.ends_with("::") {
                text.push(':');
            }
            if rng.chance(5) {
                text += &format!(
                    ":{}.{}.{}.{}",
                    rng.below(260),
                    rng.below(256),
                    rng.below(256),
                    rng.below(256)
                );
            }
            s += &text;
            if rng.chance(4) {
                s += rng.pick(&["%eth0", "%1", "%", "%25eth0", "%lo%0", "%en 0", "%€"]);
            }
            if rng.chance(15) {
                s = format!("[{s}]");
            }
        }
        _ => {
            s += &rng.string(
                &[
                    "1", "2", ".", ":", "::", "f", "x", " ", "%", "0x", "-", "+", "٣", "１",
                ],
                10,
            );
        }
    }
    if rng.chance(5) {
        s += &rng.string(&SPACES, 2);
    }
    s
}

fn bytes(rng: &mut Rng) -> Vec<u8> {
    let n = rng.below(12);
    (0..n)
        .map(|_| match rng.below(6) {
            0 => b'%',
            1 => *b"0123456789abcdefABCDEFgz".get(rng.below(24)).unwrap(),
            2 => rng.next() as u8,
            3 => 0x80 | (rng.next() as u8 & 0x7f),
            _ => *b"aZ09-._~ +/?#&=:@!*'()".get(rng.below(22)).unwrap(),
        })
        .collect()
}

fn domain(rng: &mut Rng) -> String {
    let labels = rng.below(4);
    let mut out = Vec::new();
    for _ in 0..labels {
        out.push(match rng.below(7) {
            0 => rng.string(
                &[
                    "a", "B", "-", "0", "_", "ü", "ß", "Σ", "ς", "中", "文", "😀", "\u{200d}",
                    "\u{301}", "Ａ",
                ],
                8,
            ),
            1 => "x".repeat(60 + rng.below(8)),
            2 => format!(
                "xn--{}",
                rng.string(&["a", "b", "z", "9", "-", "kva", "bcher"], 5)
            ),
            _ => rng
                .pick(&[
                    "example",
                    "bücher",
                    "BÜCHER",
                    "straße",
                    "ελληνικά",
                    "例え",
                    "テスト",
                    "xn--bcher-kva",
                    "com",
                    "de",
                    "",
                    "a-",
                    "-a",
                    "ab--cd",
                ])
                .to_string(),
        });
    }
    let sep = rng.pick(&[".", ".", ".", "。", "．", "｡"]);
    let mut s = out.join(sep);
    if rng.chance(8) {
        s.insert(0, '.');
    }
    if rng.chance(8) {
        s.push('.');
    }
    s
}

// --- cases and answers ------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn text(s: &str) -> String {
    String::from_utf8(unhex(s)).unwrap()
}

/// One case as the oracle reads it: `op<TAB>arg...`.
fn cases(seed: u64, scale: usize) -> Vec<String> {
    let mut rng = Rng(seed);
    let mut out = Vec::new();
    let mut add = |count: usize, rng: &mut Rng, make: &dyn Fn(&mut Rng) -> String| {
        for _ in 0..count * scale {
            out.push(make(rng));
        }
    };
    add(4000, &mut rng, &|r| {
        format!("num\t{:016x}", double(r).to_bits())
    });
    add(3000, &mut rng, &|r| {
        format!("tod\t{}", hex(number_text(r, true).as_bytes()))
    });
    add(2000, &mut rng, &|r| {
        let float = r.chance(4);
        format!("toi\t{}", hex(number_text(r, float).as_bytes()))
    });
    add(3000, &mut rng, &|r| {
        format!("host\t{}", hex(host_text(r).as_bytes()))
    });
    add(1000, &mut rng, &|r| format!("pct\t{}", hex(&bytes(r))));
    {
        add(4000, &mut rng, &|r| {
            format!("url\t{}", hex(url_text(r).as_bytes()))
        });
        add(1000, &mut rng, &|r| {
            let mut b = url_text(r).into_bytes();
            if !b.is_empty() && r.chance(2) {
                let at = r.below(b.len());
                b[at] = 0x80 | r.next() as u8;
            }
            format!("urle\t{}", hex(&b))
        });
        add(2000, &mut rng, &|r| {
            let base = if r.chance(4) {
                url_text(r)
            } else {
                "http://a/b/c/d;p?q".to_string()
            };
            format!(
                "res\t{}\t{}",
                hex(base.as_bytes()),
                hex(relative_url(r).as_bytes())
            )
        });
        add(1000, &mut rng, &|r| {
            let mut line = "qry".to_string();
            for _ in 0..r.below(4) {
                let pool = [
                    "a", "Z", " ", "+", "&", "=", "#", "%", "%26", "%3D", "%2B", "?", "/", "é",
                    "😀", "\u{0}", "",
                ];
                line += &format!(
                    "\t{}\t{}",
                    hex(r.string(&pool, 5).as_bytes()),
                    hex(r.string(&pool, 5).as_bytes())
                );
            }
            line
        });
        add(1500, &mut rng, &|r| {
            format!("ace\t{}", hex(domain(r).as_bytes()))
        });
    }
    // Items 308/309: base-16 toInt and the QString shaping helpers. Last, so
    // the cases above keep their seeds.
    add(1500, &mut rng, &|r| {
        let pool = [
            "0", "1", "7", "9", "a", "F", "f", "x", "X", "0x", "0X", "-", "+", " ", "\t", "g",
            "ff", "7fffffff", "80000000", "ffffffff", "\u{a0}", "\u{0}", ".",
        ];
        format!("toi16\t{}", hex(r.string(&pool, 5).as_bytes()))
    });
    add(1500, &mut rng, &|r| {
        let pool = [
            "a",
            "B",
            " ",
            "  ",
            "\t",
            "\n",
            "\u{a0}",
            "\u{2003}",
            "\u{3000}",
            "\u{85}",
            "/",
            "::",
            ".",
            "é",
            "ß",
            "😀",
            "\u{1d400}",
            "x",
        ];
        format!(
            "qstr\t{}\t{}\t{}",
            hex(r.string(&pool, 8).as_bytes()),
            r.below(6),
            r.below(6)
        )
    });
    out
}

#[cfg(feature = "url")]
fn describe_url(u: &qtcompat::url::QUrl) -> String {
    use qtcompat::url::{idna, qurl, recode};
    let (user, password) = u.credentials().unwrap_or_default();
    let request = if u.scheme() == "http" || u.scheme() == "https" {
        hex(u.request_uri().as_bytes())
    } else {
        "*".into()
    };
    [
        (u.is_valid() as u8).to_string(),
        (u.is_empty() as u8).to_string(),
        (u.is_relative() as u8).to_string(),
        (u.has_query() as u8).to_string(),
        hex(u.scheme().as_bytes()),
        hex(u.host().as_bytes()),
        hex(u.host_encoded().as_bytes()),
        u.port().to_string(),
        hex(u.to_qstring().as_bytes()),
        hex(u.to_encoded().as_bytes()),
        hex(u.query_encoded().as_bytes()),
        hex(user.as_bytes()),
        hex(password.as_bytes()),
        hex(u
            .to_string_with(qurl::REMOVE_USER_INFO | qurl::REMOVE_PORT)
            .as_bytes()),
        hex(u
            .to_string_with(qurl::REMOVE_QUERY | qurl::REMOVE_FRAGMENT | recode::FULLY_ENCODED)
            .as_bytes()),
        request,
        hex(idna::to_ace(&u.host()).as_bytes()),
    ]
    .join("|")
}

/// What the port answers for one case, in the oracle's format.
fn port_answer(case: &str) -> String {
    let a: Vec<&str> = case.split('\t').collect();
    match a[0] {
        "num" => {
            let d = f64::from_bits(u64::from_str_radix(a[1], 16).unwrap());
            let mut f = vec![fmt_g(d), fmt_g(d), fmt_g(d as f32 as f64)];
            for p in PRECISIONS {
                f.push(fmt_f(d, p));
                f.push(fmt_g_precision(d, p));
            }
            f.push(fmt_f(d, 3));
            f.push(fmt_g_precision(d, 3));
            f.push(fmt_shortest(d));
            f.join("|")
        }
        "tod" => {
            let s = text(a[1]);
            match qtcompat::to_double(&s) {
                Some(d) => format!("1|{:x}", d.to_bits()),
                None => match qtcompat::to_double_or_zero(&s) {
                    0.0 => "0|0".into(),
                    d => format!("0|{:x}", d.to_bits()),
                },
            }
        }
        "toi16" => {
            let s = text(a[1]);
            let i = qtcompat::to_int_base(&s, 16);
            let l = qtcompat::to_long_long_base(&s, 16);
            format!(
                "{}|{}|{}|{}",
                i.is_some() as u8,
                i.unwrap_or(0),
                l.is_some() as u8,
                l.unwrap_or(0)
            )
        }
        "qstr" => {
            use qtcompat::string;
            let s = text(a[1]);
            let pos: usize = a[2].parse().unwrap();
            let n: usize = a[3].parse().unwrap();
            // mid() that would cut a surrogate pair is left out: a Rust
            // String cannot hold half of one.
            let units: Vec<u16> = s.encode_utf16().collect();
            let cuts = |i: usize| i > 0 && i < units.len() && (0xDC00..0xE000).contains(&units[i]);
            let mid = if cuts(pos) || cuts(pos + n) {
                "*".to_string()
            } else {
                hex(string::mid_utf16(&s, pos, Some(n)).as_bytes())
            };
            [
                hex(string::simplified(&s).as_bytes()),
                hex(qtcompat::case::to_upper(&s).as_bytes()),
                hex(string::right_justified(&s, n, '0').as_bytes()),
                mid,
                hex(string::section_first_str(&s, "::").as_bytes()),
                hex(string::section_last(&s, '/').as_bytes()),
            ]
            .join("|")
        }
        "toi" => {
            let s = text(a[1]);
            let i = qtcompat::to_int(&s);
            let l = qtcompat::to_long_long(&s);
            format!(
                "{}|{}|{}|{}|{}",
                i.is_some() as u8,
                i.unwrap_or(0),
                l.is_some() as u8,
                l.unwrap_or(0),
                qtcompat::to_int_or_zero(&s)
            )
        }
        "host" => match HostAddress::parse(&text(a[1])) {
            None => "null".into(),
            Some(h) => format!(
                "{}|{}|{}",
                if h.ip().is_ipv4() { 4 } else { 6 },
                hex(h.to_string().as_bytes()),
                hex(h.scope_id().as_bytes())
            ),
        },
        "pct" => {
            let b = unhex(a[1]);
            format!(
                "{}|{}",
                hex(&percent::from_percent_encoding(&b)),
                hex(&percent::to_percent_encoding(&b))
            )
        }
        #[cfg(feature = "url")]
        "url" => describe_url(&qtcompat::url::QUrl::parse(&text(a[1]))),
        #[cfg(feature = "url")]
        "urle" => describe_url(&qtcompat::url::QUrl::from_encoded(&unhex(a[1]))),
        #[cfg(feature = "url")]
        "res" => {
            use qtcompat::url::QUrl;
            let r = QUrl::parse(&text(a[1])).resolved(&QUrl::parse(&text(a[2])));
            format!(
                "{}|{}|{}",
                r.is_valid() as u8,
                hex(r.to_qstring().as_bytes()),
                hex(r.to_encoded().as_bytes())
            )
        }
        #[cfg(feature = "url")]
        "qry" => {
            let mut q = qtcompat::url::UrlQuery::new();
            for pair in a[1..].chunks(2) {
                q.add_query_item(&text(pair[0]), &text(pair[1]));
            }
            format!(
                "{}|{}|{}",
                q.is_empty() as u8,
                hex(q.to_string_pretty().as_bytes()),
                hex(q.to_string_encoded().as_bytes())
            )
        }
        #[cfg(feature = "url")]
        "ace" => hex(qtcompat::url::idna::to_ace(&text(a[1])).as_bytes()),
        other => panic!("unknown op {other}"),
    }
}

/// Where the port is known to differ from Qt on purpose, with the reason.
/// Returns `Some(reason)` for a case that may differ.
fn known_difference(case: &str, qt: &str) -> Option<&'static str> {
    let op = case.split('\t').next().unwrap();
    match op {
        // Qt's removeDotsFromPath, after skipping a "./" or "../" that is the
        // whole merged path, copies the string's NUL terminator ("scheme:" +
        // "./" resolves to "scheme:%00"). The port stops at the end instead.
        // Only a base without '/' in its path and without a host gets there;
        // an HTTP redirect's base always has a host.
        "res" if qt.split('|').nth(1).is_some_and(|f| text(f).contains("%00") && !port_answer(case).contains("253030")) => {
            Some("removeDotsFromPath copies the NUL terminator after a whole \"./\" or \"../\"")
        }
        "res" if ["./", "../"].contains(&text(case.split('\t').nth(2).unwrap()).split(['?', '#']).next().unwrap()) => {
            Some("removeDotsFromPath copies the NUL terminator after a whole \"./\" or \"../\"")
        }
        // Qt 6.4's own UTS #46 table (Unicode 14) disallows the Georgian
        // capitals U+10A0..U+10CD, which the idna crate's newer table maps to
        // small letters, and every code point Unicode 14 had not assigned,
        // which the crate's mapper lets through. A host name with one is
        // invalid in Qt and valid here. The generator only makes code points
        // unassigned in Unicode 14 above U+3134A (by corrupting a byte).
        "url" | "urle" | "res" | "ace"
            if case.split('\t').skip(1).any(|a| {
                String::from_utf8_lossy(&unhex(a)).chars().any(|c| {
                    ('\u{10a0}'..='\u{10cd}').contains(&c) || c > '\u{3134a}'
                })
            }) =>
        {
            Some("Qt's IDNA table (Unicode 14) disallows Georgian capitals and unassigned code points")
        }
        _ => None,
    }
}

/// Compares the port with Qt's answers; panics with a report on differences.
fn compare(pairs: &[(String, String)], what: &str) {
    let mut failures: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut count = 0;
    for (case, qt) in pairs {
        let op = case.split('\t').next().unwrap();
        if op != "num"
            && op != "tod"
            && op != "toi"
            && op != "toi16"
            && op != "qstr"
            && op != "host"
            && op != "pct"
            && !cfg!(feature = "url")
        {
            continue;
        }
        count += 1;
        let port = port_answer(case);
        if &port != qt && known_difference(case, qt).is_none() {
            failures
                .entry(op)
                .or_default()
                .push(explain(case, qt, &port));
        }
    }
    assert!(count > 0, "{what}: no cases");
    if failures.is_empty() {
        eprintln!("{what}: {count} cases match Qt");
        return;
    }
    let total: usize = failures.values().map(Vec::len).sum();
    let mut report = format!("{what}: {total} of {count} cases differ from Qt\n");
    for (op, list) in &failures {
        report += &format!("== {op}: {} differ\n", list.len());
        let show = std::env::var("QTCOMPAT_DIFF_SHOW").map_or(8, |s| s.parse().unwrap_or(8));
        for f in list.iter().take(show) {
            report += f;
        }
    }
    panic!("{report}");
}

/// A readable account of one difference: the input decoded, and each field
/// where Qt and the port disagree.
fn explain(case: &str, qt: &str, port: &str) -> String {
    let a: Vec<&str> = case.split('\t').collect();
    let input = match a[0] {
        "num" => format!(
            "{:e} ({})",
            f64::from_bits(u64::from_str_radix(a[1], 16).unwrap()),
            a[1]
        ),
        "pct" | "urle" => format!("{:?}", String::from_utf8_lossy(&unhex(a[1]))),
        _ => a[1..]
            .iter()
            .map(|x| format!("{:?}", text(x)))
            .collect::<Vec<_>>()
            .join(" "),
    };
    // Which fields hold hex text (the others are numbers or flags).
    let is_text = |i: usize| match a[0] {
        "url" | "urle" => ![0, 1, 2, 3, 7].contains(&i),
        "res" | "qry" | "host" => i > 0,
        "pct" | "ace" => true,
        _ => false,
    };
    let decode = |i: usize, f: &str| -> String {
        if is_text(i) && f != "-" && f != "*" {
            format!("{:?}", String::from_utf8_lossy(&unhex(f)))
        } else {
            f.to_string()
        }
    };
    let mut out = format!("  {} {input}\n", a[0]);
    let (q, p): (Vec<&str>, Vec<&str>) = (qt.split('|').collect(), port.split('|').collect());
    for i in 0..q.len().max(p.len()) {
        let (qf, pf) = (
            q.get(i).copied().unwrap_or("<none>"),
            p.get(i).copied().unwrap_or("<none>"),
        );
        if qf != pf {
            out += &format!(
                "    field {i}: Qt {}  port {}\n",
                decode(i, qf),
                decode(i, pf)
            );
        }
    }
    out
}

// --- the oracle ---------------------------------------------------------------

fn oracle_source() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../oracle/qtcompat/differential.cpp")
}

/// The oracle program: `QTCOMPAT_DIFF_ORACLE`, or built here against the
/// system Qt. `None` when neither is possible.
fn oracle() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("QTCOMPAT_DIFF_ORACLE") {
        return Some(PathBuf::from(path));
    }
    let flags = Command::new("pkg-config")
        .args(["--cflags", "--libs", "Qt6Network"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let flags = String::from_utf8(flags.stdout).ok()?;
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qtcompat-differential");
    let status = Command::new("g++")
        .args(["-std=c++17", "-fPIC", "-O1"])
        .arg(oracle_source())
        .arg("-o")
        .arg(&out)
        .args(flags.split_whitespace())
        .status()
        .ok()?;
    status.success().then_some(out)
}

fn ask_qt(program: &PathBuf, cases: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the oracle starts");
    let mut stdin = child.stdin.take().unwrap();
    let input: String = cases.iter().map(|c| format!("{c}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).unwrap());
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    writer.join().unwrap();
    assert!(child.wait().unwrap().success(), "the oracle failed");
    let answers: Vec<String> = output.lines().map(str::to_string).collect();
    assert_eq!(answers.len(), cases.len(), "one answer per case");
    answers
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/differential.txt.gz")
}

/// The seed and scale the golden file is recorded with.
const GOLDEN_SEED: u64 = 170;

#[test]
fn replays_recorded_qt_answers() {
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(golden_path()).expect("golden file"))
        .read_to_string(&mut text)
        .unwrap();
    let pairs: Vec<(String, String)> = text
        .lines()
        .map(|l| {
            let (case, answer) = l.split_once("\t=\t").unwrap();
            (case.to_string(), answer.to_string())
        })
        .collect();
    assert!(pairs.len() > 15_000, "the golden file is complete");
    compare(&pairs, "recorded cases");
}

#[test]
fn matches_qt_on_fresh_random_inputs() {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let Some(program) = oracle() else {
        let msg =
            "no Qt oracle: install qt6-base-dev (g++, pkg-config) or set QTCOMPAT_DIFF_ORACLE";
        assert!(env("QTCOMPAT_DIFF_REQUIRE").is_none(), "{msg}");
        eprintln!("skipped: {msg}");
        return;
    };
    if env("QTCOMPAT_DIFF_BLESS").is_some() {
        let cases = cases(GOLDEN_SEED, 1);
        let answers = ask_qt(&program, &cases);
        let mut gz = flate2::write::GzEncoder::new(
            std::fs::File::create(golden_path()).unwrap(),
            flate2::Compression::best(),
        );
        // Every third number case keeps the file under 1 MB; each is 43 formats.
        let mut numbers = 0;
        for (c, a) in cases.iter().zip(&answers) {
            if c.starts_with("num\t") {
                numbers += 1;
                if numbers % 3 != 0 {
                    continue;
                }
            }
            writeln!(gz, "{c}\t=\t{a}").unwrap();
        }
        gz.finish().unwrap();
        let version = Command::new("pkg-config")
            .args(["--modversion", "Qt6Core"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        std::fs::write(
            golden_path().with_file_name("differential.QT_VERSION"),
            version + "\n",
        )
        .unwrap();
        eprintln!("wrote {} cases to {}", cases.len(), golden_path().display());
    }
    let seed = env("QTCOMPAT_DIFF_SEED")
        .map(|s| s.parse().expect("QTCOMPAT_DIFF_SEED is a number"))
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let scale = env("QTCOMPAT_DIFF_SCALE").map_or(1, |s| s.parse().expect("a number"));
    let cases = cases(seed, scale);
    let answers = ask_qt(&program, &cases);
    let pairs: Vec<(String, String)> = cases.into_iter().zip(answers).collect();
    compare(
        &pairs,
        &format!("seed {seed} (rerun with QTCOMPAT_DIFF_SEED={seed})"),
    );
}

// difference: qtcompat/toint-tolonglong-skip-only-ascii-whitespace
// difference: qtcompat/qhostaddress-url-s-ipv4-host-reject
// difference: qtcompat/ipvfuture-host-qt-cannot-parse-leaves
// difference: qtcompat/qurl-fromencoded-reads-bad-utf-8
// difference: qtcompat/qurl-toace-forbids-leading-dot-non
/// One case for each difference the random runs found and the port now
/// matches (Qt 6.4.2's answers).
#[test]
fn regressions() {
    use qtcompat::{to_double, to_int, to_long_long};
    // toInt skips ASCII whitespace only, and stops at a NUL.
    assert_eq!(to_int("\u{a0}5"), None);
    assert_eq!(to_int("5\u{3000}"), None);
    assert_eq!(to_int(" \t5\u{b}"), Some(5));
    assert_eq!(to_int("5 \0x"), Some(5));
    assert_eq!(to_long_long("\0 5"), None);
    // toDouble skips Unicode whitespace, reads U+2212, rejects -nan and overflow.
    assert_eq!(to_double("\u{3000}5\u{2028}"), Some(5.0));
    assert_eq!(to_double("\u{2212}5e\u{2212}1"), Some(-0.5));
    assert_eq!(to_double("-nan"), None);
    assert!(to_double("nan").unwrap().is_nan());
    assert_eq!(to_double("-inf"), Some(f64::NEG_INFINITY));
    assert_eq!(to_double("1e400"), None);
    assert_eq!(to_double("1e-400"), None);
    assert_eq!(to_double("0e-400"), Some(0.0));
    assert_eq!(to_double("5\0"), None);
    // QHostAddress: non-ASCII after a NUL still rejects; before it ends.
    assert!(HostAddress::parse("0\0\u{20ac}").is_none());
    assert_eq!(HostAddress::parse("1.2\0x").unwrap().to_string(), "1.0.0.2");
    #[cfg(feature = "url")]
    {
        use qtcompat::url::{idna::to_ace, QUrl};
        assert_eq!(to_ace(".b\u{fc}cher.de"), "");
        assert_eq!(to_ace("."), "");
        assert_eq!(to_ace("a\u{200d}.de"), "xn--a-ugn.de");
        assert_eq!(to_ace("\u{301}x.de"), "xn--x-wbb.de");
        let u = QUrl::from_encoded(b"http://h/\xe2\x82");
        assert_eq!(u.to_encoded(), "http://h/%EF%BF%BD%EF%BF%BD");
        assert_eq!(QUrl::parse("https://[v1.a\u{e9}b]/x").host(), "v1.");
        assert_eq!(QUrl::parse("https://@0\0x@ab/").host(), "0.0.0.0");
        // Path normalisation counts UTF-16 units, as Qt does.
        assert_eq!(
            QUrl::parse("http://h/a/.\u{1f600}/b").request_uri(),
            "/a/.%F0%9F%98%80/b"
        );
    }
}
