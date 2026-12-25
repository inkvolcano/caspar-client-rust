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
use crate::osc::{MovieOscMessage, RecorderOscMessage};
use crate::takes::SharedTakes;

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

    /// A movie row's clip and Loop as its command says now, without building
    /// the whole item (asked for every movie OSC message). `None` for a row
    /// that is not a movie.
    fn movie_name_and_loop(item: &Item<Self>) -> Option<(std::borrow::Cow<'_, str>, bool)> {
        match Self::play_item(item)? {
            PlayItem::Movie(movie) => {
                Some((movie.command.video_name.into(), movie.command.looping))
            }
            _ => None,
        }
    }
}

/// What comes out of the rundown for the rest of the client.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// One AMCP command for the server of that name.
    Send {
        /// The server's name.
        device: String,
        /// The AMCP command line, without its line end.
        command: String,
    },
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
        /// The row whose timer or report failed, when known.
        item: Option<ItemId>,
        /// The panic's message.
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

/// A [`Playout`] with the rundown it plays inside: one rundown on air on
/// its own, as the tests and single-rundown hosts use it.
pub struct Player<C> {
    rundown: Rundown<C>,
    playout: Playout,
}

impl<C: PlayoutSource> Player<C> {
    /// A player for `rundown` with nothing on air yet.
    pub fn new(rundown: Rundown<C>) -> Self {
        Player {
            rundown,
            playout: Playout::new(),
        }
    }

    /// See [`Engine::share_takes`].
    pub fn share_takes(&mut self, takes: &SharedTakes) {
        self.playout.share_takes(takes);
    }

    /// The rundown being played.
    pub fn rundown(&self) -> &Rundown<C> {
        &self.rundown
    }

    /// The rundown, to edit it. Call [`Player::settle`] afterwards so that
    /// what the edit made the rundown report is acted on.
    pub fn rundown_mut(&mut self) -> &mut Rundown<C> {
        &mut self.rundown
    }

    /// The items on air and their timers.
    pub fn engine(&self) -> &Engine<ItemId> {
        self.playout.engine()
    }

    /// See [`Engine::without_earlier_run_guard`]: for the timeline oracle.
    #[doc(hidden)]
    pub fn without_earlier_run_guard(&mut self) {
        self.playout.engine.without_earlier_run_guard();
    }

    /// See [`Playout::execute`].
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
        self.playout.execute(
            &mut self.rundown,
            host,
            env,
            now_ms,
            playout,
            source,
            item,
            preview_active,
        )
    }

    /// Acts on whatever the rundown has reported since the last call.
    pub fn settle(&mut self, host: &dyn Host, env: &dyn Env, now_ms: u64) -> Vec<Event> {
        self.playout
            .settle(&mut self.rundown, host, env, now_ms, Vec::new())
    }

    /// When the next timer of any item is due.
    pub fn next_deadline(&self) -> Option<u64> {
        self.playout.next_deadline()
    }

    /// Runs the timers due by `now_ms`.
    pub fn poll(&mut self, host: &dyn Host, env: &dyn Env, now_ms: u64) -> Vec<Event> {
        self.playout.poll(&mut self.rundown, host, env, now_ms)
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
        self.playout
            .movie_osc(&mut self.rundown, host, env, now_ms, item, message)
    }

    /// `shouldPreviewRedirect()` from now on; see
    /// [`Playout::set_preview_redirect`].
    pub fn set_preview_redirect(&mut self, on: bool) {
        self.playout.set_preview_redirect(on);
    }

    /// One OSC value for a File Recorder row.
    pub fn recorder_osc(&mut self, item: ItemId, message: RecorderOscMessage) -> Vec<Event> {
        self.playout.recorder_osc(&mut self.rundown, item, message)
    }

    /// `EventManager::stopAllAutoLoops`, from another rundown or a panel.
    pub fn stop_all_auto_loops(&mut self) -> Vec<Event> {
        self.playout.stop_all_auto_loops()
    }

    /// `EventManager::channelCleared` fired by another rundown.
    pub fn channel_cleared(&mut self, device: &str, channel: i32, videolayer: i32) -> Vec<Event> {
        self.playout.channel_cleared(device, channel, videolayer)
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
        self.playout
            .auto_loop_changed(&mut self.rundown, host, env, now_ms, item, auto_loop)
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
        self.playout
            .execute_play(&mut self.rundown, host, env, now_ms, item)
    }

    /// `clearDelayedCommands` on a row.
    pub fn clear_delayed_commands(
        &mut self,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
    ) -> Vec<Event> {
        self.playout.clear_delayed_commands(env, now_ms, item)
    }
}

/// The items of one rundown on air, without the rundown: the [`Engine`] and
/// the order its outputs and the rundown's effects are passed to each other.
/// Every call takes the rundown it plays, so whoever owns the rundown (a
/// window's tabs) keeps it; [`Player`] is this with the rundown inside.
#[derive(Debug, Clone, Default)]
pub struct Playout {
    engine: Engine<ItemId>,
    /// Every `Execute` / `ExecutePlay` acted on since the last
    /// [`Playout::take_executed`] (`LiveRunSheet::noteExecuted`'s feed).
    executed: Vec<(ItemId, caspar_rundown::PlayoutType)>,
    /// `shouldPreviewRedirect()` as the window sees it now: a group's
    /// Auto-Loop replay goes through `executeCommand(Play, KeyPress, item,
    /// true)`, which redirects to the preview channel only while the PVW
    /// toggle is on or the preview modifier is held.
    preview_redirect: bool,
    /// Rows whose running loop was ended by clearing their Auto-Loop box.
    /// An Undo that brings the box back restarts the loop, as the C++ row
    /// rebuilt with Auto-Loop on does (see [`Effect::Rebuilt`]).
    unticked_while_running: std::collections::HashSet<ItemId>,
    /// Rows removed while their loop counted down (Delete, Cut, a drag):
    /// an Undo that brings the row back restarts it, as the C++ row rebuilt
    /// with Auto-Loop on does.
    removed_while_running: std::collections::HashSet<ItemId>,
    /// What one batch of effects carries from one restore to the next when
    /// several restores reach on-air together: rows (by the id the earlier
    /// restore gave them, already gone again) whose loop was running, and
    /// rows unticked while running. Emptied once the batch is handled.
    carried_running: std::collections::HashSet<ItemId>,
    carried_unticked: std::collections::HashSet<ItemId>,
    /// The rows [`Playout::movie_osc_all`] copied while the caller's row
    /// number stayed the one kept here.
    copied: Option<(u64, std::collections::HashSet<ItemId>)>,
}

impl Playout {
    /// A playout with nothing on air.
    pub fn new() -> Self {
        Self::default()
    }

    /// The items on air and their timers.
    pub fn engine(&self) -> &Engine<ItemId> {
        &self.engine
    }

    /// See [`Engine::share_takes`].
    pub fn share_takes(&mut self, takes: &SharedTakes) {
        self.engine.share_takes(takes);
    }

    /// `shouldPreviewRedirect()` from now on: the PVW toggle is on or the
    /// preview modifier is held. A group's Auto-Loop replays on the preview
    /// channel only then. Off until set.
    pub fn set_preview_redirect(&mut self, on: bool) {
        self.preview_redirect = on;
    }

    /// The playout actions items ran since the last call, in order:
    /// `Execute` with its type, `ExecutePlay` as `Play`. What the original's
    /// `executeCommand` told `LiveRunSheet::noteExecuted`.
    pub fn take_executed(&mut self) -> Vec<(ItemId, caspar_rundown::PlayoutType)> {
        std::mem::take(&mut self.executed)
    }

    /// `RundownTreeWidget::executeCommand`: a playout action on `item`, or
    /// on the current row. See `Rundown::execute_command` for the arguments.
    #[allow(clippy::too_many_arguments)]
    pub fn execute<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        playout: caspar_rundown::PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> Vec<Event> {
        rundown.execute_command(host, playout, source, item, preview_active);
        self.settle(rundown, host, env, now_ms, Vec::new())
    }

    /// Acts on `effects` (the rundown's, taken by someone else first) and
    /// then on whatever the rundown has reported since. What the playout
    /// layer does not act on comes back as `Event::Rundown`, in order.
    pub fn settle<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        effects: Vec<Effect>,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        self.loops_changed(rundown, host, env, now_ms, &mut events);
        self.effects(rundown, host, env, now_ms, effects, &mut events);
        self.drain(rundown, host, env, now_ms, &mut events);
        events
    }

    /// `loopChanged` of the playing movie rows whose Loop was switched since
    /// the server was last told: the widget hears its command's signal
    /// whatever changed it. The Loop told is kept apart from the engine's
    /// copy of the row (which refreshes replace), so a switch is noticed
    /// however the copy was refreshed since; it is looked for before each
    /// pass of timers, each settle and each OSC message of the row.
    fn loops_changed<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        events: &mut Vec<Event>,
    ) {
        for (item, seen) in self.engine.playing_movie_loops() {
            self.loop_changed_to(rundown, host, env, now_ms, item, seen, events);
        }
    }

    /// [`Self::loops_changed`] for one row.
    fn loop_check<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        events: &mut Vec<Event>,
    ) {
        if let Some(seen) = self.engine.movie_loop_seen(item) {
            self.loop_changed_to(rundown, host, env, now_ms, item, seen, events);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn loop_changed_to<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        seen: bool,
        events: &mut Vec<Event>,
    ) {
        let Some(node) = rundown.tree().get(item) else {
            return;
        };
        if !matches!(C::movie_name_and_loop(&node.item), Some((_, looping)) if looping != seen) {
            return;
        }
        let Some((device, fresh)) = current(rundown, item) else {
            return;
        };
        let outputs = self.engine.loop_changed(item, &device, fresh, env, now_ms);
        self.handle(rundown, outputs, host, env, now_ms, events);
    }

    /// When the next timer of any item is due.
    pub fn next_deadline(&self) -> Option<u64> {
        self.engine.next_deadline()
    }

    /// Whether a Shell Command row's program is still running
    /// (`process->state() != NotRunning`), which its Stop asks: whoever runs
    /// the programs says so (see [`Engine::set_shell_running`]).
    pub fn set_shell_running(&mut self, item: ItemId, running: bool) {
        self.engine.set_shell_running(item, running);
    }

    /// Runs the timers due by `now_ms`.
    pub fn poll<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Event> {
        // Each timer's outputs are acted on before the next timer of the
        // pass runs, as Qt runs each slot to its end: a group's Auto-Loop
        // tick plays its children, which restarts their own ticks, so a
        // child tick due at the same millisecond no longer fires.
        let mut events = Vec::new();
        self.loops_changed(rundown, host, env, now_ms, &mut events);
        let pass = self.engine.pass();
        loop {
            let outputs = {
                let rundown = &*rundown;
                self.engine
                    .fire_one(env, now_ms, pass, &mut |id| current(rundown, id))
            };
            let Some(outputs) = outputs else { break };
            self.handle(rundown, outputs, host, env, now_ms, &mut events);
        }
        events
    }

    /// One OSC value for a movie row.
    pub fn movie_osc<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        message: MovieOscMessage,
    ) -> Vec<Event> {
        // The original's movie row listens from the moment the rundown is
        // open, played or not, and keeps the last time, clip and rate it
        // heard on its layer whichever file they were for. Which message of
        // a set completes it depends on that history (a row that heard
        // another clip's time sees each update one report late), so the
        // row's OSC state starts with its first message, not its first play
        // (`tests/timeline_oracle.rs`).
        let mut events = Vec::new();
        self.loop_check(rundown, host, env, now_ms, item, &mut events);
        if !self.engine.contains(item) {
            if let Some((device, fresh)) = current(rundown, item) {
                self.engine.set_item(item, &device, fresh);
            }
        } else if let Some((name, looping)) = rundown
            .tree()
            .get(item)
            .and_then(|node| C::movie_name_and_loop(&node.item))
        {
            // The row compares the layer's file with its clip as it is now
            // (`model.getName()` in `nameSubscriptionReceived`): a playing
            // row given another clip in the Inspector no longer hands over
            // at the end of the clip still on air. Its Loop is brought up to
            // date too (after the check above sent a switch made while it
            // played), so OSC that turns it playing notes the Loop it has.
            self.engine.set_movie_name_and_loop(item, &name, looping);
        }
        let outputs = self.engine.movie_osc(item, message, env, now_ms);
        self.handle(rundown, outputs, host, env, now_ms, &mut events);
        events
    }

    /// [`Playout::movie_osc`] for every message the rows heard since the
    /// last pass, in order. Nothing can edit a row in the middle of one
    /// pass, so each row's copy is brought up to date once, before its
    /// first message: copying the row for every message cost a large show
    /// with OSC at full rate several milliseconds a frame.
    ///
    /// `rows` is a number the caller changes whenever a row of `rundown`
    /// may have been edited (`None`: unknown). While it stays the same, a
    /// row copied in an earlier pass is not copied again.
    pub fn movie_osc_all<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        rows: Option<u64>,
        messages: impl IntoIterator<Item = (ItemId, MovieOscMessage)>,
    ) -> Vec<Event> {
        let mut fresh = match (rows, self.copied.take()) {
            (Some(now), Some((then, copied))) if now == then => copied,
            _ => std::collections::HashSet::new(),
        };
        let mut events = Vec::new();
        for (item, message) in messages {
            if fresh.insert(item) {
                if let Some((device, row)) = current(rundown, item) {
                    self.engine.set_item(item, &device, row);
                }
            }
            let outputs = self.engine.movie_osc(item, message, env, now_ms);
            self.handle(rundown, outputs, host, env, now_ms, &mut events);
        }
        self.copied = rows.map(|rows| (rows, fresh));
        events
    }

    /// One OSC value for a File Recorder row. Like a movie row, the
    /// original's recorder listens from the moment the rundown is open,
    /// recorded or not.
    pub fn recorder_osc<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        item: ItemId,
        message: RecorderOscMessage,
    ) -> Vec<Event> {
        if !self.engine.contains(item) {
            if let Some((device, fresh)) = current(rundown, item) {
                self.engine.set_item(item, &device, fresh);
            }
        }
        self.engine
            .recorder_osc(item, message)
            .into_iter()
            .map(Event::Item)
            .collect()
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
    pub fn auto_loop_changed<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
        auto_loop: bool,
    ) -> Vec<Event> {
        self.note_auto_loop_switch(item, auto_loop);
        let mut events = Vec::new();
        self.loop_check(rundown, host, env, now_ms, item, &mut events);
        if let Some((device, fresh)) = current(rundown, item) {
            self.engine.set_item(item, &device, fresh);
        }
        let outputs = self.engine.set_auto_loop(item, auto_loop, env, now_ms);
        self.handle(rundown, outputs, host, env, now_ms, &mut events);
        events
    }

    /// `executePlay` on a row's widget, called directly (see
    /// [`Engine::execute_play`]).
    pub fn execute_play<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        item: ItemId,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some((device, fresh)) = current(rundown, item) {
            let outputs = self.engine.execute_play(item, &device, fresh, env, now_ms);
            self.handle(rundown, outputs, host, env, now_ms, &mut events);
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

    /// Notes a row whose box is cleared while its loop counts down (and
    /// forgets it when the box is ticked again).
    fn note_auto_loop_switch(&mut self, item: ItemId, auto_loop: bool) {
        if auto_loop {
            self.unticked_while_running.remove(&item);
        } else if self.engine.auto_loop_active(item) {
            self.unticked_while_running.insert(item);
        }
    }

    fn drain<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        events: &mut Vec<Event>,
    ) {
        loop {
            let effects = rundown.take_effects();
            if effects.is_empty() {
                self.carried_running.clear();
                self.carried_unticked.clear();
                return;
            }
            self.effects(rundown, host, env, now_ms, effects, events);
        }
    }

    fn effects<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        effects: Vec<Effect>,
        events: &mut Vec<Event>,
    ) {
        for effect in effects {
            match effect {
                Effect::Execute { item, playout } => {
                    // Noted even when the row sends nothing, as
                    // `executeCommand` noted it for every row.
                    self.executed.push((item, playout));
                    let Some((device, fresh)) = current(rundown, item) else {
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
                        rundown.tree_mut().command_mut(item).invoke_executed();
                    }
                    self.handle(rundown, outputs, host, env, now_ms, events);
                }
                // The mixer preview: `executePlay()` straight on the
                // row, past the playout switch.
                Effect::ExecutePlay { item } => {
                    self.executed
                        .push((item, caspar_rundown::PlayoutType::Play));
                    let Some((device, fresh)) = current(rundown, item) else {
                        continue;
                    };
                    let outputs = self.engine.execute_play(item, &device, fresh, env, now_ms);
                    self.handle(rundown, outputs, host, env, now_ms, events);
                }
                Effect::RequestEndOfClip { item } => self.engine.request_end_of_clip(item),
                Effect::ClearVideolayer {
                    device,
                    channel,
                    videolayer,
                } => {
                    let command = caspar_amcp::commands::clear_videolayer(channel, videolayer);
                    let sent = self.engine.pass_command(&device, &command);
                    events.extend(
                        sent.into_iter()
                            .map(|(device, command)| Event::Send { device, command }),
                    );
                }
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
                // The row's widget hears its command's `autoLoopChanged`
                // (the context menu's Enable Auto-Loop).
                Effect::AutoLoopChanged { item, auto_loop } => {
                    self.note_auto_loop_switch(item, auto_loop);
                    if let Some((device, fresh)) = current(rundown, item) {
                        self.engine.set_item(item, &device, fresh);
                    }
                    let outputs = self.engine.set_auto_loop(item, auto_loop, env, now_ms);
                    self.handle(rundown, outputs, host, env, now_ms, events);
                }
                // `autoLoopDelayChanged` (Every N seconds, Custom Delay...).
                Effect::AutoLoopDelayChanged { item, seconds } => {
                    if let Some((device, fresh)) = current(rundown, item) {
                        self.engine.set_item(item, &device, fresh);
                    }
                    self.engine.set_auto_loop_delay(item, seconds);
                }
                // `setRundownDisabled` on the row's widget, and a group's
                // cascade over its rows: each takes `own || group`, and
                // a disabled one stops its loop.
                Effect::DisabledChanged { item, disabled } => {
                    let mut outputs = self.engine.disabled_changed(item, disabled, env, now_ms);
                    if rundown.tree().contains(item) && rundown.tree().is_group(item) {
                        for row in rundown.tree().subtree(item) {
                            if row == item {
                                continue;
                            }
                            let own = rundown.tree().command(row).disabled();
                            if disabled || own {
                                outputs.extend(self.engine.stop_item_auto_loop(row));
                            }
                        }
                    }
                    self.handle(rundown, outputs, host, env, now_ms, events);
                    events.push(Event::Rundown(effect));
                }
                // Undo/Redo rebuilt the rows. The C++ rows read their
                // commands, and `setAutoLoop(true)` restarts each looping
                // row's countdown. Here a loop that was counting down (or was
                // ended by the box this step put back) starts again on the
                // row at its place; a row that was never playing waits for
                // Play, as an opened rundown does (DIFFERENCES.md
                // `onair/auto-loop-starts-when-item-played`).
                Effect::Rebuilt { ref rows } => {
                    for &(old, new) in rows {
                        let running = self.engine.auto_loop_active(old)
                            || self.carried_running.contains(&old)
                            || self.removed_while_running.contains(&old);
                        let unticked = self.unticked_while_running.contains(&old)
                            || self.carried_unticked.contains(&old);
                        let Some(node) = rundown.tree().get(new) else {
                            // Rebuilt again by a later restore in this batch:
                            // carried to that one.
                            if running {
                                self.carried_running.insert(new);
                            }
                            if unticked {
                                self.carried_unticked.insert(new);
                            }
                            continue;
                        };
                        let on = node.item.command.auto_loop().is_some_and(|(on, _)| on);
                        if !on {
                            if running || unticked {
                                // Redo of an untick: Undo brings it back.
                                self.unticked_while_running.insert(new);
                            }
                            continue;
                        }
                        let disabled = rundown.tree().command(new).disabled();
                        if !(running || unticked) || disabled {
                            continue;
                        }
                        if let Some((device, fresh)) = current(rundown, new) {
                            self.engine.set_item(new, &device, fresh);
                            let outputs = self.engine.set_auto_loop(new, true, env, now_ms);
                            self.handle(rundown, outputs, host, env, now_ms, events);
                        }
                    }
                    events.push(Event::Rundown(effect));
                }
                Effect::StructureChanged => {
                    for id in self.engine.keys().collect::<Vec<_>>() {
                        if !rundown.tree().contains(id) && self.engine.auto_loop_active(id) {
                            self.removed_while_running.insert(id);
                        }
                    }
                    self.engine.retain(|id| rundown.tree().contains(id));
                    self.unticked_while_running
                        .retain(|&id| rundown.tree().contains(id));
                    events.push(Event::Rundown(effect));
                }
                other => events.push(Event::Rundown(other)),
            }
        }
    }

    fn handle<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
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
                self.handle_one(rundown, output, host, env, now_ms, events)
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

    fn handle_one<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        output: Output<ItemId>,
        host: &dyn Host,
        env: &dyn Env,
        now_ms: u64,
        events: &mut Vec<Event>,
    ) {
        {
            match output {
                Output::Send { device, command } => events.push(Event::Send { device, command }),
                Output::AutoPlay { item, then } => {
                    rundown.auto_play_item(host, item);
                    self.drain(rundown, host, env, now_ms, events);
                    self.engine.after_auto_play(item, then);
                }
                Output::GroupPlay { item } => {
                    // RundownTreeWidget::executeRundownItem.
                    rundown.execute_command(
                        host,
                        caspar_rundown::PlayoutType::Play,
                        ActionSource::KeyPress,
                        Some(item),
                        // allowPreview && shouldPreviewRedirect().
                        self.preview_redirect,
                    );
                    self.drain(rundown, host, env, now_ms, events);
                }
                Output::MarkUsed { item } => {
                    if let Some(node) = rundown.tree_mut().get_mut(item) {
                        node.used = true;
                    }
                    events.push(Event::Item(Output::MarkUsed { item }));
                }
                // A Clear Output item's `fireChannelClearedEvent`: the same
                // event a clear key on any row fires, for the other
                // rundowns and the Activity panel.
                Output::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                } => events.push(Event::Rundown(Effect::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                })),
                Output::DurationChanged { duration } => {
                    events.push(Event::Rundown(Effect::DurationChanged { duration }))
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
        Output::Send { .. }
        | Output::AutoLoopCountdown(_)
        | Output::ChannelCleared { .. }
        | Output::DurationChanged { .. } => None,
        Output::AutoPlay { item, .. }
        | Output::GroupPlay { item }
        | Output::MarkUsed { item }
        | Output::Progress { item, .. }
        | Output::MovieProgress { item, .. }
        | Output::AudioProgress { item, .. }
        | Output::RecorderProgress { item, .. }
        | Output::Recording { item, .. }
        | Output::Frozen { item, .. }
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
