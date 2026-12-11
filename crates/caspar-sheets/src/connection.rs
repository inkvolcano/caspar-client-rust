//! `TemplateSheetConnection` and `SheetDataResolver::parseConnection`: what a
//! template says about the sheet it reads.
//!
//! ```text
//! window.sheetConnection = { "tab": "LINEUP", "homelineup": "12", "awaylineup": "12" };
//! ```
//!
//! `tab` is the sheet tab. Every other property names one of the template's own
//! data fields whose value picks a place in the sheet, and the number is how many
//! lines are read from there, the set's header line included. `"key": "row"` is
//! the documented one-line form; `"sets": "COLUMN[:digit]"` names the member-row
//! test for templates with variable-length sets.

use caspar_common::template_scan;
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// What a template declares about the sheet it reads (`TemplateSheetConnection`).
pub struct TemplateSheetConnection {
    /// The sheet tab it reads.
    pub tab: String,
    /// (field name, line count), in declared order.
    pub blocks: Vec<(String, i32)>,
    /// A declaration exists, valid or not.
    pub declared: bool,
    /// The column that counts sets, if any.
    pub sets_column: String,
    /// Whether sets are counted by a digit in that column.
    pub sets_digit: bool,
}

impl TemplateSheetConnection {
    /// Whether the template counts sets.
    pub fn counts_sets(&self) -> bool {
        !self.sets_column.is_empty()
    }

    /// Whether it names a tab.
    pub fn is_valid(&self) -> bool {
        !self.tab.is_empty()
    }

    /// Whether it declares field blocks.
    pub fn has_blocks(&self) -> bool {
        !self.blocks.is_empty()
    }

    /// The declared fields' names, in order.
    pub fn fields(&self) -> Vec<String> {
        self.blocks.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// Parse the declaration out of a template's HTML file. Read without the embedded
/// images: a declaration holds a tab and field names, never an image.
pub fn parse_connection(template_file_path: &str) -> TemplateSheetConnection {
    if template_file_path.is_empty() {
        return TemplateSheetConnection::default();
    }
    match template_scan::read_scannable(Path::new(template_file_path)) {
        Some(content) => parse_connection_text(&content),
        None => TemplateSheetConnection::default(),
    }
}

/// The same, on text already read.
pub fn parse_connection_text(content: &str) -> TemplateSheetConnection {
    static OBJECT: OnceLock<Regex> = OnceLock::new();
    static PAIR: OnceLock<Regex> = OnceLock::new();
    // QRegularExpression without Unicode properties: \s and \w are ASCII.
    let object = OBJECT.get_or_init(|| {
        Regex::new(r"window\.sheetConnection(?-u:\s)*=(?-u:\s)*\{([^}]*)\}").unwrap()
    });
    let pair = PAIR.get_or_init(|| {
        Regex::new(r#"["']((?-u:\w)+)["'](?-u:\s)*:(?-u:\s)*["']([^"']*)["']"#).unwrap()
    });

    let mut connection = TemplateSheetConnection::default();
    let Some(found) = object.captures(content) else {
        return connection;
    };
    connection.declared = true;

    for m in pair.captures_iter(&found[1]) {
        let name = m[1].trim();
        let value = m[2].trim();
        match name {
            "tab" => connection.tab = value.to_string(),
            "key" => connection.blocks.push((value.to_string(), 1)),
            "sets" => match value.find(':') {
                Some(colon) => {
                    connection.sets_column = value[..colon].trim().to_string();
                    connection.sets_digit = value[colon + 1..].trim().to_lowercase() == "digit";
                }
                None => {
                    connection.sets_column = value.to_string();
                    connection.sets_digit = false;
                }
            },
            _ => {
                // A line count; anything that is not a positive number reads as one.
                let lines = match qtcompat::to_int(value) {
                    Some(n) if n > 0 => n,
                    _ => 1,
                };
                connection.blocks.push((name.to_string(), lines));
            }
        }
    }
    connection
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 365).
    use super::*;

    #[test]
    fn the_accessors_read_the_declaration() {
        let none = TemplateSheetConnection::default();
        assert!(!none.counts_sets() && !none.has_blocks() && !none.is_valid());
        assert!(none.fields().is_empty());
        let c = parse_connection_text(
            r#"<script>window.sheetConnection = { "tab": "LINEUP", "homelineup": "12", "awaylineup": "3", "sets": "B:digit" };</script>"#,
        );
        assert!(c.is_valid() && c.has_blocks() && c.counts_sets());
        assert_eq!(c.fields(), vec!["homelineup", "awaylineup"]);
        assert_eq!(
            c.blocks,
            vec![
                ("homelineup".to_string(), 12),
                ("awaylineup".to_string(), 3)
            ]
        );
    }
}
