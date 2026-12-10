//! The managers on every real crate beneath them at once, started in the
//! order of `Shell/Main.cpp`: a database file, a CasparCG server this test
//! plays on a socket, the GPI box (on a serial port that is not there) and
//! the three OSC listeners.

use std::sync::Arc;
use std::time::Duration;

use caspar_core::events::Event;
use caspar_core::interfaces::{
    DeviceModel, OscFactory, OscSubscription, OscSubscriptionRegistry, OscValue, Store,
};
use caspar_core::library_manager::Services;
use caspar_core::osc::{UdpControlListener, UdpMonitorListener, WebSocketListener};
use caspar_core::{
    AmcpDevice, DeviceManager, EventManager, GpiManager, LibraryManager, OscDeviceManager,
    OscListeners, OscWebSocketManager,
};
use caspar_db::ConfigurationModel;
use futures_util::SinkExt;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), future)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
    assert_eq!(
        Store::get_configuration_by_name(database, name),
        value,
        "{name}"
    );
}

/// Every OSC input on, each on a port the system picks (`0`).
fn osc_on_free_ports(database: &caspar_db::Database, refresh_rate: &str) {
    set(database, "EnableOscInputMonitor", "true");
    set(database, "EnableOscInputControl", "true");
    set(database, "EnableOscInputWebSocket", "true");
    set(database, "OscMonitorPort", "0");
    set(database, "OscControlPort", "0");
    set(database, "OscWebSocketPort", "0");
    set(database, "OscRefreshRate", refresh_rate);
}

type Heard = mpsc::UnboundedReceiver<(String, Vec<OscValue>)>;

/// Subscribe to `path` as a rundown item does, reporting what arrives.
fn subscribe(registry: &Arc<OscSubscriptionRegistry>, path: &str) -> (OscSubscription, Heard) {
    let (tx, rx) = mpsc::unbounded_channel();
    let subscription = OscSubscription::new(registry, path, move |path, arguments| {
        let _ = tx.send((path.to_owned(), arguments.to_vec()));
    });
    (subscription, rx)
}

struct Osc {
    registry: Arc<OscSubscriptionRegistry>,
    manager: OscDeviceManager<OscListeners>,
    web_socket: OscWebSocketManager<WebSocketListener>,
    monitor: Arc<UdpMonitorListener>,
    control: Arc<UdpControlListener>,
    web_socket_listener: Arc<WebSocketListener>,
    dispatcher: Option<caspar_core::OscDispatcher>,
}

/// `OscDeviceManager` and `OscWebSocketManager` on the real listeners,
/// initialized.
fn start_osc(database: &Arc<caspar_db::Database>) -> Osc {
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (listeners, dispatcher) = OscListeners::new(Arc::clone(&registry));
    let manager = OscDeviceManager::new(Arc::clone(database) as Arc<dyn Store>, listeners.clone());
    let web_socket = OscWebSocketManager::new(Arc::clone(database) as Arc<dyn Store>, move || {
        listeners.web_socket_listener()
    });
    manager.initialize();
    web_socket.initialize();
    Osc {
        monitor: manager.osc_monitor_listener().unwrap(),
        control: manager.osc_control_listener().unwrap(),
        web_socket_listener: web_socket.osc_web_socket_listener().unwrap(),
        registry,
        manager,
        web_socket,
        dispatcher: Some(dispatcher),
    }
}

impl Osc {
    /// Send one message over UDP with the manager's own sender.
    fn send(&self, port: u16, path: &str, value: OscValue) {
        self.manager
            .osc_sender()
            .unwrap()
            .send("127.0.0.1", port, path, &value, false)
            .unwrap();
    }
}

#[tokio::test]
async fn a_server_connects_its_media_lands_in_the_library_and_osc_subscriptions_fire() {
    let amcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let amcp_port = i32::from(amcp.local_addr().unwrap().port());

    // A database file, as the client has: made, filled with the defaults,
    // then told about one server.
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Database.s3db");
    let database = Arc::new(caspar_db::Database::open(&path).unwrap());
    database.initialize().unwrap();
    database
        .insert_device(&DeviceModel::new(
            0,
            "Local",
            "127.0.0.1",
            amcp_port,
            "",
            "",
            "",
            "",
            "No",
            0,
            "",
            0,
            0,
        ))
        .unwrap();
    osc_on_free_ports(&database, "200");
    set(
        &database,
        "GpiSerialPort",
        folder.path().join("no-such-port").to_str().unwrap(),
    );
    let store = || Arc::clone(&database) as Arc<dyn Store>;

    // Main.cpp: events, GPI, library, devices, OSC, OSC over WebSocket.
    let events = Arc::new(EventManager::new());
    events.initialize();
    let gpi = GpiManager::new(store(), |serial_port: &str, baud_rate: u32| {
        caspar_gpi::GpiDevice::new(serial_port, baud_rate).0
    });
    gpi.initialize();
    let devices = DeviceManager::new(store(), AmcpDevice::factory());
    let library = LibraryManager::new(Services {
        events: Arc::clone(&events),
        devices: devices.clone(),
        database: store(),
    });
    let mut media_changed = events.subscribe_where(|event| matches!(event, Event::MediaChanged(_)));
    library.initialize();
    devices.initialize();
    let mut osc = start_osc(&database);
    let library_task = tokio::spawn(library.run());
    let osc_task = tokio::spawn(osc.dispatcher.take().unwrap().run());

    // -- The server connects and is asked for everything ----------------------
    let (socket, _) = within("the connection", amcp.accept()).await.unwrap();
    let (reader, mut writer) = socket.into_split();
    let mut lines = BufReader::new(reader).lines();
    for expected in [
        "VERSION SERVER",
        "INFO",
        "CLS",
        "TLS",
        "DATA LIST",
        "THUMBNAIL LIST",
    ] {
        let line = within("a command", lines.next_line())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(line, expected);
    }
    writer
        .write_all(
            b"201 VERSION OK\r\n2.4.0 Stable\r\n\
              200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n\
              200 CLS OK\r\n\"AMB\"  MOVIE  6445960 20260101120000 268 1/25\r\n\"GO1080P25\"  MOVIE  16694084 20260101120001 445 1/25\r\n\r\n",
        )
        .await
        .unwrap();

    // -- Its media list lands in the Library model ----------------------------
    within("the library to change", media_changed.recv())
        .await
        .unwrap();
    let names = |database: &caspar_db::Database| -> Vec<(String, String)> {
        database
            .get_library_media_by_device_address("127.0.0.1")
            .into_iter()
            .map(|row| (row.name, row.r#type))
            .collect()
    };
    let expected = vec![
        ("AMB".to_owned(), "MOVIE".to_owned()),
        ("GO1080P25".to_owned(), "MOVIE".to_owned()),
    ];
    assert_eq!(names(&database), expected);

    // It is in the file, not only in this connection.
    let reopened = caspar_db::Database::open(&path).unwrap();
    assert_eq!(names(&reopened), expected);
    assert_eq!(reopened.get_devices()[0].version, "2.4.0 Stable");
    assert_eq!(reopened.get_devices()[0].channel_formats, "1080i5000");

    // -- OSC subscriptions fire -----------------------------------------------
    let monitor_port = osc.monitor.local_addr().expect("monitor bound").port();
    let control_port = osc.control.local_addr().expect("control bound").port();
    let web_socket_port = osc
        .web_socket_listener
        .local_addr()
        .expect("WebSocket bound")
        .port();

    // What a server reports about itself: subscribed with its address.
    let time_path = "127.0.0.1/channel/1/stage/layer/10/file/time";
    let (_time, mut time) = subscribe(&osc.registry, time_path);
    osc.send(
        monitor_port,
        "/channel/1/stage/layer/10/file/time",
        OscValue::Float(12.5),
    );
    assert_eq!(
        within("the monitor subscription", time.recv()).await,
        Some((time_path.to_owned(), vec![OscValue::Float(12.5)]))
    );

    // Remote triggering over UDP: subscribed without an address.
    let (_play, mut play) = subscribe(&osc.registry, "/control/abc123/play");
    osc.send(control_port, "/control/abc123/play", OscValue::Int(1));
    assert_eq!(
        within("the control subscription", play.recv()).await,
        Some(("/control/abc123/play".to_owned(), vec![OscValue::Int(1)]))
    );

    // The monitor port ignores /control, and the control port everything else.
    osc.send(monitor_port, "/control/abc123/play", OscValue::Int(1));
    osc.send(
        control_port,
        "/channel/1/stage/layer/10/file/time",
        OscValue::Float(1.0),
    );

    // Remote triggering over a WebSocket.
    let (_stop, mut stop) = subscribe(&osc.registry, "/control/abc123/stop");
    let (mut client, _) = within(
        "the WebSocket",
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{web_socket_port}")),
    )
    .await
    .unwrap();
    client
        .send(tokio_tungstenite::tungstenite::Message::text(
            r#"{"path":"/control/abc123/stop","args":[1]}"#,
        ))
        .await
        .unwrap();
    assert_eq!(
        within("the WebSocket subscription", stop.recv()).await,
        Some((
            "/control/abc123/stop".to_owned(),
            vec![OscValue::Double(1.0)]
        ))
    );

    // Nothing the wrong port heard was passed on while all that went by.
    assert!(play.try_recv().is_err());
    assert!(time.try_recv().is_err());

    // A subscription that is dropped is no longer called.
    drop(_play);
    osc.send(control_port, "/control/abc123/play", OscValue::Int(1));
    let (_again, mut again) = subscribe(&osc.registry, "/control/abc123/again");
    osc.send(control_port, "/control/abc123/again", OscValue::Int(1));
    within("the later control message", again.recv()).await;
    assert!(play.try_recv().is_err());

    osc_task.abort();
    library_task.abort();
    osc.web_socket.uninitialize();
    osc.manager.uninitialize();
    devices.uninitialize();
    gpi.uninitialize();
    events.uninitialize();
}

// difference: core/negative-oscrefreshrate-still-delivers-monitor-events
/// `OscRefreshRate` is free text read with `toInt()`: 0, a negative number
/// and text that is not a number must all leave the monitor listening. (A
/// zero interval once brought the listener down: tokio's interval refuses
/// zero.)
#[tokio::test]
async fn a_refresh_rate_that_is_zero_negative_or_not_a_number_still_delivers() {
    for refresh_rate in ["0", "-5", "fast", ""] {
        let database =
            caspar_db::Database::from_connection(rusqlite::Connection::open_in_memory().unwrap());
        database.initialize().unwrap();
        let database = Arc::new(database);
        osc_on_free_ports(&database, refresh_rate);

        let mut osc = start_osc(&database);
        let mut dispatcher = osc.dispatcher.take().unwrap();
        let monitor_port = osc.monitor.local_addr().expect("monitor bound").port();
        let path = "127.0.0.1/channel/1/mixer/audio/volume";
        let (_subscription, mut heard) = subscribe(&osc.registry, path);

        // Two messages for one path inside one batch: the later one may
        // replace the earlier, and the last one always arrives.
        osc.send(
            monitor_port,
            "/channel/1/mixer/audio/volume",
            OscValue::Int(1),
        );
        osc.send(
            monitor_port,
            "/channel/1/mixer/audio/volume",
            OscValue::Int(2),
        );

        // Driven by hand, as a UI frame drives it.
        let last = within("the monitor subscription", async {
            loop {
                dispatcher.pump();
                match heard.try_recv() {
                    Ok((_, arguments)) if arguments == [OscValue::Int(2)] => break arguments,
                    _ => tokio::time::sleep(Duration::from_millis(2)).await,
                }
            }
        })
        .await;
        assert_eq!(
            last,
            vec![OscValue::Int(2)],
            "OscRefreshRate {refresh_rate:?}"
        );
    }
}

#[tokio::test]
async fn osc_inputs_that_are_switched_off_do_not_listen() {
    let database =
        caspar_db::Database::from_connection(rusqlite::Connection::open_in_memory().unwrap());
    database.initialize().unwrap();
    let database = Arc::new(database);
    osc_on_free_ports(&database, "200");
    set(&database, "EnableOscInputMonitor", "false");
    set(&database, "EnableOscInputControl", "false");
    set(&database, "EnableOscInputWebSocket", "false");

    let osc = start_osc(&database);
    assert_eq!(osc.monitor.local_addr(), None);
    assert_eq!(osc.control.local_addr(), None);
    assert_eq!(osc.web_socket_listener.local_addr(), None);
    // The sender is there all the same.
    assert!(osc.manager.osc_sender().is_some());
}

/// A port that cannot be had is logged and the client carries on without
/// that input, as the original does.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_port_that_is_taken_leaves_that_input_off_and_the_rest_running() {
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let taken_port = taken.local_addr().unwrap().port();

    let database =
        caspar_db::Database::from_connection(rusqlite::Connection::open_in_memory().unwrap());
    database.initialize().unwrap();
    let database = Arc::new(database);
    osc_on_free_ports(&database, "200");
    set(&database, "OscWebSocketPort", &taken_port.to_string());

    let mut osc = start_osc(&database);
    assert_eq!(osc.web_socket_listener.local_addr(), None);

    let task = tokio::spawn(osc.dispatcher.take().unwrap().run());
    let control_port = osc.control.local_addr().expect("control bound").port();
    let (_go, mut go) = subscribe(&osc.registry, "/control/x/go");
    osc.send(control_port, "/control/x/go", OscValue::Bool(true));
    assert_eq!(
        within("the control subscription", go.recv()).await,
        Some(("/control/x/go".to_owned(), vec![OscValue::Bool(true)]))
    );
    task.abort();
}

// difference: core/osc-events-reach-registry-through-one
/// The factory is what the managers take: it makes a fresh listener each
/// time it is asked, as `new OscMonitorListener()` does, all feeding the one
/// dispatcher.
#[tokio::test]
async fn every_listener_a_factory_makes_feeds_its_dispatcher() {
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (listeners, mut dispatcher) = OscListeners::new(Arc::clone(&registry));
    let (first, second) = (listeners.control_listener(), listeners.control_listener());
    {
        use caspar_core::interfaces::OscControlListener;
        first.start(0, 400);
        second.start(0, 400);
    }
    let (_subscription, mut heard) = subscribe(&registry, "/control/a/b");
    let sender = listeners.sender();
    for listener in [&first, &second] {
        let port = listener.local_addr().unwrap().port();
        sender
            .send("127.0.0.1", port, "/control/a/b", &OscValue::Int(7), true)
            .unwrap();
    }
    within("both messages", async {
        let mut count = 0;
        while count < 2 {
            dispatcher.pump();
            while heard.try_recv().is_ok() {
                count += 1;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await;
    assert!(!dispatcher.pump());
}

// difference: core/starting-osc-listener-already-running-stops
#[tokio::test]
async fn starting_a_running_listener_again_lets_the_first_port_go() {
    use caspar_core::interfaces::OscControlListener;
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (listeners, _dispatcher) = OscListeners::new(registry);
    let listener = listeners.control_listener();
    listener.start(0, 400);
    let first = listener.local_addr().unwrap();
    listener.start(0, 400);
    let second = listener.local_addr().unwrap();
    assert_ne!(first.port(), second.port());
    // The first socket is closed, so its port can be bound again (the
    // original leaked it, still bound and still delivering).
    within("the first port to be free", async {
        while std::net::UdpSocket::bind(first).is_err() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
}
