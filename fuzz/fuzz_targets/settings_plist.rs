//! macOS preferences as caspar-settings reads a copied `.plist` (XML or
//! binary): `qtValue` (`from_plist`), the key mapping, and back.
//!
//! Besides "no panic": a value converted to a property list and back settles
//! after one round, and keys survive `mac_key`/`qt_key`. Not when the round
//! wrote data that starts with `@`: Qt's `qtValue` reads such data through
//! `stringToVariant`, so a byte array holding "@@x" or "@ByteArray(...)"
//! comes back as the value its text names, like Qt (fuzz nightly 2026-12-24).
#![no_main]

use std::io::Cursor;

use caspar_settings::mac;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(plist) = plist::Value::from_reader(Cursor::new(data)) else {
        return;
    };
    let value = mac::from_plist(&plist);
    let once = mac::to_plist(&value);
    let twice = mac::to_plist(&mac::from_plist(&once));
    assert!(
        at_data(&once) || format!("{once:?}") == format!("{twice:?}"),
        "to_plist(from_plist(x)) does not settle:\n{once:?}\n{twice:?}"
    );

    if let plist::Value::Dictionary(dict) = &plist {
        for key in dict.keys() {
            let qt = mac::qt_key(key);
            assert_eq!(mac::qt_key(&mac::mac_key(&qt)), qt, "key {key:?}");
        }
    }
});

/// Whether the property list holds data starting with `@`, which Qt reads
/// back as an encoded value rather than as bytes.
fn at_data(value: &plist::Value) -> bool {
    match value {
        plist::Value::Data(bytes) => bytes.starts_with(b"@"),
        plist::Value::Array(items) => items.iter().any(at_data),
        plist::Value::Dictionary(dict) => dict.values().any(at_data),
        _ => false,
    }
}
