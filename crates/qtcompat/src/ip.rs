//! Port of Qt 6.5 `qipaddress.cpp` (`QIPAddressUtils`) and the parsing half
//! of `QHostAddress`.

/// `QIPAddressUtils::IPv6Address`: sixteen bytes, network order.
pub type Ipv6Address = [u8; 16];

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

fn is_ascii_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// `qstrntoull(ptr, size, base)`: `(value, used)` where `used` counts from the
/// start of `s` (leading blanks and a '+' included). `used == 0` is failure.
fn strntoull(s: &[u8], base: u32) -> (u64, usize) {
    let mut p = 0;
    while p < s.len() && is_ascii_space(s[p]) {
        p += 1;
    }
    if p >= s.len() || s[p] == b'-' {
        return (0, 0);
    }
    if s[p] == b'+' {
        p += 1;
    }
    // scanPrefix
    let mut base = base;
    if p < s.len() && s[p].is_ascii_digit() {
        if s[p] == b'0' {
            match s.get(p + 1) {
                Some(b'b') | Some(b'B') => {
                    if base == 0 {
                        base = 2;
                    }
                    if base == 2 {
                        p += 2;
                    }
                }
                Some(b'x') | Some(b'X') => {
                    if base == 0 {
                        base = 16;
                    }
                    if base == 16 {
                        p += 2;
                    }
                }
                _ => {
                    if base == 0 {
                        base = 8;
                    }
                }
            }
        } else if base == 0 {
            base = 10;
        }
    }
    if base == 0 || p >= s.len() {
        return (0, 0);
    }
    // std::from_chars: digits only, no sign, fails on overflow
    let start = p;
    let mut value: u64 = 0;
    while p < s.len() {
        let Some(d) = (s[p] as char).to_digit(base) else {
            break;
        };
        value = match value
            .checked_mul(base as u64)
            .and_then(|v| v.checked_add(d as u64))
        {
            Some(v) => v,
            None => return (0, 0),
        };
        p += 1;
    }
    if p == start {
        return (0, 0);
    }
    (value, p)
}

/// `parseIp4Internal`. `s` is the whole ASCII text.
fn parse_ip4_internal(s: &[u8], accept_leading_zero: bool) -> Option<u32> {
    let mut address: u32 = 0;
    let mut dot_count = 0;
    let mut ptr = 0;
    let at = |i: usize| -> u8 { s.get(i).copied().unwrap_or(0) };
    while dot_count < 4 {
        if !accept_leading_zero && at(ptr) == b'0' && at(ptr + 1) != b'.' && at(ptr + 1) != 0 {
            return None;
        }
        let (ll, used) = strntoull(&s[ptr.min(s.len())..], 0);
        let x = ll as u32;
        if used == 0 || ll != x as u64 {
            return None;
        }
        let next = at(ptr + used);
        if next == b'.' || dot_count == 3 {
            if x & !0xff != 0 {
                return None;
            }
            address <<= 8;
        } else if dot_count == 2 {
            if x & !0xffff != 0 {
                return None;
            }
            address <<= 16;
        } else if dot_count == 1 {
            if x & !0xff_ffff != 0 {
                return None;
            }
            address <<= 24;
        }
        address |= x;
        if dot_count == 3 || next == 0 {
            return (next == 0).then_some(address);
        }
        if next != b'.' {
            return None;
        }
        dot_count += 1;
        ptr += used + 1;
    }
    None
}

/// `checkedToAscii`: Qt copies into a NUL-terminated buffer and rejects
/// anything at or above 0x7f. An embedded NUL ends the text early.
fn to_ascii(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        if c as u32 >= 0x7f {
            return None;
        }
        if c == '\0' {
            break;
        }
        out.push(c as u8);
    }
    Some(out)
}

/// `QIPAddressUtils::parseIp4` (accepts inet_aton forms such as `127.1`,
/// `0x7f.1` and octal `010.0.0.1`).
pub fn parse_ip4(text: &str) -> Option<u32> {
    parse_ip4_internal(&to_ascii(text)?, true)
}

/// `QIPAddressUtils::toString` for IPv4: dotted decimal.
pub fn ip4_to_string(address: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        address >> 24,
        (address >> 16) & 0xff,
        (address >> 8) & 0xff,
        address & 0xff
    )
}

/// `QIPAddressUtils::parseIp6`, without brackets or zone id.
pub fn parse_ip6(text: &str) -> Option<Ipv6Address> {
    let buf = to_ascii(text)?;
    if buf.is_empty() {
        return None;
    }
    let len = text.chars().count();
    let at = |i: usize| -> u8 { buf.get(i).copied().unwrap_or(0) };
    let colon_count = buf.iter().filter(|&&c| c == b':').count() as i32;
    let dot_count = buf.iter().filter(|&&c| c == b'.').count();
    if dot_count != 0 && dot_count != 3 {
        return None;
    }
    let mut address = [0u8; 16];
    if colon_count == 2 && len == 2 {
        return Some(address);
    }
    let mut zero_words_to_fill: i32;
    if (at(0) == b':' && at(1) == b':') || (len >= 2 && at(len - 2) == b':' && at(len - 1) == b':')
    {
        zero_words_to_fill = 9 - colon_count;
    } else if !(2..=7).contains(&colon_count) {
        return None;
    } else {
        zero_words_to_fill = 8 - colon_count;
    }
    if dot_count != 0 {
        zero_words_to_fill -= 1;
    }
    let mut ptr = 0usize;
    let mut pos = 0usize;
    while pos < 15 {
        if at(ptr) == b':' {
            if zero_words_to_fill < 1 {
                return None;
            }
            if pos == 0 || pos == (colon_count * 2) as usize {
                if at(ptr) == 0 || at(ptr + 1) != b':' {
                    return None;
                }
                ptr += 1;
            }
            pos += (zero_words_to_fill * 2) as usize;
            zero_words_to_fill = 0;
            ptr += 1;
            continue;
        }
        let (ll, used) = strntoull(&buf[ptr.min(buf.len())..], 16);
        let x = ll as u16;
        if used == 0 || used > 4 {
            return None;
        }
        if at(ptr + used) == b'.' {
            if pos != 12 {
                return None;
            }
            let ip4 = parse_ip4_internal(&buf[ptr..], false)?;
            address[12..16].copy_from_slice(&ip4.to_be_bytes());
            return Some(address);
        }
        if pos + 1 >= 16 {
            return None;
        }
        address[pos] = (x >> 8) as u8;
        address[pos + 1] = x as u8;
        pos += 2;
        let next = at(ptr + used);
        if next == 0 {
            break;
        }
        if next != b':' {
            return None;
        }
        ptr += used + 1;
    }
    (pos == 16).then_some(address)
}

/// `QIPAddressUtils::toString(IPv6Address)`.
pub fn ip6_to_string(address: &Ipv6Address) -> String {
    let mut out = String::new();
    let mut embedded_ip4 = false;
    if address[..10].iter().all(|&b| b == 0) {
        if address[10] == 0xff && address[11] == 0xff {
            embedded_ip4 = true;
        } else if address[10] == 0 && address[11] == 0 {
            if address[12] != 0 || address[13] != 0 || address[14] != 0 {
                embedded_ip4 = true;
            } else if address[15] == 0 {
                return "::".to_string();
            }
        }
    }
    let mut zero_run_length = 0i32;
    let mut zero_run_offset = 0i32;
    let mut i = 0usize;
    while i < 16 {
        if address[i] == 0 && address[i + 1] == 0 {
            let mut j = i;
            while j < 16 {
                if address[j] != 0 || address[j + 1] != 0 {
                    break;
                }
                j += 2;
            }
            if (j - i) as i32 > zero_run_length {
                zero_run_length = (j - i) as i32;
                zero_run_offset = i as i32;
                i = j;
            }
        }
        i += 2;
    }
    if zero_run_length < 4 {
        zero_run_offset = -1;
    } else if zero_run_offset == 0 {
        out.push(':');
    }
    let hex = |n: u8| char::from_digit(n as u32, 16).unwrap();
    let mut i = 0usize;
    while i < 16 {
        if i as i32 == zero_run_offset {
            out.push(':');
            i += zero_run_length as usize;
            continue;
        }
        if i == 12 && embedded_ip4 {
            let ip4 = u32::from_be_bytes([address[12], address[13], address[14], address[15]]);
            out.push_str(&ip4_to_string(ip4));
            return out;
        }
        let (hi, lo) = (address[i], address[i + 1]);
        if hi != 0 {
            if hi >> 4 != 0 {
                out.push(hex(hi >> 4));
            }
            out.push(hex(hi & 0xf));
            out.push(hex(lo >> 4));
            out.push(hex(lo & 0xf));
        } else if lo >> 4 != 0 {
            out.push(hex(lo >> 4));
            out.push(hex(lo & 0xf));
        } else {
            out.push(hex(lo & 0xf));
        }
        if i != 14 {
            out.push(':');
        }
        i += 2;
    }
    out
}

/// `QString::simplified()`: trim and collapse inner whitespace runs to one
/// space (Qt's `isSpace`, which matches Unicode White_Space).
pub fn simplified(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A parsed `QHostAddress`: an IPv4 or IPv6 address, and for IPv6 the scope
/// id (`fe80::1%eth0`) as Qt keeps it, a name or a number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostAddress {
    ip: IpAddr,
    scope_id: String,
}

impl HostAddress {
    /// `QHostAddress(text)`: `None` where Qt's address would be null.
    ///
    /// The text is `simplified()` first, so padding is ignored. Text with a
    /// ':' is tried as IPv6, with anything after the last '%' as the scope
    /// id; then as IPv4 in every `inet_aton` form Qt takes (`127.1`,
    /// `0x7f.0.0.1`, `010.0.0.1`, `2130706433`).
    pub fn parse(text: &str) -> Option<Self> {
        let a = simplified(text);
        if a.is_empty() {
            return None;
        }
        if a.contains(':') {
            let (address, scope_id) = match a.rfind('%') {
                Some(p) => (&a[..p], &a[p + 1..]),
                None => (&a[..], ""),
            };
            if let Some(octets) = parse_ip6(address) {
                return Some(Self {
                    ip: IpAddr::V6(Ipv6Addr::from(octets)),
                    scope_id: scope_id.to_string(),
                });
            }
        }
        parse_ip4(&a).map(|v4| Self {
            ip: IpAddr::V4(Ipv4Addr::from(v4)),
            scope_id: String::new(),
        })
    }

    /// The address without its scope.
    pub fn ip(&self) -> IpAddr {
        self.ip
    }

    /// `scopeId()`: empty for IPv4 and for IPv6 written without one.
    pub fn scope_id(&self) -> &str {
        &self.scope_id
    }
}

impl From<IpAddr> for HostAddress {
    fn from(ip: IpAddr) -> Self {
        Self {
            ip,
            scope_id: String::new(),
        }
    }
}

/// `QHostAddress::toString()`: dotted decimal, or Qt's IPv6 form with
/// `%scope` appended when there is one.
impl std::fmt::Display for HostAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.ip {
            IpAddr::V4(v4) => f.write_str(&ip4_to_string(u32::from(v4))),
            IpAddr::V6(v6) => {
                f.write_str(&ip6_to_string(&v6.octets()))?;
                if !self.scope_id.is_empty() {
                    write!(f, "%{}", self.scope_id)?;
                }
                Ok(())
            }
        }
    }
}

/// Whether `QHostAddress(text).isNull()` is false.
pub fn is_host_address(text: &str) -> bool {
    HostAddress::parse(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip4_accepts_inet_aton_forms() {
        assert_eq!(
            parse_ip4("127.1").map(ip4_to_string).as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            parse_ip4("0x7f.1").map(ip4_to_string).as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            parse_ip4("010.0.0.1").map(ip4_to_string).as_deref(),
            Some("8.0.0.1")
        );
        assert_eq!(parse_ip4("1.2.3.256"), None);
        assert_eq!(parse_ip4("example"), None);
    }

    #[test]
    fn ip6_round_trips_in_qt_form() {
        let a = parse_ip6("::1").unwrap();
        assert_eq!(ip6_to_string(&a), "::1");
        let a = parse_ip6("::ffff:1.2.3.4").unwrap();
        assert_eq!(ip6_to_string(&a), "::ffff:1.2.3.4");
        let a = parse_ip6("2001:DB8:0:0:1:0:0:1").unwrap();
        assert_eq!(ip6_to_string(&a), "2001:db8::1:0:0:1");
        assert_eq!(parse_ip6("1:2"), None);
    }

    #[test]
    fn host_address_takes_what_qhostaddress_takes() {
        let p = |t: &str| HostAddress::parse(t).map(|a| a.to_string());
        assert_eq!(p("127.1").as_deref(), Some("127.0.0.1"));
        assert_eq!(p("  10.0.0.1 ").as_deref(), Some("10.0.0.1"));
        assert_eq!(p("2130706433").as_deref(), Some("127.0.0.1"));
        assert_eq!(p("fe80::1%eth0").as_deref(), Some("fe80::1%eth0"));
        assert_eq!(p("FE80::1%3").as_deref(), Some("fe80::1%3"));
        assert_eq!(p("::ffff:1.2.3.4").as_deref(), Some("::ffff:1.2.3.4"));
        let a = HostAddress::parse("fe80::1%eth0").unwrap();
        assert_eq!(a.scope_id(), "eth0");
        assert_eq!(a.ip(), "fe80::1".parse::<IpAddr>().unwrap());
        assert_eq!(p(""), None);
        assert_eq!(p("   "), None);
        assert_eq!(p("example.com"), None);
        assert_eq!(p("1.2.3.4%eth0"), None);
        assert_eq!(p("1.2.3.256"), None);
    }
}
