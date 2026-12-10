//! A GPI box on a serial port: caspar-gpi's state machine fed any bytes the
//! box might send, cut into the four-byte frames the driver reads, between
//! setup calls, triggers, timeouts and I/O errors from the client side.
//!
//! Besides "no panic": only one write is ever outstanding, as the driver
//! relies on.
#![no_main]

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_gpi::engine::{Action, CountKind, Engine};
use caspar_gpi::Voltage;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut engine = Engine::new();
    let mut now = Instant::now();
    let mut handles = Vec::new();
    let mut writing = false;
    let mut open = false;
    let mut opening = false;
    engine.start();
    let mut bytes = data.iter().copied();
    while let Some(op) = bytes.next() {
        let arg = bytes.next().unwrap_or(0);
        let port = i32::from(arg % 12) - 1;
        let level = if arg & 0x80 != 0 {
            Voltage::High
        } else {
            Voltage::Low
        };
        match op % 16 {
            0 => {
                if opening {
                    engine.opened(now);
                    opening = false;
                    open = true;
                }
            }
            1 => {
                if opening {
                    engine.open_failed(now);
                    opening = false;
                }
            }
            2 => {
                // A frame from the box.
                let b2 = bytes.next().unwrap_or(b'1');
                if open {
                    engine.frame_received([arg, b2, b'\r', b'\n']);
                }
            }
            3 => {
                if writing {
                    engine.write_done(now);
                    writing = false;
                }
            }
            4 => {
                if open {
                    engine.io_error(now);
                }
            }
            5 => {
                if let Some(deadline) = engine.next_deadline() {
                    now = now.max(deadline);
                    engine.handle_timeout(now);
                }
            }
            6 => now += Duration::from_millis(u64::from(arg) * 20),
            7 => engine.setup_gpi_pulse(port, level),
            8 => engine.setup_gpi_tally(port, level),
            9 => engine.stop_gpi(port),
            10 => {
                let writer = Arc::new(());
                let handle = Arc::new(());
                let id = handles.len() as u64;
                engine.setup_gpo_pulse(
                    id,
                    port,
                    level,
                    Duration::from_millis(u64::from(arg)),
                    writer,
                    Arc::downgrade(&handle),
                );
                handles.push(Some(handle));
            }
            11 => {
                let writer = Arc::new(());
                let handle = Arc::new(());
                let id = handles.len() as u64;
                engine.setup_gpo_switch(id, port, level, writer, Arc::downgrade(&handle));
                handles.push(Some(handle));
            }
            12 => engine.fire(u64::from(arg) % (handles.len() as u64 + 1)),
            13 => engine.switch_set(u64::from(arg) % (handles.len() as u64 + 1), arg & 1 == 1),
            14 => {
                let _ = engine.request_count(if arg & 1 == 0 {
                    CountKind::Gpi
                } else {
                    CountKind::Gpo
                });
            }
            _ => {
                // The caller drops a handle.
                if let Some(slot) = handles.get_mut(usize::from(arg)) {
                    *slot = None;
                }
            }
        }
        while let Some(action) = engine.poll_action() {
            match action {
                Action::Write(_) => {
                    assert!(open, "a write on a closed port");
                    assert!(!writing, "a second write while one is outstanding");
                    writing = true;
                }
                Action::Close => {
                    open = false;
                    writing = false;
                }
                Action::Open => {
                    assert!(!open, "open while the port is open");
                    opening = true;
                }
                Action::Event(_) | Action::CountKnown(..) => {}
            }
        }
        let _ = engine.state();
    }
});
