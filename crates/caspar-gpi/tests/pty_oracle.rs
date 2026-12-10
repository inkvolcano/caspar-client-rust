//! Runs the script of oracle/gpi/gpi_oracle.cpp against the Rust port: a
//! scripted GPI box on a pseudo-terminal, the device opening the pty's slave
//! as a real serial port. The transcript must match oracle/gpi/golden.txt,
//! which the compiled original produced.
#![cfg(target_os = "linux")]

use std::ffi::CStr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use caspar_gpi::{DeviceEvent, SerialPortDevice, Voltage};

#[derive(Default)]
struct Log {
    wire: Vec<String>,
    events: Vec<String>,
    stdout: Vec<String>,
    answering: bool,
    stopping: bool,
}

struct Shared {
    log: Mutex<Log>,
    cv: Condvar,
}

impl Shared {
    fn wait(&self, what: &str, pred: impl Fn(&Log) -> bool) {
        let log = self.log.lock().unwrap();
        let (log, timeout) = self
            .cv
            .wait_timeout_while(log, Duration::from_secs(20), |l| !pred(l))
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "timed out waiting for {what}; wire {:?}, events {:?}",
            log.wire,
            log.events
        );
    }
    fn wait_wire(&self, n: usize) {
        self.wait(&format!("{n} wire frames"), |l| l.wire.len() >= n);
    }
    fn wait_events(&self, n: usize) {
        self.wait(&format!("{n} events"), |l| l.events.len() >= n);
    }
    fn event(&self, line: String) {
        self.log.lock().unwrap().events.push(line);
        self.cv.notify_all();
    }
}

fn box_send(master: i32, two: &str) {
    let b = two.as_bytes();
    let buf = [b[0], b[1], b'\r', b'\n'];
    let n = unsafe { libc::write(master, buf.as_ptr().cast(), 4) };
    assert_eq!(n, 4, "box write {two}: {}", std::io::Error::last_os_error());
}

fn box_thread(master: i32, shared: Arc<Shared>) {
    let mut buf = [0u8; 4];
    let mut have = 0usize;
    loop {
        if shared.log.lock().unwrap().stopping {
            return;
        }
        let n = unsafe { libc::read(master, buf[have..].as_mut_ptr().cast(), 4 - have) };
        if n <= 0 {
            // EIO while the client has the port closed; EAGAIN when idle.
            have = 0;
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        have += n as usize;
        if have < 4 {
            continue;
        }
        have = 0;
        let two = String::from_utf8_lossy(&buf[..2]).into_owned();
        let answer = {
            let mut log = shared.log.lock().unwrap();
            if two != "a?" {
                log.wire.push(two.clone());
            }
            shared.cv.notify_all();
            log.answering
        };
        match two.as_str() {
            "a?" if answer => box_send(master, "a!"),
            "i?" => box_send(master, "i8"),
            "o?" => box_send(master, "o4"),
            _ => {}
        }
    }
}

fn open_pty() -> (i32, String) {
    let mut master = -1;
    let mut slave = -1;
    let mut name = [0 as libc::c_char; 256];
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            name.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    assert_eq!(rc, 0, "openpty");
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        libc::tcgetattr(master, &mut t);
        libc::cfmakeraw(&mut t);
        libc::tcsetattr(master, libc::TCSANOW, &t);
        libc::close(slave);
        let flags = libc::fcntl(master, libc::F_GETFL);
        libc::fcntl(master, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
    let name = unsafe { CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    (master, name)
}

#[test]
fn matches_the_original_over_a_pty() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _guard = rt.enter();
    let shared = Arc::new(Shared {
        log: Mutex::new(Log {
            answering: true,
            ..Log::default()
        }),
        cv: Condvar::new(),
    });
    let (master, name) = open_pty();
    let boxed = {
        let shared = shared.clone();
        std::thread::spawn(move || box_thread(master, shared))
    };

    let (device, mut events) = SerialPortDevice::create(&name, 115200);
    {
        let shared = shared.clone();
        rt.spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    DeviceEvent::Connection(on) => {
                        shared.event(format!("connection {}", u8::from(on)))
                    }
                    DeviceEvent::GpiPulse { port } => shared.event(format!("gpi {port}")),
                    DeviceEvent::GpiTally { port, on } => {
                        shared.event(format!("tally {port} {}", u8::from(on)))
                    }
                    DeviceEvent::UnsubscribedGpi { port } => shared
                        .log
                        .lock()
                        .unwrap()
                        .stdout
                        .push(format!("Unsubsribed GPI event on port {port}")),
                }
            }
        });
    }

    // Step 1: set up before the box has answered.
    let gpo2 = device.setup_gpo_pulse(2, Voltage::Low, 50);
    let gpo3 = device.setup_gpo_pulse(3, Voltage::High, 50);
    device.setup_gpi_pulse(1, Voltage::Low);
    device.setup_gpi_pulse(4, Voltage::High);
    device.setup_gpi_tally(5, Voltage::Low);

    // Step 2: handshake; silence is written again on connect.
    shared.wait_events(2);
    shared.wait_wire(4);

    // Step 3: two queued pulses on 2, then one on 3.
    gpo2.fire().unwrap();
    gpo2.fire().unwrap();
    shared.wait_wire(8);
    gpo3.fire().unwrap();
    shared.wait_wire(10);

    // Step 4: GPI edges and tally levels; 7 is not listened to.
    for f in ["11", "10", "40", "41", "40", "51", "50", "71"] {
        box_send(master, f);
    }
    shared.wait_events(6);

    // Step 5: stop listening on 4.
    device.stop_gpi(4);
    for f in ["41", "40", "51"] {
        box_send(master, f);
    }
    shared.wait_events(7);

    // Step 6: the box stops answering, then comes back.
    shared.log.lock().unwrap().answering = false;
    shared.wait_events(8);
    shared.log.lock().unwrap().answering = true;
    shared.wait_events(9);
    shared.wait_wire(12);

    // Step 7: port counts, asked once each and then known.
    let n = rt.block_on(device.num_gpi_ports());
    shared.event(format!("num_gpi {n}"));
    let n = rt.block_on(device.num_gpo_ports());
    shared.event(format!("num_gpo {n}"));
    let n = rt.block_on(device.num_gpi_ports());
    shared.event(format!("num_gpi {n}"));

    // Step 8: setting a port up again expires the old handle.
    let gpo2b = device.setup_gpo_pulse(2, Voltage::Low, 50);
    std::thread::sleep(Duration::from_millis(200));
    match gpo2.fire() {
        Ok(()) => shared.event("fired".into()),
        Err(_) => shared.event("expired".into()),
    }
    gpo2b.fire().unwrap();
    shared.wait_wire(17);

    rt.block_on(device.shutdown());
    shared.log.lock().unwrap().stopping = true;
    boxed.join().unwrap();

    let log = shared.log.lock().unwrap();
    let mut out = String::from("[wire]\n");
    for line in log.wire.iter() {
        out += &format!("{line}\n");
    }
    out += "[events]\n";
    for line in log.events.iter() {
        out += &format!("{line}\n");
    }
    out += "[stdout]\n";
    for line in log.stdout.iter() {
        out += &format!("{line}\n");
    }
    let golden = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../oracle/gpi/golden.txt"
    ))
    .unwrap();
    assert_eq!(out, golden);
}
