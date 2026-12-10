//! Two different panics in a row on one thread (the on-air engine's, say):
//! the second is not held up while the first one's frames are being named
//! on the reporter thread, which takes 100-400 ms in a debug build. Its own
//! test binary, so nothing else uses the panic hook meanwhile.

use caspar_log::crash;

fn first_fault() {
    panic!("first fault");
}

fn second_fault() {
    panic!("second fault");
}

#[test]
fn a_second_panic_does_not_wait_for_the_first_report() {
    crash::install_with(None);
    let _ = crash::catch("the first", first_fault);
    let started = std::time::Instant::now();
    let _ = crash::catch("the second", second_fault);
    let took = started.elapsed();
    crash::flush();
    assert!(
        took < std::time::Duration::from_millis(50),
        "the second catch took {took:?}"
    );
}
