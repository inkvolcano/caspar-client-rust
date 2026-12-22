//! Gateway items on air, across the tabs of a window.
//!
//! The three gateway widgets (`RundownAutoPlayGatewayWidget`,
//! `RundownCommandGatewayWidget`, `RundownFocusGatewayWidget`) send nothing
//! themselves: their `executeCommand` only flashes the row. What a gateway
//! does is decided by `RundownTreeWidget` before the widget is reached, and
//! `caspar-rundown` ports that:
//!
//! * an Autoplay Gateway entrance met by an AutoPlay chain sends the chain on
//!   after its selected exit; executed by hand (Play, Next, Stop, any key),
//!   it moves the selection to that exit, as a Focus Gateway does;
//! * a Command Gateway entrance hands the action that executed it (Play,
//!   Stop, Next, ...) to the row after its selected exit; its exit moves the
//!   selection back to the entrance;
//! * a Focus Gateway moves the selection between entrance and exit;
//! * every exit's "← Return" button moves the selection to the entrance
//!   ([`caspar_rundown::Rundown::focus_jump_to_entrance`]).
//!
//! Inside one rundown that is all [`Playout`] needs. When the partner is in
//! another tab, the rundown says so (`Effect::CrossTabGateway`,
//! `CrossTabGatewayRelay`, `CrossTabFocusGateway`), `RundownWidget` finds the
//! tab (`caspar_rundown_tabs::Workspace::pump`) and executes there, and what
//! that rundown then plays has to reach *its* items' timers and servers.
//! [`TabsPlayout`] is that loop: one [`Playout`] per tab, the workspace
//! answering what crosses tabs, until nothing more comes out.
//!
//! The window (caspar-ui) runs this same loop over players of its own, one
//! per tab, which also carry movie OSC, the panic guard and the run sheet's
//! feed (`HostedPanels::follow_gateways`); its `gateway_parity` tests check
//! the two against each other.
//!
//! In the original the cross-tab signals are direct connections, so the
//! other tab plays in the middle of the call that emitted them. Here it
//! plays once the emitting tab's call has finished. The rundown emits a
//! cross-tab gateway as the last thing it does for that action, so the
//! commands come out in the same order.

use std::collections::BTreeMap;

use caspar_rundown::{ActionSource, Effect, Host, ItemId, PlayoutType};
use caspar_rundown_tabs::{Out, TabId, Workspace};

use crate::env::Env;
use crate::osc::MovieOscMessage;
use crate::player::{Event, Playout, PlayoutSource};
use crate::takes::SharedTakes;

/// How many rounds of tab-to-tab hand-overs one call follows (here and in
/// the window's own loop). Each round is
/// a whole `Workspace::pump`, which has its own bound; this one stops a
/// chain that keeps coming back through the on-air layer (two autoplay
/// gateways whose exits lead into each other's tab).
pub const MAX_ROUNDS: usize = 32;

/// What a window's rundowns report, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowEvent {
    /// What one tab's items and rundown report (see [`Event`]). Cross-tab
    /// gateways are never among them: they have been answered.
    Tab {
        /// The tab whose rundown or items reported it.
        tab: TabId,
        /// What was reported.
        event: Event,
    },
    /// What the workspace asks of the host (see [`Out`]). Never
    /// `Out::Rundown`: those went through the tab's [`Playout`] and come out
    /// as [`WindowEvent::Tab`].
    Workspace(Out),
}

impl WindowEvent {
    /// The command, if this is one: `(device, text)`.
    pub fn sent(&self) -> Option<(&str, &str)> {
        match self {
            WindowEvent::Tab {
                event: Event::Send { device, command },
                ..
            } => Some((device, command)),
            _ => None,
        }
    }
}

/// Every command among `events`, as `(device, text)`.
pub fn sent(events: &[WindowEvent]) -> Vec<(&str, &str)> {
    events.iter().filter_map(WindowEvent::sent).collect()
}

/// The effects the workspace answers rather than the on-air layer.
fn for_workspace(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::CrossTabGateway { .. }
            | Effect::CrossTabGatewayRelay { .. }
            | Effect::CrossTabFocusGateway { .. }
            | Effect::AllowRemoteTriggering { .. }
            | Effect::RepositoryRundown { .. }
    )
}

/// The items of every tab on air: one [`Playout`] per [`TabId`], kept
/// beside the [`Workspace`] that owns the rundowns.
///
/// Every call ends the same way: whatever the tab reported that the
/// workspace answers goes to it, the workspace is pumped, and what that
/// made any tab's rundown do is played by that tab's `Playout`, round after
/// round. So call one of these instead of `Workspace::pump` after anything
/// that may execute a row, or pass what `pump`/`take_out` gave you to
/// [`TabsPlayout::settle`].
#[derive(Debug, Default)]
pub struct TabsPlayout {
    playouts: BTreeMap<TabId, Playout>,
    takes: SharedTakes,
}

impl TabsPlayout {
    /// Nothing on air yet; a tab gets its [`Playout`] when first played.
    pub fn new() -> Self {
        Self::default()
    }

    fn tab(&mut self, tab: TabId) -> &mut Playout {
        self.playouts.entry(tab).or_insert_with(|| {
            let mut playout = Playout::new();
            playout.share_takes(&self.takes);
            playout
        })
    }

    /// The tab's items on air, if anything of it was ever played.
    pub fn playout(&self, tab: TabId) -> Option<&Playout> {
        self.playouts.get(&tab)
    }

    /// When the next timer of any tab is due.
    pub fn next_deadline(&self) -> Option<u64> {
        self.playouts
            .values()
            .filter_map(Playout::next_deadline)
            .min()
    }

    /// `RundownTreeWidget::executeCommand` on a tab: a key, a menu entry, a
    /// GPI pulse, a remote trigger. Gateways among what it reaches are
    /// followed into other tabs.
    #[allow(clippy::too_many_arguments)]
    pub fn execute<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        tab: TabId,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        playout: PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> Vec<WindowEvent> {
        let mut first = Vec::new();
        if let Some(entry) = workspace.tab_mut(tab) {
            let events = self.tab(tab).execute(
                &mut entry.rundown,
                host,
                env,
                now_ms,
                playout,
                source,
                item,
                preview_active,
            );
            first.extend(events.into_iter().map(|event| (tab, event)));
        }
        self.run(workspace, host, env, now_ms, first, Vec::new())
    }

    /// The "← Return" button of a gateway exit in `tab`
    /// (`handleFocusJumpToEntrance`).
    pub fn focus_jump_to_entrance<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        tab: TabId,
        gateway_id: &str,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<WindowEvent> {
        if let Some(entry) = workspace.tab_mut(tab) {
            entry.rundown.focus_jump_to_entrance(gateway_id);
        }
        self.run(workspace, host, env, now_ms, Vec::new(), Vec::new())
    }

    /// Runs every tab's timers due by `now_ms`, in tab order. An AutoPlay
    /// chain that reaches a gateway into another tab goes on there.
    pub fn poll<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<WindowEvent> {
        let mut first = Vec::new();
        for tab in workspace.tab_order() {
            let Some(playout) = self.playouts.get_mut(&tab) else {
                continue;
            };
            if playout.next_deadline().is_none_or(|due| due > now_ms) {
                continue;
            }
            if let Some(entry) = workspace.tab_mut(tab) {
                let events = playout.poll(&mut entry.rundown, host, env, now_ms);
                first.extend(events.into_iter().map(|event| (tab, event)));
            }
        }
        self.run(workspace, host, env, now_ms, first, Vec::new())
    }

    /// One OSC value for a movie row of `tab` (how a movie with AutoPlay
    /// starts the next item, which may be a gateway into another tab).
    #[allow(clippy::too_many_arguments)]
    pub fn movie_osc<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        tab: TabId,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        message: MovieOscMessage,
    ) -> Vec<WindowEvent> {
        let mut first = Vec::new();
        if let (Some(entry), Some(playout)) = (workspace.tab_mut(tab), self.playouts.get_mut(&tab))
        {
            let events = playout.movie_osc(&mut entry.rundown, host, env, now_ms, item, message);
            first.extend(events.into_iter().map(|event| (tab, event)));
        }
        self.run(workspace, host, env, now_ms, first, Vec::new())
    }

    /// Acts on what the host took from the workspace itself
    /// (`Workspace::take_out` after an edit or its own `pump`): the
    /// `Out::Rundown` effects are played by their tab, the rest comes back.
    /// Also drains anything the rundowns reported since.
    pub fn settle<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        outs: Vec<Out>,
    ) -> Vec<WindowEvent> {
        self.run(workspace, host, env, now_ms, Vec::new(), outs)
    }

    /// The loop. `pending` is what tabs reported, `outs` what the
    /// workspace asked; both are acted on until neither has anything more.
    fn run<C: PlayoutSource>(
        &mut self,
        workspace: &mut Workspace<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        mut pending: Vec<(TabId, Event)>,
        mut outs: Vec<Out>,
    ) -> Vec<WindowEvent> {
        let mut events = Vec::new();
        // The last gateway handed to the workspace, for the warning when a
        // chain is cut.
        let mut gateway = String::new();
        for round in 0.. {
            // What the tabs reported: the workspace's part to it, the rest
            // out.
            for (tab, event) in pending.drain(..) {
                match event {
                    Event::Rundown(effect) if for_workspace(&effect) => {
                        if let Effect::CrossTabGateway { gateway_id, .. }
                        | Effect::CrossTabGatewayRelay { gateway_id, .. }
                        | Effect::CrossTabFocusGateway { gateway_id, .. } = &effect
                        {
                            gateway.clone_from(gateway_id);
                        }
                        workspace.rundown_effects(tab, vec![effect]);
                    }
                    event => events.push(WindowEvent::Tab { tab, event }),
                }
            }

            // The workspace answers cross-tab gateways; what that made a
            // rundown do comes out as Out::Rundown for its tab.
            workspace.pump(host);
            outs.extend(workspace.take_out());

            let mut by_tab: Vec<(TabId, Vec<Effect>)> = Vec::new();
            for out in outs.drain(..) {
                match out {
                    Out::Rundown { tab, effect } => match by_tab.last_mut() {
                        Some((last, effects)) if *last == tab => effects.push(effect),
                        _ => by_tab.push((tab, vec![effect])),
                    },
                    Out::Closed { tab } => {
                        self.playouts.remove(&tab);
                        events.push(WindowEvent::Workspace(Out::Closed { tab }));
                    }
                    out => events.push(WindowEvent::Workspace(out)),
                }
            }
            if by_tab.is_empty() {
                break;
            }
            if round == MAX_ROUNDS {
                tracing::warn!(
                    "Gateways keep leading from tab to tab; chain cut at gateway \"{gateway}\""
                );
                break;
            }

            for (tab, effects) in by_tab {
                let Some(entry) = workspace.tab_mut(tab) else {
                    continue;
                };
                let reported = self
                    .tab(tab)
                    .settle(&mut entry.rundown, host, env, now_ms, effects);
                pending.extend(reported.into_iter().map(|event| (tab, event)));
            }
        }
        events
    }
}
