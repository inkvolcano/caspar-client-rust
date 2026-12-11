//! The Library as a drag source.
//!
//! The original hands the rundown, the shotbox and the template data editor a
//! text payload under a MIME type, built in each tree's `mouseMoveEvent`. The
//! port builds the same text, so every drop target can keep reading it the way
//! it always has, and carries it in egui's drag-and-drop as a [`LibraryDrag`].
//!
//! ```text
//! application/library-item      <treeWidgetVideo>,,AMB,,12,,AMB,,Server,,MOVIE,,0,,00:00:10:00;<...>
//! application/library-item      <treeWidgetPreset>,,name,,id,,<xml>
//! application/library-dataitem  <treeWidgetData>,,name
//! ```
//!
//! Deliberate difference: the original builds the payload with chained
//! `QString::arg`, so a `%1`..`%99` inside a name was replaced by a later
//! column. The port writes each column as it is.

use crate::rows::{col, to_int, Row};
use crate::view_model::LibraryModel;

/// MIME type for dragged library items.
pub const LIBRARY_ITEM_MIME: &str = "application/library-item";
/// MIME type for a dragged stored-data item.
pub const LIBRARY_DATA_ITEM_MIME: &str = "application/library-dataitem";

/// What is being dragged out of the Library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryDrag {
    /// One of the MIME types above.
    pub mime: &'static str,
    /// The payload text.
    pub data: String,
}

/// Tools, Audio, Images, Templates and Videos: every selected row, seven
/// columns each, separated by `;` (`VideoTreeBaseWidget::mouseMoveEvent` and
/// its four copies).
pub fn library_items(tree_name: &str, rows: &[&Row]) -> LibraryDrag {
    let mut data = String::new();
    for row in rows {
        data.push('<');
        data.push_str(tree_name);
        data.push('>');
        for column in 0..7 {
            data.push_str(",,");
            data.push_str(row.text(column));
        }
        data.push(';');
    }
    // `data.remove(data.length() - 1, 1)`; with nothing selected that is
    // `remove(-1, 1)`, which Qt ignores.
    data.pop();

    LibraryDrag {
        mime: LIBRARY_ITEM_MIME,
        data,
    }
}

/// Presets: the first selected row only, name, id and the preset XML
/// (`PresetTreeBaseWidget::mouseMoveEvent`).
pub fn preset_item(row: &Row) -> LibraryDrag {
    LibraryDrag {
        mime: LIBRARY_ITEM_MIME,
        data: format!(
            "<treeWidgetPreset>,,{},,{},,{}",
            row.text(col::NAME),
            row.text(col::ID),
            row.text(col::PRESET_VALUE)
        ),
    }
}

/// Stored data: the first selected row's column 2 (`DataTreeBaseWidget::mouseMoveEvent`).
pub fn data_item(row: &Row) -> LibraryDrag {
    LibraryDrag {
        mime: LIBRARY_DATA_ITEM_MIME,
        data: format!("<treeWidgetData>,,{}", row.text(col::LABEL)),
    }
}

/// What a drop target reads out of a payload, as the receivers in the original
/// read it (`RundownTreeBaseWidget::dropMimeData`,
/// `TemplateDataTreeBaseWidget::dropMimeData`).
#[derive(Debug, Clone, PartialEq)]
pub enum Dropped {
    /// Library items, as parsed from the payload.
    Items(Vec<LibraryModel>),
    /// The preset XML.
    Preset(String),
    /// A stored data name.
    Data(String),
}

/// Reads a payload the way the receiving widgets do. Where the original would
/// index past the end of a malformed payload and crash, this returns `None`.
pub fn decode(drag: &LibraryDrag) -> Option<Dropped> {
    let data = drag.data.as_str();
    if drag.mime == LIBRARY_DATA_ITEM_MIME {
        if !data.starts_with("<treeWidgetData>") {
            return None;
        }
        return data
            .split(",,")
            .nth(1)
            .map(|s| Dropped::Data(s.to_string()));
    }

    if drag.mime != LIBRARY_ITEM_MIME {
        return None;
    }

    const ITEM_TREES: [&str; 5] = [
        "<treeWidgetVideo>",
        "<treeWidgetTool>",
        "<treeWidgetTemplate>",
        "<treeWidgetImage>",
        "<treeWidgetAudio>",
    ];

    if ITEM_TREES.iter().any(|tree| data.starts_with(tree)) {
        let mut models = Vec::new();
        for item in data.split(';') {
            let parts: Vec<&str> = item.split(",,").collect();
            if parts.len() < 8 {
                return None;
            }
            models.push(LibraryModel::new(
                to_int(parts[2]),
                parts[3],
                parts[1],
                parts[4],
                parts[5],
                to_int(parts[6]),
                parts[7],
            ));
        }
        return Some(Dropped::Items(models));
    }

    if data.starts_with("<treeWidgetPreset>") {
        return data
            .split(",,")
            .nth(3)
            .map(|s| Dropped::Preset(s.to_string()));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows::{library_row, MOVIE_ICON};

    fn row(name: &str, id: i32) -> Row {
        library_row(
            &LibraryModel::new(id, name, name, "Server", "MOVIE", 3, "00:00:10:00"),
            MOVIE_ICON,
            "00:00:10:00",
        )
    }

    #[test]
    fn several_rows_are_joined_by_semicolons() {
        let a = row("AMB", 12);
        let b = row("CG1080i50", 13);
        let drag = library_items("treeWidgetVideo", &[&a, &b]);
        assert_eq!(drag.mime, LIBRARY_ITEM_MIME);
        assert_eq!(
            drag.data,
            "<treeWidgetVideo>,,AMB,,12,,AMB,,Server,,MOVIE,,3,,00:00:10:00;\
             <treeWidgetVideo>,,CG1080i50,,13,,CG1080i50,,Server,,MOVIE,,3,,00:00:10:00"
        );
    }

    #[test]
    fn an_empty_selection_is_an_empty_payload() {
        assert_eq!(library_items("treeWidgetVideo", &[]).data, "");
    }

    #[test]
    fn the_rundown_reads_back_what_was_dragged() {
        let a = row("AMB", 12);
        let b = row("GO1080p25", 14);
        let dropped = decode(&library_items("treeWidgetVideo", &[&a, &b])).unwrap();
        assert_eq!(dropped, Dropped::Items(vec![a.to_model(), b.to_model()]));
    }

    // difference: panel-library/drag-payloads-keep-n-names
    #[test]
    fn a_name_with_a_percent_sign_survives() {
        let a = row("50%2 off.mov", 1);
        let dropped = decode(&library_items("treeWidgetVideo", &[&a])).unwrap();
        let Dropped::Items(models) = dropped else {
            panic!()
        };
        assert_eq!(models[0].name, "50%2 off.mov");
    }

    #[test]
    fn a_preset_carries_its_xml() {
        let preset = Row {
            cols: vec!["Open".into(), "4".into(), "<items/>".into()],
            icon: "",
            tooltip: None,
        };
        let drag = preset_item(&preset);
        assert_eq!(drag.data, "<treeWidgetPreset>,,Open,,4,,<items/>");
        assert_eq!(decode(&drag), Some(Dropped::Preset("<items/>".into())));
    }

    #[test]
    fn stored_data_carries_its_label() {
        let data = library_row(
            &LibraryModel::new(2, "scores", "scores", "", "DATA", 0, ""),
            "",
            "",
        );
        let drag = data_item(&data);
        assert_eq!(drag.mime, LIBRARY_DATA_ITEM_MIME);
        assert_eq!(drag.data, "<treeWidgetData>,,scores");
        assert_eq!(decode(&drag), Some(Dropped::Data("scores".into())));
    }

    // difference: panel-library/malformed-drag-payload-refused
    #[test]
    fn a_malformed_payload_is_refused_rather_than_read_past_its_end() {
        let drag = LibraryDrag {
            mime: LIBRARY_ITEM_MIME,
            data: "<treeWidgetVideo>,,AMB".into(),
        };
        assert_eq!(decode(&drag), None);
    }
}
