//! One rundown and the items it plays, joined.
//!
//! `caspar-rundown` decides which rows an action reaches and says so as
//! `Effect::Execute`; the [`Engine`] knows what a row then sends and when.
//! The [`Player`] passes each to the other in the order the original's
//! direct calls and signals run: an item whose timer hands over to autoplay
//! makes the rundown start the next item before anything else happens.
//!
//! It has no clock and no sockets. [`crate::OnAir`] drives one against
//! tokio's clock and the real servers.

use caspar_rundown::{ActionSource, Effect, Host, Item, ItemId, Rundown, RundownCommand};

use crate::engine::{Engine, Output};
use crate::env::Env;
use crate::item::PlayItem;
use crate::osc::MovieOscMessage;

/// A command type the playout layer can play: the bridge from the commands
/// crate (`Core/Commands`) to the item types of `caspar-playout`.
pub trait PlayoutSource: RundownCommand {
    /// The row as its widget would act on it now: the command's fields,
    /// with the effective channel (`getChannel()`, a preview override
    /// applied). `None` for a type that does nothing when executed.
    fn play_item(item: &Item<Self>) -> Option<PlayItem>;

    /// Called on the row's own command right after an Invoke was executed
    /// on it. `play_item` copies, so anything the widget consumes from the
    /// command while it executes has to be consumed here: a template's
    /// pending invoke override (`takePendingInvokeOverride`), which must be
    /// used once. Does nothing by default.
    fn invoke_executed(&mut self) {}
}

/// What comes out of the rundown for the rest of the client.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// One AMCP command for the server of that name.
    Send { device: String, command: String },
    /// What the rundown reports and the player does not act on itself:
    /// status bar lines, activity, selection moves, cross-tab gateways.
    Rundown(Effect),
    /// What an item reports besides commands: used marks, countdowns,
    /// progress, and what control items ask for. Never `Send`, `AutoPlay`
    /// or `GroupPlay`, which the player has dealt with.
    Item(Output<ItemId>),
    /// Something in the on-air engine panicked and was caught; playout
    /// carries on. `item` is the row whose timer or report failed, when
    /// known. The panic itself is in the client log.
    Fault {
        item: Option<ItemId>,
        message: String,
    },
}

/// The commands among `events`, as `(device, text)`.
pub fn sent(events: &[Event]) -> Vec<(&str, &str)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Send { device, command } => Some((device.as_str(), command.as_str())),
            _ => None,
        })
        .collect()
}

fn playout_type(playout: caspar_rundown::PlayoutType) -> caspar_playout::PlayoutType {
    use caspar_playout::PlayoutType as P;
    use caspar_rundown::PlayoutType as R;
    match playout {
        R::Stop => P::Stop,
        R::Play => P::Play,
        R::PlayNow => P::PlayNow,
        R::PauseResume => P::PauseResume,
        R::Load => P::Load,
        R::Next => P::Next,
        R::Update => P::Update,
        R::Invoke => P::Invoke,
        R::Preview => P::Preview,
        R::Clear => P::Clear,
        R::ClearVideoLayer => P::ClearVideoLayer,
        R::ClearChannel => P::ClearChannel,
    }
}

pub struct Player<C> {
    rundown: Rundown<C>,
    engine: Engine<ItemId>,
}

impl<C: PlayoutSource> Player<C> {
    pub fn new(rundown: Rundown<C>) -> Self {
        Player {
            rundown,
            engine: Engine::new(),
        }
    }

    pub fn rundown(&self) -> &Rundown<C> {
        &self.rundown
    }

    /// The rundown, to edit it. Call [`Player::settle`] afterwards so that
    /// what the edit made the rundown report is acted on.
    pub fn rundown_mut(&mut self) -> &mut Rundown<C> {
        &mut self.rundown
    }

    pub fn engine(&self) -> &Engine<ItemId> {
        &self.engine
    }

    /// `RundownTreeWidget::executeCommand`: a playout action on `item`, or
    /// on the current row. See `Rundown::execute_command` for the arguments.
    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &mut self,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        playout: caspar_rundown::PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> Vec<Event> {
        self.rundown
            .execute_command(host, playout, source, item, preview_active);
        self.settle(host, env, now_ms)
    }

    /// Acts on whatever the rundown has reported since the last call.
    pub fn settle(&mut self, host: &dyn Host, env: &dyn Env, now_ms: u64) -> Vec<Event> {
        let mut events = Vec::new();
        self.drain(host, env, now_ms, &mut events);
        events
    }

    /// When the next timer of any item is due.
    pub fn next_deadline(&self) -> Option<u64> {
        self.engine.next_deadline()
    }

    /// Runs the timers due by `now_ms`.
    pub fn poll(&mut self, host: &dyn Host, env: &dyn Env, now_ms: u64) -> Vec<Event> {
        let rundown = &self.rundown;
        let outputs = self
            .engine
            .poll_with(env, now_ms, &mut |id| current(rundown, id));
        let mut events = Vec::new();
        self.handle(outputs, host, env, now_ms, &mut events);
        events
    }

    /// One OSC value for a movie row.
    pub fn movie_osc(
        &mut self,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        message: MovieOscMessage,
    ) -> Vec<Event> {
        let outputs = self.engine.movie_osc(item, message);
        let mut events = Vec::new();
        self.handle(outputs, host, env, now_ms, &mut events);
        events
    }

    /// `EventManager::stopAllAutoLoops`, from another rundown or a panel.
    pub fn stop_all_auto_loops(&mut self) -> Vec<Event> {
        self.engine
            .stop_all_auto_loops()
            .into_iter()
            .map(Event::Item)
            .collect()
    }

    /// `EventManager::channelCleared` fired by another rundown.
    pub fn channel_cleared(&mut self, device: &str, channel: i32, videolayer: i32) -> Vec<Event> {
        self.engine
            .channel_cleared(device, channel, videolayer)
            .into_iter()
            .map(Event::Item)
            .collect()
    }

    /// The Inspector's Auto-Loop box of a row changed.
    pub fn auto_loop_changed(
        &mut self,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        auto_loop: bool,
    ) -> Vec<Event> {
        if let Some((device, fresh)) = current(&self.rundown, item) {
            self.engine.set_item(item, &device, fresh);
        }
        let outputs = self.engine.set_auto_loop(item, auto_loop, env, now_ms);
        let mut events = Vec::new();
        self.handle(outputs, host, env, now_ms, &mut events);
        events
    }

    /// `executePlay` on a row's widget, called directly (see
    /// [`Engine::execute_play`]).
    pub fn execute_play(
        &mut self,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some((device, fresh)) = current(&self.rundown, item) {
            let outputs = self.engine.execute_play(item, &device, fresh, env, now_ms);
            self.handle(outputs, host, env, now_ms, &mut events);
        }
        events
    }

    /// `clearDelayedCommands` on a row.
    pub fn clear_delayed_commands(
        &mut self,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
    ) -> Vec<Event> {
        self.engine
            .clear_delayed_commands(item, env, now_ms)
            .into_iter()
            .map(Event::Item)
            .collect()
    }

    fn drain(&mut self, host: &dyn Host, env: &dyn Env, now_ms: u64, events: &mut Vec<Event>) {
        loop {
            let effects = self.rundown.take_effects();
            if effects.is_empty() {
                return;
            }
            for effect in effects {
                match effect {
                    Effect::Execute { item, playout } => {
                        let Some((device, fresh)) = current(&self.rundown, item) else {
                            continue;
                        };
                        let outputs = self.engine.execute(
                            item,
                            &device,
                            fresh,
                            playout_type(playout),
                            env,
                            now_ms,
                        );
                        if playout == caspar_rundown::PlayoutType::Invoke {
                            self.rundown.tree_mut().command_mut(item).invoke_executed();
                        }
                        self.handle(outputs, host, env, now_ms, events);
                    }
                    // The mixer preview: `executePlay()` straight on the
                    // row, past the playout switch.
                    Effect::ExecutePlay { item } => {
                        let Some((device, fresh)) = current(&self.rundown, item) else {
                            continue;
                        };
                        let outputs = self.engine.execute_play(item, &device, fresh, env, now_ms);
                        self.handle(outputs, host, env, now_ms, events);
                    }
                    Effect::RequestEndOfClip { item } => self.engine.request_end_of_clip(item),
                    Effect::ClearVideolayer {
                        device,
                        channel,
                        videolayer,
                    } => events.push(Event::Send {
                        device,
                        command: caspar_amcp::commands::clear_videolayer(channel, videolayer),
                    }),
                    Effect::ChannelCleared {
                        ref device,
                        channel,
                        videolayer,
                    } => {
                        let outputs = self.engine.channel_cleared(device, channel, videolayer);
                        events.extend(outputs.into_iter().map(Event::Item));
                        // Passed on: the other rundowns hear the event too.
                        events.push(Event::Rundown(effect));
                    }
                    Effect::StructureChanged => {
                        let rundown = &self.rundown;
                        self.engine.retain(|id| rundown.tree().contains(id));
                        events.push(Event::Rundown(effect));
                    }
                    other => events.push(Event::Rundown(other)),
                }
            }
        }
    }

    fn handle(
        &mut self,
        outputs: Vec<Output<ItemId>>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        events: &mut Vec<Event>,
    ) {
        for output in outputs {
            let item = output_item(&output);
            let before = events.len();
            let handled = caspar_log::crash::catch("the on-air engine", || {
                self.handle_one(output, host, env, now_ms, events)
            });
            if let Err(caught) = handled {
                // What this output had added is dropped with it; the
                // outputs after it are still handled.
                events.truncate(before);
                events.push(Event::Fault {
                    item,
                    message: caught.to_string(),
                });
            }
        }
    }

    fn handle_one(
        &mut self,
        output: Output<ItemId>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        events: &mut Vec<Event>,
    ) {
        {
            match output {
                Output::Send { device, command } => events.push(Event::Send { device, command }),
                Output::AutoPlay { item } => {
                    self.rundown.auto_play_item(host, item);
                    self.drain(host, env, now_ms, events);
                }
                Output::GroupPlay { item } => {
                    // RundownTreeWidget::executeRundownItem.
                    self.rundown.execute_command(
                        host,
                        caspar_rundown::PlayoutType::Play,
                        ActionSource::KeyPress,
                        Some(item),
                        true,
                    );
                    self.drain(host, env, now_ms, events);
                }
                Output::MarkUsed { item } => {
                    if let Some(node) = self.rundown.tree_mut().get_mut(item) {
                        node.used = true;
                    }
                    events.push(Event::Item(Output::MarkUsed { item }));
                }
                Output::TimerFailed { item, message } => events.push(Event::Fault {
                    item: Some(item),
                    message,
                }),
                other => events.push(Event::Item(other)),
            }
        }
    }
}

/// The row an output is about, if it names one.
fn output_item(output: &Output<ItemId>) -> Option<ItemId> {
    match output {
        Output::Send { .. } | Output::AutoLoopCountdown(_) => None,
        Output::AutoPlay { item }
        | Output::GroupPlay { item }
        | Output::MarkUsed { item }
        | Output::Progress { item, .. }
        | Output::MovieProgress { item, .. }
        | Output::Control { item, .. }
        | Output::TimerFailed { item, .. } => Some(*item),
    }
}

/// The row's server name and the item as its command says now.
fn current<C: PlayoutSource>(rundown: &Rundown<C>, id: ItemId) -> Option<(String, PlayItem)> {
    let node = rundown.tree().get(id)?;
    let item = &node.item;
    Some((item.device_name.clone(), C::play_item(item)?))
}
