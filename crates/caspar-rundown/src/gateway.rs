//! Gateways: finding entrances and exits, jumping focus, relaying commands,
//! starting autoplay after an exit, and adding gateways and exits.
//!
//! An entrance and its exits share a gateway id. An entrance names the exit it
//! leads to by label, with an optional time condition choosing another.

use crate::edit::Place;
use crate::effect::Effect;
use crate::item::{types, Item, ItemKind, RundownCommand};
use crate::playout::{ActionSource, PlayoutType};
use crate::playout_engine::{AutoPlayQueue, Host};
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// `GatewayExitLocation`: a gateway row and where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GatewayLocation {
    /// The gateway row.
    pub item: ItemId,
    /// The group the row is in; `None` at the top level.
    pub container: Option<ItemId>,
    /// Its row in that container.
    pub index: usize,
}

impl<C: RundownCommand> Rundown<C> {
    /// Rows down to `levels` levels below the top (0 is the top level only),
    /// in document order, with where each sits.
    fn rows_to_depth(&self, levels: usize) -> Vec<GatewayLocation> {
        fn walk<C: RundownCommand>(
            rundown: &Rundown<C>,
            container: Option<ItemId>,
            levels: usize,
            out: &mut Vec<GatewayLocation>,
        ) {
            for (index, &item) in rundown.tree.children(container).iter().enumerate() {
                out.push(GatewayLocation {
                    item,
                    container,
                    index,
                });
                if levels > 0 && rundown.tree.is_group(item) {
                    walk(rundown, Some(item), levels - 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, None, levels, &mut out);
        out
    }

    fn is_exit_of(&self, id: ItemId, gateway_id: &str) -> bool {
        self.tree
            .command(id)
            .gateway()
            .is_some_and(|props| props.is_exit && props.gateway_id == gateway_id)
    }

    /// `findGatewayExitInTree`: the first exit of a gateway, with the given
    /// label when one is given. The top level and the rows directly in top
    /// level groups are searched; an exit inside an inner group is not found.
    pub fn find_gateway_exit(&self, gateway_id: &str, exit_label: &str) -> Option<GatewayLocation> {
        self.rows_to_depth(1).into_iter().find(|location| {
            self.tree
                .command(location.item)
                .gateway()
                .is_some_and(|props| {
                    props.is_exit
                        && props.gateway_id == gateway_id
                        && (exit_label.is_empty() || props.exit_label == exit_label)
                })
        })
    }

    /// `findAllGatewayExitsInTree`.
    pub fn find_all_gateway_exits(&self, gateway_id: &str) -> Vec<GatewayLocation> {
        self.rows_to_depth(1)
            .into_iter()
            .filter(|location| self.is_exit_of(location.item, gateway_id))
            .collect()
    }

    /// `findGatewayPartnerInTree`: the entrance of a gateway, or one of its
    /// exits (by label when one is given). Searched at every depth.
    pub fn find_gateway_partner(
        &self,
        gateway_id: &str,
        partner_is_exit: bool,
        exit_label: &str,
    ) -> Option<GatewayLocation> {
        self.rows_to_depth(2).into_iter().find(|location| {
            self.tree
                .command(location.item)
                .gateway()
                .is_some_and(|props| {
                    props.is_exit == partner_is_exit
                        && props.gateway_id == gateway_id
                        && (exit_label.is_empty()
                            || !partner_is_exit
                            || props.exit_label == exit_label)
                })
        })
    }

    /// `getGatewayEntrances`: the id and label of each entrance of one
    /// gateway type, once per gateway id, for the Inspector's lists.
    pub fn gateway_entrances(&self, type_name: &str) -> Vec<(String, String)> {
        let mut result: Vec<(String, String)> = Vec::new();
        for location in self.rows_to_depth(1) {
            let item = self.tree.item(location.item);
            if item.type_name != type_name {
                continue;
            }
            let Some(props) = item.command.gateway() else {
                continue;
            };
            if props.is_exit || props.gateway_id.is_empty() {
                continue;
            }
            if result.iter().any(|(id, _)| *id == props.gateway_id) {
                continue;
            }
            result.push((props.gateway_id.clone(), item.label.clone()));
        }
        result
    }

    /// `getGatewayExitLabels`: the labels of a gateway's exits, sorted.
    pub fn gateway_exit_labels(&self, gateway_id: &str) -> Vec<String> {
        let mut labels: Vec<String> = self
            .find_all_gateway_exits(gateway_id)
            .into_iter()
            .filter_map(|location| self.tree.command(location.item).gateway())
            .map(|props| props.exit_label.clone())
            .collect();
        labels.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        labels
    }

    /// `hasGatewayExit`.
    pub fn has_gateway_exit(&self, gateway_id: &str) -> bool {
        self.find_gateway_exit(gateway_id, "").is_some()
    }

    /// `hasFocusGatewayPartner`.
    pub fn has_focus_gateway_partner(
        &self,
        gateway_id: &str,
        from_is_exit: bool,
        exit_label: &str,
    ) -> bool {
        self.find_gateway_partner(gateway_id, !from_is_exit, exit_label)
            .is_some()
    }

    /// `executeFocusJump`: the selection moves to a gateway's partner. Called
    /// on the rundown that has the partner when the jump came from another.
    pub fn execute_focus_jump(
        &mut self,
        gateway_id: &str,
        from_is_exit: bool,
        exit_label: &str,
    ) -> bool {
        match self.find_gateway_partner(gateway_id, !from_is_exit, exit_label) {
            Some(location) => {
                self.set_current(Some(location.item));
                self.scroll_to(location.item);
                true
            }
            None => false,
        }
    }

    /// The buttons a gateway row shows under its label
    /// (`Rundown*GatewayWidget::rebuildExitButtons`): `None` for a row that is
    /// not a gateway, an empty list for an exit (it shows only "Return"), and
    /// for an entrance its gateway's exit labels in order (the selected exit
    /// alone when this rundown has no exit for it) with the one it takes now,
    /// time condition included, as the second value.
    pub fn gateway_exit_buttons(&self, item: ItemId, now_ms: u32) -> Option<(Vec<String>, String)> {
        let props = self.tree.get(item)?.item.command.gateway()?;
        if props.is_exit {
            return Some((Vec::new(), String::new()));
        }
        let mut labels = self.gateway_exit_labels(&props.gateway_id);
        if labels.is_empty() {
            labels.push(props.selected_exit_label.clone());
        }
        Some((labels, props.effective_exit_label(now_ms).to_string()))
    }

    /// A click on one of an entrance's exit buttons: the entrance takes that
    /// exit from now on (`setSelectedExitLabel`). Like the original, not an
    /// undo step. False when the row is not a gateway entrance, or is gone
    /// (a click that arrives after the row was removed).
    pub fn select_gateway_exit(&mut self, item: ItemId, label: &str) -> bool {
        let Some(node) = self.tree.get_mut(item) else {
            return false;
        };
        match node.item.command.gateway_mut() {
            Some(props) if !props.is_exit => {
                props.selected_exit_label = label.to_string();
                true
            }
            _ => false,
        }
    }

    /// "\u{2190} Return" on a gateway exit (`handleFocusJumpToEntrance`): the
    /// entrance of that gateway becomes the current row, or, when it is not in
    /// this rundown, the other tabs are asked for it.
    pub fn focus_jump_to_entrance(&mut self, gateway_id: &str) {
        if !self.execute_focus_jump(gateway_id, true, "") {
            self.effects.push(Effect::CrossTabFocusGateway {
                gateway_id: gateway_id.to_string(),
                from_is_exit: true,
                exit_label: String::new(),
            });
        }
    }

    /// An autoplay or focus gateway was executed: from an entrance to its
    /// effective exit, from an exit back to the entrance. A partner that is
    /// not in this rundown is asked for across the tabs.
    pub(crate) fn focus_jump_from(&mut self, host: &dyn Host, gateway: ItemId) {
        let Some(props) = self.tree.command(gateway).gateway().cloned() else {
            return;
        };
        let target_label = if props.is_exit {
            String::new()
        } else {
            props
                .effective_exit_label(host.time_of_day_ms())
                .to_string()
        };
        if !self.execute_focus_jump(&props.gateway_id, props.is_exit, &target_label) {
            self.effects.push(Effect::CrossTabFocusGateway {
                gateway_id: props.gateway_id,
                from_is_exit: props.is_exit,
                exit_label: target_label,
            });
        }
    }

    /// A command gateway was executed. Its exit jumps the selection back to
    /// the entrance. Its entrance hands the command to the row after the
    /// matching exit among its own siblings, or to another rundown.
    pub(crate) fn execute_command_gateway(
        &mut self,
        host: &dyn Host,
        gateway: ItemId,
        playout: PlayoutType,
        source: ActionSource,
    ) -> bool {
        let Some(props) = self.tree.command(gateway).gateway().cloned() else {
            return true;
        };

        if props.is_exit {
            if !self.execute_focus_jump(&props.gateway_id, true, "") {
                self.effects.push(Effect::CrossTabFocusGateway {
                    gateway_id: props.gateway_id,
                    from_is_exit: true,
                    exit_label: String::new(),
                });
            }
            return true;
        }

        let selected = props
            .effective_exit_label(host.time_of_day_ms())
            .to_string();
        let rows = self.tree.children(self.tree.parent(gateway)).to_vec();
        let mut first_exit = None;
        let mut exit = None;
        for (at, &row) in rows.iter().enumerate() {
            if self.is_exit_of(row, &props.gateway_id) {
                first_exit.get_or_insert(at);
                if self
                    .tree
                    .command(row)
                    .gateway()
                    .is_some_and(|other| other.exit_label == selected)
                {
                    exit = Some(at);
                    break;
                }
            }
        }
        if let Some(&target) = exit.or(first_exit).and_then(|at| rows.get(at + 1)) {
            if self.following_gateways.contains(&gateway) {
                // The row after the exit leads back here: the original
                // (`RundownTreeWidget::executeCommand`, which calls itself on
                // the row after the exit) recursed until the stack overflowed
                // and the client crashed. The chain stops at the second visit.
                // Named by its row: gateway ids are UUIDs nobody can read.
                let label = self.tree.item(gateway).label.trim().to_string();
                let name = if label.is_empty() {
                    props.gateway_id.clone()
                } else {
                    label
                };
                self.effects.push(Effect::Statusbar {
                    message: format!("Gateway \"{name}\" leads back to itself; stopped"),
                    timeout_ms: 3000,
                    error: true,
                });
                return true;
            }
            self.set_current(Some(target));
            // `setCurrentItem` on the shown tree scrolls to the row
            // (`QAbstractItemView::currentChanged`), which opens the
            // collapsed groups above it.
            self.expand_parents(target);
            self.following_gateways.push(gateway);
            let result = self.execute_command_following(host, playout, source, Some(target), false);
            self.following_gateways.pop();
            return result;
        }

        // No exit here, or nothing after it: another rundown may have it.
        self.effects.push(Effect::CrossTabGatewayRelay {
            gateway_id: props.gateway_id,
            playout,
            exit_label: selected,
        });
        true
    }

    /// `relayCommandToGatewayExit`: a command gateway in another rundown
    /// leads here. The row after the exit becomes current and is executed.
    pub fn relay_command_to_gateway_exit(
        &mut self,
        host: &dyn Host,
        gateway_id: &str,
        playout: PlayoutType,
        exit_label: &str,
    ) -> bool {
        let Some(location) = self.find_gateway_exit(gateway_id, exit_label) else {
            return false;
        };
        match self.tree.child(location.container, location.index + 1) {
            Some(target) => {
                // The tab was brought to the front first, so its tree is
                // shown and `setCurrentItem` opens the groups above the row.
                self.set_current(Some(target));
                self.expand_parents(target);
                self.execute_command(host, playout, ActionSource::KeyPress, Some(target), false)
            }
            None => false,
        }
    }

    /// `startAutoPlayFromGatewayExit`: an autoplay chain in another rundown
    /// reached a gateway whose exit is here. Autoplay goes on with what
    /// follows the exit. Returns false when the exit is not in this rundown.
    pub fn start_auto_play_from_gateway_exit(
        &mut self,
        host: &dyn Host,
        gateway_id: &str,
        exit_label: &str,
    ) -> bool {
        let Some(location) = self.find_gateway_exit(gateway_id, exit_label) else {
            return false;
        };

        let Some(group) = location.container else {
            // An exit at the top level: the row after it is played.
            if let Some(next) = self.tree.child(None, location.index + 1) {
                self.execute_command(
                    host,
                    PlayoutType::Play,
                    ActionSource::KeyPress,
                    Some(next),
                    false,
                );
            }
            return true;
        };

        // An exit inside a group: the group's rows after it become a queue.
        let rows = self.tree.children(Some(group)).to_vec();
        for &row in &rows {
            if matches!(
                self.tree.item(row).kind(),
                ItemKind::Movie | ItemKind::Still
            ) {
                self.tree.command_mut(row).set_auto_play(true);
            }
        }

        let mut queue = Vec::new();
        let mut is_first = true;
        for &row in &rows[location.index + 1..] {
            let kind = self.tree.item(row).kind();
            if self.queueable(row) {
                if is_first {
                    let playout = if kind == ItemKind::Movie {
                        PlayoutType::Next
                    } else {
                        PlayoutType::Play
                    };
                    self.effects.push(Effect::Execute { item: row, playout });
                    self.current_auto_play = Some(row);
                    self.auto_play_highlight = Some(row);
                }
                queue.push(row);
                is_first = false;
            } else if kind == ItemKind::AutoPlayGateway && !is_first {
                queue.push(row);
            }
        }
        if !queue.is_empty() {
            self.queues.push(AutoPlayQueue {
                queue,
                group: Some(group),
                pending_end_of_clip: false,
                is_top_level_chain: self.tree.parent(group).is_none(),
                preview: false,
            });
        }
        true
    }

    // ----- adding gateways -----

    /// The number the next gateway of a type gets: one more than the highest
    /// number that ends the label of an existing gateway of that type.
    pub fn next_gateway_number(&self, type_name: &str) -> i32 {
        self.tree
            .all()
            .into_iter()
            .map(|id| self.tree.item(id))
            .filter(|item| item.type_name == type_name)
            .filter_map(|item| item.label.split(' ').next_back().and_then(qtcompat::to_int))
            .fold(0, i32::max)
            + 1
    }

    /// The label a new gateway of a type gets: "Gateway 3", "Command Gateway
    /// 1", "Autoplay Gateway 2".
    pub fn gateway_label(&self, type_name: &str) -> String {
        let word = match type_name {
            types::FOCUSGATEWAY => "Gateway",
            types::COMMANDGATEWAY => "Command Gateway",
            _ => "Autoplay Gateway",
        };
        format!("{word} {}", self.next_gateway_number(type_name))
    }

    /// `insertRundownItem` for a gateway: an entrance and its first exit,
    /// "Exit A", under a new gateway id, as one undo step. `template` is a
    /// new gateway item of the wanted type; its label is replaced by the
    /// numbered one. Each of the two rows is placed like any inserted item,
    /// the exit relative to the entrance, and the exit ends up current.
    pub fn insert_gateway_pair(
        &mut self,
        template: Item<C>,
        place: Place,
    ) -> Option<(ItemId, ItemId)> {
        template.command.gateway()?;
        self.begin_undo("Add Item");

        let mut entrance = template;
        entrance.label = self.gateway_label(&entrance.type_name);
        // QUuid::toString(): with braces, unlike a clone group id.
        let gateway_id = format!("{{{}}}", (self.new_uuid)());

        let mut exit = entrance.clone();
        if let Some(props) = entrance.command.gateway_mut() {
            props.gateway_id = gateway_id.clone();
            props.is_exit = false;
            props.selected_exit_label = "Exit A".to_string();
        }
        if let Some(props) = exit.command.gateway_mut() {
            props.gateway_id = gateway_id.clone();
            props.is_exit = true;
            props.exit_label = "Exit A".to_string();
        }

        let entrance = self.insert_item(entrance, place);
        let exit = self.insert_item(exit, place);
        self.effects
            .push(Effect::GatewayExitsChanged { gateway_id });

        self.end_undo();
        Some((entrance, exit))
    }

    /// `addGatewayExit`: one more exit for the gateway of the current row,
    /// labelled with the next letter, placed after the gateway's last exit
    /// among the current row's siblings (or after its entrance, or at the
    /// end). `exit_command` is a new gateway command. The new exit becomes
    /// current.
    pub fn add_gateway_exit(&mut self, mut exit_command: C) -> Option<ItemId> {
        if self.selected.len() != 1 {
            return None;
        }
        let current = self.current?;
        let item = self.tree.item(current);
        if !item.kind().is_gateway() {
            return None;
        }
        let type_name = item.type_name.clone();
        let gateway_id = item.command.gateway()?.gateway_id.clone();
        let fallback_label = item.label.clone();

        let container = self.tree.parent(current);
        let rows = self.tree.children(container).to_vec();
        let of_gateway = |row: ItemId, exit: bool| {
            self.tree
                .command(row)
                .gateway()
                .is_some_and(|props| props.gateway_id == gateway_id && props.is_exit == exit)
        };
        let exits: Vec<usize> = (0..rows.len())
            .filter(|&at| of_gateway(rows[at], true))
            .collect();
        let entrance = (0..rows.len()).find(|&at| of_gateway(rows[at], false));

        // "Exit A", "Exit B", ... by how many exits there are already.
        let letter = char::from_u32('A' as u32 + exits.len() as u32).unwrap_or('?');
        let entrance_label = entrance
            .map(|at| self.tree.item(rows[at]).label.clone())
            .filter(|label| !label.is_empty())
            .unwrap_or(fallback_label);

        let props = exit_command.gateway_mut()?;
        props.gateway_id = gateway_id.clone();
        props.is_exit = true;
        props.exit_label = format!("Exit {letter}");

        let index = exits
            .last()
            .or(entrance.as_ref())
            .map_or(rows.len(), |&at| at + 1);
        let exit = self.tree.insert(
            container,
            index,
            Item::new(&type_name, &entrance_label, "", "", exit_command),
        );
        self.set_current(Some(exit));
        self.effects
            .push(Effect::GatewayExitsChanged { gateway_id });
        Some(exit)
    }
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
