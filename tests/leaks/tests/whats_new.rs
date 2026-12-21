//! What's New lays out only the part of the change list in view. Laying out
//! all of CHANGES.html every frame held about 54 MB of text layouts for as
//! long as the window was open, and it opens by itself ten seconds after
//! every start until "Don't show on startup" is ticked.

use caspar_leaks::live_heap_bytes;
use caspar_leaks::window::Window;
use caspar_ui::menu::Command;

#[test]
fn whats_new_holds_little_while_open_and_gives_it_back() {
    let mut window = Window::open();
    window.frames(5);
    // The glyph atlas doubles its height when it is full. Whether that falls
    // in here depends on the machine's fonts and on what was drawn before, and
    // one doubling can be 16 MB on its own: it is taken out of the count.
    let atlas = |window: &Window| -> i64 {
        let [width, height] = window.ctx().fonts(|f| f.font_image_resolution());
        (width * height * size_of::<eframe::egui::Color32>()) as i64
    };
    let atlas_before = atlas(&window);
    let before = live_heap_bytes();
    window.command(Command::WhatsNew);
    window.frames(5);
    assert!(window.shows("Don't show on startup"));
    let grown = atlas(&window) - atlas_before;
    let open = live_heap_bytes() - before - grown;
    assert!(
        open < 16 * 1024 * 1024,
        "What's New holds {} KiB while open",
        open / 1024
    );
    assert!(window.click_text("OK"));
    window.frames(5);
    assert!(!window.shows("Don't show on startup"));
    let grown = atlas(&window) - atlas_before;
    let closed = live_heap_bytes() - before - grown;
    eprintln!(
        "open: +{} KiB, closed: +{} KiB, atlas: +{} KiB",
        open / 1024,
        closed / 1024,
        grown / 1024
    );
    // The font atlas keeps the glyphs it rasterized (about 2.5 MB in a
    // release build, 4.5 in a debug one); the text layouts go.
    assert!(
        closed < 8 * 1024 * 1024,
        "+{} KiB once closed",
        closed / 1024
    );
}
