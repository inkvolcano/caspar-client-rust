//! Beeps and window attention (work item 428, docs/parity/attention.md).
//!
//! The rules and the queue are `caspar_common::attention`: message boxes
//! queue their sound as they appear, [`pump`] adds "MenuPopup" for every menu
//! that opened this frame and plays what was queued, through
//! `caspar_screens::sound` (Windows only, as Qt).

use caspar_common::attention;

/// Once a frame, after everything is drawn.
pub fn pump(ctx: &eframe::egui::Context) {
    attention::watch_menus(ctx);
    for sound in attention::take_sounds(ctx) {
        caspar_screens::sound::play_system_sound(sound.alias());
    }
}
