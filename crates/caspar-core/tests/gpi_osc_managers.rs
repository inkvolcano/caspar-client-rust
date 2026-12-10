//! `GpiManager`, `OscDeviceManager` and `OscWebSocketManager`. The original
//! has no suite for these; each test states a behaviour read from the
//! matching `.cpp` in `src/Core`.

mod common;

use std::sync::{Arc, Mutex};

use caspar_core::interfaces::{
    GpiDevice, GpiPortModel, GpoPortModel, OscControlListener, OscFactory, OscMonitorListener,
    OscWebSocketListener, PlayoutType, Store,
};
use caspar_core::{GpiManager, OscDeviceManager, OscWebSocketManager};
use common::FakeDatabase;

type Log = Arc<Mutex<Vec<String>>>;

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut log.lock().unwrap())
}

fn database() -> Arc<FakeDatabase> {
    Arc::new(FakeDatabase::default())
}

// -- GPI ----------------------------------------------------------------------

struct FakeGpi(Log);

impl GpiDevice for FakeGpi {
    async fn reset(&mut self, serial_port: &str, baud_rate: u32) {
        self.0
            .lock()
            .unwrap()
            .push(format!("reset {serial_port} {baud_rate}"));
    }

    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool) {
        self.0
            .lock()
            .unwrap()
            .push(format!("gpi {gpi} rising={rising_edge}"));
    }

    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: u64, rising_edge: bool) {
        self.0.lock().unwrap().push(format!(
            "gpo {gpo} pulse={pulse_length_millis} rising={rising_edge}"
        ));
    }

    fn is_connected(&self) -> bool {
        false
    }

    fn trigger(&self, gpo: i32) -> Result<(), caspar_gpi::TriggerError> {
        self.0.lock().unwrap().push(format!("trigger {gpo}"));
        Ok(())
    }
}

fn gpi_manager(database: &Arc<FakeDatabase>) -> (GpiManager<FakeGpi>, Log) {
    let log = Log::default();
    let factory_log = Arc::clone(&log);
    let manager = GpiManager::new(
        Arc::clone(database) as Arc<dyn Store>,
        move |port: &str, baud: u32| {
            factory_log
                .lock()
                .unwrap()
                .push(format!("open {port} {baud}"));
            FakeGpi(Arc::clone(&factory_log))
        },
    );
    (manager, log)
}

fn with_ports(database: &FakeDatabase) {
    *database.gpi_ports.lock().unwrap() = vec![
        GpiPortModel::new(0, true, PlayoutType::Play),
        GpiPortModel::new(1, false, PlayoutType::Stop),
    ];
    *database.gpo_ports.lock().unwrap() = vec![
        GpoPortModel::new(0, true, 100),
        GpoPortModel::new(1, false, 250),
    ];
}

#[tokio::test]
async fn gpi_initialize_opens_the_port_in_settings_and_sets_every_port_up() {
    let database = database();
    database.set("GpiSerialPort", "COM3");
    database.set("GpiBaudRate", "115200");
    with_ports(&database);
    let (manager, log) = gpi_manager(&database);
    assert!(manager.gpi_device().is_none());

    manager.initialize();

    assert_eq!(
        take(&log),
        vec![
            "open COM3 115200",
            "gpi 0 rising=true",
            "gpi 1 rising=false",
            "gpo 0 pulse=100 rising=true",
            "gpo 1 pulse=250 rising=false",
        ]
    );
    assert!(manager.gpi_device().is_some());
}

#[tokio::test]
async fn gpi_reinitialize_moves_the_same_device_and_sets_the_ports_up_again() {
    let database = database();
    database.set("GpiSerialPort", "COM3");
    database.set("GpiBaudRate", "115200");
    with_ports(&database);
    let (manager, log) = gpi_manager(&database);
    manager.initialize();
    let before = manager.gpi_device().unwrap();
    take(&log);

    database.set("GpiSerialPort", "/dev/ttyUSB0");
    database.set("GpiBaudRate", "9600");
    manager.reinitialize().await;

    assert_eq!(
        take(&log),
        vec![
            "reset /dev/ttyUSB0 9600",
            "gpi 0 rising=true",
            "gpi 1 rising=false",
            "gpo 0 pulse=100 rising=true",
            "gpo 1 pulse=250 rising=false",
        ]
    );
    assert!(Arc::ptr_eq(&before, &manager.gpi_device().unwrap()));
}

#[tokio::test]
async fn gpi_settings_that_are_not_numbers_are_zero() {
    let database = database();
    database.set("GpiBaudRate", "fast");
    *database.gpo_ports.lock().unwrap() = vec![GpoPortModel::new(0, true, -5)];
    let (manager, log) = gpi_manager(&database);

    manager.initialize();
    assert_eq!(take(&log), vec!["open  0", "gpo 0 pulse=0 rising=true"]);
}

// difference: core/gpimanager-reinitialize-before-initialize-initializes
#[tokio::test]
async fn gpi_reinitialize_before_initialize_initializes() {
    let database = database();
    database.set("GpiSerialPort", "COM1");
    database.set("GpiBaudRate", "9600");
    let (manager, log) = gpi_manager(&database);

    manager.reinitialize().await;
    assert_eq!(take(&log), vec!["open COM1 9600"]);
    assert!(manager.gpi_device().is_some());
    manager.uninitialize();
}

// -- OSC ----------------------------------------------------------------------

struct FakeListener(&'static str, Log);

impl OscMonitorListener for FakeListener {
    fn start(&self, port: i32, batch_interval: i32) {
        self.1
            .lock()
            .unwrap()
            .push(format!("{} start {port} {batch_interval}", self.0));
    }
}

impl OscControlListener for FakeListener {
    fn start(&self, port: i32, batch_interval: i32) {
        self.1
            .lock()
            .unwrap()
            .push(format!("{} start {port} {batch_interval}", self.0));
    }
}

impl OscWebSocketListener for FakeListener {
    fn start(&self, port: i32) {
        self.1
            .lock()
            .unwrap()
            .push(format!("{} start {port}", self.0));
    }
}

struct FakeOsc(Log);

impl OscFactory for FakeOsc {
    type Sender = &'static str;
    type Monitor = FakeListener;
    type Control = FakeListener;

    fn sender(&self) -> Arc<Self::Sender> {
        Arc::new("sender")
    }

    fn monitor_listener(&self) -> Arc<Self::Monitor> {
        Arc::new(FakeListener("monitor", Arc::clone(&self.0)))
    }

    fn control_listener(&self) -> Arc<Self::Control> {
        Arc::new(FakeListener("control", Arc::clone(&self.0)))
    }
}

fn osc_manager(database: &Arc<FakeDatabase>) -> (OscDeviceManager<FakeOsc>, Log) {
    let log = Log::default();
    let manager = OscDeviceManager::new(
        Arc::clone(database) as Arc<dyn Store>,
        FakeOsc(Arc::clone(&log)),
    );
    (manager, log)
}

// difference: core/oscdevicemanager-holds-real-sender
#[test]
fn osc_listeners_exist_but_are_not_started_unless_switched_on() {
    let database = database();
    let (manager, log) = osc_manager(&database);
    assert!(manager.osc_monitor_listener().is_none());
    assert!(manager.osc_control_listener().is_none());
    assert!(manager.osc_sender().is_none());

    manager.initialize();

    assert!(take(&log).is_empty());
    assert!(manager.osc_monitor_listener().is_some());
    assert!(manager.osc_control_listener().is_some());
    assert_eq!(*manager.osc_sender().unwrap(), "sender");
    manager.uninitialize();
}

#[test]
fn osc_listeners_start_on_the_default_ports_and_rates() {
    let database = database();
    database.set("EnableOscInputMonitor", "true");
    database.set("EnableOscInputControl", "true");
    let (manager, log) = osc_manager(&database);

    manager.initialize();

    // The control listener batches at twice the refresh rate.
    assert_eq!(
        take(&log),
        vec!["monitor start 6250 200", "control start 3250 400"]
    );
}

#[test]
fn osc_listeners_start_on_the_ports_and_rate_in_settings() {
    let database = database();
    database.set("EnableOscInputMonitor", "true");
    database.set("EnableOscInputControl", "true");
    database.set("OscMonitorPort", "6251");
    database.set("OscControlPort", "3251");
    database.set("OscRefreshRate", "50");
    let (manager, log) = osc_manager(&database);

    manager.initialize();

    assert_eq!(
        take(&log),
        vec!["monitor start 6251 50", "control start 3251 100"]
    );
}

// difference: core/true-only-value-switches-setting-port
#[test]
fn osc_each_listener_is_switched_on_by_its_own_setting_and_only_by_true() {
    let database = database();
    database.set("EnableOscInputMonitor", "True");
    database.set("EnableOscInputControl", "true");
    let (manager, log) = osc_manager(&database);
    manager.initialize();
    assert_eq!(take(&log), vec!["control start 3250 400"]);
}

// difference: core/true-only-value-switches-setting-port
#[test]
fn osc_a_setting_that_is_not_a_number_is_zero_not_the_default() {
    let database = database();
    database.set("EnableOscInputMonitor", "true");
    database.set("OscMonitorPort", "auto");
    database.set("OscRefreshRate", "fast");
    let (manager, log) = osc_manager(&database);
    manager.initialize();
    assert_eq!(take(&log), vec!["monitor start 0 0"]);
}

fn websocket_manager(database: &Arc<FakeDatabase>) -> (OscWebSocketManager<FakeListener>, Log) {
    let log = Log::default();
    let factory_log = Arc::clone(&log);
    let manager = OscWebSocketManager::new(Arc::clone(database) as Arc<dyn Store>, move || {
        Arc::new(FakeListener("websocket", Arc::clone(&factory_log)))
    });
    (manager, log)
}

#[test]
fn websocket_listener_is_not_started_unless_switched_on() {
    let database = database();
    database.set("OscWebSocketPort", "4251");
    let (manager, log) = websocket_manager(&database);
    assert!(manager.osc_web_socket_listener().is_none());

    manager.initialize();
    assert!(take(&log).is_empty());
    assert!(manager.osc_web_socket_listener().is_some());
    manager.uninitialize();
}

#[test]
fn websocket_listener_starts_on_the_default_port_or_the_one_in_settings() {
    let database = database();
    database.set("EnableOscInputWebSocket", "true");
    let (manager, log) = websocket_manager(&database);
    manager.initialize();
    assert_eq!(take(&log), vec!["websocket start 4250"]);

    database.set("OscWebSocketPort", "4251");
    let (manager, log) = websocket_manager(&database);
    manager.initialize();
    assert_eq!(take(&log), vec!["websocket start 4251"]);
}
