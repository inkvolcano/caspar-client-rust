//! `OscThread::run`'s backstop lines (docs/log-messages.md).

use caspar_log::capture;
use caspar_osc::listener::osc_thread;

#[tokio::test(flavor = "current_thread")]
async fn a_panic_in_the_listener_ends_it_with_the_original_line() {
    capture::start();
    osc_thread(async { panic!("malformed bundle") }).await;
    osc_thread(async { std::panic::panic_any(42_u8) }).await;
    osc_thread(async {}).await;
    assert_eq!(
        capture::taken(),
        [
            "[D] OSC thread stopped on an unhandled exception: malformed bundle",
            "[D] OSC thread stopped on an unknown exception",
        ]
    );
}
