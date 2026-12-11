//! Port of Qt 6.5 `qt_ACE_do` (`qurlidna.cpp`): host name normalisation and
//! ACE (punycode) conversion.
//!
//! The ASCII path, the label rules, the punycode step and the TLD whitelist
//! are Qt's. For host names with non-ASCII characters the UTS #46 mapping and
//! the label validity checks come from the `idna` crate instead of Qt's own
//! Unicode tables; both implement UTS #46 non-transitional processing, so
//! they agree on ordinary names. The crate follows a newer Unicode than Qt
//! 6.4, so the code points Qt's table rejects (`qchar::idna_rejected`,
//! generated from Qt) are rejected first.

use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};

/// `QUrlPrivate::AceOperation`: what `qt_ACE_do` is asked to do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AceOperation {
    /// Convert to ASCII-compatible encoding only.
    ToAceOnly,
    /// Also normalise labels already in ACE form.
    NormalizeAce,
}

/// `AceLeadingDot`: whether a host may start with a dot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AceLeadingDot {
    /// A leading dot is kept.
    AllowLeadingDot,
    /// A leading dot makes the host invalid.
    ForbidLeadingDot,
}

const MAX_DOMAIN_LABEL_LENGTH: usize = 63;

/// `idn_whitelist`: TLDs whose names Qt shows in Unicode.
const IDN_WHITELIST: &[&str] = &[
    "ac",
    "ar",
    "asia",
    "at",
    "biz",
    "br",
    "cat",
    "ch",
    "cl",
    "cn",
    "com",
    "de",
    "dk",
    "es",
    "fi",
    "gr",
    "hu",
    "il",
    "info",
    "io",
    "is",
    "ir",
    "jp",
    "kr",
    "li",
    "lt",
    "lu",
    "lv",
    "museum",
    "name",
    "net",
    "no",
    "nu",
    "nz",
    "org",
    "pl",
    "pr",
    "se",
    "sh",
    "tel",
    "th",
    "tm",
    "tw",
    "ua",
    "vn",
    "xn--fiqs8s",
    "xn--fiqz9s",
    "xn--fzc2c9e2c",
    "xn--j6w193g",
    "xn--kprw13d",
    "xn--kpry57d",
    "xn--mgba3a4f16a",
    "xn--mgba3a4fra",
    "xn--mgbaam7a8h",
    "xn--mgbayh7gpa",
    "xn--mgberp4a5d4ar",
    "xn--ogbpf8fl",
    "xn--p1ai",
    "xn--wgbh1c",
    "xn--wgbl6a",
    "xn--xkc2al3hye2a",
];

fn is_valid_in_normalized_ascii_label(c: char) -> bool {
    c == '-' || c == '_' || c.is_ascii_digit() || c.is_ascii_lowercase()
}

fn is_valid_in_normalized_ascii_name(c: char) -> bool {
    is_valid_in_normalized_ascii_label(c) || c == '.'
}

/// `qt_is_idn_enabled`. Qt binary-searches a sorted list with a comparison
/// that, for this list, amounts to an exact match, except that its `equal()`
/// treats an empty TLD (a name ending in '.') as matching.
fn is_idn_enabled(ace_domain: &str) -> bool {
    match ace_domain.rfind('.') {
        Some(idx) => {
            let tld = &ace_domain[idx + 1..];
            tld.is_empty() || IDN_WHITELIST.contains(&tld)
        }
        None => false,
    }
}

/// `validateAsciiLabel`.
fn validate_ascii_label(label: &str) -> bool {
    if label.len() > MAX_DOMAIN_LABEL_LENGTH {
        return false;
    }
    if label.starts_with('-') || label.ends_with('-') {
        return false;
    }
    label.chars().all(is_valid_in_normalized_ascii_label)
}

/// `checkAsciiDomainName`: returns whether any label uses punycode, or
/// `None` if the name is not acceptable.
fn check_ascii_domain_name(domain: &str, dot: AceLeadingDot) -> Option<bool> {
    let mut has_punycode = false;
    let bytes = domain.as_bytes();
    let mut last = 0;
    while last < bytes.len() {
        let idx = domain[last..]
            .find('.')
            .map(|p| p + last)
            .unwrap_or(domain.len());
        if idx == last {
            if idx == domain.len() {
                break;
            }
            if dot == AceLeadingDot::ForbidLeadingDot || idx > 0 {
                return None;
            }
        } else {
            let label = &domain[last..idx];
            if !validate_ascii_label(label) {
                return None;
            }
            has_punycode = has_punycode || label.starts_with("xn--");
        }
        last = idx + 1;
    }
    Some(has_punycode)
}

/// `mapDomainName` + NFC + `convertToAscii` for a name with non-ASCII
/// characters.
///
/// Qt only maps (UTS #46, non-transitional, without the STD3 rules), puts the
/// result in NFC and punycode-encodes each non-ASCII label. It does not run the
/// UTS #46 validity checks on the way to ACE (joiners, a leading combining
/// mark, bidi, an `xn--` label that does not decode), so neither does this:
/// `QUrl::toAce("a\u{200d}.de")` is "xn--a-ugn.de" (the differential test in
/// tests/differential.rs found this against Qt 6.4.2).
fn non_ascii_to_ace(domain: &str, dot: AceLeadingDot) -> Option<String> {
    // Qt lowercases ASCII and rejects any ASCII character outside
    // [a-z0-9-_.] before mapping the rest.
    for c in domain.chars() {
        if c.is_ascii() && !is_valid_in_normalized_ascii_name(c.to_ascii_lowercase()) {
            return None;
        }
        // Qt's table is its own Unicode version's, older than the crate's.
        if crate::qchar::idna_rejected(c) {
            return None;
        }
    }
    // A disallowed character maps to U+FFFD, which is itself disallowed;
    // the second pass marks what the first lets through unmapped but Qt's
    // table still disallows, such as an unassigned code point.
    let adapter = idna_adapter::Adapter::new();
    let mapped: String = adapter
        .normalize_validate(adapter.map_normalize(domain.chars()))
        .collect();
    if mapped.contains('\u{FFFD}') {
        return None;
    }
    let labels: Vec<&str> = mapped.split('.').collect();
    let mut ace = String::with_capacity(mapped.len() + 8);
    for (i, label) in labels.iter().enumerate() {
        // convertToAscii: an empty label is only allowed as a single leading
        // dot with AllowLeadingDot, or as the trailing root.
        if label.is_empty()
            && i + 1 != labels.len()
            && (dot == AceLeadingDot::ForbidLeadingDot || i > 0)
        {
            return None;
        }
        if i > 0 {
            ace.push('.');
        }
        if label.is_ascii() {
            ace.push_str(label);
        } else {
            ace.push_str("xn--");
            ace.push_str(&idna::punycode::encode_str(label)?);
        }
    }
    Some(ace)
}

/// `convertToUnicode`: decode each punycode label for display, keeping the
/// ASCII form if any label does not decode to a valid name.
fn convert_to_unicode(ascii_domain: &str) -> String {
    let mut result = String::with_capacity(ascii_domain.len());
    let labels: Vec<&str> = ascii_domain.split('.').collect();
    for (i, label) in labels.iter().enumerate() {
        if !label.is_empty() {
            if label.len() > MAX_DOMAIN_LABEL_LENGTH {
                return ascii_domain.to_string();
            }
            if let Some(encoded) = label.strip_prefix("xn--") {
                let Some(decoded) = idna::punycode::decode_to_string(encoded) else {
                    return ascii_domain.to_string();
                };
                if decoded.is_empty() || !label_is_valid_unicode(&decoded, label) {
                    return ascii_domain.to_string();
                }
                result.push_str(&decoded);
            } else {
                result.push_str(label);
            }
        }
        if i + 1 != labels.len() {
            result.push('.');
        }
    }
    result
}

/// Qt's `DomainValidityChecker::checkLabel`: the label must map
/// to itself under UTS #46 (which covers NFC, disallowed and mapped
/// characters) and must follow the hyphen rules.
fn label_is_valid_unicode(decoded: &str, ace_label: &str) -> bool {
    let chars: Vec<char> = decoded.chars().collect();
    if chars.len() >= 4 && chars[2] == '-' && chars[3] == '-' {
        return false;
    }
    if decoded.starts_with('-') || decoded.ends_with('-') || decoded.contains('.') {
        return false;
    }
    if decoded.chars().any(crate::qchar::idna_rejected) {
        return false;
    }
    match Uts46::new().to_ascii(
        decoded.as_bytes(),
        AsciiDenyList::EMPTY,
        Hyphens::Allow,
        DnsLength::Ignore,
    ) {
        Ok(ace) => ace == ace_label,
        Err(_) => false,
    }
}

/// `qt_ACE_do`. Returns an empty string when the name is not acceptable.
pub fn ace_do(domain: &str, op: AceOperation, dot: AceLeadingDot) -> String {
    if domain.is_empty() {
        return String::new();
    }
    // mapDomainName, ASCII fast path: lowercase and check the characters.
    let ascii_only = domain.is_ascii();
    let ace_result = if ascii_only {
        let lowered = domain.to_ascii_lowercase();
        if !lowered.chars().all(is_valid_in_normalized_ascii_name) {
            return String::new();
        }
        lowered
    } else {
        match non_ascii_to_ace(domain, dot) {
            Some(a) => a,
            None => return String::new(),
        }
    };
    if ace_result.is_empty() {
        return String::new();
    }
    let Some(needs_conversion_to_unicode) = check_ascii_domain_name(&ace_result, dot) else {
        return String::new();
    };
    if op == AceOperation::ToAceOnly || !needs_conversion_to_unicode || !is_idn_enabled(&ace_result)
    {
        return ace_result;
    }
    convert_to_unicode(&ace_result)
}

/// `QUrl::toAce`, which forbids a leading dot: `QUrl::toAce(".a.de")` is empty
/// (a URL's host keeps one, as `QUrl::toString(FullyEncoded)` shows; that goes
/// through [`ace_do`] with [`AceLeadingDot::AllowLeadingDot`]).
pub fn to_ace(domain: &str) -> String {
    ace_do(
        domain,
        AceOperation::ToAceOnly,
        AceLeadingDot::ForbidLeadingDot,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use AceLeadingDot::*;
    use AceOperation::*;

    #[test]
    fn ascii_names_are_lowercased_and_checked() {
        assert_eq!(
            ace_do("Example.COM", NormalizeAce, ForbidLeadingDot),
            "example.com"
        );
        assert_eq!(ace_do("my_host", NormalizeAce, ForbidLeadingDot), "my_host");
        assert_eq!(ace_do("a b", NormalizeAce, ForbidLeadingDot), "");
        assert_eq!(ace_do("-a", NormalizeAce, ForbidLeadingDot), "");
        assert_eq!(ace_do("a..b", NormalizeAce, ForbidLeadingDot), "");
        assert_eq!(ace_do("a.", NormalizeAce, ForbidLeadingDot), "a.");
    }

    #[test]
    fn unicode_names_show_only_on_whitelisted_tlds() {
        assert_eq!(
            ace_do("bücher.de", NormalizeAce, ForbidLeadingDot),
            "bücher.de"
        );
        assert_eq!(
            ace_do("bücher.example", NormalizeAce, ForbidLeadingDot),
            "xn--bcher-kva.example"
        );
        assert_eq!(
            ace_do("bücher.de", ToAceOnly, AllowLeadingDot),
            "xn--bcher-kva.de"
        );
    }
}
