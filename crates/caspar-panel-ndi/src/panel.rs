//! The NDI panel without drawing (`NdiPanelWidget`): starting NDI, the grid
//! of viewers, the saved configuration and the menu actions.

use std::time::Instant;

use crate::backend::NdiBackend;
use crate::config::{self, keys, ConfigStore};
use crate::viewer::NdiViewer;

/// The panel's id in the layout and the registry.
pub const PANEL_ID: &str = "NDI";

/// Where the runtime can be downloaded (the link in [`Notice::RuntimeMissing`]).
pub const RUNTIME_URL: &str = "https://ndi.video/for-developers/ndi-sdk/";

/// `NdiPanelWidget::startNdi`'s label in a safe start.
const SAFE_START_HTML: &str = "<div style='color: #ccc; text-align: center; padding: 20px;'><b>NDI is off for this safe start.</b><br><br>Start the client normally to have it back.</div>";

/// `NdiPanelWidget::startNdi`'s label when `NdiManager::initialize()` fails.
const RUNTIME_MISSING_HTML: &str = "<div style='color: #ccc; text-align: center; padding: 20px;'><b>NDI Runtime not installed</b><br><br>Download the free NDI Runtime from:<br><a href='https://ndi.video/for-developers/ndi-sdk/' style='color: #6af;'>ndi.video/for-developers/ndi-sdk/</a></div>";

/// What the panel shows instead of the grid when NDI does not start. The
/// C++ puts these in a rich-text label; the parts are kept here word for word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// A safe start leaves NDI off.
    SafeStart,
    /// `NdiManager::initialize()` failed: no runtime, or it would not start.
    RuntimeMissing,
}

impl Notice {
    /// The bold first line.
    pub fn title(self) -> &'static str {
        match self {
            Notice::SafeStart => "NDI is off for this safe start.",
            Notice::RuntimeMissing => "NDI Runtime not installed",
        }
    }

    /// The text after the blank line.
    pub fn body(self) -> &'static str {
        match self {
            Notice::SafeStart => "Start the client normally to have it back.",
            Notice::RuntimeMissing => "Download the free NDI Runtime from:",
        }
    }

    /// The link under the body: (shown text, target).
    pub fn link(self) -> Option<(&'static str, &'static str)> {
        match self {
            Notice::SafeStart => None,
            Notice::RuntimeMissing => Some(("ndi.video/for-developers/ndi-sdk/", RUNTIME_URL)),
        }
    }

    /// The label's text as the C++ sets it (`Qt::RichText`), word for
    /// word. The panel draws it from [`title`](Self::title),
    /// [`body`](Self::body) and [`link`](Self::link), which are its parts.
    pub fn rich_text(self) -> &'static str {
        match self {
            Notice::SafeStart => SAFE_START_HTML,
            Notice::RuntimeMissing => RUNTIME_MISSING_HTML,
        }
    }
}

/// What the shell has to do after the panel ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelRequests {
    /// The panel is spanned and was collapsed or expanded: only a layout
    /// rebuild can resize its row (`fireRebuildLayout`).
    pub rebuild_layout: bool,
}

/// The NDI panel's state: the viewer grid, its layout and the saved configuration (`NdiPanelWidget`), without drawing.
pub struct NdiPanel {
    backend: Box<dyn NdiBackend>,
    safe_start: bool,
    started: bool,
    available: bool,
    notice: Option<Notice>,
    viewers: Vec<NdiViewer>,
    output_count: i32,
    cols: i32,
    rows: i32,
    pending: Vec<(String, bool)>,
    collapsed: bool,
}

impl NdiPanel {
    /// Built with the window, but NDI is not touched until [`start`](Self::start)
    /// (the C++ starts it on the panel's first `showEvent`).
    pub fn new(backend: Box<dyn NdiBackend>, safe_start: bool, config: &dyn ConfigStore) -> Self {
        Self {
            backend,
            safe_start,
            started: false,
            available: false,
            notice: None,
            viewers: Vec::new(),
            output_count: 1,
            cols: 1,
            rows: 1,
            pending: Vec::new(),
            collapsed: config.get(keys::COLLAPSED) == "true",
        }
    }

    /// Whether [`start`](Self::start) has run.
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Whether NDI started (`ndiAvailable`).
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// What is shown instead of the grid, if anything.
    pub fn notice(&self) -> Option<Notice> {
        self.notice
    }

    /// The viewers, one per tile.
    pub fn viewers(&self) -> &[NdiViewer] {
        &self.viewers
    }

    /// The viewer in tile `index`, if there is one.
    pub fn viewer_mut(&mut self, index: usize) -> Option<&mut NdiViewer> {
        self.viewers.get_mut(index)
    }

    /// `outputCount`.
    pub fn output_count(&self) -> i32 {
        self.output_count
    }

    /// (columns, rows).
    pub fn grid(&self) -> (i32, i32) {
        (self.cols, self.rows)
    }

    /// Whether the panel is collapsed to its title bar.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// Tiles still waiting for their source to be discovered.
    pub fn pending(&self) -> &[(String, bool)] {
        &self.pending
    }

    /// Where receivers and sources come from.
    pub fn backend(&mut self) -> &mut dyn NdiBackend {
        self.backend.as_mut()
    }

    /// The viewers placed in the grid, with their cell, in the order the C++
    /// adds them. Viewers past `cols * rows` are not placed (but keep running).
    pub fn placements(&self) -> Vec<(usize, i32, i32)> {
        let mut out = Vec::new();
        let mut idx = 0;
        for r in 0..self.rows {
            for c in 0..self.cols {
                if idx >= self.viewers.len() {
                    return out;
                }
                out.push((idx, r, c));
                idx += 1;
            }
        }
        out
    }

    /// `startNdi`: once only.
    pub fn start(&mut self, config: &mut dyn ConfigStore, now: Instant) {
        if self.started {
            return;
        }
        self.started = true;

        if self.safe_start {
            self.notice = Some(Notice::SafeStart);
            return;
        }

        self.available = self.backend.initialize();
        if !self.available {
            self.notice = Some(Notice::RuntimeMissing);
            return;
        }

        self.restore_config(config);
        self.rebuild_grid(config, now);
        // The first build almost always runs before discovery has found
        // anything; a saved tile is filled when its source turns up.
        self.apply_pending_assignments(config, now);
    }

    /// Per frame: discovery news, receiver events, the overlay timers.
    /// `areas[i]` is the size viewer `i` is shown at.
    pub fn update(&mut self, config: &mut dyn ConfigStore, now: Instant, areas: &[(i32, i32)]) {
        if !self.available {
            return;
        }
        if self.backend.sources_changed() {
            self.apply_pending_assignments(config, now);
        }
        for (i, viewer) in self.viewers.iter_mut().enumerate() {
            viewer.poll(now, areas.get(i).copied().unwrap_or((0, 0)));
            viewer.tick(now);
        }
    }

    /// `restoreConfig`.
    fn restore_config(&mut self, config: &dyn ConfigStore) {
        let restored = config::restore(config);
        self.output_count = restored.output_count;
        self.cols = restored.cols;
        self.rows = restored.rows;
        self.pending = restored.assignments;
    }

    fn tiles(&self) -> Vec<(String, bool)> {
        self.viewers
            .iter()
            .map(|v| (v.source_name().to_string(), v.is_muted()))
            .collect()
    }

    /// `saveConfig`.
    fn save_config(&self, config: &mut dyn ConfigStore) {
        config::save(
            config,
            self.output_count,
            self.cols,
            self.rows,
            &self.tiles(),
        );
    }

    /// `rebuildGrid`.
    fn rebuild_grid(&mut self, config: &mut dyn ConfigStore, now: Instant) {
        if !self.available {
            return;
        }

        // Carry the live assignments across; at startup there are none, and
        // the set restored from the last session stands in.
        let mut saved = self.tiles();
        if saved.is_empty() {
            saved = self.pending.clone();
        }

        // Dropping a viewer stops its receiver.
        self.viewers.clear();
        for _ in 0..self.output_count {
            let mut viewer = NdiViewer::new();
            viewer.set_label_auto_hide(true, now);
            self.viewers.push(viewer);
        }

        let sources = self.backend.sources();
        for (i, (name, muted)) in saved
            .iter()
            .enumerate()
            .take(saved.len().min(self.viewers.len()))
        {
            if !name.is_empty() {
                if let Some(source) = sources.iter().find(|s| &s.name == name) {
                    self.viewers[i].connect_to_source(self.backend.as_mut(), source.clone(), now);
                    self.save_config(config);
                }
            }
            self.viewers[i].set_muted(*muted);
        }

        self.apply_performance_settings(config, now);
    }

    /// `applyPerformanceSettings`.
    pub fn apply_performance_settings(&mut self, config: &mut dyn ConfigStore, now: Instant) {
        let performance = config::performance(config);
        for i in 0..self.viewers.len() {
            let reconnected =
                self.viewers[i].set_bandwidth(self.backend.as_mut(), performance.bandwidth, now);
            if reconnected {
                self.save_config(config);
            }
            self.viewers[i].set_fps_limit(performance.fps_limit);
            self.viewers[i].set_scaling_quality(performance.scaling);
        }
    }

    /// `applyLayout`: the shape only; drawing places the viewers.
    fn apply_layout(&mut self, cols: i32, rows: i32) {
        self.cols = cols;
        self.rows = rows;
    }

    /// `applyPendingAssignments`: called again on every discovery until each
    /// tile it can fill has been filled.
    pub fn apply_pending_assignments(&mut self, config: &mut dyn ConfigStore, now: Instant) {
        if self.pending.is_empty() {
            return;
        }
        let sources = self.backend.sources();
        let mut any_left = false;
        let n = self.pending.len().min(self.viewers.len());
        for i in 0..n {
            let wanted = self.pending[i].0.clone();
            if wanted.is_empty() {
                continue;
            }
            // Never take a tile the operator has already filled by hand.
            if !self.viewers[i].source_name().is_empty() {
                self.pending[i].0.clear();
                continue;
            }
            match sources.iter().find(|s| s.name == wanted) {
                Some(source) => {
                    self.viewers[i].connect_to_source(self.backend.as_mut(), source.clone(), now);
                    self.save_config(config);
                    self.viewers[i].set_muted(self.pending[i].1);
                    self.pending[i].0.clear();
                }
                None => any_left = true,
            }
        }
        if !any_left {
            self.pending.clear();
        }
    }

    /// `setOutputCount` (Outputs menu, or Settings).
    pub fn set_output_count(&mut self, count: i32, config: &mut dyn ConfigStore, now: Instant) {
        let count = config::bound_count(count);
        if count == self.output_count {
            return;
        }
        self.output_count = count;
        let (cols, rows) = config::default_layout_for_count(count);
        self.cols = cols;
        self.rows = rows;
        self.rebuild_grid(config, now);
        self.save_config(config);
    }

    /// Layout menu: `layoutSelected`.
    pub fn select_layout(&mut self, cols: i32, rows: i32, config: &mut dyn ConfigStore) {
        self.apply_layout(cols, rows);
        self.save_config(config);
    }

    /// The Layout menu's entries: (columns, rows, checked).
    pub fn layout_menu(&self) -> Vec<(i32, i32, bool)> {
        config::valid_layouts_for_count(self.output_count)
            .into_iter()
            .map(|(c, r)| (c, r, c == self.cols && r == self.rows))
            .collect()
    }

    /// Mutes every viewer and saves the configuration.
    pub fn mute_all(&mut self, config: &mut dyn ConfigStore) {
        for v in &mut self.viewers {
            v.set_muted(true);
        }
        self.save_config(config);
    }

    /// Unmutes every viewer and saves the configuration.
    pub fn unmute_all(&mut self, config: &mut dyn ConfigStore) {
        for v in &mut self.viewers {
            v.set_muted(false);
        }
        self.save_config(config);
    }

    /// A Quality submenu choice: write the row, then apply all three.
    pub fn set_quality(
        &mut self,
        key: &str,
        value: &str,
        config: &mut dyn ConfigStore,
        now: Instant,
    ) {
        config.set(key, value);
        self.apply_performance_settings(config, now);
    }

    /// A viewer's Set Source choice.
    pub fn connect_viewer(
        &mut self,
        index: usize,
        source: caspar_ndi::NdiSourceInfo,
        config: &mut dyn ConfigStore,
        now: Instant,
    ) {
        if let Some(viewer) = self.viewers.get_mut(index) {
            viewer.connect_to_source(self.backend.as_mut(), source, now);
            self.save_config(config);
        }
    }

    /// A viewer's Disconnect.
    pub fn disconnect_viewer(&mut self, index: usize, config: &mut dyn ConfigStore, now: Instant) {
        if let Some(viewer) = self.viewers.get_mut(index) {
            viewer.disconnect_source(now);
            self.save_config(config);
        }
    }

    /// A viewer's Mute toggle. The C++ does not save here: the tile's mute
    /// reaches the database with the next save.
    pub fn set_viewer_muted(&mut self, index: usize, muted: bool) {
        if let Some(viewer) = self.viewers.get_mut(index) {
            viewer.set_muted(muted);
        }
    }

    /// The Collapse / Expand entry's text.
    pub fn collapse_label(&self) -> &'static str {
        if self.collapsed {
            "Expand"
        } else {
            "Collapse"
        }
    }

    /// `toggleExpandCollapse` with `PanelHelper::setPanelCollapsed`.
    pub fn toggle_collapsed(&mut self, config: &mut dyn ConfigStore) -> PanelRequests {
        self.collapsed = !self.collapsed;
        config.set(keys::COLLAPSED, if self.collapsed { "true" } else { "" });
        PanelRequests {
            rebuild_layout: !config.get(&format!("PanelSpan_{PANEL_ID}")).is_empty(),
        }
    }
}
