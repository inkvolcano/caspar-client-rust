//! Linked clones kept in step: `CloneGroupRegistry` as the C++ client runs it.
//!
//! In the original every rundown item widget hooks its command's
//! `propertyChanged` (`RundownWidgetHelper::setupCloneSupport`). When a command
//! with a clone group id changes, a sync of its group is queued for the next
//! pass of the event loop, once however many properties changed, and then
//! `CloneGroupRegistry::syncFromSource` writes the command's properties to XML
//! and reads them into every other member. The registry is global, so clones
//! in different rundown tabs stay linked; `setCloneGroupId` and a command's
//! destruction keep it up to date, and a group left with one member dissolves.
//!
//! [`CloneSync`] is that for every open [`Rundown`]. The host calls
//! [`CloneSync::pump`] once per frame (one pass of the event loop) with all
//! open rundowns, after the frame's edits, and [`CloneSync::follow`] after
//! each edit when a frame can hold more than one (the original's registry
//! changes inside the edit; a sync waits for the event loop). A pump
//!
//! 1. takes every row's pending signals (and hands them back, so the other
//!    listeners still get them),
//! 2. brings the registry up to date with the rows: rows gone since the last
//!    pump leave their groups, rows read from XML since then (open, paste,
//!    undo, repository) join the group they were read with, and a row whose
//!    clone group id changed leaves the old group and joins the new one;
//!    leaving can dissolve a group, which clears the last member's id,
//! 3. syncs the group of every row that changed while it had a clone group id,
//!    in the order the changes happened, skipping rows that are gone or no
//!    longer linked.
//!
//! What counts as a change is what queues a sync in the original: a
//! `propertyChanged` emitted while the command's clone group id was not empty,
//! and reading a row from XML with a clone group id (`readProperties` sets the
//! id before the properties that come after it). Setting the id alone, as
//! Create Linked Clone, Ctrl+drag and Unlink Clone do, is not a change.
//!
//! A sync reads the source's XML into each sibling as a file is read, which
//! replaces the sibling's template data and HTTP key/value rows (nick's
//! decision Q2a, difference `commands/reading-template-http-rows-replaces-rows-there`;
//! the original appended them, docs/known-issues-in-cpp-client.md #29). Every
//! other result of the original is kept; `tests/clone_sync_golden.rs` checks
//! the port against the compiled original, and
//! `tests/clone_factory_differential.rs` against the original's own rundowns
//! on random scripts (oracle/clone_factory).
//!
//! The three gateway widgets do not install the hook, so a gateway row in a
//! clone group (Paste as Linked Clones links whatever was copied) is synced
//! from the others but its own edits reach nobody. That is kept.

use std::collections::BTreeMap;

use caspar_commands::clone_group::{CloneGroupRegistry, Commands};
use caspar_commands::Command;

use crate::banks::RundownId;
use crate::item::RundownCommand;
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// One row of one open rundown.
pub type RowKey = (RundownId, ItemId);

/// The `caspar-commands` command inside a rundown row, which is what a clone
/// group sync reads and writes.
pub trait CloneCommand {
    /// The row's command.
    fn command(&self) -> &Command;
    /// The row's command, for changing.
    fn command_mut(&mut self) -> &mut Command;
}

impl CloneCommand for Command {
    fn command(&self) -> &Command {
        self
    }
    fn command_mut(&mut self) -> &mut Command {
        self
    }
}

/// The signals one row emitted since the last pump, oldest first.
pub type RowSignals = (RowKey, Vec<&'static str>);

/// The clone group registry of the window, and the queue of syncs.
#[derive(Debug, Default)]
pub struct CloneSync {
    registry: CloneGroupRegistry<RowKey>,
    /// The clone group id each row had at the end of the last pump.
    known: BTreeMap<RowKey, String>,
    /// Syncs asked for since the last pump: the signal's number and the row.
    queue: Vec<(u64, RowKey)>,
    /// Rows read from XML that the registry has not taken in yet.
    read: Vec<(RowKey, String)>,
    /// Signals taken from the rows since the last pump.
    signals: Vec<RowSignals>,
    warnings: Vec<String>,
    /// Whether the last pump synced a group (rows read from XML are
    /// rewritten with their signals blocked, so no signal tells).
    synced: bool,
}

impl CloneSync {
    /// Creates a `CloneSync` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The members of a group, in the order they joined.
    pub fn members(&self, group_id: &str) -> &[RowKey] {
        self.registry.members(group_id)
    }

    /// The group ids, sorted as the original's `QMap` sorts them.
    pub fn group_ids(&self) -> impl Iterator<Item = &str> {
        self.registry.group_ids()
    }

    /// Whether the last [`CloneSync::pump`] synced a group, and so may have
    /// changed rows in any rundown though it handed on no signals.
    pub fn synced(&self) -> bool {
        self.synced
    }

    /// What the original logs with `qWarning` when a sync fails, oldest first.
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    /// Brings the registry up to date with the rows at once, as the
    /// original's does inside the edit itself: rows gone leave their groups
    /// (a group left with one member dissolves and that member's clone group
    /// id is cleared), rows read from XML join theirs, and a row whose id
    /// changed moves. The syncs the rows' signals ask for are queued for the
    /// next [`CloneSync::pump`], and so are the signals, which that pump
    /// hands on.
    ///
    /// Call it after each edit that adds, removes, links or unlinks rows when
    /// more than one edit can happen before the next pump (two key presses
    /// in one frame, a script). Without it a Copy made after a Delete in the
    /// same frame still carries the clone group id of a row whose group the
    /// Delete dissolved in the original.
    pub fn follow<C>(&mut self, rundowns: &mut [&mut Rundown<C>])
    where
        C: RundownCommand + CloneCommand,
    {
        // 1. The signals and the rows read from XML since the last call.
        for rundown in rundowns.iter_mut() {
            let rundown_id = rundown.id();
            for (sequence, item, group_id) in rundown.take_read_rows() {
                let key = (rundown_id, item);
                if !group_id.is_empty() && hooked(rundown, item) {
                    self.queue.push((sequence, key));
                }
                self.read.push((key, group_id));
            }
            for item in rundown.tree.all() {
                // Looked at before it is borrowed for changing: that copies
                // a row shared with an undo step.
                let command = rundown.tree.command(item).command();
                if command.signals.pending().is_empty() {
                    continue;
                }
                let key = (rundown_id, item);
                let command = rundown.tree.command_mut(item).command_mut();
                let emitted = command.take_signals_in_sequence_linked();
                let before = self.known.get(&key).map(String::as_str).unwrap_or("");
                if let Some(sequence) = first_change_in_group(&emitted, before) {
                    if hooked(rundown, item) {
                        self.queue.push((sequence, key));
                    }
                }
                self.signals
                    .push((key, emitted.into_iter().map(|(_, name, _)| name).collect()));
            }
        }

        // 2. The registry follows the rows.
        let mut rows = Rows(rundowns);
        let gone: Vec<RowKey> = self
            .known
            .keys()
            .copied()
            .filter(|&key| !rows.contains(key))
            .collect();
        for key in gone {
            self.known.remove(&key);
            self.registry.unregister(&mut rows, key);
        }
        for (key, group_id) in std::mem::take(&mut self.read) {
            if group_id.is_empty() {
                continue;
            }
            self.registry.register(&group_id, key);
            self.known.insert(key, group_id.clone());
            if !rows.contains(key) {
                self.known.remove(&key);
                self.registry.unregister(&mut rows, key);
            }
        }
        for key in rows.keys() {
            let now = rows.group_id(key);
            let before = self.known.get(&key).cloned().unwrap_or_default();
            if now == before {
                continue;
            }
            if !before.is_empty() {
                self.registry.unregister(&mut rows, key);
            }
            // A dissolve above may have cleared this very row's id.
            let now = rows.group_id(key);
            if !now.is_empty() {
                self.registry.register(&now, key);
            }
        }
        self.known.clear();
        for key in rows.keys() {
            let id = rows.group_id(key);
            if !id.is_empty() {
                self.known.insert(key, id);
            }
        }
    }

    /// One pass of the event loop for the clone groups of `rundowns`, which
    /// must be every open rundown: a row of a rundown left out counts as
    /// removed. Returns the signals taken from the rows, for the other
    /// listeners (Inspector, OSC subscriptions).
    pub fn pump<C>(&mut self, rundowns: &mut [&mut Rundown<C>]) -> Vec<RowSignals>
    where
        C: RundownCommand + CloneCommand,
    {
        self.follow(rundowns);
        let mut rows = Rows(rundowns);

        // 3. The queued syncs, each once, in the order they were queued.
        let mut queue = std::mem::take(&mut self.queue);
        queue.sort_by_key(|&(sequence, _)| sequence);
        let mut done = Vec::new();
        self.synced = false;
        for (_, key) in queue {
            if done.contains(&key) {
                continue;
            }
            done.push(key);
            if !rows.contains(key) {
                continue;
            }
            let group_id = rows.group_id(key);
            if group_id.is_empty() {
                continue;
            }
            self.synced = true;
            if let Err(warning) = self.registry.sync_from_source(&mut rows, &group_id, key) {
                self.warnings.push(warning);
            }
        }

        // The siblings' signals were blocked while they were read; a dissolve
        // emits cloneGroupIdChanged, which the next pump hands on.
        std::mem::take(&mut self.signals)
    }
}

/// Whether the row's widget installs `setupCloneSupport` in the original:
/// every item widget but the three gateways. A gateway can still join a
/// clone group (Paste as Linked Clones links whatever was copied) and is
/// synced from the others, but its own edits and reading it queue no sync.
fn hooked<C: RundownCommand>(rundown: &Rundown<C>, item: ItemId) -> bool {
    rundown
        .tree
        .get(item)
        .is_some_and(|node| !node.item.kind().is_gateway())
}

/// The number of the first `propertyChanged` emitted while the row had a clone
/// group id: the id it had at the last pump, then what each
/// `cloneGroupIdChanged` noted when it was emitted. (Taking the id the row
/// has at the end of the frame for every signal after the first
/// `cloneGroupIdChanged` counted an edit made before Paste as Linked Clones
/// linked the row as an edit of the linked row, so the edit overwrote the
/// pasted copies where the original's copies overwrite the edit.)
fn first_change_in_group(
    emitted: &[(u64, &'static str, Option<bool>)],
    before: &str,
) -> Option<u64> {
    let mut linked = !before.is_empty();
    for &(sequence, name, noted) in emitted {
        match (name, noted) {
            ("cloneGroupIdChanged", Some(now)) => linked = now,
            ("propertyChanged", _) if linked => return Some(sequence),
            _ => {}
        }
    }
    None
}

/// Every open rundown's rows, as the registry reaches them.
struct Rows<'a, 'b, C>(&'a mut [&'b mut Rundown<C>]);

impl<C: RundownCommand + CloneCommand> Rows<'_, '_, C> {
    fn rundown(&self, id: RundownId) -> Option<&Rundown<C>> {
        self.0.iter().find(|r| r.id() == id).map(|r| &**r)
    }

    fn contains(&self, (rundown, item): RowKey) -> bool {
        self.rundown(rundown).is_some_and(|r| r.tree.contains(item))
    }

    fn group_id(&self, key: RowKey) -> String {
        self.command(key)
            .map(|c| c.clone_group_id().to_string())
            .unwrap_or_default()
    }

    /// Every row, rundown by rundown, each in tree order.
    fn keys(&self) -> Vec<RowKey> {
        self.0
            .iter()
            .flat_map(|r| {
                let id = r.id();
                r.tree.all().into_iter().map(move |item| (id, item))
            })
            .collect()
    }
}

impl<C: RundownCommand + CloneCommand> Commands<RowKey> for Rows<'_, '_, C> {
    fn command(&self, (rundown, item): RowKey) -> Option<&Command> {
        self.rundown(rundown)?
            .tree
            .get(item)
            .map(|node| node.item.command.command())
    }

    fn command_mut(&mut self, (rundown, item): RowKey) -> Option<&mut Command> {
        self.0
            .iter_mut()
            .find(|r| r.id() == rundown)?
            .tree
            .get_mut(item)
            .map(|node| node.item.command.command_mut())
    }
}
