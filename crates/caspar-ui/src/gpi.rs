//! The GPI box in the shell: what `MainWindow`, `RundownWidget` and every
//! `RundownTreeWidget` do with `GpiManager`.
//!
//! * At startup (`Main.cpp`) the box is opened on the serial port Settings
//!   names: [`ShellGpi::start`].
//! * A pulse on a GPI input runs the action bound to that input on the
//!   current item of **every** open rundown, primary and secondary tabs
//!   alike, because each `RundownTreeWidget` connects to `gpiTriggered`
//!   itself: [`ShellGpi::frame`]. Items without "Allow GPI" ignore it (the
//!   rundown checks that).
//! * The settings dialog's GPI tab sets ports up, reopens the box and
//!   rebinds inputs through [`ShellGpi::handle`] and
//!   [`ShellGpi::binding_changed`].
//! * A GPI Output item pulses its GPO port when the rundown runs it:
//!   [`ShellGpi::execute_output`] for an `Effect::Execute` on such an item,
//!   and [`ShellGpi::poll_outputs`] each frame for delayed pulses.
//! * Every item showing a GPI icon redraws it on a connection change:
//!   [`ShellGpi::is_connected`].

use std::sync::Arc;

use caspar_core::interfaces::Store;
use caspar_core::{GpiHandle, GpiOutputFields, GpiOutputs, GpiRuntime, GpiUpdate};
use caspar_rundown::playout_engine::Host;
use caspar_rundown::{ActionSource, Rundown, RundownCommand, RundownId};

pub use caspar_core::gpi_runtime::GpiBindings;
pub use caspar_rundown::tree::ItemId;

/// The database's `PlayoutType` (what GPI bindings store) as the rundown's.
/// Both carry the original's `QEvent::User + n` values.
pub fn rundown_playout(playout: caspar_db::PlayoutType) -> caspar_rundown::PlayoutType {
    use caspar_db::PlayoutType as Db;
    use caspar_rundown::PlayoutType as Rd;
    match playout {
        Db::Stop => Rd::Stop,
        Db::Play => Rd::Play,
        Db::PlayNow => Rd::PlayNow,
        Db::PauseResume => Rd::PauseResume,
        Db::Load => Rd::Load,
        Db::Next => Rd::Next,
        Db::Update => Rd::Update,
        Db::Invoke => Rd::Invoke,
        Db::Preview => Rd::Preview,
        Db::Clear => Rd::Clear,
        Db::ClearVideoLayer => Rd::ClearVideoLayer,
        Db::ClearChannel => Rd::ClearChannel,
    }
}

/// The rundown's `PlayoutType` as the database's, for a GPI Output item run
/// by the rundown.
pub fn db_playout(playout: caspar_rundown::PlayoutType) -> caspar_db::PlayoutType {
    caspar_db::PlayoutType::ALL
        .into_iter()
        .find(|&candidate| rundown_playout(candidate) == playout)
        .expect("both enums list the same twelve actions")
}

/// A GPI Output item: which rundown, which row.
pub type OutputKey = (RundownId, ItemId);

/// The shell's GPI state.
pub struct ShellGpi {
    runtime: GpiRuntime,
    outputs: GpiOutputs<OutputKey>,
    binding_changes: usize,
}

impl ShellGpi {
    /// Wrap a runtime (the real one from [`ShellGpi::start`], or one wired
    /// to a fake device).
    pub fn new(runtime: GpiRuntime) -> Self {
        Self {
            runtime,
            outputs: GpiOutputs::new(),
            binding_changes: 0,
        }
    }

    /// `GpiManager::getInstance().initialize()`: open the box on `runtime`.
    pub fn start(runtime: &tokio::runtime::Handle, database: Arc<caspar_db::Database>) -> Self {
        Self::new(GpiRuntime::start_real(runtime, database))
    }

    /// [`start`](Self::start) with any store and serial port opener.
    pub fn start_with(
        runtime: &tokio::runtime::Handle,
        database: Arc<dyn Store>,
        opener: Arc<dyn caspar_gpi::SerialOpener>,
    ) -> Self {
        Self::new(GpiRuntime::start(runtime, database, opener))
    }

    /// For the settings dialog: `setup_gpi_port`, `setup_gpo_port`,
    /// `reinitialize`.
    pub fn handle(&self) -> GpiHandle {
        self.runtime.handle()
    }

    /// `isConnected()`, for the GPI icon on items with "Allow GPI" and the
    /// "disconnected" label of GPI Output items.
    pub fn is_connected(&self) -> bool {
        self.runtime.is_connected()
    }

    /// `SettingsDialog::gpiBindingChanged` → `RundownWidget::gpiBindingChanged`.
    pub fn binding_changed(&mut self, port: i32, action: caspar_db::PlayoutType) {
        self.binding_changes += 1;
        self.runtime.binding_changed(port, action);
    }

    /// How many `gpiBindingChanged` calls arrived, including those that
    /// left the binding as it was (a new edge on the same action).
    pub fn binding_changes(&self) -> usize {
        self.binding_changes
    }

    /// What each GPI port triggers.
    pub fn bindings(&self) -> &GpiBindings {
        self.runtime.bindings()
    }

    /// What the box reported since the last call (pulses already mapped to
    /// their bound action). Call it once per frame, then hand the pulses to
    /// the open rundowns with [`deliver`](Self::deliver).
    pub fn pump(&mut self) -> Vec<GpiUpdate> {
        self.runtime.pump()
    }

    /// Deliver the pulses among `updates` to every open rundown, as
    /// `gpiPortTriggered` does (`executeCommand(binding, GpiPulse, nullptr,
    /// true)`). `preview_redirect` is `shouldPreviewRedirect()` (the PVW
    /// toggle or the preview modifier key).
    pub fn deliver<'a, C: RundownCommand + 'a>(
        updates: &[GpiUpdate],
        rundowns: impl IntoIterator<Item = &'a mut Rundown<C>>,
        host: &dyn Host,
        preview_redirect: bool,
    ) {
        let pulses: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                GpiUpdate::Pulse { playout, .. } => Some(rundown_playout(*playout)),
                GpiUpdate::ConnectionStateChanged(_) => None,
            })
            .collect();
        if pulses.is_empty() {
            return;
        }
        for rundown in rundowns {
            for &playout in &pulses {
                rundown.execute_command(
                    host,
                    playout,
                    ActionSource::GpiPulse,
                    None,
                    preview_redirect,
                );
            }
        }
    }

    /// [`pump`](Self::pump) and [`deliver`](Self::deliver) in one. Returns
    /// what happened, connection changes included, so the caller can redraw
    /// the GPI icons.
    pub fn frame<'a, C: RundownCommand + 'a>(
        &mut self,
        rundowns: impl IntoIterator<Item = &'a mut Rundown<C>>,
        host: &dyn Host,
        preview_redirect: bool,
    ) -> Vec<GpiUpdate> {
        let updates = self.pump();
        Self::deliver(&updates, rundowns, host, preview_redirect);
        updates
    }

    /// `RundownGpiOutputWidget::executeCommand` for an `Effect::Execute` the
    /// rundown produced on a GPI Output item. `delay_type_setting` is the
    /// `DelayType` setting. Returns true when the item pulsed now (mark it
    /// used if "Mark used items" is on).
    pub fn execute_output(
        &mut self,
        key: OutputKey,
        fields: &GpiOutputFields,
        playout: caspar_rundown::PlayoutType,
        delay_type_setting: &str,
        now_ms: u64,
    ) -> bool {
        let gpi = self.runtime.handle();
        self.outputs.execute(
            key,
            fields,
            db_playout(playout),
            &gpi,
            delay_type_setting,
            now_ms,
        )
    }

    /// Fire the delayed GPI Output pulses that are due. `fields_of` gives
    /// an item's fields now, or `None` if it was deleted. Returns the items
    /// that pulsed.
    pub fn poll_outputs(
        &mut self,
        now_ms: u64,
        fields_of: impl FnMut(OutputKey) -> Option<GpiOutputFields>,
    ) -> Vec<OutputKey> {
        let gpi = self.runtime.handle();
        self.outputs.poll(now_ms, &gpi, fields_of)
    }

    /// When the next delayed pulse is due, to ask egui for a repaint then.
    pub fn next_output_deadline(&self) -> Option<u64> {
        self.outputs.next_deadline()
    }

    /// A GPI Output item was deleted or its rundown closed.
    pub fn remove_output(&mut self, key: OutputKey) {
        self.outputs.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_playout_enums_agree() {
        for playout in caspar_db::PlayoutType::ALL {
            let rundown = rundown_playout(playout);
            assert_eq!(rundown as i32, playout as i32);
            assert_eq!(db_playout(rundown), playout);
        }
    }
}
