//! The entries of DIFFERENCES.md where qtcompat answers differently from Qt
//! on purpose (work item 219). `tests/differential.rs` lets exactly these
//! through in `known_difference`; these tests say what qtcompat gives.

// difference: qtcompat/double-returns-none-overflow
#[test]
fn to_double_is_none_on_overflow_and_or_zero_gives_qts_value() {
    assert_eq!(qtcompat::to_double("1e400"), None);
    assert_eq!(qtcompat::to_double_or_zero("1e400"), f64::INFINITY);
    assert_eq!(qtcompat::to_double_or_zero("x"), 0.0);
}

// difference: qtcompat/qurl-resolved-whole-or-path
#[cfg(feature = "url")]
#[test]
fn resolving_a_whole_dot_path_stops_at_the_end() {
    use qtcompat::url::QUrl;
    let base = QUrl::parse("a:b");
    assert_eq!(base.resolved(&QUrl::parse("./")).to_encoded(), "a:");
    assert_eq!(base.resolved(&QUrl::parse("../")).to_encoded(), "a:");
}
