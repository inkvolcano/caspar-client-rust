//! `src/Widgets/FindReplaceDialog`: Edit > Find and Replace (build 310) - text
//! replaced across the open rundown, or every open rundown, in the kinds of
//! text ticked: item labels, template field values, operator notes, HTML page
//! addresses, custom AMCP commands, shell command lines.
//!
//! Find All lists every match first. Replace All is one undo step per rundown;
//! a locked rundown is left alone and the window says so. A label is changed
//! through the item's own label handler ([`Rundown::set_label`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::host::{CommandKind, ItemId, OpsEvent, Rundown, DEFAULT_RUNDOWN_NAME};
use caspar_common::find_replace_rules::{self as rules, kind_text, Kind, Options};

/// "Untitled rundown", or the file's name without its extension.
pub fn rundown_name(rundown: &dyn Rundown) -> String {
    let path = rundown.path();
    if path == DEFAULT_RUNDOWN_NAME {
        return "Untitled rundown".to_string();
    }
    let file = Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match file.rfind('.') {
        Some(dot) => file[..dot].to_string(),
        None => file,
    }
}

/// One piece of text that matches, and where it lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Index into the rundowns passed in.
    pub rundown: usize,
    /// The row.
    pub item: ItemId,
    /// What kind of text.
    pub kind: Kind,
    /// The field's name, or which command line.
    pub location: String,
    /// The text.
    pub text: String,
    /// How many matches it has.
    pub matches: usize,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The rundown's name.
    pub rundown: String,
    /// The item's label.
    pub item: String,
    /// Where in the item.
    pub location: String,
    /// The text.
    pub text: String,
    /// The full text.
    pub tooltip: String,
}

/// The kinds of text and whether each starts ticked, with the box's text.
pub const KIND_BOXES: [(Kind, bool, &str); 6] = [
    (Kind::Label, true, "Item labels"),
    (Kind::FieldValue, true, "Template field values"),
    (Kind::Note, true, "Operator notes"),
    (Kind::Url, false, "HTML page addresses"),
    (Kind::AmcpCommand, false, "Custom AMCP commands"),
    (Kind::ShellLine, false, "Shell command lines"),
];

/// The window's state, without the window.
#[derive(Debug, Clone)]
pub struct FindReplace {
    /// The text to find.
    pub find: String,
    /// The replacement.
    pub replace: String,
    /// Match case.
    pub match_case: bool,
    /// Whole words only.
    pub whole_words: bool,
    /// Ticked kinds, as the original's bit flags.
    pub kinds: u32,
    /// "All open rundowns" rather than "This rundown".
    pub all_rundowns: bool,
    /// What was found.
    pub hits: Vec<Hit>,
    /// The list, one row per hit.
    pub rows: Vec<Row>,
    /// The line under the list.
    pub summary: String,
    /// Whether Replace can run.
    pub can_replace: bool,
    /// What the list was made with; anything else makes it stale.
    made_with: Option<(String, bool, bool, u32, bool)>,
}

impl Default for FindReplace {
    fn default() -> Self {
        Self::new()
    }
}

impl FindReplace {
    /// Empty fields, with the default kinds ticked.
    pub fn new() -> Self {
        let kinds = KIND_BOXES
            .iter()
            .filter(|(_, on, _)| *on)
            .fold(0, |k, (kind, _, _)| k | *kind as i32 as u32);
        Self {
            find: String::new(),
            replace: String::new(),
            match_case: false,
            whole_words: false,
            kinds,
            all_rundowns: false,
            hits: Vec::new(),
            rows: Vec::new(),
            summary: String::new(),
            can_replace: false,
            made_with: None,
        }
    }

    /// The case and whole-word options.
    pub fn options(&self) -> Options {
        Options {
            match_case: self.match_case,
            whole_words: self.whole_words,
        }
    }

    fn settings(&self) -> (String, bool, bool, u32, bool) {
        (
            self.find.clone(),
            self.match_case,
            self.whole_words,
            self.kinds,
            self.all_rundowns,
        )
    }

    /// Call after any edit to the find text, the options or the kinds: a list
    /// made with other settings is not the list Replace All would change. (The
    /// replacement text is not one of them.)
    pub fn settings_changed(&mut self) {
        let Some(made) = &self.made_with else { return };
        if *made == self.settings() {
            return;
        }
        if self.hits.is_empty() && self.rows.is_empty() {
            return;
        }
        self.hits.clear();
        self.rows.clear();
        self.can_replace = false;
        self.made_with = None;
        self.summary = "Find All again to see what would change.".to_string();
    }

    /// The rundowns searched, in order: the one on screen first.
    fn order(&self, count: usize, on_screen: Option<usize>) -> Vec<usize> {
        if !self.all_rundowns {
            return on_screen.into_iter().collect();
        }
        let mut order: Vec<usize> = (0..count).collect();
        if let Some(i) = on_screen.filter(|i| *i < count) {
            order.retain(|x| *x != i);
            order.insert(0, i);
        }
        order
    }

    /// Fills the list from `rundowns`; `on_screen` is the one shown, for This rundown.
    pub fn find_all(&mut self, rundowns: &[&mut dyn Rundown], on_screen: Option<usize>) {
        self.hits.clear();
        self.rows.clear();
        self.made_with = Some(self.settings());
        if self.find.is_empty() || self.kinds == 0 {
            self.summary = if self.find.is_empty() {
                "Type what to find.".into()
            } else {
                "Tick at least one kind of text to look in.".into()
            };
            self.can_replace = false;
            return;
        }
        let trees = self.order(rundowns.len(), on_screen);
        for &r in &trees {
            for item in rundowns[r].depth_first() {
                self.collect(r, rundowns[r].as_ref_dyn(), item);
            }
        }
        let mut total = 0;
        let mut items = HashSet::new();
        for hit in &self.hits {
            total += hit.matches;
            items.insert((hit.rundown, hit.item));
            let rundown: &dyn Rundown = rundowns[hit.rundown].as_ref_dyn();
            let label = rundown
                .item(hit.item)
                .map(|d| d.label.clone())
                .unwrap_or_default();
            self.rows.push(Row {
                rundown: rundown_name(rundown),
                item: label,
                location: if hit.location.is_empty() {
                    kind_text(hit.kind).to_string()
                } else {
                    format!("{}: {}", kind_text(hit.kind), hit.location)
                },
                text: rules::excerpt(&hit.text, &self.find, &self.options(), 80),
                tooltip: html_escape(&hit.text).replace('\n', "<br/>"),
            });
        }
        self.summary = if self.hits.is_empty() {
            format!(
                "\"{}\" is not in {}.",
                self.find,
                if trees.len() == 1 {
                    "this rundown"
                } else {
                    "the open rundowns"
                }
            )
        } else {
            format!(
                "{total} {} in {} {}. Replace All changes them all; Edit > Undo in each rundown takes it back.",
                if total == 1 { "match" } else { "matches" },
                items.len(),
                if items.len() == 1 { "item" } else { "items" }
            )
        };
        self.can_replace = !self.hits.is_empty();
    }

    fn collect(&mut self, r: usize, rundown: &dyn Rundown, item: ItemId) {
        let Some(data) = rundown.item(item) else {
            return;
        };
        let o = self.options();
        let k = self.kinds;
        // Borrowed, not copied: this runs for every row of every open
        // rundown.
        let find = &self.find;
        let hits = &mut self.hits;
        let mut add = |kind: Kind, location: &str, text: &str| {
            let n = rules::count(text, find, &o);
            if n > 0 {
                hits.push(Hit {
                    rundown: r,
                    item,
                    kind,
                    location: location.to_string(),
                    text: text.to_string(),
                    matches: n,
                });
            }
        };
        if k & Kind::Label as i32 as u32 != 0 {
            add(Kind::Label, "", &data.label);
        }
        if k & Kind::FieldValue as i32 as u32 != 0 {
            if let Some(t) = data
                .template
                .as_ref()
                .filter(|_| data.kind == CommandKind::Template)
            {
                for field in &t.fields {
                    add(Kind::FieldValue, &field.key, &field.value);
                }
            }
        }
        if k & Kind::Note as i32 as u32 != 0 {
            add(Kind::Note, "", &data.note);
        }
        if k & Kind::Url as i32 as u32 != 0 {
            if let Some(url) = data
                .html_url
                .as_ref()
                .filter(|_| data.kind == CommandKind::Html)
            {
                add(Kind::Url, "", url);
            }
        }
        if k & Kind::AmcpCommand as i32 as u32 != 0 {
            if let Some(custom) = data
                .custom
                .as_ref()
                .filter(|_| data.kind == CommandKind::Custom)
            {
                for (name, line) in custom.lines() {
                    add(Kind::AmcpCommand, name, line);
                }
            }
        }
        if k & Kind::ShellLine as i32 as u32 != 0 {
            if let Some(line) = data
                .shell_command
                .as_ref()
                .filter(|_| data.kind == CommandKind::Shell)
            {
                add(Kind::ShellLine, "", line);
            }
        }
    }

    /// Replace All: each rundown once, each item in it once, in the order they
    /// were listed. `on_screen` is the rundown whose selection the Inspector
    /// shows.
    pub fn replace_all(
        &mut self,
        rundowns: &mut [&mut dyn Rundown],
        on_screen: Option<usize>,
        events: &mut Vec<OpsEvent>,
    ) {
        if self.hits.is_empty() {
            return;
        }
        let mut order: Vec<usize> = Vec::new();
        let mut items_of: HashMap<usize, Vec<ItemId>> = HashMap::new();
        for hit in &self.hits {
            if hit.rundown >= rundowns.len() {
                continue;
            }
            if !items_of.contains_key(&hit.rundown) {
                order.push(hit.rundown);
            }
            let items = items_of.entry(hit.rundown).or_default();
            if !items.contains(&hit.item) {
                items.push(hit.item);
            }
        }
        let mut replaced = 0;
        let mut changed_items = 0;
        let mut locked = Vec::new();
        for r in order {
            let rundown = &mut rundowns[r];
            if rundown.is_locked() {
                locked.push(rundown_name(rundown.as_ref_dyn()));
                continue;
            }
            let mut in_this = 0;
            rundown.begin_undo(&format!("Replace \"{}\"", self.find));
            for &item in &items_of[&r] {
                let n = self.replace_in(&mut **rundown, item);
                if n > 0 {
                    in_this += n;
                    changed_items += 1;
                }
            }
            rundown.end_undo();
            replaced += in_this;
            // The Inspector shows the item it was showing again, with its new text.
            if in_this > 0 && Some(r) == on_screen {
                if let Some(current) = rundown.current().filter(|c| items_of[&r].contains(c)) {
                    events.push(OpsEvent::ItemReselected { item: current });
                }
            }
        }
        log::info!(
            "Find and replace: \"{}\" -> \"{}\", {replaced} replaced in {changed_items} items",
            self.find,
            self.replace
        );
        self.hits.clear();
        self.rows.clear();
        self.can_replace = false;
        self.summary = format!(
            "Replaced {replaced} in {changed_items} {}.",
            if changed_items == 1 { "item" } else { "items" }
        );
        if !locked.is_empty() {
            self.summary += &format!(" Left alone because locked: {}.", locked.join(", "));
        }
    }

    fn replace_in(&self, rundown: &mut dyn Rundown, item: ItemId) -> usize {
        let (find, with, o, k) = (
            self.find.as_str(),
            self.replace.as_str(),
            self.options(),
            self.kinds,
        );
        let mut n = 0;
        if k & Kind::Label as i32 as u32 != 0 {
            if let Some(label) = rundown.item(item).map(|d| d.label.clone()) {
                let here = rules::count(&label, find, &o);
                if here > 0 {
                    rundown.set_label(item, &rules::replaced(&label, find, with, &o));
                    n += here;
                }
            }
        }
        let Some(data) = rundown.item_mut(item) else {
            return n;
        };
        let kind = data.kind;
        let swap = |text: &mut String| -> usize {
            let here = rules::count(text, find, &o);
            if here > 0 {
                *text = rules::replaced(text, find, with, &o);
            }
            here
        };
        if k & Kind::FieldValue as i32 as u32 != 0 && kind == CommandKind::Template {
            if let Some(t) = data.template.as_mut() {
                for field in &mut t.fields {
                    n += swap(&mut field.value);
                }
            }
        }
        if k & Kind::Note as i32 as u32 != 0 {
            n += swap(&mut data.note);
        }
        if k & Kind::Url as i32 as u32 != 0 && kind == CommandKind::Html {
            if let Some(url) = data.html_url.as_mut() {
                n += swap(url);
            }
        }
        if k & Kind::AmcpCommand as i32 as u32 != 0 && kind == CommandKind::Custom {
            if let Some(custom) = data.custom.as_mut() {
                for (_, line) in custom.lines_mut() {
                    n += swap(line);
                }
            }
        }
        if k & Kind::ShellLine as i32 as u32 != 0 && kind == CommandKind::Shell {
            if let Some(line) = data.shell_command.as_mut() {
                n += swap(line);
            }
        }
        n
    }

    /// Show: the rundown to bring to the front and the row to select.
    pub fn target_of_row(&self, row: usize) -> Option<(usize, ItemId)> {
        self.hits.get(row).map(|h| (h.rundown, h.item))
    }
}

/// `QString::toHtmlEscaped`.
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `&mut dyn Rundown` to `&dyn Rundown` without fighting the borrow checker in
/// the loops above.
trait AsRefDyn {
    fn as_ref_dyn(&self) -> &dyn Rundown;
}
impl AsRefDyn for &mut dyn Rundown {
    fn as_ref_dyn(&self) -> &dyn Rundown {
        &**self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{CustomCommands, ItemData, KeyValue, TemplateData};
    use crate::mock::MockRundown;

    fn show() -> (MockRundown, ItemId, ItemId, ItemId) {
        let mut r = MockRundown::new("/shows/Evening News.xml");
        let a = r.add(
            None,
            ItemData {
                label: "Lower third Anna".into(),
                note: "anna on set".into(),
                ..Default::default()
            },
        );
        let t = r.add(
            None,
            ItemData {
                kind: CommandKind::Template,
                label: "Name strap".into(),
                template: Some(TemplateData {
                    fields: vec![
                        KeyValue {
                            key: "f0".into(),
                            value: "Anna Smith".into(),
                            ..Default::default()
                        },
                        KeyValue {
                            key: "f1".into(),
                            value: "Annabel".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let c = r.add(
            None,
            ItemData {
                kind: CommandKind::Custom,
                label: "Custom".into(),
                custom: Some(CustomCommands {
                    play: "PLAY 1-10 ANNA".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        (r, a, t, c)
    }

    #[test]
    fn finds_lists_and_replaces_as_one_undo_step() {
        let (mut r, a, t, c) = show();
        let mut f = FindReplace::new();
        f.find = "anna".into();
        f.replace = "Maria".into();
        f.find_all(&[&mut r], Some(0));
        // Labels, field values and notes are ticked by default; AMCP is not.
        assert_eq!(f.hits.len(), 4);
        assert_eq!(f.summary, "4 matches in 2 items. Replace All changes them all; Edit > Undo in each rundown takes it back.");
        assert_eq!(f.rows[0].rundown, "Evening News");
        assert_eq!(f.rows[0].location, "Label");
        assert_eq!(f.rows[2].location, "Field value: f0");

        f.whole_words = true;
        f.settings_changed();
        assert!(f.hits.is_empty() && !f.can_replace);
        assert_eq!(f.summary, "Find All again to see what would change.");

        f.kinds |= Kind::AmcpCommand as i32 as u32;
        f.find_all(&[&mut r], Some(0));
        assert_eq!(f.hits.len(), 4, "Annabel is not the whole word");
        r.selected = Some(t);
        let mut ev = Vec::new();
        f.replace_all(&mut [&mut r], Some(0), &mut ev);
        assert_eq!(f.summary, "Replaced 4 in 3 items.");
        assert_eq!(r.item(a).unwrap().label, "Lower third Maria");
        assert_eq!(r.item(a).unwrap().note, "Maria on set");
        assert_eq!(
            r.item(t).unwrap().template.as_ref().unwrap().fields[0].value,
            "Maria Smith"
        );
        assert_eq!(
            r.item(t).unwrap().template.as_ref().unwrap().fields[1].value,
            "Annabel"
        );
        assert_eq!(
            r.item(c).unwrap().custom.as_ref().unwrap().play,
            "PLAY 1-10 Maria"
        );
        assert_eq!(r.undo_steps, ["Replace \"anna\""]);
        assert_eq!(ev, vec![OpsEvent::ItemReselected { item: t }]);
    }

    #[test]
    fn a_locked_rundown_is_left_alone_and_said_so() {
        let (mut r, _, _, _) = show();
        let (mut other, _, _, _) = show();
        other.path = DEFAULT_RUNDOWN_NAME.into();
        other.locked = true;
        let mut f = FindReplace::new();
        f.find = "Anna".into();
        f.all_rundowns = true;
        f.find_all(&[&mut r, &mut other], Some(1));
        assert_eq!(f.hits[0].rundown, 1, "the rundown on screen comes first");
        f.replace_all(&mut [&mut r, &mut other], Some(1), &mut Vec::new());
        assert_eq!(
            f.summary,
            "Replaced 4 in 2 items. Left alone because locked: Untitled rundown."
        );
    }

    #[test]
    fn nothing_to_find() {
        let (mut r, _, _, _) = show();
        let mut f = FindReplace::new();
        f.find_all(&[&mut r], Some(0));
        assert_eq!(f.summary, "Type what to find.");
        f.find = "x".into();
        f.kinds = 0;
        f.find_all(&[&mut r], Some(0));
        assert_eq!(f.summary, "Tick at least one kind of text to look in.");
        f.kinds = Kind::Label as i32 as u32;
        f.find = "zebra".into();
        f.find_all(&[&mut r], Some(0));
        assert_eq!(f.summary, "\"zebra\" is not in this rundown.");
    }
}
