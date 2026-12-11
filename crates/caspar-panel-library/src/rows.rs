//! Library rows: what each tree holds and how a row turns back into a model.
//!
//! The original keeps everything in the `QTreeWidgetItem` text columns and
//! rebuilds a `LibraryModel` from them on every double click, menu action and
//! drag. The port keeps the same seven columns as text so those round trips
//! (an id parsed with `toInt`, a type that is whatever the column says) behave
//! the same.

use caspar_common::media_listing::{self, Entry, SortBy};

use crate::view_model::{LibraryModel, PresetModel};

/// The pages of the Library's tool box, in order (`Library::*_PAGE_INDEX` in
/// `src/Common/Global.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Page {
    /// The tools tree.
    Tools = 0,
    /// Audio files.
    Audio = 1,
    /// Still images.
    Still = 2,
    /// Templates.
    Template = 3,
    /// Videos.
    Movie = 4,
    /// Stored data.
    Data = 5,
    /// Presets.
    Preset = 6,
}

impl Page {
    /// Every page, in tool box order.
    pub const ALL: [Page; 7] = [
        Page::Tools,
        Page::Audio,
        Page::Still,
        Page::Template,
        Page::Movie,
        Page::Data,
        Page::Preset,
    ];

    /// The page's position in the tool box.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The tool box label before the first refresh, from `LibraryWidget.ui`.
    pub fn initial_title(self) -> &'static str {
        match self {
            Page::Tools => "Tools",
            Page::Audio => "Audio",
            Page::Still => "Images",
            Page::Template => "Templates",
            Page::Movie => "Videos",
            Page::Data => "Stored Data",
            Page::Preset => "Presets",
        }
    }

    /// The label after a refresh: `"Videos (%1)"` and so on. The Tools page
    /// never shows a count.
    pub fn title_with_count(self, count: usize) -> String {
        match self {
            Page::Tools => "Tools".to_string(),
            Page::Audio => format!("Audio ({count})"),
            Page::Still => format!("Images ({count})"),
            Page::Template => format!("Templates ({count})"),
            Page::Movie => format!("Videos ({count})"),
            Page::Data => format!("Stored Data ({count})"),
            Page::Preset => format!("Presets ({count})"),
        }
    }

    /// The tree's `objectName`, which leads every drag payload.
    pub fn tree_name(self) -> &'static str {
        match self {
            Page::Tools => "treeWidgetTool",
            Page::Audio => "treeWidgetAudio",
            Page::Still => "treeWidgetImage",
            Page::Template => "treeWidgetTemplate",
            Page::Movie => "treeWidgetVideo",
            Page::Data => "treeWidgetData",
            Page::Preset => "treeWidgetPreset",
        }
    }

    /// Ctrl and shift extend the selection on these trees
    /// (`QAbstractItemView::ExtendedSelection`); Stored Data and Presets keep
    /// Qt's default single selection.
    pub fn extended_selection(self) -> bool {
        !matches!(self, Page::Data | Page::Preset)
    }

    /// How the page's `QTreeWidget` is set up in `LibraryWidget.ui`: extended
    /// selection on the media trees, single on Stored Data and Presets,
    /// `dragEnabled` on all but Presets.
    pub fn view_config(self) -> caspar_common::item_view::Config {
        use caspar_common::item_view::{Config, Mode};
        let cfg = Config::tree(if self.extended_selection() {
            Mode::Extended
        } else {
            Mode::Single
        });
        if self == Page::Preset {
            cfg
        } else {
            cfg.with_drag()
        }
    }
}

/// Column indexes, as the original addresses them.
pub mod col {
    /// The name.
    pub const NAME: usize = 0;
    /// The database id.
    pub const ID: usize = 1;
    /// The label a new rundown item gets.
    pub const LABEL: usize = 2;
    /// The server's name.
    pub const DEVICE: usize = 3;
    /// The media type (`AUDIO`, `STILL`, `MOVIE`, ...).
    pub const TYPE: usize = 4;
    /// The thumbnail id.
    pub const THUMBNAIL: usize = 5;
    /// The duration as timecode.
    pub const TIMECODE: usize = 6;
    /// Preset rows: name, id, then the preset XML in column 2.
    pub const PRESET_VALUE: usize = 2;
}

/// One tree row: its text columns, icon resource and tooltip.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Seven columns for library rows, three for presets.
    pub cols: Vec<String>,
    /// The Qt resource path the original sets as the icon.
    pub icon: &'static str,
    /// The tooltip, if any.
    pub tooltip: Option<String>,
}

impl Row {
    /// Column `column`'s text, or an empty string past the last.
    pub fn text(&self, column: usize) -> &str {
        self.cols.get(column).map(String::as_str).unwrap_or("")
    }

    /// `LibraryModel(text(1).toInt(), text(2), text(0), text(3), text(4),
    /// text(5).toInt(), text(6))`, the expression the original repeats at every
    /// place a row leaves the Library.
    pub fn to_model(&self) -> LibraryModel {
        LibraryModel::new(
            to_int(self.text(col::ID)),
            self.text(col::LABEL),
            self.text(col::NAME),
            self.text(col::DEVICE),
            self.text(col::TYPE),
            to_int(self.text(col::THUMBNAIL)),
            self.text(col::TIMECODE),
        )
    }
}

/// `QString::toInt()` without the `ok` flag: zero when it does not parse.
pub fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

/// Icon for audio rows.
pub const AUDIO_ICON: &str = ":/Graphics/Images/AudioSmall.png";
/// Icon for still rows.
pub const STILL_ICON: &str = ":/Graphics/Images/StillSmall.png";
/// Icon for video rows.
pub const MOVIE_ICON: &str = ":/Graphics/Images/MovieSmall.png";
/// Icon for template rows.
pub const TEMPLATE_ICON: &str = ":/Graphics/Images/TemplateSmall.png";
/// Icon for stored data rows.
pub const DATA_ICON: &str = ":/Graphics/Images/DataSmall.png";
/// Icon for preset rows.
pub const PRESET_ICON: &str = ":/Graphics/Images/PresetSmall.png";

/// `libraryRow(model, icon, timecode)` in `LibraryWidget.cpp`.
pub fn library_row(model: &LibraryModel, icon: &'static str, timecode: &str) -> Row {
    Row {
        cols: vec![
            model.name.clone(),
            model.id.to_string(),
            model.label.clone(),
            model.device_name.clone(),
            model.r#type.clone(),
            model.thumbnail_id.to_string(),
            timecode.to_string(),
        ],
        icon,
        tooltip: None,
    }
}

/// A preset row: name, id, and the preset's XML in the hidden third column.
pub fn preset_row(model: &PresetModel) -> Row {
    Row {
        cols: vec![
            model.name.clone(),
            model.id.to_string(),
            model.value.clone(),
        ],
        icon: PRESET_ICON,
        tooltip: None,
    }
}

/// With drop-frame notation on, the last `:` of a timecode becomes `.`
/// (`timecode.replace(timecode.lastIndexOf(":"), 1, ".")`). A timecode with no
/// colon is left alone: `replace(-1, ...)` does nothing in Qt 6.
pub fn drop_frame_timecode(timecode: &str) -> String {
    match timecode.rfind(':') {
        Some(at) => {
            let mut out = String::with_capacity(timecode.len());
            out.push_str(&timecode[..at]);
            out.push('.');
            out.push_str(&timecode[at + 1..]);
            out
        }
        None => timecode.to_string(),
    }
}

/// `LibraryWidget::applySort`: one order for the whole media list, applied
/// before rows are built. Name order is what the query already returned, so it
/// is left untouched; the others are a stable sort on `MediaListing::lessThan`.
pub fn apply_sort(models: &mut Vec<LibraryModel>, sort_by: SortBy) {
    if sort_by == SortBy::Name {
        return;
    }

    let mut keyed: Vec<(Entry, usize)> = models
        .iter()
        .enumerate()
        .map(|(i, model)| {
            let entry = Entry {
                name: model.name.clone(),
                size_bytes: model.size,
                timestamp: model.timestamp.clone().unwrap_or_default(),
                duration_ms: media_listing::ms_from_timecode(&model.timecode),
                ..Entry::default()
            };
            (entry, i)
        })
        .collect();

    keyed.sort_by(|left, right| media_listing::ordering(&left.0, &right.0, sort_by));

    let sorted: Vec<LibraryModel> = keyed.iter().map(|(_, i)| models[*i].clone()).collect();
    *models = sorted;
}

/// The rows of the three media pages, split by type as `mediaChanged` does.
/// Any other type is dropped.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MediaRows {
    /// The Audio page's rows.
    pub audio: Vec<Row>,
    /// The Images page's rows.
    pub still: Vec<Row>,
    /// The Videos page's rows.
    pub movie: Vec<Row>,
}

/// Splits `models` into the three media pages' rows; timecodes use drop-frame notation when asked.
pub fn media_rows(models: &[LibraryModel], use_drop_frame_notation: bool) -> MediaRows {
    let mut rows = MediaRows::default();
    for model in models {
        let timecode = if use_drop_frame_notation {
            drop_frame_timecode(&model.timecode)
        } else {
            model.timecode.clone()
        };

        match model.r#type.as_str() {
            "AUDIO" => rows.audio.push(library_row(model, AUDIO_ICON, &timecode)),
            "STILL" => rows.still.push(library_row(model, STILL_ICON, &timecode)),
            "MOVIE" => rows.movie.push(library_row(model, MOVIE_ICON, &timecode)),
            _ => {}
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str, size: i64, timestamp: &str, timecode: &str) -> LibraryModel {
        LibraryModel {
            size,
            timestamp: Some(timestamp.to_string()),
            ..LibraryModel::new(1, name, name, "server", "MOVIE", 0, timecode)
        }
    }

    #[test]
    fn a_row_keeps_the_columns_the_original_writes() {
        let model = LibraryModel::new(42, "label", "AMB", "Server 1", "MOVIE", 7, "00:00:10:05");
        let row = library_row(&model, MOVIE_ICON, "00:00:10.05");
        assert_eq!(
            row.cols,
            [
                "AMB",
                "42",
                "label",
                "Server 1",
                "MOVIE",
                "7",
                "00:00:10.05"
            ]
        );
    }

    #[test]
    fn a_row_becomes_the_same_model_again() {
        let model = LibraryModel::new(42, "label", "AMB", "Server 1", "MOVIE", 7, "00:00:10:05");
        let row = library_row(&model, MOVIE_ICON, &model.timecode);
        assert_eq!(row.to_model(), model);
    }

    #[test]
    fn an_id_that_does_not_parse_is_zero() {
        let row = Row {
            cols: vec!["Video".into(), "x".into(), "Video".into()],
            icon: "",
            tooltip: None,
        };
        let model = row.to_model();
        assert_eq!(model.id, 0);
        assert_eq!(model.thumbnail_id, 0);
        assert_eq!(model.r#type, "");
    }

    #[test]
    fn drop_frame_notation_changes_only_the_last_colon() {
        assert_eq!(drop_frame_timecode("00:01:02:03"), "00:01:02.03");
        assert_eq!(drop_frame_timecode("12"), "12");
        assert_eq!(drop_frame_timecode(""), "");
    }

    #[test]
    fn media_is_split_by_type_and_other_types_dropped() {
        let models = vec![
            LibraryModel::new(1, "a", "a", "s", "AUDIO", 0, "00:00:01:00"),
            LibraryModel::new(2, "b", "b", "s", "STILL", 0, ""),
            LibraryModel::new(3, "c", "c", "s", "MOVIE", 0, "00:00:03:00"),
            LibraryModel::new(4, "d", "d", "s", "TEMPLATE", 0, ""),
        ];
        let rows = media_rows(&models, true);
        assert_eq!(rows.audio.len(), 1);
        assert_eq!(rows.still.len(), 1);
        assert_eq!(rows.movie.len(), 1);
        assert_eq!(rows.audio[0].text(col::TIMECODE), "00:00:01.00");
        assert_eq!(rows.movie[0].icon, MOVIE_ICON);
    }

    #[test]
    fn name_order_is_left_as_the_query_returned_it() {
        let mut models = vec![clip("b", 1, "", ""), clip("a", 2, "", "")];
        apply_sort(&mut models, SortBy::Name);
        assert_eq!(models[0].name, "b");
    }

    #[test]
    fn largest_first_puts_unknown_sizes_last() {
        let mut models = vec![
            clip("small", 10, "", ""),
            clip("unknown", -1, "", ""),
            clip("big", 1000, "", ""),
        ];
        apply_sort(&mut models, SortBy::Largest);
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["big", "small", "unknown"]);
    }

    #[test]
    fn newest_and_longest_use_the_timestamp_and_the_timecode() {
        let mut models = vec![
            clip("old", -1, "20200101000000", "00:00:05:00"),
            clip("new", -1, "20250101000000", "00:01:00:00"),
            clip("none", -1, "", ""),
        ];
        apply_sort(&mut models, SortBy::Newest);
        assert_eq!(models[0].name, "new");
        assert_eq!(models[2].name, "none");

        apply_sort(&mut models, SortBy::Longest);
        assert_eq!(models[0].name, "new");
        assert_eq!(models[1].name, "old");
        assert_eq!(models[2].name, "none");
    }

    #[test]
    fn titles_carry_the_count() {
        assert_eq!(Page::Movie.title_with_count(3), "Videos (3)");
        assert_eq!(Page::Data.title_with_count(0), "Stored Data (0)");
        assert_eq!(Page::Tools.title_with_count(9), "Tools");
    }
}
