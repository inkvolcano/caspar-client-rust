//! One tile of the grid: a viewer showing one NDI source (`NdiViewerWidget`),
//! without drawing. Times are passed in so the overlay's auto-hide can be
//! tested.

use std::time::{Duration, Instant};

use caspar_ndi::{NdiSourceInfo, ReceiverEvent, RecvBandwidth, TransformationMode, VideoFrame};

use crate::backend::{NdiBackend, ReceiverSettings, RunningReceiver};

/// The overlay hides this long after it appears, in a grid, once connected.
pub const LABEL_HIDE_AFTER: Duration = Duration::from_millis(5000);

/// The overlay's texts.
pub const NO_SOURCE: &str = "No Source";
/// Shown while waiting for the first frame.
pub const CONNECTING: &str = "Connecting...";
/// Shown, in red, when the source stops sending.
pub const SIGNAL_LOST: &str = "Signal Lost";
/// The Set Source menu's only entry when discovery has found nothing.
pub const NO_SOURCES_FOUND: &str = "(No sources found)";

/// The source-name label in the bottom-left corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    /// The text shown.
    pub text: String,
    /// The red error style (`setOverlayStyle(true)`).
    pub signal_lost: bool,
    /// Whether the label is showing.
    pub visible: bool,
}

/// An entry of the Set Source menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEntry {
    /// The source this entry chooses.
    pub source: NdiSourceInfo,
    /// The source this viewer shows has a check mark.
    pub checked: bool,
}

/// One NDI tile (`NdiViewerWidget`): its source, receiver, latest frame and overlay label.
pub struct NdiViewer {
    source: NdiSourceInfo,
    muted: bool,
    connected: bool,
    overlay: Overlay,
    label_auto_hide: bool,
    hide_at: Option<Instant>,
    scaling: TransformationMode,
    bandwidth: RecvBandwidth,
    fps_limit: i32,
    receiver: Option<Box<dyn RunningReceiver>>,
    frame: Option<VideoFrame>,
    frame_serial: u64,
}

impl Default for NdiViewer {
    fn default() -> Self {
        Self::new()
    }
}

impl NdiViewer {
    /// A viewer with no source, showing "No Source".
    pub fn new() -> Self {
        Self {
            source: NdiSourceInfo::default(),
            muted: false,
            connected: false,
            overlay: Overlay {
                text: NO_SOURCE.into(),
                signal_lost: false,
                visible: true,
            },
            label_auto_hide: false,
            hide_at: None,
            scaling: TransformationMode::Smooth,
            bandwidth: RecvBandwidth::Highest,
            fps_limit: 0,
            receiver: None,
            frame: None,
            frame_serial: 0,
        }
    }

    /// `sourceName`: empty when nothing is assigned.
    pub fn source_name(&self) -> &str {
        &self.source.name
    }

    /// Whether sound is off.
    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Whether a frame has arrived from the current source.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The source-name label.
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// Whether a receiver is running.
    pub fn has_receiver(&self) -> bool {
        self.receiver.is_some()
    }

    /// How frames are scaled to the tile.
    pub fn scaling(&self) -> TransformationMode {
        self.scaling
    }

    /// The bandwidth asked of the sender.
    pub fn bandwidth(&self) -> RecvBandwidth {
        self.bandwidth
    }

    /// The frame-rate cap; 0 means none.
    pub fn fps_limit(&self) -> i32 {
        self.fps_limit
    }

    /// The last frame received and a number that changes with each new one.
    pub fn frame(&self) -> Option<(&VideoFrame, u64)> {
        self.frame.as_ref().map(|f| (f, self.frame_serial))
    }

    fn set_overlay(&mut self, text: &str, signal_lost: bool) {
        self.overlay.text = text.to_string();
        self.overlay.signal_lost = signal_lost;
    }

    /// `connectToSource`. Always reports a source change (`sourceChanged`).
    pub fn connect_to_source(
        &mut self,
        backend: &mut dyn NdiBackend,
        source: NdiSourceInfo,
        now: Instant,
    ) {
        self.stop_receiver();
        self.source = source;
        self.connected = false;
        self.set_overlay(CONNECTING, false);
        self.restart_label_hide(now);
        self.start_receiver(backend);
    }

    /// `disconnectSource`. Always reports a source change.
    pub fn disconnect_source(&mut self, now: Instant) {
        self.stop_receiver();
        self.source = NdiSourceInfo::default();
        self.connected = false;
        self.set_overlay(NO_SOURCE, false);
        self.restart_label_hide(now);
        self.frame = None;
    }

    /// `setLabelAutoHide`.
    pub fn set_label_auto_hide(&mut self, enabled: bool, now: Instant) {
        self.label_auto_hide = enabled;
        self.restart_label_hide(now);
    }

    /// Show the overlay and (re)arm the hide countdown; error states stay visible.
    fn restart_label_hide(&mut self, now: Instant) {
        self.overlay.visible = true;
        self.hide_at = None;
        if self.label_auto_hide && self.connected {
            self.hide_at = Some(now + LABEL_HIDE_AFTER);
        }
    }

    /// The hide timer's `timeout`, when it is due.
    pub fn tick(&mut self, now: Instant) {
        if let Some(at) = self.hide_at {
            if now >= at {
                self.hide_at = None;
                if self.label_auto_hide && self.connected {
                    self.overlay.visible = false;
                }
            }
        }
    }

    /// When [`tick`](Self::tick) next has something to do.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.hide_at
    }

    /// `setMuted`.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(receiver) = &self.receiver {
            receiver.controls().set_muted(muted);
        }
    }

    /// `setBandwidth`: fixed when a receiver is made, so a change reconnects.
    /// True when it reconnected (which reports a source change).
    pub fn set_bandwidth(
        &mut self,
        backend: &mut dyn NdiBackend,
        bandwidth: RecvBandwidth,
        now: Instant,
    ) -> bool {
        if self.bandwidth == bandwidth {
            return false;
        }
        self.bandwidth = bandwidth;
        if !self.source.name.is_empty() {
            let source = self.source.clone();
            self.connect_to_source(backend, source, now);
            return true;
        }
        false
    }

    /// `setFpsLimit`.
    pub fn set_fps_limit(&mut self, fps: i32) {
        self.fps_limit = fps;
        if let Some(receiver) = &self.receiver {
            receiver.controls().set_fps_limit(fps);
        }
    }

    /// `setScalingQuality`: used from the next frame on.
    pub fn set_scaling_quality(&mut self, mode: TransformationMode) {
        self.scaling = mode;
    }

    fn start_receiver(&mut self, backend: &mut dyn NdiBackend) {
        if self.source.name.is_empty() {
            return;
        }
        self.receiver = backend.start_receiver(&ReceiverSettings {
            source: self.source.clone(),
            muted: self.muted,
            bandwidth: self.bandwidth,
            fps_limit: self.fps_limit,
        });
    }

    /// `stopReceiver`: events still queued from the old receiver are dropped
    /// with it, so a manual disconnect never shows "Signal Lost".
    fn stop_receiver(&mut self) {
        self.receiver = None;
    }

    /// Handle what the receiver sent since the last call (the queued signal
    /// connections). `area` is the size the frame is shown at, in pixels.
    pub fn poll(&mut self, now: Instant, area: (i32, i32)) {
        let Some(receiver) = self.receiver.as_mut() else {
            return;
        };
        let events = receiver.poll();
        for event in events {
            match event {
                ReceiverEvent::VideoFrame(frame) => self.on_video_frame(frame, now, area),
                ReceiverEvent::ConnectionStateChanged(connected) => {
                    self.on_connection_state_changed(connected, now)
                }
                ReceiverEvent::Loudness { .. } | ReceiverEvent::Finished => {}
            }
        }
    }

    /// `onVideoFrame`.
    pub fn on_video_frame(&mut self, frame: VideoFrame, now: Instant, area: (i32, i32)) {
        if !self.connected {
            self.connected = true;
            let name = self.source.name.clone();
            self.set_overlay(&name, false);
            self.restart_label_hide(now);
        }
        self.frame = Some(frame);
        self.frame_serial += 1;
        if let Some(receiver) = &self.receiver {
            let controls = receiver.controls();
            controls.set_target_size(area.0, area.1);
            controls.set_scaling_mode(self.scaling as i32);
            controls.frame_shown();
        }
    }

    /// `onConnectionStateChanged`: only a loss changes anything; the first
    /// frame is what marks a connection.
    pub fn on_connection_state_changed(&mut self, connected: bool, now: Instant) {
        if !connected {
            self.connected = false;
            self.set_overlay(SIGNAL_LOST, true);
            self.restart_label_hide(now);
        }
    }

    /// `setupSourceMenu`: the sources found, the current one checked. Empty
    /// means the menu shows [`NO_SOURCES_FOUND`], disabled.
    pub fn source_menu(&self, sources: &[NdiSourceInfo]) -> Vec<SourceEntry> {
        sources
            .iter()
            .map(|source| SourceEntry {
                source: source.clone(),
                checked: source.name == self.source.name,
            })
            .collect()
    }
}
