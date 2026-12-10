//! The managers on the real crates beneath them: a `caspar_db::Database` in
//! memory and an `AmcpDevice` talking to a socket this test listens on.

use std::sync::Arc;
use std::time::Duration;

use caspar_core::events::Event;
use caspar_core::interfaces::{CasparDevice, DeviceEvent, DeviceModel, Store};
use caspar_core::library_manager::Services;
use caspar_core::{AmcpDevice, DeviceManager, EventManager, LibraryManager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

fn database() -> Arc<caspar_db::Database> {
    let database =
        caspar_db::Database::from_connection(rusqlite::Connection::open_in_memory().unwrap());
    database.initialize().unwrap();
    Arc::new(database)
}

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), future)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

#[test]
fn a_new_database_answers_the_settings_the_managers_read() {
    let database = database();
    let store: &dyn Store = database.as_ref();

    assert_eq!(
        store.get_configuration_by_name("AutoRefreshLibrary"),
        "false"
    );
    assert_eq!(
        store.get_configuration_by_name("RefreshLibraryInterval"),
        "60"
    );
    assert_eq!(
        store.get_configuration_by_name("StoreThumbnailsInDatabase"),
        "true"
    );
    assert_eq!(store.get_configuration_by_name("NoSuchSetting"), "");

    let all = store.get_all_configurations();
    assert_eq!(
        all.get("RefreshLibraryInterval").map(String::as_str),
        Some("60")
    );
    // A new database on Windows starts with a "Localhost" server, as the
    // C++ client's did; elsewhere it has none.
    let devices: Vec<String> = store.get_devices().into_iter().map(|d| d.name).collect();
    if cfg!(windows) {
        assert_eq!(devices, ["Localhost"]);
    } else {
        assert!(devices.is_empty());
    }
}

#[tokio::test]
async fn an_amcp_device_writes_the_commands_and_passes_on_the_signals() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = i32::from(listener.local_addr().unwrap().port());

    let device = AmcpDevice::spawn("127.0.0.1", port);
    assert_eq!(device.address(), "127.0.0.1");
    assert_eq!(device.port(), port);
    assert!(!device.is_connected());

    let mut signals = device.subscribe();
    let mut also = device.subscribe();
    device.connect_device();

    let (socket, _) = within("the connection", listener.accept()).await.unwrap();
    let (reader, mut writer) = socket.into_split();
    let mut lines = BufReader::new(reader).lines();

    // Both subscribers hear the server come up.
    let up = DeviceEvent::ConnectionStateChanged { connected: true };
    assert_eq!(within("connected", signals.recv()).await, Some(up.clone()));
    assert_eq!(within("connected", also.recv()).await, Some(up));
    assert!(device.is_connected());

    device.refresh_server_version();
    device.refresh_channels();
    device.refresh_media();
    device.refresh_template();
    device.refresh_data();
    device.refresh_thumbnail();
    device.retrieve_thumbnail("AMB");
    for expected in [
        "VERSION SERVER",
        "INFO",
        "CLS",
        "TLS",
        "DATA LIST",
        "THUMBNAIL LIST",
        "THUMBNAIL RETRIEVE \"AMB\"",
    ] {
        let line = within("a command", lines.next_line())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(line, expected);
    }

    writer
        .write_all(b"201 VERSION OK\r\n2.4.0 Stable\r\n")
        .await
        .unwrap();
    loop {
        match within("the version", signals.recv()).await.unwrap() {
            DeviceEvent::VersionChanged(version) => {
                assert_eq!(version, "2.4.0 Stable");
                break;
            }
            DeviceEvent::ResponseChanged(_) | DeviceEvent::Received(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    }

    device.disconnect_device();
}

#[tokio::test]
async fn a_server_in_the_database_is_connected_and_its_media_list_lands_in_the_library() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = i32::from(listener.local_addr().unwrap().port());

    let database = database();
    database
        .insert_device(&DeviceModel::new(
            0,
            "Local",
            "127.0.0.1",
            port,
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

    let events = Arc::new(EventManager::new());
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    let library = LibraryManager::new(Services {
        events: Arc::clone(&events),
        devices: devices.clone(),
        database: Arc::clone(&database) as Arc<dyn Store>,
    });
    let mut media_changed = events.subscribe_where(|event| matches!(event, Event::MediaChanged(_)));

    // The original's order: library, then devices.
    library.initialize();
    devices.initialize();
    let task = tokio::spawn(library.run());

    let (socket, _) = within("the connection", listener.accept()).await.unwrap();
    let (reader, mut writer) = socket.into_split();
    let mut lines = BufReader::new(reader).lines();

    // Coming up, the server is asked for everything, in the original's order.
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
              200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 720p5000 PLAYING\r\n\r\n\
              200 CLS OK\r\n\"AMB\"  MOVIE  6445960 20260101120000 268 1/25\r\n\"CG1080I50\"  MOVIE  6159792 20260101120001 264 1/25\r\n\r\n",
        )
        .await
        .unwrap();

    within("the library to change", media_changed.recv())
        .await
        .unwrap();

    let media = database.get_library_media_by_device_address("127.0.0.1");
    let rows: Vec<(&str, &str, i64, Option<&str>)> = media
        .iter()
        .map(|row| {
            (
                row.name.as_str(),
                row.r#type.as_str(),
                row.size,
                row.timestamp.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("AMB", "MOVIE", 6445960, Some("20260101120000")),
            ("CG1080I50", "MOVIE", 6159792, Some("20260101120001")),
        ]
    );

    let stored = database.get_devices();
    assert_eq!(stored[0].version, "2.4.0 Stable");
    assert_eq!(stored[0].channels, 2);
    assert_eq!(stored[0].channel_formats, "1080i5000,720p5000");

    task.abort();
    devices.uninitialize();
}

/// Venue acceptance run (item 108): on one start in three the server was
/// sent the whole handshake twice. The startup refresh was dealt with after
/// the socket was up but before the "connected" signal was, so it asked the
/// server for everything and the signal then asked again. The C++ client
/// does it all on one thread and asks once. Here the library is held back
/// until the connection is up, which is the slow first frame that lost the
/// race at the venue.
#[tokio::test]
async fn a_server_already_up_when_the_library_first_runs_is_asked_once() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = i32::from(listener.local_addr().unwrap().port());

    let database = database();
    database
        .insert_device(&DeviceModel::new(
            0,
            "Local",
            "127.0.0.1",
            port,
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

    let events = Arc::new(EventManager::new());
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    let library = LibraryManager::new(Services {
        events: Arc::clone(&events),
        devices: devices.clone(),
        database: Arc::clone(&database) as Arc<dyn Store>,
    });

    library.initialize();
    devices.initialize();

    let (socket, _) = within("the connection", listener.accept()).await.unwrap();
    let device = devices.device_by_name("Local").unwrap();
    within("the device to say it is up", async {
        while !device.is_connected() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await;

    let task = tokio::spawn(library.run());

    let (reader, _writer) = socket.into_split();
    let mut lines = BufReader::new(reader).lines();
    let mut heard = Vec::new();
    while let Ok(Ok(Some(line))) =
        tokio::time::timeout(Duration::from_millis(500), lines.next_line()).await
    {
        heard.push(line);
    }
    assert_eq!(
        heard,
        [
            "VERSION SERVER",
            "INFO",
            "CLS",
            "TLS",
            "DATA LIST",
            "THUMBNAIL LIST",
        ]
    );

    task.abort();
    devices.uninitialize();
}
