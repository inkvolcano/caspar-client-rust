//! Qt number formatting, shared with `caspar_common::qt_json`.

/// `QVariant(double).toString()` in Qt 6: `QString::number(d, 'g',
/// QLocale::FloatingPointShortest)`, the same text Qt's JSON writer uses.
pub use caspar_common::qt_json::number_shortest;

#[cfg(test)]
mod tests {
    use super::number_shortest;

    /// Each value as Qt 6.4.2's `QVariant(double).toString()` printed it.
    #[test]
    fn shortest_forms() {
        for (d, s) in [
            (100.0, "100"),
            (1e5, "1e+05"),
            (12345.0, "12345"),
            (123000.0, "123000"),
            (1230000.0, "1230000"),
            (12300000.0, "12300000"),
            (1e100, "1e+100"),
            (1.5e-7, "1.5e-07"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (0.001, "0.001"),
            (0.0001, "1e-04"),
            (0.00012, "0.00012"),
            (-2.5, "-2.5"),
            (-0.0, "0"),
        ] {
            assert_eq!(number_shortest(d), s, "{d}");
        }
    }
}
