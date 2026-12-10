//! `RundownItemFactory` (`src/Widgets/Rundown/RundownItemFactory.cpp`): a new
//! rundown row for a library item, by its type name.
//!
//! The C++ factory builds the row's widget. Here it builds the row's data,
//! an [`ItemData`], with what the widget constructors put there: the type's
//! default command and colour, the library item's device, label and name, and
//! the five constructors that copy the library item's name into the command
//! (audio, image scroller, movie, still, template). The movie widget also
//! takes `UseFreezeOnLoad` from the settings and keeps the library item's
//! timecode.
//!
//! `GROUP` is not made here, as in the C++: groups are built by the rundown
//! itself. An unknown type gives `None` where the C++ returned `NULL`.

use caspar_common::global::rundown;

use crate::item_types;
use crate::rundown_xml::ItemData;
use crate::Command;

/// The type names the factory makes a row for, in the order it tests them:
/// [`item_types::ALL`] without `GROUP`.
pub fn types() -> impl Iterator<Item = &'static str> {
    item_types::ALL
        .into_iter()
        .filter(|t| *t != item_types::GROUP)
}

/// Whether [`create`] makes a row for this type name. Case matters, as in the
/// C++'s `QString` comparison.
pub fn knows(item_type: &str) -> bool {
    types().any(|t| t == item_type)
}

/// The library item a row is made from: the fields of `LibraryModel` the
/// widget constructors read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryItem {
    /// `getType()`: a `Rundown::` type name.
    pub item_type: String,
    /// `getDeviceName()`.
    pub device_name: String,
    /// `getLabel()`.
    pub label: String,
    /// `getName()`: the media, image or template name.
    pub name: String,
    /// `getTimecode()`: a movie's duration as `hh:mm:ss:ff`.
    pub timecode: String,
}

/// What the widget constructors read from the settings (through
/// `RundownWidgetHelper`'s config cache).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FactorySettings {
    /// `UseFreezeOnLoad` is `"true"`: a new movie row freezes on load.
    pub use_freeze_on_load: bool,
}

impl FactorySettings {
    /// Reads the settings through `value`, which returns a setting's value by
    /// name, or the empty string when there is none.
    pub fn from_config(value: impl Fn(&str) -> String) -> Self {
        Self {
            use_freeze_on_load: value("UseFreezeOnLoad") == "true",
        }
    }
}

/// `RundownItemFactory::createWidget(model)`: a new row for the library item,
/// or `None` for `GROUP` and for a type the factory does not know.
pub fn create(item: &LibraryItem, settings: FactorySettings) -> Option<ItemData> {
    if !knows(&item.item_type) {
        return None;
    }
    let mut row = ItemData::new(&item.item_type)?;
    row.device_name = item.device_name.clone();
    row.label = item.label.clone();
    row.name = item.name.clone();

    match &mut row.command {
        Command::Audio(c) => c.set_audio_name(&item.name),
        Command::ImageScroller(c) => c.set_image_scroller_name(&item.name),
        Command::Still(c) => c.set_image_name(&item.name),
        Command::Template(c) => c.set_template_name(&item.name),
        Command::Movie(c) => {
            c.set_video_name(&item.name);
            c.set_freeze_on_load(settings.use_freeze_on_load);
        }
        _ => {}
    }
    if item.item_type == rundown::MOVIE {
        row.timecode = item.timecode.clone();
    }
    Some(row)
}
