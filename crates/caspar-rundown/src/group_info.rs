//! `RundownGroupWidget::updateGroupInfo`: what a group row says about what is
//! in it.

use std::collections::BTreeSet;

use crate::item::{ItemKind, RundownCommand};
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// The summary of the rows directly in a group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupInfo {
    /// The channels its rows play on.
    pub channels: BTreeSet<i32>,
    /// Number of stills.
    pub images: usize,
    /// Number of movies.
    pub videos: usize,
    /// Number of templates.
    pub templates: usize,
    /// Number of audio items.
    pub audio: usize,
    /// Number of other items.
    pub others: usize,
}

impl GroupInfo {
    /// The type list in its fixed order, with counts and plurals; types with
    /// nothing in them are left out.
    pub fn type_lines(&self) -> Vec<(usize, &'static str)> {
        let rows = [
            (self.images, "Image", "Images"),
            (self.videos, "Video", "Videos"),
            (self.templates, "Template", "Templates"),
            (self.audio, "Audio", "Audio"),
            (self.others, "Other", "Others"),
        ];
        rows.into_iter()
            .filter(|&(count, _, _)| count > 0)
            .map(|(count, singular, plural)| (count, if count == 1 { singular } else { plural }))
            .collect()
    }
}

impl<C: RundownCommand> Rundown<C> {
    /// The summary of a group. An inner group counts as one "Other".
    pub fn group_info(&self, group: ItemId) -> GroupInfo {
        let mut info = GroupInfo::default();
        for &child in self.tree.children(Some(group)) {
            let item = self.tree.item(child);
            info.channels.insert(item.command.channel());
            match item.kind() {
                ItemKind::Still => info.images += 1,
                ItemKind::Movie => info.videos += 1,
                ItemKind::Template => info.templates += 1,
                ItemKind::Audio => info.audio += 1,
                _ => info.others += 1,
            }
        }
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_list_is_ordered_counted_and_pluralised() {
        let info = GroupInfo {
            images: 1,
            videos: 2,
            templates: 0,
            audio: 3,
            others: 1,
            ..GroupInfo::default()
        };
        assert_eq!(
            info.type_lines(),
            [(1, "Image"), (2, "Videos"), (3, "Audio"), (1, "Other")]
        );
        assert!(GroupInfo::default().type_lines().is_empty());
        let info = GroupInfo {
            templates: 1,
            others: 4,
            ..GroupInfo::default()
        };
        assert_eq!(info.type_lines(), [(1, "Template"), (4, "Others")]);
    }
}
