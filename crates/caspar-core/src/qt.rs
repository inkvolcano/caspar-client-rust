//! Qt behaviour this crate needs that is not in `qtcompat` yet. To be moved
//! there at merge (see PORTING.md, "Shared code goes through its owner").

use std::cmp::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A `QMap<QString, _>` key: ordered as `QString::operator<` orders, by UTF-16
/// code unit. A plain `String` orders by code point, which differs for
/// characters outside the Basic Multilingual Plane, and the order of this map
/// is the order servers are refreshed and listed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QtKey(pub String);

impl Ord for QtKey {
    fn cmp(&self, other: &Self) -> Ordering {
        qtcompat::compare_utf16(&self.0, &other.0)
    }
}

impl PartialOrd for QtKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `QString::toInt()` without the `ok`: 0 for anything that is not a number.
pub(crate) fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

/// Lock a mutex, carrying on with the data if a holder panicked.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_int_is_zero_for_text_that_is_not_a_number() {
        assert_eq!(to_int("60"), 60);
        assert_eq!(to_int(" 60 "), 60);
        assert_eq!(to_int(""), 0);
        assert_eq!(to_int("sixty"), 0);
        assert_eq!(to_int("99999999999"), 0);
    }

    #[test]
    fn keys_order_by_utf16_code_unit() {
        // U+FF5E is one unit, 0xFF5E. U+1F600 is a surrogate pair starting
        // 0xD83D, so Qt sorts it first; by code point it would sort last.
        let mut keys = [QtKey("\u{FF5E}".into()), QtKey("\u{1F600}".into())];
        keys.sort();
        assert_eq!(keys[0].0, "\u{1F600}");
    }
}
