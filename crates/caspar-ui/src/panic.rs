//! The double-Esc panic clear (`MainWindow::panicClearAll`) on the running
//! client: every channel of every connected server is cleared, except the
//! channels the device manager holds locked.

use caspar_core::ClientCore;

use crate::shell::{PanicTarget, Shell};

/// The servers as `panicClearAll` walks them: the device manager's models in
/// its order, whether each one's connection is up, and its channel count.
pub fn targets(core: &ClientCore) -> Vec<PanicTarget> {
    core.devices
        .device_models()
        .into_iter()
        .map(|model| PanicTarget {
            connected: core
                .devices
                .device_by_name(&model.name)
                .is_some_and(|device| device.is_connected()),
            channels: model.channels,
            name: model.name,
        })
        .collect()
}

/// One Esc of the panic, at `now_ms` on the window's clock, against the
/// running client: the first arms it; the second, inside the window, writes
/// `CLEAR <channel>` to every channel that is not locked (per server, on
/// every server or timed) and puts the "PANIC: ..." line in the status bar.
/// Returns the channels cleared as (server, channel).
pub fn panic_clear_all(shell: &mut Shell, now_ms: u64, core: &ClientCore) -> Vec<(String, i32)> {
    let targets = targets(core);
    let devices = &core.devices;
    let cleared = shell.panic(now_ms, &targets, &|server, channel| {
        devices.is_channel_locked(server, channel)
    });
    for (server, channel) in &cleared {
        if let Some(device) = devices.device_by_name(server) {
            device.write(&caspar_amcp::commands::clear_channel(*channel));
        }
    }
    cleared
}
