//! macOS preferences as caspar-settings reads a copied `.plist` (XML or
//! binary): `qtValue` (`from_plist`), the key mapping, and back.
//!
//! Besides "no panic": a value converted to a property list and back settles
//! after one round, and keys survive `mac_key`/`qt_key`.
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
    assert_eq!(
        format!("{once:?}"),
        format!("{twice:?}"),
        "to_plist(from_plist(x)) does not settle"
    );

    if let plist::Value::Dictionary(dict) = &plist {
        for key in dict.keys() {
            let qt = mac::qt_key(key);
            assert_eq!(mac::qt_key(&mac::mac_key(&qt)), qt, "key {key:?}");
        }
    }
});
