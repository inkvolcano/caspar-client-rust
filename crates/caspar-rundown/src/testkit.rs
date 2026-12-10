//! Helpers for this crate's tests: rundowns written as one line of text, a
//! host with settable answers, and short readings of the result.
//!
//! An outline is rows separated by spaces. `name` is a plain item, `m:name` a
//! movie, `am:name` a movie with AutoPlay, `s:name` a still with AutoPlay and
//! a duration, `t:name` a template with AutoPlay and a duration, `ps:name` a
//! still with neither. `name[ ... ]` is an expanded group and `name( ... )` a
//! collapsed one; `a:name[...]` gives the group AutoPlay and `al:name[...]`
//! AutoPlay and Loop. `ag:1>`, `fg:1>` and `cg:1>` are the entrance of an
//! autoplay, focus or command gateway with id "1"; `ag:1<A` is its "Exit A".

use std::cell::Cell;

use crate::basic::{make, BasicCommand};
use crate::item::{types, Item, ItemData};
use crate::{Effect, Host, ItemId, PlayoutType, Rundown, TriggerBanks};

pub type R = Rundown<BasicCommand>;

pub struct TestHost {
    pub preview: i32,
    pub locked: Vec<(&'static str, i32)>,
    pub missing: Vec<&'static str>,
    pub show_last_action: bool,
    pub per_channel: bool,
    pub autostep: bool,
    pub now_ms: Cell<u32>,
}

impl Default for TestHost {
    fn default() -> Self {
        TestHost {
            preview: 0,
            locked: Vec::new(),
            missing: Vec::new(),
            show_last_action: false,
            per_channel: true,
            autostep: false,
            now_ms: Cell::new(12 * 3600 * 1000),
        }
    }
}

impl Host for TestHost {
    fn preview_channel(&self, device: &str) -> i32 {
        if device == "srv" {
            self.preview
        } else {
            0
        }
    }
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        self.locked.contains(&(device, channel))
    }
    fn in_library(&self, device: &str, name: &str) -> bool {
        device == "srv" && !self.missing.contains(&name)
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        device == "srv"
    }
    fn show_last_action(&self) -> bool {
        self.show_last_action
    }
    fn active_indicator_per_channel(&self) -> bool {
        self.per_channel
    }
    fn autostep_mode(&self) -> bool {
        self.autostep
    }
    fn time_of_day_ms(&self) -> u32 {
        self.now_ms.get()
    }
}

fn leaf(token: &str) -> Item<BasicCommand> {
    match token.split_once(':') {
        Some(("m", name)) => make::movie(name),
        Some(("am", name)) => make::auto_movie(name),
        Some(("s", name)) => make::still(name, 1000, true),
        Some(("ps", name)) => make::still(name, 0, false),
        Some(("t", name)) => make::template(name, 1000, true),
        Some(("ag", name)) => gateway(types::AUTOPLAYGATEWAY, name),
        Some(("fg", name)) => gateway(types::FOCUSGATEWAY, name),
        Some(("cg", name)) => gateway(types::COMMANDGATEWAY, name),
        Some((other, _)) => panic!("unknown item prefix {other:?}"),
        None => make::item("OPACITY", token),
    }
}

/// `1>` is the entrance of gateway "1" leading to "Exit A", `1>B` leads to
/// "Exit B"; `1<A` is its exit "Exit A". The row's label is the token.
fn gateway(type_name: &str, token: &str) -> Item<BasicCommand> {
    if let Some((id, selected)) = token.split_once('>') {
        let mut row = make::gateway(type_name, token, id, None);
        if !selected.is_empty() {
            row.command.gateway.as_mut().unwrap().selected_exit_label = format!("Exit {selected}");
        }
        row
    } else if let Some((id, exit)) = token.split_once('<') {
        make::gateway(type_name, token, id, Some(&format!("Exit {exit}")))
    } else {
        panic!("a gateway is id> or id<label, not {token:?}")
    }
}

fn group(token: &str) -> Item<BasicCommand> {
    let (prefix, name) = token.split_once(':').unwrap_or(("", token));
    let mut group = make::group(name);
    group.command.auto_play = prefix.contains('a');
    group.command.group_loop = prefix.contains('l');
    group
}

fn parse_rows(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Vec<ItemData<BasicCommand>> {
    let mut rows = Vec::new();
    loop {
        while chars.peek() == Some(&' ') {
            chars.next();
        }
        match chars.peek() {
            None | Some(']') | Some(')') => return rows,
            _ => {}
        }
        let mut token = String::new();
        while let Some(&c) = chars.peek() {
            if " []()".contains(c) {
                break;
            }
            token.push(c);
            chars.next();
        }
        match chars.peek() {
            Some(&open @ ('[' | '(')) => {
                chars.next();
                let children = parse_rows(chars);
                chars.next();
                rows.push(ItemData::group(group(&token), open == '[', children));
            }
            _ => rows.push(ItemData::leaf(leaf(&token))),
        }
    }
}

pub fn data(outline: &str) -> Vec<ItemData<BasicCommand>> {
    parse_rows(&mut outline.chars().peekable())
}

/// A rundown built from an outline, with no undo history and nothing current.
pub fn build(outline: &str) -> R {
    build_with(outline, TriggerBanks::new())
}

pub fn build_with(outline: &str, banks: TriggerBanks) -> R {
    let mut rundown = R::new(banks);
    for row in data(outline) {
        let end = rundown.tree().child_count(None);
        rundown.tree_mut().insert_data(None, end, &row, 2);
    }
    let mut next = 0;
    rundown.set_uuid_source(move || {
        next += 1;
        format!("uuid-{next}")
    });
    rundown
}

fn write(rundown: &R, id: ItemId, out: &mut String) {
    let node = rundown.tree().node(id);
    out.push_str(&node.item.label);
    if node.item.type_name == types::GROUP {
        out.push(if node.expanded { '[' } else { '(' });
        for (at, &child) in node.children().iter().enumerate() {
            if at > 0 {
                out.push(' ');
            }
            write(rundown, child, out);
        }
        out.push(if node.expanded { ']' } else { ')' });
    }
}

/// The rundown back as an outline of labels.
pub fn outline(rundown: &R) -> String {
    let mut out = String::new();
    for (at, &id) in rundown.tree().top_level().iter().enumerate() {
        if at > 0 {
            out.push(' ');
        }
        write(rundown, id, &mut out);
    }
    out
}

/// The first row with a label.
pub fn id(rundown: &R, label: &str) -> ItemId {
    rundown
        .tree()
        .all()
        .into_iter()
        .find(|&id| rundown.tree().item(id).label == label)
        .unwrap_or_else(|| panic!("no row labelled {label:?} in {}", outline(rundown)))
}

pub fn label(rundown: &R, id: Option<ItemId>) -> String {
    id.map_or_else(
        || "-".to_string(),
        |id| rundown.tree().item(id).label.clone(),
    )
}

pub fn labels(rundown: &R, ids: &[ItemId]) -> Vec<String> {
    ids.iter()
        .map(|&id| rundown.tree().item(id).label.clone())
        .collect()
}

/// Makes one row current and the only selected one.
pub fn pick(rundown: &mut R, label: &str) -> ItemId {
    let row = id(rundown, label);
    rundown.set_current(Some(row));
    row
}

/// Selects several rows; the first named is current.
pub fn pick_many(rundown: &mut R, names: &[&str]) {
    let rows: Vec<ItemId> = names.iter().map(|name| id(rundown, name)).collect();
    rundown.select(rows.first().copied(), &rows);
}

pub fn cmd<'a>(rundown: &'a mut R, label: &str) -> &'a mut BasicCommand {
    let row = id(rundown, label);
    rundown.tree_mut().command_mut(row)
}

/// The executions among some effects, as "label:Playout".
pub fn executes(rundown: &R, effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Execute { item, playout } => {
                Some(format!("{}:{:?}", label(rundown, Some(*item)), playout))
            }
            _ => None,
        })
        .collect()
}

/// Runs a command on a labelled row and returns what was executed.
pub fn run(rundown: &mut R, host: &TestHost, name: &str, playout: PlayoutType) -> Vec<String> {
    let row = id(rundown, name);
    rundown.take_effects();
    rundown.execute_command(
        host,
        playout,
        crate::ActionSource::KeyPress,
        Some(row),
        false,
    );
    let effects = rundown.take_effects();
    executes(rundown, &effects)
}

/// An item of a chain reports; returns what was executed.
pub fn report(rundown: &mut R, host: &TestHost, name: &str) -> Vec<String> {
    let row = id(rundown, name);
    rundown.take_effects();
    rundown.auto_play_item(host, row);
    let effects = rundown.take_effects();
    executes(rundown, &effects)
}

/// The autoplay queues as labels.
pub fn queues(rundown: &R) -> Vec<Vec<String>> {
    rundown
        .auto_play_queues()
        .iter()
        .map(|info| labels(rundown, &info.queue))
        .collect()
}

#[test]
fn outlines_round_trip() {
    for text in ["a b c", "a G[b c] d", "G(a H[b c]) d", "", "G[]"] {
        assert_eq!(outline(&build(text)), text);
    }
    let rundown = build("a:G[am:x s:y] m:z");
    assert_eq!(outline(&rundown), "G[x y] z");
    assert!(rundown.tree().command(id(&rundown, "G")).auto_play);
    assert_eq!(rundown.tree().item(id(&rundown, "y")).type_name, "STILL");
}
