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
    let before = live_heap_bytes();
    window.command(Command::WhatsNew);
    window.frames(5);
    assert!(window.shows("Don't show on startup"));
    let open = live_heap_bytes() - before;
    assert!(
        open < 16 * 1024 * 1024,
        "What's New holds {} KiB while open",
        open / 1024
    );
    assert!(window.click_text("OK"));
    window.frames(5);
    assert!(!window.shows("Don't show on startup"));
    let closed = live_heap_bytes() - before;
    eprintln!("open: +{} KiB, closed: +{} KiB", open / 1024, closed / 1024);
    // The font atlas keeps the glyphs it rasterized (about 2.5 MB in a
    // release build, 4.5 in a debug one); the text layouts go.
    assert!(
        closed < 8 * 1024 * 1024,
        "+{} KiB once closed",
        closed / 1024
    );
}
