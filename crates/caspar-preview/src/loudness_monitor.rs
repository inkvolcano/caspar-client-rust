//! `Widgets/LoudnessMonitor`: the loudness of one server channel (build 312),
//! measured for as long as the client runs once something has asked for it.
//!
//! From the channel's NDI output when the server's casparcg.config declares
//! one and it can be found on the network: a real EBU R128 reading from an
//! audio-only receiver that plays nothing. Otherwise - and while NDI is being
//! looked for, or after its audio stops for 5 s - an estimate from the OSC
//! peak levels the audio meters already read, always labelled as one. NDI is
//! never started for a channel that does not declare it.

use crate::reference_capture;
use crate::services::loudness_meter::{self as loudness, PeakEstimate};
use crate::services::reference_capture_rules;
use crate::services::{
    global, NdiBandwidth, NdiEvent, NdiReceiver, NdiReceiverOptions, OscSubscription, Services,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const TICK_MS: i64 = 250;
/// No audio from NDI this long: back to the estimate.
const NDI_SILENT_MS: i64 = 5000;
/// How often a declared but unseen source is looked for.
const NDI_LOOK_MS: i64 = 10000;

/// Loudness of one server channel: R128 from the channel's NDI output when there is one, else an estimate from OSC peaks (`LoudnessMonitor`).
pub struct LoudnessMonitor {
    services: Services,
    server_name: String,
    channel_number: i32,
    running: bool,

    // NDI.
    from_ndi: bool,
    ndi_declared: bool,
    ndi_name: String,
    ndi_source: String,
    receiver: Option<Box<dyn NdiReceiver>>,
    last_ndi_ms: i64,
    last_ndi_look_ms: i64,
    ndi_momentary: f64,
    ndi_short: f64,
    ndi_integrated: f64,

    // OSC.
    subscription: Option<Box<dyn OscSubscription>>,
    estimate: PeakEstimate,
    last_osc_ms: i64,

    last_tick_ms: i64,
    /// Changes reported by `poll`, for [`LoudnessMonitor::ticks`].
    ticks: u64,
    changes: u64,
}

impl LoudnessMonitor {
    fn new(services: Services, server: &str, channel: i32) -> Self {
        Self {
            services,
            server_name: server.to_string(),
            channel_number: channel,
            running: false,
            from_ndi: false,
            ndi_declared: false,
            ndi_name: String::new(),
            ndi_source: String::new(),
            receiver: None,
            last_ndi_ms: 0,
            last_ndi_look_ms: 0,
            ndi_momentary: loudness::none(),
            ndi_short: loudness::none(),
            ndi_integrated: loudness::none(),
            subscription: None,
            estimate: PeakEstimate::new(),
            last_osc_ms: 0,
            last_tick_ms: 0,
            ticks: 0,
            changes: 0,
        }
    }

    /// The server's name.
    pub fn server(&self) -> &str {
        &self.server_name
    }

    /// The channel.
    pub fn channel(&self) -> i32 {
        self.channel_number
    }

    /// Whether it has started.
    pub fn is_started(&self) -> bool {
        self.running
    }

    /// Starts measuring.
    pub fn start(&mut self, now: i64) {
        if self.running {
            return;
        }
        self.running = true;

        // NDI only for a channel whose config declares it, and never in a safe start.
        if !self.services.safe_start {
            let declared = reference_capture::declared_ndi_name(
                &self.services,
                &self.server_name,
                self.channel_number,
            );
            self.ndi_name = declared.name;
            self.ndi_declared = declared.declared;
        }

        self.subscribe_osc();
        self.last_tick_ms = now;

        if self.ndi_declared {
            self.look_for_ndi(now);
        }
    }

    fn subscribe_osc(&mut self) {
        self.subscription = None;
        if !self.services.devices.has_device(&self.server_name) {
            return;
        }
        let filter = global::audio_channel_filter(
            &self.services.devices.resolve_ip_address(&self.server_name),
            self.channel_number,
        );
        self.subscription = Some(self.services.osc.subscribe(&filter));
    }

    fn look_for_ndi(&mut self, now: i64) {
        self.last_ndi_look_ms = now;
        if !self.services.ndi.initialize() {
            return;
        }
        let source =
            reference_capture_rules::find_source(&self.services.ndi.sources(), &self.ndi_name);
        if !source.is_empty() {
            self.start_ndi(&source, now);
        }
    }

    fn start_ndi(&mut self, source: &str, now: i64) {
        if self.receiver.is_some() {
            return;
        }
        // Audio only, played nowhere, on its own thread - as an NDI viewer runs one.
        let options = NdiReceiverOptions {
            source: source.to_string(),
            muted: true,
            bandwidth: NdiBandwidth::AudioOnly,
            fps_limit: 0,
            loudness: true,
        };
        let Some(receiver) = self.services.ndi.open(options) else {
            return;
        };
        self.receiver = Some(receiver);
        self.ndi_source = source.to_string();
        self.last_ndi_ms = now;
    }

    fn stop_ndi(&mut self) {
        if let Some(receiver) = self.receiver.take() {
            receiver.request_stop();
        }
        if self.from_ndi {
            eprintln!(
                "Loudness: {} channel {} - no NDI audio for 5 s, estimating from OSC",
                self.server_name, self.channel_number
            );
        }
        self.from_ndi = false;
        self.ndi_momentary = loudness::none();
        self.ndi_short = loudness::none();
        self.ndi_integrated = loudness::none();
    }

    /// Take in what has arrived and, four times a second, do the housekeeping
    /// the original does on its timer. Returns true when a reading may have
    /// changed (the original's `changed` signal).
    pub fn poll(&mut self, now: i64) -> bool {
        if !self.running {
            return false;
        }

        if let Some(subscription) = &mut self.subscription {
            for arguments in subscription.poll() {
                let peaks: Vec<f64> = arguments
                    .iter()
                    .map(|v| (v.to_double() / i32::MAX as f64).max(0.0))
                    .collect();
                self.last_osc_ms = now;
                self.estimate.add(&peaks, now);
            }
        }

        let mut finished = false;
        if let Some(receiver) = &mut self.receiver {
            for event in receiver.poll() {
                match event {
                    NdiEvent::Loudness {
                        momentary,
                        short_term,
                        integrated,
                    } => {
                        self.last_ndi_ms = now;
                        self.ndi_momentary = momentary;
                        self.ndi_short = short_term;
                        self.ndi_integrated = integrated;
                        if !self.from_ndi {
                            self.from_ndi = true;
                            eprintln!(
                                "Loudness: {} channel {} measured from NDI ({})",
                                self.server_name, self.channel_number, self.ndi_source
                            );
                        }
                    }
                    NdiEvent::Finished => finished = true,
                    _ => {}
                }
            }
        }
        if finished {
            // The receiver ended by itself; the silence rule below takes it from here.
            self.last_ndi_ms = self.last_ndi_ms.min(now - NDI_SILENT_MS - 1);
        }

        if now - self.last_tick_ms < TICK_MS && now >= self.last_tick_ms {
            return false;
        }
        self.last_tick_ms = now;
        self.tick(now);
        self.ticks += 1;
        true
    }

    /// How many times [`poll`](Self::poll) has reported a change: a readout
    /// redraws its texts when this moves, as the original's labels change only
    /// on the monitor's `changed` signal.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    fn tick(&mut self, now: i64) {
        if self.receiver.is_some() && now - self.last_ndi_ms > NDI_SILENT_MS {
            self.stop_ndi();
        } else if self.receiver.is_none()
            && self.ndi_declared
            && now - self.last_ndi_look_ms > NDI_LOOK_MS
        {
            self.look_for_ndi(now);
        }

        // A server added or reconnected after start: subscribe again.
        if self.subscription.is_none() {
            self.subscribe_osc();
        }

        self.changes += 1;
    }

    /// Starts the integrated reading again.
    pub fn reset(&mut self) {
        self.estimate.reset();
        if let Some(receiver) = &self.receiver {
            receiver.reset_loudness();
        }
        self.ndi_integrated = loudness::none();
        self.changes += 1;
    }

    /// True while the readings are R128 from NDI; false for the OSC estimate.
    pub fn measured(&self) -> bool {
        self.from_ndi
    }

    /// Momentary loudness, LUFS.
    pub fn momentary(&self) -> f64 {
        if self.from_ndi {
            self.ndi_momentary
        } else {
            loudness::none()
        }
    }

    /// Short-term loudness at `now`, LUFS.
    pub fn short_term(&self, now: i64) -> f64 {
        if self.from_ndi {
            self.ndi_short
        } else {
            self.estimate.short_term(now)
        }
    }

    /// Integrated loudness, LUFS.
    pub fn integrated(&self) -> f64 {
        if self.from_ndi {
            self.ndi_integrated
        } else {
            self.estimate.integrated()
        }
    }

    /// Where the readings come from, for the tooltip.
    pub fn source_text(&self) -> String {
        if self.from_ndi {
            return format!("R128 from NDI ({})", self.ndi_source);
        }
        if self.ndi_declared && self.receiver.is_none() {
            return "Estimate from OSC peaks - NDI output declared but not found yet".to_string();
        }
        "Estimate from OSC peaks (no NDI output on this channel) - reads high on speech".to_string()
    }

    /// A number that goes up when anything shown changes.
    pub fn changes(&self) -> u64 {
        self.changes
    }
}

/// A monitor shared between readouts.
pub type SharedMonitor = Arc<Mutex<LoudnessMonitor>>;

/// One monitor per server channel, made on first ask and kept, so the
/// integrated reading survives the meters panel being rebuilt.
///
/// The original keeps these in a process-wide table and drives each from its
/// own timer. Here the table is a value the shell owns, and whoever shows the
/// readings calls [`poll`](Self::poll): for the readings to go on while no
/// panel is showing them, as they do in the original, the shell calls it from
/// its own loop.
pub struct LoudnessMonitors {
    services: Services,
    monitors: Mutex<BTreeMap<(String, i32), SharedMonitor>>,
}

impl LoudnessMonitors {
    /// An empty table over `services`.
    pub fn new(services: Services) -> Self {
        Self {
            services,
            monitors: Mutex::new(BTreeMap::new()),
        }
    }

    /// `LoudnessMonitor::forChannel`.
    pub fn for_channel(&self, server: &str, channel: i32) -> SharedMonitor {
        self.monitors
            .lock()
            .unwrap()
            .entry((server.to_string(), channel))
            .or_insert_with(|| {
                Arc::new(Mutex::new(LoudnessMonitor::new(
                    self.services.clone(),
                    server,
                    channel,
                )))
            })
            .clone()
    }

    /// `LoudnessMonitor::started()`: by server, then channel.
    pub fn started(&self) -> Vec<SharedMonitor> {
        self.monitors
            .lock()
            .unwrap()
            .values()
            .filter(|m| m.lock().unwrap().is_started())
            .cloned()
            .collect()
    }

    /// Poll every started monitor. True when any may have a new reading.
    pub fn poll(&self, now: i64) -> bool {
        let monitors: Vec<SharedMonitor> =
            self.monitors.lock().unwrap().values().cloned().collect();
        let mut changed = false;
        for monitor in monitors {
            changed |= monitor.lock().unwrap().poll(now);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::mock::Mocks;
    use crate::services::OscValue;

    const FILTER: &str = "127.0.0.1/channel/2/mixer/audio/volume";

    fn peaks_at(dbfs: f64) -> Vec<OscValue> {
        let value = (10f64.powf(dbfs / 20.0) * i32::MAX as f64) as i32;
        vec![OscValue::Int(value), OscValue::Int(value)]
    }

    // difference: preview/meters-loudness-polled-not-timer-driven
    #[test]
    fn readings_wait_for_the_poll() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.server_config.set_ndi_outputs("Main", &[None, None]);
        let monitors = LoudnessMonitors::new(mocks.services());
        let monitor = monitors.for_channel("Main", 2);
        let mut m = monitor.lock().unwrap();
        let t = 1_000_000;
        m.start(t);
        for _ in 0..250 {
            mocks.osc.send(FILTER, peaks_at(-23.0));
        }
        let _ = t;
        assert!(
            !loudness::is_reading(m.integrated()),
            "nothing runs on its own: the queue waits"
        );
        let mut t = t;
        for _ in 0..250 {
            mocks.osc.send(FILTER, peaks_at(-23.0));
            m.poll(t);
            t += 20;
        }
        assert!(loudness::is_reading(m.integrated()));
    }

    #[test]
    fn a_channel_with_no_ndi_output_is_estimated_from_osc_and_says_so() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.server_config.set_ndi_outputs("Main", &[None, None]);
        let monitors = LoudnessMonitors::new(mocks.services());
        let monitor = monitors.for_channel("Main", 2);
        let mut m = monitor.lock().unwrap();

        let mut t = 1_000_000;
        m.start(t);
        assert_eq!(
            mocks.osc.filters(),
            vec![FILTER],
            "it listens where the audio meters listen"
        );
        assert!(
            mocks.ndi.opened().is_empty(),
            "NDI is never started for a channel that does not declare it"
        );

        for _ in 0..250 {
            mocks.osc.send(FILTER, peaks_at(-23.0));
            m.poll(t);
            t += 20;
        }
        assert!(!m.measured());
        assert!(
            (m.short_term(t) - (-23.69)).abs() < 0.1,
            "steady peaks at -23 dBFS read about -23.7 ({})",
            m.short_term(t)
        );
        assert!((m.integrated() - (-23.69)).abs() < 0.1);
        assert!(
            !loudness::is_reading(m.momentary()),
            "an estimate has no momentary reading"
        );
        assert_eq!(
            m.source_text(),
            "Estimate from OSC peaks (no NDI output on this channel) - reads high on speech"
        );

        m.reset();
        assert!(
            !loudness::is_reading(m.integrated()),
            "a reset starts the integrated reading again"
        );
    }

    #[test]
    fn a_declared_ndi_output_is_measured_once_found_and_given_up_after_five_silent_seconds() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1"), Some("Channel 2")]);
        let monitors = LoudnessMonitors::new(mocks.services());
        let monitor = monitors.for_channel("Main", 2);
        let mut m = monitor.lock().unwrap();

        let mut t = 1_000_000;
        m.start(t);
        assert!(mocks.ndi.opened().is_empty(), "nothing on the network yet");
        assert_eq!(
            m.source_text(),
            "Estimate from OSC peaks - NDI output declared but not found yet"
        );

        // Discovery finds it; the monitor looks again ten seconds after its last look.
        mocks
            .ndi
            .set_sources(&["PLAYOUT (Channel 1)", "PLAYOUT (channel 2)"]);
        t += 9_000;
        m.poll(t);
        assert!(
            mocks.ndi.opened().is_empty(),
            "not before the ten seconds are up"
        );
        t += 1_500;
        m.poll(t);
        let opened = mocks.ndi.opened();
        assert_eq!(opened.len(), 1);
        assert_eq!(
            opened[0].source, "PLAYOUT (channel 2)",
            "this channel's output, by the name in brackets"
        );
        assert!(
            opened[0].muted && opened[0].loudness && opened[0].bandwidth == NdiBandwidth::AudioOnly,
            "audio only, played nowhere"
        );

        mocks.ndi.send(
            "PLAYOUT (channel 2)",
            NdiEvent::Loudness {
                momentary: -20.0,
                short_term: -22.0,
                integrated: -23.0,
            },
        );
        t += 100;
        m.poll(t);
        assert!(m.measured());
        assert_eq!(
            (m.momentary(), m.short_term(t), m.integrated()),
            (-20.0, -22.0, -23.0)
        );
        assert_eq!(m.source_text(), "R128 from NDI (PLAYOUT (channel 2))");

        m.reset();
        assert!(!loudness::is_reading(m.integrated()));
        assert_eq!(
            mocks.ndi.receivers.lock().unwrap()[0]
                .state
                .loudness_resets
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );

        // Its audio stops.
        t += 5_300;
        m.poll(t);
        assert!(
            !m.measured(),
            "after five seconds without NDI audio it is an estimate again"
        );
        assert!(mocks.ndi.receivers.lock().unwrap()[0]
            .state
            .stopped
            .load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn a_safe_start_never_starts_ndi() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1")]);
        mocks.ndi.set_sources(&["PLAYOUT (Channel 1)"]);
        let mut services = mocks.services();
        services.safe_start = true;
        let monitors = LoudnessMonitors::new(services);
        let monitor = monitors.for_channel("Main", 1);
        monitor.lock().unwrap().start(1_000);
        monitors.poll(20_000);
        assert!(mocks.ndi.opened().is_empty());
    }

    #[test]
    fn monitors_are_kept_and_listed_once_started() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let monitors = LoudnessMonitors::new(mocks.services());
        let a = monitors.for_channel("Main", 2);
        let b = monitors.for_channel("Main", 2);
        assert!(Arc::ptr_eq(&a, &b), "one per server channel, kept");
        monitors.for_channel("Main", 1);
        monitors.for_channel("Backup", 1).lock().unwrap().start(0);
        a.lock().unwrap().start(0);

        let started: Vec<(String, i32)> = monitors
            .started()
            .iter()
            .map(|m| {
                let m = m.lock().unwrap();
                (m.server().to_string(), m.channel())
            })
            .collect();
        assert_eq!(
            started,
            vec![("Backup".to_string(), 1), ("Main".to_string(), 2)],
            "only those started, by server then channel"
        );
    }

    #[test]
    fn a_server_added_after_start_is_subscribed_to_on_the_next_tick() {
        let mocks = Mocks::default();
        let monitors = LoudnessMonitors::new(mocks.services());
        let monitor = monitors.for_channel("Main", 2);
        monitor.lock().unwrap().start(0);
        assert!(mocks.osc.filters().is_empty());

        mocks.devices.add("Main", 2, true);
        monitors.poll(300);
        assert_eq!(mocks.osc.filters(), vec![FILTER]);
    }
}
