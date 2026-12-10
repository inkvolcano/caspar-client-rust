//! Gateways that lead to another tab, and the gateway lists the Inspector
//! asks for.
//!
//! A rundown that meets a gateway whose partner it does not hold emits one
//! of three effects. `RundownWidget` answers them by looking through every
//! other tab, the primary pane's first, for the first one that has the
//! partner, bringing that tab to the front and carrying on there.

use caspar_rundown::{Effect, Host, PlayoutType, RundownCommand};

use crate::tab::TabId;
use crate::workspace::{PaneId, Workspace};

/// A focus jump waiting for the event that caused it to finish
/// (`QTimer::singleShot(0, ...)` in `handleCrossTabFocusGateway`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FocusJump {
    pane: PaneId,
    index: usize,
    tab: TabId,
    gateway_id: String,
    from_is_exit: bool,
    exit_label: String,
}

/// How many rounds of gateway hand-overs one [`Workspace::pump`] follows.
/// Two autoplay gateways that lead into each other across tabs recurse in
/// the original until the stack runs out; here the chain is cut.
const MAX_ROUNDS: usize = 64;

impl<C: RundownCommand> Workspace<C> {
    /// The gateway entrance provider `RundownWidget` registers with the
    /// `EventManager`: the id and label of every entrance of one gateway
    /// type, in all tabs of all panes.
    pub fn gateway_entrances(&self, type_name: &str) -> Vec<(String, String)> {
        self.tabs()
            .flat_map(|tab| tab.rundown.gateway_entrances(type_name))
            .collect()
    }

    /// The gateway exit label provider: the labels of a gateway's exits in
    /// all tabs of all panes, each tab's sorted.
    pub fn gateway_exit_labels(&self, gateway_id: &str) -> Vec<String> {
        self.tabs()
            .flat_map(|tab| tab.rundown.gateway_exit_labels(gateway_id))
            .collect()
    }

    /// Collects what every rundown did since the last call, without
    /// following gateways into other tabs (those wait for
    /// [`Workspace::pump`]): after rows were changed or executed directly
    /// on a tab's rundown, this brings their effects out in
    /// [`Workspace::take_out`].
    pub fn collect_effects(&mut self) {
        for tab in self.tab_order() {
            self.drain_effects(tab);
        }
    }

    /// Collects what every rundown did since the last call and answers the
    /// gateways that lead to another tab. Call it after anything that may
    /// have executed a row: a key, a GPI pulse, an OSC control, a timer.
    /// `host` is the same one the rundowns are executed with.
    pub fn pump(&mut self, host: &dyn Host) {
        // The last gateway answered, for the warning when a chain is cut.
        let mut last = String::new();
        for _ in 0..MAX_ROUNDS {
            for tab in self.tab_order() {
                self.drain_effects(tab);
            }
            if self.cross_tab.is_empty() && self.deferred.is_empty() {
                return;
            }
            for (sender, effect) in std::mem::take(&mut self.cross_tab) {
                if let Effect::CrossTabGateway { gateway_id, .. }
                | Effect::CrossTabGatewayRelay { gateway_id, .. }
                | Effect::CrossTabFocusGateway { gateway_id, .. } = &effect
                {
                    last.clone_from(gateway_id);
                }
                match effect {
                    Effect::CrossTabGateway {
                        gateway_id,
                        exit_label,
                    } => self.handle_cross_tab_gateway(host, sender, &gateway_id, &exit_label),
                    Effect::CrossTabGatewayRelay {
                        gateway_id,
                        playout,
                        exit_label,
                    } => self.handle_cross_tab_gateway_relay(
                        host,
                        sender,
                        &gateway_id,
                        playout,
                        &exit_label,
                    ),
                    Effect::CrossTabFocusGateway {
                        gateway_id,
                        from_is_exit,
                        exit_label,
                    } => self.handle_cross_tab_focus_gateway(
                        sender,
                        &gateway_id,
                        from_is_exit,
                        &exit_label,
                    ),
                    _ => {}
                }
            }
            // The focus jumps run once everything the triggering event set
            // off has been answered.
            if self.cross_tab.is_empty() {
                for jump in std::mem::take(&mut self.deferred) {
                    self.run_focus_jump(jump);
                }
            }
        }
        // The original recursed until it crashed; say which gateway, so
        // whoever built the loop can find it.
        tracing::warn!(
            "Cross-tab gateways keep leading into each other; chain cut at gateway \"{last}\""
        );
        // The last round's answers left the next hand-over on a rundown;
        // taken now and dropped, or the next pump would carry the chain on
        // (and cut it again, every frame). Their other effects still go out.
        for tab in self.tab_order() {
            self.drain_effects(tab);
        }
        self.cross_tab.clear();
        self.deferred.clear();
    }

    /// The first tab other than `sender`, primary pane first, for which
    /// `has` holds.
    fn find_other_tab(
        &self,
        sender: TabId,
        has: impl Fn(&caspar_rundown::Rundown<C>) -> bool,
    ) -> Option<(PaneId, usize, TabId)> {
        for pane in [PaneId::Primary, PaneId::Secondary] {
            for (index, &tab) in self.pane_tabs(pane).iter().enumerate() {
                if tab == sender {
                    continue;
                }
                if self.tabs.get(&tab).is_some_and(|tab| has(&tab.rundown)) {
                    return Some((pane, index, tab));
                }
            }
        }
        None
    }

    /// `handleCrossTabGateway`: autoplay goes on after the exit in another
    /// tab, which is brought to the front.
    fn handle_cross_tab_gateway(
        &mut self,
        host: &dyn Host,
        sender: TabId,
        gateway_id: &str,
        exit_label: &str,
    ) {
        let Some((pane, index, tab)) =
            self.find_other_tab(sender, |rundown| rundown.has_gateway_exit(gateway_id))
        else {
            tracing::debug!("Cross-tab gateway: no matching exit found in any tab");
            return;
        };
        // Found. Switch to this tab, then start autoplay.
        self.set_focused_pane(pane);
        self.set_current_index(pane, index as i64);
        if let Some(entry) = self.tabs.get_mut(&tab) {
            entry
                .rundown
                .start_auto_play_from_gateway_exit(host, gateway_id, exit_label);
        }
    }

    /// `handleCrossTabGatewayRelay`: the command is executed on the row
    /// after the exit in another tab.
    fn handle_cross_tab_gateway_relay(
        &mut self,
        host: &dyn Host,
        sender: TabId,
        gateway_id: &str,
        playout: PlayoutType,
        exit_label: &str,
    ) {
        let Some((pane, index, tab)) =
            self.find_other_tab(sender, |rundown| rundown.has_gateway_exit(gateway_id))
        else {
            tracing::debug!("Cross-tab gateway relay: no matching exit found in any tab");
            return;
        };
        self.set_focused_pane(pane);
        self.set_current_index(pane, index as i64);
        if let Some(entry) = self.tabs.get_mut(&tab) {
            entry
                .rundown
                .relay_command_to_gateway_exit(host, gateway_id, playout, exit_label);
        }
    }

    /// `handleCrossTabFocusGateway`: the partner is looked up now, the jump
    /// is made after the current event. Without the wait the tab that
    /// becomes active would act on the same key press and jump straight
    /// back.
    fn handle_cross_tab_focus_gateway(
        &mut self,
        sender: TabId,
        gateway_id: &str,
        from_is_exit: bool,
        exit_label: &str,
    ) {
        let Some((pane, index, tab)) = self.find_other_tab(sender, |rundown| {
            rundown.has_focus_gateway_partner(gateway_id, from_is_exit, exit_label)
        }) else {
            return;
        };
        self.deferred.push(FocusJump {
            pane,
            index,
            tab,
            gateway_id: gateway_id.to_string(),
            from_is_exit,
            exit_label: exit_label.to_string(),
        });
    }

    fn run_focus_jump(&mut self, jump: FocusJump) {
        self.set_current_index(jump.pane, jump.index as i64);
        self.set_focused_pane(jump.pane);
        if let Some(entry) = self.tabs.get_mut(&jump.tab) {
            entry
                .rundown
                .execute_focus_jump(&jump.gateway_id, jump.from_is_exit, &jump.exit_label);
        }
    }
}
