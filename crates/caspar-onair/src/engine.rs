//! Items, their timers and their auto-loops, with no socket and no clock of
//! its own.
//!
//! The [`Engine`] holds one [`PlayItem`] per rundown row that has been
//! executed, and does what the item widgets, their `ItemScheduler`s and
//! their `AutoLoopController`s do between them: it runs an action on an
//! item, carries out the timers the item asks for, and when a timer comes
//! due runs the slot the widget connects it to. Everything that leaves the
//! rundown comes back as [`Output`]s in the order the original does it.
//!
//! Time is a count of milliseconds the caller passes in. The caller sleeps
//! until [`Engine::next_deadline`] and calls [`Engine::poll`].

use std::collections::{BTreeMap, BTreeSet};

use caspar_playout::control::scheduler::{self, ScheduleUnits};
use caspar_playout::control::ControlEffect;
use caspar_playout::media::Context;
use caspar_playout::{Effect, PlayoutType};
use caspar_rundown::autoloop::{AutoLoop, AutoLoopCountdown, AutoLoopTick};

use crate::env::Env;
use crate::item::{Outside, PlayItem};
use crate::osc::{MovieOsc, MovieOscUpdate, RecorderOsc, RecorderOscMessage, RecorderOscUpdate};
use crate::takes::SharedTakes;
use crate::timers::{Pass, SchedulerId, TimerKind, TimerQueue};

/// What the item that fired autoplay writes to its own flags once the
/// rundown's handler has returned.
///
/// In the original the item widget emits `fireAutoPlayRundownItemEvent` and
/// the rundown acts on it inside that call - it may execute the very same
/// item again (a looping group of one) - and only then does the widget go on
/// to write its flags, over whatever the handler set. A movie that fired at
/// its first frames marks the event sent and stops waiting to send it, so a
/// clip a looping group restarted from that handler never hands over again;
/// a still whose duration ran out is no longer loaded or playing and will
/// stop, not hand over, when the duration it was just restarted with runs
/// out. The port keeps that order: the engine sends `AutoPlay` with what to
/// write, and the player writes it after the rundown has acted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterAutoPlay {
    /// `RundownMovieWidget::updateOscWidget`, the event at the first frames:
    /// `sendAutoPlay = false`, `hasSentAutoPlay = true`, `playing = true`.
    MovieStarted,
    /// The same, the event near the end: `fireAtEndOfClip = false`,
    /// `playing = true`.
    MovieEnding,
    /// `RundownStillWidget::executeStop`: `sendAutoPlay = false`, not paused,
    /// loaded or playing.
    StillStopped,
    /// `RundownTemplateWidget::executeStop`: `sendAutoPlay = false`,
    /// `loaded = false`.
    TemplateStopped,
    /// Nothing written afterwards.
    Nothing,
}

/// Something for the world outside the rundown.
#[derive(Debug, Clone, PartialEq)]
pub enum Output<K> {
    /// One AMCP command for one server. `device` is the server's name; it
    /// was connected when the item decided to send.
    Send {
        /// The server's name, as `model.getDeviceName()` gives it.
        device: String,
        /// The AMCP command line, without its line end.
        command: String,
    },
    /// `fireAutoPlayRundownItemEvent(item)`: the rundown moves on. Once the
    /// rundown has acted on it, pass `then` to [`Engine::after_auto_play`].
    AutoPlay {
        /// The item that fired the event.
        item: K,
        /// What the item writes to its flags afterwards.
        then: AfterAutoPlay,
    },
    /// A group's Auto-Loop ran out: `ExecuteRundownItemEvent(Play, item)`.
    GroupPlay {
        /// The group to play again.
        item: K,
    },
    /// `setUsed(true)` on the row.
    MarkUsed {
        /// The row to mark.
        item: K,
    },
    /// `AutoLoopCountdownEvent` for the Activity panel.
    AutoLoopCountdown(AutoLoopCountdown),
    /// `DurationChangedEvent` for the Duration (iNews) panel, in
    /// milliseconds; 0 resets it. A group sends it on Play, Stop and clears.
    DurationChanged {
        /// Duration, in milliseconds.
        duration: i32,
    },
    /// The still's progress bar: started for so many milliseconds, or
    /// stopped.
    Progress {
        /// The still's row.
        item: K,
        /// How long the bar runs, or `None` to stop it.
        duration_ms: Option<i32>,
    },
    /// A movie reported its position (`PlaybackProgressEvent`).
    MovieProgress {
        /// The movie's row.
        item: K,
        /// The position as the row shows it.
        update: MovieOscUpdate,
    },
    /// An audio row's set of OSC values was complete
    /// (`RundownAudioWidget::fireProgressEvent`): the Activity panel's
    /// `PlaybackProgressEvent`, and the live run sheet's clip time
    /// (`clipTime`), which counts only while the row plays. `playing` and
    /// `paused` are the row's own state, not the server's.
    AudioProgress {
        /// The audio row.
        item: K,
        /// The position as the row shows it.
        update: MovieOscUpdate,
        /// Whether the row plays.
        playing: bool,
        /// Whether the row is paused.
        paused: bool,
    },
    /// A File Recorder row's set of OSC values was complete
    /// (`RundownFileRecorderWidget::updateOscWidget`): the row's time and
    /// the Activity panel's `PlaybackProgressEvent`.
    RecorderProgress {
        /// The File Recorder row.
        item: K,
        /// The recording time as the row shows it.
        update: RecorderOscUpdate,
    },
    /// A File Recorder row started or stopped recording: its time turns
    /// red or back (`widgetOscTime->setRecording`).
    Recording {
        /// The File Recorder row.
        item: K,
        /// `true` when it started recording.
        on: bool,
    },
    /// `RundownMovieWidget::setFrozen`: the clip's time stood still while
    /// it played (`on`), or moved again or stopped (`!on`). `device` and
    /// `channel` are the item's server and effective channel.
    Frozen {
        /// The movie's row.
        item: K,
        /// The server the item plays on.
        device: String,
        /// The item's effective channel.
        channel: i32,
        /// `true` when the time stopped moving, `false` when it moved again.
        on: bool,
    },
    /// What a control item asks for besides AMCP: GPO, OSC, HTTP, a
    /// program, a key press.
    Control {
        /// The control item's row.
        item: K,
        /// What to do outside the servers.
        effect: ControlEffect,
    },
    /// A timer of this item panicked. Nothing it decided was sent, the item
    /// was dropped with all its timers (it starts fresh the next time it is
    /// executed), and the rest of the rundown's timers carry on. The panic
    /// is in the client log. The original would have crashed.
    TimerFailed {
        /// The item whose timer panicked.
        item: K,
        /// The panic's message.
        message: String,
    },
    /// `EventManager::fireChannelClearedEvent` from a Clear Output item:
    /// this engine's own Auto-Loops there are stopped already; the caller
    /// passes it to the other rundowns, the Shotbox and the Activity panel.
    /// `device` is the item's server.
    ChannelCleared {
        /// The Clear Output item's server.
        device: String,
        /// The channel cleared.
        channel: i32,
        /// The layer cleared, or -1 for the whole channel.
        videolayer: i32,
    },
}

#[derive(Debug, Clone)]
struct Slot {
    item: PlayItem,
    /// `model.getDeviceName()`.
    device: String,
    auto_loop: AutoLoop,
    osc: MovieOsc,
    /// A File Recorder row's `OscFileModel`.
    recorder: RecorderOsc,
    frozen: FrozenWatch,
    /// A movie's current run: its `Movie::runs` count and when it started.
    run: Option<MovieRun>,
    /// The last time message came while the layer named another file, so
    /// a set it completes mixes that file's time with this one's name.
    foreign_time: bool,
    /// A playing movie's Loop as the row last told the server (by its PLAY
    /// or a `CALL ... LOOP`): what a switched Loop is noticed against. Kept
    /// apart from the item's command, which every refresh replaces. `None`
    /// while the movie is not playing.
    loop_seen: Option<bool>,
}

/// Commands for servers, as outputs.
fn sends<K>(commands: Vec<(String, String)>) -> impl Iterator<Item = Output<K>> {
    commands
        .into_iter()
        .map(|(device, command)| Output::Send { device, command })
}

/// The Loop a playing movie last told the server (noted from its command
/// the first time it is asked); `None`, and forgotten, while it does not play.
fn seen_loop(slot: &mut Slot) -> Option<bool> {
    match &slot.item {
        PlayItem::Movie(movie) if movie.state.playing => {
            Some(*slot.loop_seen.get_or_insert(movie.command.looping))
        }
        _ => {
            slot.loop_seen = None;
            None
        }
    }
}

/// When a movie's run started, so that reports of an earlier run of the
/// same file can be told apart (`osc::from_this_run`, issue #194).
#[derive(Debug, Clone, Copy, PartialEq)]
struct MovieRun {
    count: u64,
    started_ms: u64,
}

/// `RundownMovieWidget`'s `lastTime`, `lastTimeChange` and `frozen`.
#[derive(Debug, Clone, PartialEq)]
struct FrozenWatch {
    last_time: f64,
    /// When the time last moved; `None` before any OSC time arrived.
    last_change: Option<u64>,
    /// `fileModel.getTotalTime()` as last reported.
    total: f64,
    frozen: bool,
    /// What the layer's last name message said: `Some(true)` while it
    /// plays this item's file. Times count only then, so another file on
    /// the same layer neither freezes nor thaws this row.
    own_file: Option<bool>,
    /// The movie's run (`Movie::runs`) a Clear Output took off air: until
    /// the next play it is not watched, whatever late reports still say.
    cleared_run: Option<u64>,
}

impl Default for FrozenWatch {
    fn default() -> Self {
        FrozenWatch {
            last_time: -1.0,
            last_change: None,
            total: 0.0,
            frozen: false,
            own_file: None,
            cleared_run: None,
        }
    }
}

/// Every executed item of one rundown with its timers and auto-loops: the
/// rundown's item widgets with their `ItemScheduler`s and
/// `AutoLoopController`s, keyed by the caller's row key `K`. See the module
/// documentation.
#[derive(Debug, Clone)]
pub struct Engine<K> {
    slots: BTreeMap<K, Slot>,
    timers: TimerQueue<K>,
    shell_running: BTreeSet<K>,
    /// Off only in the timeline oracle: see [`Engine::without_earlier_run_guard`].
    earlier_run_guard: bool,
    takes: SharedTakes,
}

impl<K> Default for Engine<K> {
    fn default() -> Self {
        Engine {
            slots: BTreeMap::new(),
            timers: TimerQueue::default(),
            shell_running: BTreeSet::new(),
            earlier_run_guard: true,
            takes: SharedTakes::default(),
        }
    }
}

impl<K: Copy + Ord> Engine<K> {
    /// An engine with no items and no timers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Plays through `takes`, which other engines share: the rundowns and
    /// the Shotbox put their items on the same layers.
    pub fn share_takes(&mut self, takes: &SharedTakes) {
        self.takes = takes.clone();
    }

    /// A command that goes to a server past the items.
    pub(crate) fn pass_command(&self, device: &str, command: &str) -> Vec<(String, String)> {
        self.takes.pass(device, command)
    }

    /// Acts on every complete OSC set as the original does, including sets
    /// of an earlier run of the same file (issue #194). For the timeline
    /// oracle only: a case that parts from the original must match it
    /// exactly with the guard off, so that only that deliberate difference
    /// is excused.
    #[doc(hidden)]
    pub fn without_earlier_run_guard(&mut self) {
        self.earlier_run_guard = false;
    }

    /// The item as it stands, if it has been executed or set.
    pub fn item(&self, key: K) -> Option<&PlayItem> {
        self.slots.get(&key).map(|slot| &slot.item)
    }

    /// Whether the row has been executed or set, so the engine holds an
    /// item for it.
    pub fn contains(&self, key: K) -> bool {
        self.slots.contains_key(&key)
    }

    /// The rows the engine holds items for, in key order.
    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.slots.keys().copied()
    }

    /// Puts an item's current settings in place without executing anything.
    /// Its play state and timers are kept when it was already known.
    pub fn set_item(&mut self, key: K, device: &str, fresh: PlayItem) {
        match self.slots.get_mut(&key) {
            Some(slot) => {
                slot.item.adopt(fresh);
                slot.device = device.to_string();
            }
            None => {
                self.slots.insert(
                    key,
                    Slot {
                        item: fresh,
                        device: device.to_string(),
                        auto_loop: AutoLoop::new(),
                        osc: MovieOsc::default(),
                        recorder: RecorderOsc::default(),
                        run: None,
                        foreign_time: false,
                        frozen: FrozenWatch::default(),
                        loop_seen: None,
                    },
                );
            }
        }
    }

    /// The item that fired autoplay writes its flags, after the rundown has
    /// acted on the event (see [`AfterAutoPlay`]).
    pub fn after_auto_play(&mut self, key: K, then: AfterAutoPlay) {
        let Some(slot) = self.slots.get_mut(&key) else {
            return;
        };
        match (then, &mut slot.item) {
            (AfterAutoPlay::MovieStarted, PlayItem::Movie(movie)) => {
                movie.send_auto_play = false;
                movie.has_sent_auto_play = true;
                movie.state.playing = true;
            }
            (AfterAutoPlay::MovieEnding, PlayItem::Movie(movie)) => {
                movie.fire_at_end_of_clip = false;
                movie.state.playing = true;
            }
            (AfterAutoPlay::StillStopped, PlayItem::Still(still)) => {
                still.send_auto_play = false;
                still.state = Default::default();
            }
            (AfterAutoPlay::TemplateStopped, PlayItem::Template(template)) => {
                template.send_auto_play = false;
                template.loaded = false;
            }
            _ => {}
        }
    }

    /// `executeCommand` on the item's widget, with the item's settings as
    /// they are now.
    pub fn execute(
        &mut self,
        key: K,
        device: &str,
        fresh: PlayItem,
        action: PlayoutType,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        self.set_item(key, device, fresh);
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, ctx, outside| {
            Some(item.execute(action, ctx, outside))
        });
        out
    }

    /// `executePlay` on the item's widget, called directly: what its play
    /// timer runs, with no delay, no scheduler and nothing cancelled. The
    /// Inspector's live preview of a mixer value does this
    /// (`EventManager::preview`).
    pub fn execute_play(
        &mut self,
        key: K,
        device: &str,
        fresh: PlayItem,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        self.set_item(key, device, fresh);
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, ctx, outside| {
            Some(item.fire(TimerKind::Play(SchedulerId::Main), ctx, outside))
        });
        out
    }

    /// When the next timer is due.
    pub fn next_deadline(&self) -> Option<u64> {
        let timer = self.timers.next_deadline();
        timer.into_iter().chain(self.takes.next_deadline()).min()
    }

    /// Whether anything is waiting to fire.
    pub fn is_idle(&self) -> bool {
        self.timers.is_empty() && self.takes.next_deadline().is_none()
    }

    /// One pass of the event loop: runs the timers that are due by `now_ms`
    /// as the call begins, in Qt's order. A timer that one of them starts
    /// is left for the next call even when it has nothing to wait for, so
    /// call again while [`Engine::next_deadline`] is not in the future.
    pub fn poll(&mut self, env: &dyn Env, now_ms: u64) -> Vec<Output<K>> {
        self.poll_with(env, now_ms, &mut |_| None)
    }

    /// [`Engine::poll`], asking `refresh` for an item's server and current
    /// settings before each of its timers runs: the widget's slots read the
    /// command as it is when the timer fires, not as it was when the item
    /// was executed.
    pub fn poll_with(
        &mut self,
        env: &dyn Env,
        now_ms: u64,
        refresh: &mut dyn FnMut(K) -> Option<(String, PlayItem)>,
    ) -> Vec<Output<K>> {
        let mut out = Vec::new();
        let pass = self.pass();
        while let Some(fired) = self.fire_one(env, now_ms, pass, refresh) {
            out.extend(fired);
        }
        out
    }

    /// The pass that [`Engine::fire_one`] serves: the timers started before
    /// this call. Take it once at the start of a pass of the event loop.
    pub fn pass(&self) -> Pass {
        self.timers.pass()
    }

    /// Runs the next timer of `pass` that is due by `now_ms`, or returns
    /// `None` when there is none. In Qt a slot runs to its end before the
    /// next timer of the pass is looked at, so a caller that acts on the
    /// outputs (a group's tick that plays its children, which restarts the
    /// children's own Auto-Loop timers) must do so before calling again:
    /// a timer that is stopped or restarted by then does not fire.
    pub fn fire_one(
        &mut self,
        env: &dyn Env,
        now_ms: u64,
        pass: Pass,
        refresh: &mut dyn FnMut(K) -> Option<(String, PlayItem)>,
    ) -> Option<Vec<Output<K>>> {
        let taken = self.takes.poll(now_ms, now_ms);
        if !taken.is_empty() {
            return Some(sends(taken).collect());
        }
        let Some(fired) = self.timers.take_due(now_ms, pass) else {
            let taken = self.takes.poll(now_ms, u64::MAX);
            return (!taken.is_empty()).then(|| sends(taken).collect());
        };
        let mut out = Vec::new();
        // The timer is out of the queue before it runs, so one that panics
        // is not run again; the others due in this pass still run.
        let context = format!("the on-air timer {:?}", fired.kind);
        let ran = caspar_log::crash::catch(&context, || {
            if let Some((device, fresh)) = refresh(fired.item) {
                self.set_item(fired.item, &device, fresh);
            }
            match fired.kind {
                TimerKind::AutoLoopTick => {
                    self.auto_loop_tick(fired.item, fired.due_ms, env, now_ms, &mut out)
                }
                TimerKind::FrozenCheck => self.check_frozen(fired.item, env, now_ms, &mut out),
                kind => self.with_item(fired.item, env, now_ms, &mut out, |item, ctx, outside| {
                    Some(item.fire(kind, ctx, outside))
                }),
            }
        });
        if let Err(caught) = ran {
            // All or nothing: a timer that failed half way sends none of
            // what it decided, and the item, whose state may be half
            // changed, starts again from its row the next time.
            out.clear();
            self.remove(fired.item);
            out.push(Output::TimerFailed {
                item: fired.item,
                message: caught.to_string(),
            });
        }
        Some(out)
    }

    /// `RundownMovieWidget::checkFrozen`: frozen when the time has stood
    /// still for the alarm time while playing; looked at again every second
    /// while frozen, so a stop or a pause clears it.
    fn check_frozen(&mut self, key: K, env: &dyn Env, now_ms: u64, out: &mut Vec<Output<K>>) {
        let Some(Slot {
            item: PlayItem::Movie(movie),
            device,
            frozen: watch,
            osc,
            ..
        }) = self.slots.get_mut(&key)
        else {
            return;
        };
        // A clip holds its last frame at its out point, which is the file's
        // end only when it has no Length: the end rule is judged against the
        // out point that `file/clip` gives (decided fix for C++ known issue
        // 72, trimmed clips too).
        let (clip_in, clip_length) = osc.clip();
        let out_point =
            caspar_common::clip_window::from(watch.last_time, watch.total, clip_in, clip_length)
                .out;
        // The rules take 0 as "never moved"; the engine's clock starts at 0,
        // so both times are counted from 1.
        let now = caspar_common::frozen_rules::is_frozen(
            now_ms as i64 + 1,
            watch.last_change.map_or(0, |at| at as i64 + 1),
            watch.last_time,
            out_point,
            // A cleared clip is off air, even when a report the server sent
            // before the CLEAR arrives after it.
            movie.state.playing && watch.cleared_run != Some(movie.runs),
            movie.state.paused,
            env.settings().frozen_after_ms,
        );
        if now != watch.frozen {
            watch.frozen = now;
            out.push(Output::Frozen {
                item: key,
                device: device.clone(),
                channel: movie.command.channel,
                on: now,
            });
        }
        if watch.frozen {
            self.timers.start(key, TimerKind::FrozenCheck, now_ms, 1000);
        }
    }

    fn auto_loop_tick(
        &mut self,
        key: K,
        due_ms: u64,
        env: &dyn Env,
        now_ms: u64,
        out: &mut Vec<Output<K>>,
    ) {
        let Some(slot) = self.slots.get_mut(&key) else {
            return;
        };
        match slot.auto_loop.tick() {
            Some(AutoLoopTick::Countdown(event)) => {
                out.push(Output::AutoLoopCountdown(event));
                // A repeating QTimer counts its next round from when this
                // one was due, not from when it was served.
                self.timers
                    .start_at(key, TimerKind::AutoLoopTick, due_ms + 1000);
            }
            Some(AutoLoopTick::FirePlay) => {
                self.with_item(key, env, now_ms, out, |item, ctx, _| {
                    item.auto_loop_fired(ctx)
                });
            }
            None => {}
        }
    }

    /// `clearDelayedCommands` on one item.
    pub fn clear_delayed_commands(&mut self, key: K, env: &dyn Env, now_ms: u64) -> Vec<Output<K>> {
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, _, _| {
            Some(item.clear_delayed_commands())
        });
        out
    }

    /// The row is gone: its widget, and with it its timers, are destroyed.
    /// Nothing is sent and no countdown event goes out, as in the original
    /// (the Activity panel row of a running loop is left to time out there
    /// too).
    pub fn remove(&mut self, key: K) {
        self.slots.remove(&key);
        self.timers.stop_all(key);
        self.shell_running.remove(&key);
    }

    /// Drops every item `keep` does not want.
    pub fn retain(&mut self, mut keep: impl FnMut(K) -> bool) {
        let gone: Vec<K> = self
            .slots
            .keys()
            .copied()
            .filter(|&key| !keep(key))
            .collect();
        for key in gone {
            self.remove(key);
        }
    }

    /// `EventManager::channelCleared`: a Clear Output is a panic action and
    /// stops the loop of every item on that channel of that server (or that
    /// exact layer; `videolayer` -1 is the whole channel), and of every
    /// group on that channel whatever the server.
    pub fn channel_cleared(
        &mut self,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) -> Vec<Output<K>> {
        let hit: Vec<K> = self
            .slots
            .iter()
            .filter(|(_, slot)| {
                slot.item.loop_target().is_some_and(|target| {
                    if target.group {
                        AutoLoop::group_cleared(
                            target.channel,
                            target.videolayer,
                            channel,
                            videolayer,
                        )
                    } else {
                        AutoLoop::item_cleared(
                            &slot.device,
                            target.channel,
                            target.videolayer,
                            device,
                            channel,
                            videolayer,
                        )
                    }
                })
            })
            .map(|(&key, _)| key)
            .collect();
        let mut out = Vec::new();
        for key in hit {
            self.stop_auto_loop(key, &mut out);
        }
        // A cleared clip is off air: its time stops because nothing plays,
        // not because the server stuck, so the frozen watch forgets it and a
        // raised FROZEN goes (decided fix in both clients; the original only
        // stopped the auto-loop and raised FROZEN three seconds later).
        let cleared: Vec<K> = self
            .slots
            .iter()
            .filter(|(_, slot)| match &slot.item {
                PlayItem::Movie(movie) => AutoLoop::item_cleared(
                    &slot.device,
                    movie.command.channel,
                    movie.command.videolayer,
                    device,
                    channel,
                    videolayer,
                ),
                _ => false,
            })
            .map(|(&key, _)| key)
            .collect();
        for key in cleared {
            self.timers.stop(key, TimerKind::FrozenCheck);
            let Some(Slot {
                item: PlayItem::Movie(movie),
                device,
                frozen: watch,
                ..
            }) = self.slots.get_mut(&key)
            else {
                continue;
            };
            watch.last_change = None;
            watch.last_time = -1.0;
            watch.cleared_run = Some(movie.runs);
            if watch.frozen {
                watch.frozen = false;
                out.push(Output::Frozen {
                    item: key,
                    device: device.clone(),
                    channel: movie.command.channel,
                    on: false,
                });
            }
        }
        out
    }

    /// `EventManager::stopAllAutoLoops`.
    pub fn stop_all_auto_loops(&mut self) -> Vec<Output<K>> {
        let keys: Vec<K> = self.slots.keys().copied().collect();
        let mut out = Vec::new();
        for key in keys {
            self.stop_auto_loop(key, &mut out);
        }
        out
    }

    /// Whether the item's Auto-Loop is counting down.
    pub fn auto_loop_active(&self, key: K) -> bool {
        self.slots
            .get(&key)
            .is_some_and(|slot| slot.auto_loop.is_active())
    }

    /// `autoLoopChanged`: the Inspector's Auto-Loop box was ticked or
    /// cleared. Ticking it starts the countdown at once.
    pub fn set_auto_loop(
        &mut self,
        key: K,
        auto_loop: bool,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, _, _| match item {
            PlayItem::Movie(movie) => Some(movie.set_auto_loop(auto_loop)),
            PlayItem::Still(still) => Some(still.set_auto_loop(auto_loop)),
            PlayItem::Template(template) => Some(template.set_auto_loop(auto_loop)),
            // autoLoopChanged: the countdown restarts even on a disabled
            // group; its firePlay gate stops it.
            PlayItem::Group(group) => Some(group.auto_loop_changed(auto_loop)),
            _ => None,
        });
        out
    }

    /// The Loop a playing movie row last told the server, noted the first
    /// time it is asked while the movie plays; `None` for a row that is not
    /// a playing movie. What [`Engine::loop_changed`] is called against.
    pub fn movie_loop_seen(&mut self, key: K) -> Option<bool> {
        let slot = self.slots.get_mut(&key)?;
        seen_loop(slot)
    }

    /// [`Engine::movie_loop_seen`] of every playing movie row.
    pub fn playing_movie_loops(&mut self) -> Vec<(K, bool)> {
        self.slots
            .iter_mut()
            .filter_map(|(key, slot)| seen_loop(slot).map(|seen| (*key, seen)))
            .collect()
    }

    /// `loopChanged` on a movie row (`RundownMovieWidget::loopChanged`): the
    /// row's Loop was switched (Inspector, Paste Item Properties, a linked
    /// clone's sync), and while the clip plays `CALL <channel>-<layer> LOOP`
    /// tells the row's server at once, so a clip whose loop is turned off
    /// runs out. `device` and `fresh` are the row as it is now (its server,
    /// channel and layer, as the widget reads them from its model and
    /// command).
    pub fn loop_changed(
        &mut self,
        key: K,
        device: &str,
        fresh: PlayItem,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        let PlayItem::Movie(new) = &fresh else {
            return Vec::new();
        };
        let looping = new.command.looping;
        self.set_item(key, device, fresh);
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.loop_seen = Some(looping);
        }
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, ctx, _| match item {
            PlayItem::Movie(movie) => Some(movie.set_looping(looping, ctx)),
            _ => None,
        });
        out
    }

    /// The row's clip and Loop as its command has them now (the Inspector's
    /// Target and Loop box). The clip is what its OSC is matched with
    /// (`nameSubscriptionReceived` compares with `model.getName()`); the
    /// Loop is what is noted as told when OSC turns the row playing, so
    /// that a Loop switched while the row was idle sends nothing later (the
    /// widget sends `CALL ... LOOP` only from the setter, and only while it
    /// plays). Call it after the player's Loop check, which sends a switch
    /// made while the row plays. The rest of the engine's copy is refreshed
    /// where the row is acted on.
    pub fn set_movie_name_and_loop(&mut self, key: K, name: &str, looping: bool) {
        if let Some(Slot {
            item: PlayItem::Movie(movie),
            ..
        }) = self.slots.get_mut(&key)
        {
            if movie.command.video_name != name {
                movie.command.video_name = name.to_string();
            }
            movie.command.looping = looping;
        }
    }

    /// `autoLoopDelayChanged`: the item's `AutoLoopController` takes the new
    /// delay (`setDelaySeconds`, at least 1). A countdown already running
    /// keeps its count; the next restart uses the new delay.
    pub fn set_auto_loop_delay(&mut self, key: K, seconds: i32) {
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.auto_loop.set_delay_seconds(seconds);
        }
    }

    /// `setRundownDisabled` on a group: disabling stops its loop.
    pub fn group_disabled(
        &mut self,
        key: K,
        disabled: bool,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        let mut out = Vec::new();
        self.with_item(key, env, now_ms, &mut out, |item, _, _| match item {
            PlayItem::Group(group) => Some(group.disabled_changed(disabled)),
            _ => None,
        });
        out
    }

    /// `setRundownDisabled(disabled)` on a row's widget (its command's
    /// `disabledChanged`): a disabled movie, still, template or group stops
    /// its Auto-Loop. A group also takes the flag for its loop's gate.
    pub fn disabled_changed(
        &mut self,
        key: K,
        disabled: bool,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        let is_group = matches!(
            self.slots.get(&key),
            Some(Slot {
                item: PlayItem::Group(_),
                ..
            })
        );
        if is_group {
            return self.group_disabled(key, disabled, env, now_ms);
        }
        let mut out = Vec::new();
        if disabled {
            self.stop_auto_loop(key, &mut out);
        }
        out
    }

    /// `autoLoopController.stop()` on one item, as a disabled group's
    /// cascade does to its rows (`setRundownDisabled(true)`) without
    /// touching their own flag.
    pub fn stop_item_auto_loop(&mut self, key: K) -> Vec<Output<K>> {
        let mut out = Vec::new();
        self.stop_auto_loop(key, &mut out);
        out
    }

    /// `requestEndOfClipAutoPlay` on a movie.
    pub fn request_end_of_clip(&mut self, key: K) {
        if let Some(Slot {
            item: PlayItem::Movie(movie),
            ..
        }) = self.slots.get_mut(&key)
        {
            movie.request_end_of_clip_auto_play();
        }
    }

    /// One OSC value for a movie arrived. When the set for its file is
    /// complete this is `updateOscWidget`: the movie reports that it has
    /// started, and later that it is about to end, to the autoplay chain.
    ///
    /// A time that moved clears a frozen clip and looks again after the
    /// alarm time (`timeSubscriptionReceived`).
    ///
    /// A set that says the clip has played longer than it has been since
    /// the item's PLAY went out is of an earlier run of the same file
    /// (`osc::from_this_run`): it still shows as progress, as in the
    /// original, but it does not move the autoplay chain (issue #194).
    pub fn movie_osc(
        &mut self,
        key: K,
        message: crate::osc::MovieOscMessage,
        env: &dyn Env,
        now_ms: u64,
    ) -> Vec<Output<K>> {
        let mut out = Vec::new();
        if let Some(Slot {
            item: PlayItem::Audio(audio),
            osc,
            ..
        }) = self.slots.get_mut(&key)
        {
            // `RundownAudioWidget`: the same set as a movie's (time, frame
            // rate and this file's name; `fireProgressEvent` clears all but
            // the clip), with no autoplay, no freeze check and no run.
            if let Some(update) = osc.receive(message, &audio.command.audio_name) {
                out.push(Output::AudioProgress {
                    item: key,
                    update,
                    playing: audio.state.playing,
                    paused: audio.state.paused,
                });
            }
            return out;
        }
        let Some(Slot {
            item: PlayItem::Movie(movie),
            device,
            frozen: watch,
            foreign_time,
            ..
        }) = self.slots.get_mut(&key)
        else {
            return out;
        };
        if let crate::osc::MovieOscMessage::Time { .. } = &message {
            *foreign_time = watch.own_file == Some(false);
        }
        // `timeSubscriptionReceived`: the time message on its own, counted
        // while the layer names this item's file (`osc::names_file`).
        if let crate::osc::MovieOscMessage::Name(name) = &message {
            let own = crate::osc::names_file(name, &movie.command.video_name);
            watch.own_file = Some(own);
            if !own {
                // Another file took the layer: this clip is not on air there
                // to freeze.
                self.timers.stop(key, TimerKind::FrozenCheck);
                watch.last_change = None;
                watch.last_time = -1.0;
                if watch.frozen {
                    watch.frozen = false;
                    out.push(Output::Frozen {
                        item: key,
                        device: device.clone(),
                        channel: movie.command.channel,
                        on: false,
                    });
                }
            }
        }
        if let (crate::osc::MovieOscMessage::Time { time, total }, Some(true)) =
            (&message, watch.own_file)
        {
            let (time, total) = (*time, *total);
            watch.total = total;
            if time != watch.last_time {
                watch.last_time = time;
                watch.last_change = Some(now_ms);
                if watch.frozen {
                    watch.frozen = false;
                    out.push(Output::Frozen {
                        item: key,
                        device: device.clone(),
                        channel: movie.command.channel,
                        on: false,
                    });
                }
                self.timers.start(
                    key,
                    TimerKind::FrozenCheck,
                    now_ms,
                    env.settings().frozen_after_ms,
                );
            }
        }
        let Some(Slot {
            item: PlayItem::Movie(movie),
            device,
            osc,
            run,
            foreign_time,
            ..
        }) = self.slots.get_mut(&key)
        else {
            return out;
        };
        let Some(update) = osc.receive(message, &movie.command.video_name) else {
            return out;
        };
        // `file/time` counts from the start of the file, not from the in
        // point. `elapsed` is measured from `file/clip`'s in point; before
        // the first `file/clip` of a run (or from a server that sends none)
        // the in point is the Seek the server was sent with the file (not
        // the item's Seek now, which may have been edited since the LOADBG).
        // A negative Seek from a hand-edited rundown is taken as 0: the
        // server cannot start before the first frame, and a negative in
        // point would make every set look older than the run.
        //
        // Seek counts frames of the channel's format (25 a second on
        // 1080i50), but OSC `framerate` is the field rate on an interlaced
        // channel (50), so the channel's frame rate from its format is
        // used (`Env::seek_fps`; 30000/1001 on 1080i5994, whose Format
        // row says 59.94), and the OSC rate only when the format gives none.
        let played = if update.total_clip > 0.0 {
            update.elapsed
        } else {
            let format_fps = env
                .seek_fps(device)
                .and_then(|rates| {
                    let index = usize::try_from(movie.command.channel)
                        .ok()?
                        .checked_sub(1)?;
                    rates.get(index).copied()
                })
                .filter(|fps| *fps > 0.0);
            crate::osc::played_from_seek(
                update.time,
                movie.sent_seek,
                format_fps.unwrap_or(update.frames_per_second),
            )
        };
        // A set whose time came while the layer named another file (the
        // clip before this one, until this file's name arrives in the same
        // batch) is not of an earlier run of this file: the original takes
        // it as this file's start, and so does the port, so that a clip that
        // follows a longer one on its layer reports its start in the same
        // batch as in the original.
        let this_run = !self.earlier_run_guard
            || *foreign_time
            || run.is_none_or(|run| {
                crate::osc::from_this_run(played, now_ms.saturating_sub(run.started_ms))
            });
        if !this_run {
            out.push(Output::MovieProgress { item: key, update });
            return out;
        }
        // The item waiting behind this clip is taken as it ends.
        if update.total_clip > 0.0 && movie.state.playing {
            let targets = env.targets(device);
            let remaining_ms = (update.remaining.max(0.0) * 1000.0) as u64;
            for target in targets.primary.iter().chain(&targets.shadows) {
                self.takes.clip(
                    &target.name,
                    (movie.command.channel, movie.command.videolayer),
                    remaining_ms,
                    movie.command.looping,
                    now_ms,
                );
            }
        }
        let mut early = false;
        if movie.send_auto_play && !movie.has_sent_auto_play {
            out.push(Output::AutoPlay {
                item: key,
                then: AfterAutoPlay::MovieStarted,
            });
            movie.send_auto_play = false;
            movie.has_sent_auto_play = true;
            early = true;
        }
        // Not in the update that reported the start (the handler may have
        // just asked for the end, on values of the clip's first frames), and
        // not in the first second.
        if movie.fire_at_end_of_clip
            && !early
            && update.total_clip > 0.0
            && update.time > 1.0
            && update.remaining <= (1.0 / update.frames_per_second) * 2.0
        {
            out.push(Output::AutoPlay {
                item: key,
                then: AfterAutoPlay::MovieEnding,
            });
            movie.fire_at_end_of_clip = false;
        }
        movie.state.playing = true;
        out.push(Output::MovieProgress { item: key, update });
        out
    }

    /// What a File Recorder row's server said on its output's OSC
    /// (`frameSubscriptionReceived`, `fpsSubscriptionReceived`,
    /// `pathSubscriptionReceived`). A complete set is reported once and
    /// cleared. Other rows ignore it.
    pub fn recorder_osc(&mut self, key: K, message: RecorderOscMessage) -> Vec<Output<K>> {
        let Some(Slot {
            item: PlayItem::FileRecorder(recorder),
            recorder: osc,
            ..
        }) = self.slots.get_mut(&key)
        else {
            return Vec::new();
        };
        osc.receive(message, &recorder.command.output)
            .map(|update| Output::RecorderProgress { item: key, update })
            .into_iter()
            .collect()
    }

    /// The program a shell command item started is running, or has ended.
    pub fn set_shell_running(&mut self, key: K, running: bool) {
        if running {
            self.shell_running.insert(key);
        } else {
            self.shell_running.remove(&key);
        }
    }

    fn stop_auto_loop(&mut self, key: K, out: &mut Vec<Output<K>>) {
        if let Some(slot) = self.slots.get_mut(&key) {
            if let Some(event) = slot.auto_loop.stop() {
                out.push(Output::AutoLoopCountdown(event));
            }
            self.timers.stop(key, TimerKind::AutoLoopTick);
        }
    }

    /// Runs `act` on an item with the servers and settings as they are now,
    /// then carries out what it asked for.
    fn with_item(
        &mut self,
        key: K,
        env: &dyn Env,
        now_ms: u64,
        out: &mut Vec<Output<K>>,
        act: impl FnOnce(&mut PlayItem, &Context, &Outside) -> Option<Vec<Effect>>,
    ) {
        let Some(slot) = self.slots.get_mut(&key) else {
            return;
        };
        let settings = env.settings();
        let targets = env.targets(&slot.device);
        let fps = env.channel_fps(&slot.device);
        // The widgets read DelayType with "Milliseconds" for an unset value;
        // the scheduler ignores what they pass and reads the setting itself.
        let delay_type = if settings.delay_type.is_empty() {
            scheduler::DELAY_IN_MILLISECONDS
        } else {
            settings.delay_type.as_str()
        };
        let ctx = Context {
            targets: &targets,
            channel_fps: fps.as_deref(),
            delay_type,
            mark_used_items: settings.mark_used_items,
            duration_unit: &settings.duration_unit,
            preview_freeze_template: settings.preview_freeze_template,
        };
        let outside = Outside {
            env,
            shell_running: self.shell_running.contains(&key),
        };
        let is_group = matches!(slot.item, PlayItem::Group(_));
        let was_recording = recording(&slot.item);
        let Some(effects) = act(&mut slot.item, &ctx, &outside) else {
            return;
        };
        if let Some(on) = recording(&slot.item).filter(|on| Some(*on) != was_recording) {
            out.push(Output::Recording { item: key, on });
        }
        if let PlayItem::Movie(movie) = &slot.item {
            if movie.runs > 0 && slot.run.map(|run| run.count) != Some(movie.runs) {
                // A new run: sets that say the clip has played longer than
                // this are of the last one. The half-collected set is kept,
                // as the widget's `FileModel` keeps it: which message
                // completes a set decides the batch a report fires in, and
                // the timeline oracle (tests/timeline_oracle.rs) shows the
                // original's timing only with it kept.
                slot.run = Some(MovieRun {
                    count: movie.runs,
                    started_ms: now_ms,
                });
            }
        }
        let units = ScheduleUnits::new(&settings.delay_type, &settings.duration_unit);
        for effect in effects {
            self.apply(key, is_group, effect, &units, now_ms, out);
        }
    }

    fn apply(
        &mut self,
        key: K,
        is_group: bool,
        effect: Effect,
        units: &ScheduleUnits,
        now_ms: u64,
        out: &mut Vec<Output<K>>,
    ) {
        match effect {
            Effect::Send(sent) => {
                out.extend(sends(self.pass_command(&sent.device, &sent.command)));
            }
            Effect::Take { device, take } => {
                out.extend(sends(self.takes.play(&device, &take, now_ms)));
            }
            Effect::Cancel(which) => {
                // ItemScheduler::cancel stops all three of its timers.
                let id = SchedulerId::from(which);
                self.timers.stop(key, TimerKind::Play(id));
                self.timers.stop(key, TimerKind::Stop(id));
                self.timers.stop(key, TimerKind::Update(id));
            }
            Effect::SchedulePlayAndStop {
                scheduler: which,
                delay,
                duration,
                fps,
                ..
            } => {
                let id = SchedulerId::from(which);
                self.timers.stop(key, TimerKind::Play(id));
                self.timers.stop(key, TimerKind::Stop(id));
                self.timers.stop(key, TimerKind::Update(id));
                let intervals = scheduler::play_and_stop(delay, duration, fps, units);
                self.timers
                    .start(key, TimerKind::Play(id), now_ms, i64::from(intervals.play));
                if let Some(stop) = intervals.stop {
                    self.timers
                        .start(key, TimerKind::Stop(id), now_ms, i64::from(stop));
                }
            }
            Effect::ScheduleUpdate { delay, fps, .. } => {
                let after = scheduler::update(delay, fps, units);
                self.timers.start(
                    key,
                    TimerKind::Update(SchedulerId::Main),
                    now_ms,
                    i64::from(after),
                );
            }
            Effect::AutoLoopRestart {
                channel,
                videolayer,
                label,
                item_type,
                delay_seconds,
            } => {
                if let Some(slot) = self.slots.get_mut(&key) {
                    slot.auto_loop
                        .set_context(channel, videolayer, &label, item_type);
                    slot.auto_loop.set_delay_seconds(delay_seconds);
                    out.push(Output::AutoLoopCountdown(
                        slot.auto_loop.restart_countdown(),
                    ));
                    self.timers
                        .start(key, TimerKind::AutoLoopTick, now_ms, 1000);
                }
            }
            Effect::AutoLoopStop => self.stop_auto_loop(key, out),
            Effect::FireAutoPlay if is_group => out.push(Output::GroupPlay { item: key }),
            Effect::FireAutoPlay => {
                let then = match self.slots.get(&key).map(|slot| &slot.item) {
                    Some(PlayItem::Still(_)) => AfterAutoPlay::StillStopped,
                    Some(PlayItem::Template(_)) => AfterAutoPlay::TemplateStopped,
                    _ => AfterAutoPlay::Nothing,
                };
                out.push(Output::AutoPlay { item: key, then });
            }
            Effect::MarkUsed => out.push(Output::MarkUsed { item: key }),
            Effect::StartProgress { duration_ms } => out.push(Output::Progress {
                item: key,
                duration_ms: Some(duration_ms),
            }),
            Effect::StopProgress => out.push(Output::Progress {
                item: key,
                duration_ms: None,
            }),
            Effect::DurationChanged { duration } => out.push(Output::DurationChanged { duration }),
            Effect::Control(ControlEffect::StopAllAutoLoops) => {
                // The event reaches every item of every rundown; this
                // engine's own are stopped here, and the output lets the
                // caller pass it to the other rundowns.
                out.extend(self.stop_all_auto_loops());
                out.push(Output::Control {
                    item: key,
                    effect: ControlEffect::StopAllAutoLoops,
                });
            }
            Effect::Control(ControlEffect::ChannelCleared {
                channel,
                videolayer,
            }) => {
                // Every item of every rundown hears it; this engine's own
                // stop here, the output reaches the rest.
                let Some(device) = self.slots.get(&key).map(|slot| slot.device.clone()) else {
                    return;
                };
                out.extend(self.channel_cleared(&device, channel, videolayer));
                out.push(Output::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                });
            }
            Effect::Control(effect) => out.push(Output::Control { item: key, effect }),
        }
    }
}

/// A File Recorder's recording flag; `None` for other items.
fn recording(item: &PlayItem) -> Option<bool> {
    match item {
        PlayItem::FileRecorder(recorder) => Some(recorder.recording),
        _ => None,
    }
}
