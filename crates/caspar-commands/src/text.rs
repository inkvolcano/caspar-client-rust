//! How a command writes a flag into its XML: `value ? "true" : "false"`, as the
//! original's `toXml` does. The Qt number and string behaviour the commands
//! use (`QString::number`, `qBound`, `mid`, `toInt(&ok, 16)`, `arg`,
//! `toUpper`) comes from `qtcompat`, and the template data JSON from
//! `caspar_common::qt_json`.

/// `value ? "true" : "false"`.
pub fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}
