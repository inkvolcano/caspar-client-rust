//! GpiDevice (src/Gpi/GpiDevice.cpp) and the tokio driver, on an in-memory
//! port with tokio's paused clock. No GPI test exists in the C++ tree.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_gpi::serial::OpenFuture;
use caspar_gpi::{GpiDevice, GpiEvent, SerialOpener, SerialPortDevice, TriggerError, Voltage};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc::UnboundedReceiver;

/// Hands out queued in-memory ports; fails to open once they run out.
#[derive(Clone, Default)]
struct Ports(
    Arc<Mutex<VecDeque<DuplexStream>>>,
    Arc<Mutex<Vec<(String, u32)>>>,
);

impl Ports {
    /// Queue a port and return the box's end of it.
    fn add(&self) -> DuplexStream {
        let (ours, theirs) = tokio::io::duplex(64);
        self.0.lock().unwrap().push_back(ours);
        theirs
    }
    fn opened(&self) -> Vec<(String, u32)> {
        self.1.lock().unwrap().clone()
    }
}

impl SerialOpener for Ports {
    fn open<'a>(&'a self, port: &'a str, baud_rate: u32) -> OpenFuture<'a> {
        Box::pin(async move {
            self.1.lock().unwrap().push((port.to_string(), baud_rate));
            match self.0.lock().unwrap().pop_front() {
                Some(p) => Ok(Box::new(p) as Box<dyn caspar_gpi::serial::SerialIo>),
                None => Err(io::Error::new(io::ErrorKind::NotFound, "no such port")),
            }
        })
    }
}

async fn read_frame(b: &mut DuplexStream) -> String {
    let mut buf = [0u8; 4];
    b.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf[2..], b"\r\n");
    String::from_utf8_lossy(&buf[..2]).into_owned()
}

/// Read frames until `want`, answering keep-alives, and return what came
/// before it (keep-alives left out).
async fn expect(b: &mut DuplexStream, want: &str) -> Vec<String> {
    let mut seen = vec![];
    loop {
        let f = read_frame(b).await;
        if f == "a?" {
            b.write_all(b"a!\r\n").await.unwrap();
        }
        if f == want {
            return seen;
        }
        if f != "a?" {
            seen.push(f);
        }
    }
}

async fn next(rx: &mut UnboundedReceiver<GpiEvent>) -> GpiEvent {
    tokio::time::timeout(Duration::from_secs(30), rx.recv())
        .await
        .expect("an event")
        .expect("channel open")
}

#[tokio::test(start_paused = true)]
async fn connects_triggers_and_reports_gpi() {
    let ports = Ports::default();
    let mut b = ports.add();
    let (mut dev, mut rx) = GpiDevice::with_opener("/dev/ttyUSB0", 9600, Arc::new(ports.clone()));
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    assert!(!dev.is_connected());
    assert_eq!(dev.trigger(1), Err(TriggerError::NotSetUp));

    dev.setup_gpi_port(1, true);
    dev.setup_gpi_port(2, false);
    dev.setup_gpo_port(0, 40, true);
    dev.setup_gpo_port(7, 40, false);
    assert_eq!(read_frame(&mut b).await, "a?");
    b.write_all(b"a!\r\n").await.unwrap();
    assert_eq!(expect(&mut b, "71").await, vec!["00"]);
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(true));
    assert!(dev.is_connected());
    assert_eq!(ports.opened(), vec![("/dev/ttyUSB0".to_string(), 9600)]);
    // Silence again on connect.
    assert_eq!(expect(&mut b, "71").await, vec!["00"]);

    dev.trigger(7).unwrap();
    let start = tokio::time::Instant::now();
    assert_eq!(expect(&mut b, "70").await, Vec::<String>::new());
    assert_eq!(expect(&mut b, "71").await, Vec::<String>::new());
    assert_eq!(start.elapsed(), Duration::from_millis(40));

    b.write_all(b"10\r\n11\r\n21\r\n20\r\n31\r\n")
        .await
        .unwrap();
    assert_eq!(next(&mut rx).await, GpiEvent::GpiTriggered(1));
    assert_eq!(next(&mut rx).await, GpiEvent::GpiTriggered(2));

    // Counts are asked for once per connection.
    let (n, seen) = tokio::join!(dev.num_gpi(), async {
        let seen = expect(&mut b, "i?").await;
        b.write_all(b"i6\r\n").await.unwrap();
        seen
    });
    assert_eq!((n, seen), (6, vec![]));
    assert_eq!(dev.num_gpi().await, 6);

    // A box that never answers costs a second and gives -1.
    let start = tokio::time::Instant::now();
    let (n, _) = tokio::join!(dev.num_gpo(), expect(&mut b, "o?"));
    assert_eq!(n, -1);
    assert_eq!(start.elapsed(), Duration::from_millis(1000));

    // Reset: "disconnected" at once, GPO setups gone, a new port opened.
    let mut b2 = ports.add();
    dev.reset("COM3", 115200).await;
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    assert!(!dev.is_connected());
    assert_eq!(dev.trigger(7), Err(TriggerError::NotSetUp));
    assert_eq!(read_frame(&mut b2).await, "a?");
    assert_eq!(ports.opened()[1], ("COM3".to_string(), 115200));
    // The old port was closed.
    let mut rest = vec![];
    assert_eq!(b.read_to_end(&mut rest).await.unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn losing_the_box_reports_disconnected_and_reconnects() {
    let ports = Ports::default();
    let mut b = ports.add();
    let (dev, mut rx) = GpiDevice::with_opener("p", 9600, Arc::new(ports.clone()));
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    assert_eq!(read_frame(&mut b).await, "a?");
    b.write_all(b"a!\r\n").await.unwrap();
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(true));
    // Unplugged: the port reports an error and the device starts retrying.
    let mut b2 = ports.add();
    drop(b);
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    assert!(!dev.is_connected());
    let lost = tokio::time::Instant::now();
    assert_eq!(read_frame(&mut b2).await, "a?");
    assert_eq!(lost.elapsed(), Duration::from_millis(300));
    b2.write_all(b"a!\r\n").await.unwrap();
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(true));
}

#[tokio::test(start_paused = true)]
async fn missing_port_is_retried_with_backoff() {
    let ports = Ports::default();
    let (_dev, mut rx) = GpiDevice::with_opener("nothing", 9600, Arc::new(ports.clone()));
    assert_eq!(next(&mut rx).await, GpiEvent::ConnectionStateChanged(false));
    tokio::time::sleep(Duration::from_millis(
        300 + 600 + 1200 + 2400 + 4800 + 5000 + 1,
    ))
    .await;
    assert_eq!(ports.opened().len(), 7);
}

#[tokio::test(start_paused = true)]
async fn switch_handles_track_state_and_expire() {
    let ports = Ports::default();
    let mut b = ports.add();
    let (dev, _rx) = SerialPortDevice::with_opener("p", 9600, ports.clone());
    let tally = dev.setup_gpo_tally(4, Voltage::High);
    assert_eq!(read_frame(&mut b).await, "a?");
    assert_eq!(read_frame(&mut b).await, "41");
    assert_eq!(tally.get(), Ok(false));
    tally.toggle().unwrap();
    assert_eq!(tally.get(), Ok(true));
    assert_eq!(read_frame(&mut b).await, "40");
    let trigger = dev.setup_gpo_pulse(4, Voltage::Low, 10);
    assert_eq!(read_frame(&mut b).await, "40");
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert!(tally.set(true).is_err());
    assert!(tally.get().is_err());
    trigger.fire().unwrap();
    assert_eq!(read_frame(&mut b).await, "41");
    dev.shutdown().await;
    assert!(trigger.fire().is_err());
}

#[test]
fn trigger_errors_read_as_the_original_messages() {
    // The log shows these where the original's exceptions were printed.
    assert_eq!(TriggerError::NotSetUp.to_string(), "GPO not setup for port");
    assert_eq!(TriggerError::Expired.to_string(), "GPO trigger is expired");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_device_closes_the_port() {
    let ports = Ports::default();
    let mut b = ports.add();
    let (dev, _rx) = SerialPortDevice::with_opener("p", 9600, ports.clone());
    assert_eq!(read_frame(&mut b).await, "a?");
    drop(dev);
    // The port is closed: the box reads the end, not another keep-alive.
    let mut buf = [0u8; 4];
    let n = tokio::time::timeout(Duration::from_secs(30), b.read(&mut buf))
        .await
        .expect("closed in time")
        .unwrap();
    assert_eq!(n, 0, "read {:?}", &buf[..n]);
}

#[test]
fn an_expired_handle_says_so() {
    assert_eq!(
        caspar_gpi::serial::GpoHandleExpired.to_string(),
        "GPO handle is expired"
    );
}
