//! `LibraryManager` and `ThumbnailWorker`. The original has no suite for
//! these; each test states a behaviour read from `src/Core/LibraryManager.cpp`
//! and `src/Core/ThumbnailWorker.cpp`.
//!
//! Time is tokio's paused clock: `wait` moves it on and lets the manager deal
//! with whatever became due.

mod common;

use std::sync::Arc;
use std::time::Duration;

use caspar_core::bus::Subscription;
use caspar_core::events::{AutoRefreshLibraryEvent, Event, RefreshLibraryEvent};
use caspar_core::interfaces::{
    CasparData, CasparMedia, CasparTemplate, CasparThumbnail, DeviceEvent, LibraryModel,
    SharedDevice, ThumbnailModel,
};
use caspar_core::library_manager::LibraryManager;
use common::{server, FakeDevice, Rig};

const EVERYTHING: [&str; 6] = [
    "VERSION",
    "INFO",
    "CLS",
    "TLS",
    "DATA LIST",
    "THUMBNAIL LIST",
];

/// A rig with one connected server "A" at 10.0.0.1, its library manager, and
/// everything fired from here on.
fn one_server() -> (Rig, LibraryManager, Arc<FakeDevice>, Subscription<Event>) {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.database.set("StoreThumbnailsInDatabase", "true");
    rig.database.set("RefreshLibraryInterval", "60");
    let mut library = LibraryManager::new(rig.services());
    rig.devices.initialize();
    library.pump();
    let device = rig.device(0);
    // Up, and the library has heard so (and asked it for everything).
    device.come_up();
    library.pump();
    device.take_calls();
    let spy = rig.events.subscribe();
    (rig, library, device, spy)
}

fn shared(device: &Arc<FakeDevice>) -> SharedDevice {
    Arc::clone(device) as SharedDevice
}

/// Move the clock on and let the manager work.
async fn wait(library: &mut LibraryManager, millis: u64) {
    tokio::time::advance(Duration::from_millis(millis)).await;
    library.pump();
}

fn names(events: Vec<Event>) -> Vec<&'static str> {
    events.iter().map(Event::name).collect()
}

fn statusbar(events: Vec<Event>) -> Vec<String> {
    events
        .into_iter()
        .map(|event| match event {
            Event::Statusbar(status) => status.message,
            other => other.name().to_string(),
        })
        .collect()
}

fn media(name: &str, kind: &str, size: i64, timestamp: &str) -> CasparMedia {
    CasparMedia {
        name: name.to_string(),
        kind: kind.to_string(),
        timecode: "00:00:10:00".to_string(),
        size,
        timestamp: timestamp.to_string(),
    }
}

/// A stored row. An empty timestamp is a row stored without one (NULL).
fn stored(id: i32, name: &str, kind: &str, size: i64, timestamp: &str) -> LibraryModel {
    let timestamp = (!timestamp.is_empty()).then(|| timestamp.to_string());
    LibraryModel::new(id, name, name, "A", kind, 0, "").with_details(size, timestamp)
}

fn thumbnail(name: &str, timestamp: &str, size: &str) -> CasparThumbnail {
    CasparThumbnail {
        name: name.to_string(),
        timestamp: timestamp.to_string(),
        size: size.to_string(),
    }
}

// -- Starting up and refreshing ---------------------------------------------

#[tokio::test(start_paused = true)]
async fn initialize_asks_for_a_refresh_and_reads_auto_refresh_from_settings() {
    let rig = Rig::new();
    rig.database.set("AutoRefreshLibrary", "true");
    rig.database.set("RefreshLibraryInterval", "30");
    let library = LibraryManager::new(rig.services());
    let mut spy = rig.events.subscribe();

    library.initialize();

    assert_eq!(
        spy.drain(),
        vec![
            Event::RefreshLibrary(RefreshLibraryEvent::new(0)),
            Event::AutoRefreshLibrary(AutoRefreshLibraryEvent::new(true, 30_000)),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn auto_refresh_is_off_unless_settings_says_true_exactly() {
    for value in ["false", "", "True", "1"] {
        let rig = Rig::new();
        rig.database.set("AutoRefreshLibrary", value);
        rig.database.set("RefreshLibraryInterval", "sixty");
        let library = LibraryManager::new(rig.services());
        let mut spy = rig.events.subscribe();
        library.initialize();
        assert_eq!(
            spy.drain()[1],
            Event::AutoRefreshLibrary(AutoRefreshLibraryEvent::new(false, 0)),
            "AutoRefreshLibrary = {value:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_refresh_asks_every_connected_server_for_everything() {
    let (rig, mut library, device, mut spy) = one_server();

    rig.events.fire(RefreshLibraryEvent::new(0));
    library.pump();

    assert_eq!(device.take_calls(), EVERYTHING);
    assert_eq!(
        statusbar(spy.drain()),
        vec!["refreshLibrary", "Refreshing library..."]
    );
}

#[tokio::test(start_paused = true)]
async fn a_refresh_waits_for_its_delay() {
    let (rig, mut library, device, _spy) = one_server();

    rig.events.fire(RefreshLibraryEvent::new(500));
    library.pump();
    assert!(device.take_calls().is_empty());
    assert_eq!(
        library.next_deadline(),
        Some(tokio::time::Instant::now() + Duration::from_millis(500))
    );

    wait(&mut library, 499).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), EVERYTHING);
    assert_eq!(library.next_deadline(), None);
}

#[tokio::test(start_paused = true)]
async fn a_refresh_skips_servers_that_are_down_and_shadow_servers() {
    let rig = Rig::new();
    let mut shadow = server("Shadow", "10.0.0.3");
    shadow.shadow = "Yes".to_string();
    rig.database.set_devices(vec![
        server("Down", "10.0.0.1"),
        server("Up", "10.0.0.2"),
        shadow,
    ]);
    let mut library = LibraryManager::new(rig.services());
    rig.devices.initialize();
    for index in [1, 2] {
        rig.device(index).come_up();
    }
    library.pump();
    for index in 0..3 {
        rig.device(index).take_calls();
    }

    library.refresh();

    assert!(rig.device(0).take_calls().is_empty());
    assert_eq!(rig.device(1).take_calls(), EVERYTHING);
    assert!(rig.device(2).take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_refresh_with_no_servers_says_nothing() {
    let rig = Rig::new();
    let mut library = LibraryManager::new(rig.services());
    let mut spy = rig.events.subscribe();
    library.refresh();
    assert!(spy.drain().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_refresh_follows_settings_list_of_servers_first() {
    let (rig, mut library, first, _spy) = one_server();
    rig.database
        .set_devices(vec![server("A", "10.0.0.1"), server("B", "10.0.0.2")]);

    library.refresh();

    assert_eq!(rig.made_count(), 2);
    assert_eq!(first.take_calls(), EVERYTHING);
    // Just added, not up yet: told to connect and nothing else.
    assert_eq!(rig.device(1).take_calls(), vec!["connect"]);

    // And it is listened to: when it comes up it is asked for everything.
    rig.device(1).come_up();
    library.pump();
    assert_eq!(rig.device(1).take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn auto_refresh_runs_every_interval_until_switched_off() {
    let (rig, mut library, device, _spy) = one_server();

    rig.events.fire(AutoRefreshLibraryEvent::new(true, 60_000));
    library.pump();
    assert!(library.auto_refresh_active());
    assert!(device.take_calls().is_empty());

    wait(&mut library, 59_999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), EVERYTHING);
    wait(&mut library, 60_000).await;
    assert_eq!(device.take_calls(), EVERYTHING);

    rig.events.fire(AutoRefreshLibraryEvent::new(false, 60_000));
    library.pump();
    assert!(!library.auto_refresh_active());
    wait(&mut library, 600_000).await;
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_new_interval_starts_a_running_auto_refresh_over() {
    let (rig, mut library, device, _spy) = one_server();
    rig.events.fire(AutoRefreshLibraryEvent::new(true, 60_000));
    library.pump();
    wait(&mut library, 50_000).await;

    // Asked for again with the same interval: carries on as it was.
    rig.events.fire(AutoRefreshLibraryEvent::new(true, 60_000));
    library.pump();
    assert_eq!(
        library.next_deadline(),
        Some(tokio::time::Instant::now() + Duration::from_millis(10_000))
    );

    // With another interval: a full interval from now.
    rig.events.fire(AutoRefreshLibraryEvent::new(true, 30_000));
    library.pump();
    assert_eq!(
        library.next_deadline(),
        Some(tokio::time::Instant::now() + Duration::from_millis(30_000))
    );
    wait(&mut library, 29_999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn any_refresh_resets_the_auto_refresh_to_the_interval_in_settings() {
    let (rig, mut library, device, _spy) = one_server();
    rig.events.fire(AutoRefreshLibraryEvent::new(true, 60_000));
    library.pump();
    wait(&mut library, 50_000).await;

    // Settings now says 20 seconds, and somebody presses Refresh.
    rig.database.set("RefreshLibraryInterval", "20");
    rig.events.fire(RefreshLibraryEvent::new(0));
    library.pump();
    assert_eq!(device.take_calls(), EVERYTHING);

    // The next automatic one is 20 seconds after that, not 10.
    wait(&mut library, 19_999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn a_negative_interval_does_not_start_auto_refresh() {
    let (rig, mut library, device, _spy) = one_server();
    rig.events.fire(AutoRefreshLibraryEvent::new(true, -1000));
    library.pump();
    assert!(!library.auto_refresh_active());
    wait(&mut library, 600_000).await;
    assert!(device.take_calls().is_empty());
}

// -- What servers say --------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_server_coming_up_is_asked_for_everything() {
    let (_rig, mut library, device, _spy) = one_server();
    device.come_up();
    library.pump();
    assert_eq!(device.take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn a_server_going_down_is_asked_for_nothing() {
    let (_rig, mut library, device, _spy) = one_server();
    device
        .connected
        .store(false, std::sync::atomic::Ordering::SeqCst);
    device.say(DeviceEvent::ConnectionStateChanged { connected: false });
    library.pump();
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_shadow_server_coming_up_is_asked_for_nothing() {
    let rig = Rig::new();
    let mut shadow = server("Shadow", "10.0.0.3");
    shadow.shadow = "Yes".to_string();
    rig.database.set_devices(vec![shadow]);
    let mut library = LibraryManager::new(rig.services());
    rig.devices.initialize();
    rig.device(0).take_calls();

    rig.device(0).come_up();
    library.pump();
    assert!(rig.device(0).take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_state_asked_is_the_servers_now_not_the_signals() {
    // The original's slot is handed the device and asks it; a server that
    // went down again before the signal was dealt with is left alone.
    let (_rig, mut library, device, _spy) = one_server();
    device.come_up();
    device
        .connected
        .store(false, std::sync::atomic::Ordering::SeqCst);
    library.pump();
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn version_and_channels_are_written_to_the_database() {
    let (rig, mut library, device, _spy) = one_server();

    device.say(DeviceEvent::VersionChanged("2.4.0 Stable".to_string()));
    device.say(DeviceEvent::InfoChanged(vec![
        "1 1080i5000 PLAYING".to_string(),
        "2 720p5000 PLAYING".to_string(),
    ]));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec![
            "version 10.0.0.1 2.4.0 Stable",
            "channels 10.0.0.1 2",
            "formats 10.0.0.1 1080i5000,720p5000",
        ]
    );
}

// difference: core/info-line-one-word-gives-no
#[tokio::test(start_paused = true)]
async fn an_info_line_with_no_format_is_counted_but_gives_no_format() {
    let (rig, mut library, device, _spy) = one_server();
    library.info_changed(
        &["1 PAL PLAYING".to_string(), "2".to_string()],
        &shared(&device),
    );
    assert_eq!(
        rig.database.take_writes(),
        vec!["channels 10.0.0.1 2", "formats 10.0.0.1 PAL"]
    );
}

#[tokio::test(start_paused = true)]
async fn media_new_on_the_server_is_inserted_and_media_gone_is_deleted() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![
        stored(1, "KEPT", "MOVIE", 100, "20260101000000"),
        stored(2, "GONE", "STILL", 5, "20260101000000"),
    ];

    device.say(DeviceEvent::MediaChanged(vec![
        media("NEW", "MOVIE", 300, "20260202000000"),
        media("KEPT", "MOVIE", 100, "20260101000000"),
    ]));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec!["media 10.0.0.1 delete[GONE] insert[NEW]"]
    );
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
}

// Library rows keep the C++ null-ness of the date and the timecode.
#[tokio::test(start_paused = true)]
async fn an_inserted_media_row_carries_what_the_server_said() {
    use caspar_core::interfaces::Store;
    use std::sync::Mutex;

    // A database that keeps the rows it is handed.
    #[derive(Default)]
    struct Keeping {
        inserted: Mutex<Vec<LibraryModel>>,
        inner: common::FakeDatabase,
    }
    impl Store for Keeping {
        fn get_configuration_by_name(&self, name: &str) -> String {
            self.inner.get_configuration_by_name(name)
        }
        fn get_all_configurations(&self) -> std::collections::BTreeMap<String, String> {
            self.inner.get_all_configurations()
        }
        fn get_gpi_ports(&self) -> Vec<caspar_core::interfaces::GpiPortModel> {
            Vec::new()
        }
        fn get_gpo_ports(&self) -> Vec<caspar_core::interfaces::GpoPortModel> {
            Vec::new()
        }
        fn get_devices(&self) -> Vec<caspar_core::interfaces::DeviceModel> {
            Vec::new()
        }
        fn update_device_version(&self, _: &caspar_core::interfaces::DeviceModel) {}
        fn update_device_channels(&self, _: &caspar_core::interfaces::DeviceModel) {}
        fn update_device_channel_formats(&self, _: &caspar_core::interfaces::DeviceModel) {}
        fn get_library_media_by_device_address(&self, _: &str) -> Vec<LibraryModel> {
            Vec::new()
        }
        fn get_library_template_by_device_address(&self, _: &str) -> Vec<LibraryModel> {
            Vec::new()
        }
        fn get_library_data_by_device_address(&self, _: &str) -> Vec<LibraryModel> {
            Vec::new()
        }
        fn update_library_media(&self, _: &str, _: &[LibraryModel], insert: &[LibraryModel]) {
            self.inserted.lock().unwrap().extend_from_slice(insert);
        }
        fn update_library_media_details(&self, _: &str, _: &[LibraryModel]) {}
        fn update_library_template(&self, _: &str, _: &[LibraryModel], insert: &[LibraryModel]) {
            self.inserted.lock().unwrap().extend_from_slice(insert);
        }
        fn update_library_data(&self, _: &str, _: &[LibraryModel], insert: &[LibraryModel]) {
            self.inserted.lock().unwrap().extend_from_slice(insert);
        }
        fn get_thumbnail_by_device_address(&self, _: &str) -> Vec<ThumbnailModel> {
            Vec::new()
        }
        fn update_thumbnail(&self, _: &ThumbnailModel) {}
    }

    let rig = Rig::new();
    let keeping = Arc::new(Keeping::default());
    let mut services = rig.services();
    services.database = Arc::clone(&keeping) as Arc<dyn Store>;
    let mut library = LibraryManager::new(services);
    let device = FakeDevice::new("10.0.0.1", 5250);

    library.media_changed(
        &[
            media("AMB", "MOVIE", 6445960, "20260202000000"),
            // A listing with no date: the C++ entry's timestamp is a null
            // QString (an empty field cannot reach it: the fields are split
            // with SkipEmptyParts), stored as NULL.
            media("NODATE", "STILL", 10, ""),
            // No length: a null timecode, stored as NULL too.
            CasparMedia {
                timecode: String::new(),
                ..media("NOLENGTH", "AUDIO", 3, "")
            },
        ],
        &shared(&device),
    );
    library.template_changed(
        &[CasparTemplate {
            name: "LOWER/THIRD".to_string(),
        }],
        &shared(&device),
    );
    library.data_changed(
        &[CasparData {
            name: "SCORES".to_string(),
        }],
        &shared(&device),
    );

    assert_eq!(
        *keeping.inserted.lock().unwrap(),
        vec![
            // Label and name are both the server's name; the device name is
            // left for the database to fill in.
            LibraryModel {
                id: 0,
                label: "AMB".to_string(),
                name: "AMB".to_string(),
                device_name: String::new(),
                r#type: "MOVIE".to_string(),
                thumbnail_id: 0,
                timecode: "00:00:10:00".to_string(),
                timecode_null: false,
                size: 6445960,
                timestamp: Some("20260202000000".to_string()),
            },
            LibraryModel {
                id: 0,
                label: "NODATE".to_string(),
                name: "NODATE".to_string(),
                device_name: String::new(),
                r#type: "STILL".to_string(),
                thumbnail_id: 0,
                timecode: "00:00:10:00".to_string(),
                timecode_null: false,
                size: 10,
                timestamp: None,
            },
            LibraryModel::new(0, "NOLENGTH", "NOLENGTH", "", "AUDIO", 0, "")
                .with_timecode(None)
                .with_details(3, None),
            LibraryModel::new(0, "LOWER/THIRD", "LOWER/THIRD", "", "TEMPLATE", 0, ""),
            LibraryModel::new(0, "SCORES", "SCORES", "", "DATA", 0, ""),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn media_that_matches_writes_nothing_and_says_nothing() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![stored(1, "KEPT", "MOVIE", 100, "20260101000000")];

    device.say(DeviceEvent::MediaChanged(vec![media(
        "KEPT",
        "MOVIE",
        100,
        "20260101000000",
    )]));
    library.pump();

    assert!(rig.database.take_writes().is_empty());
    assert!(spy.drain().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_stored_row_takes_a_size_or_date_it_did_not_have() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![
        stored(1, "OLD", "MOVIE", -1, ""),
        stored(2, "RESIZED", "MOVIE", 100, "20260101000000"),
        stored(3, "SAME", "MOVIE", 7, "20260101000000"),
    ];

    device.say(DeviceEvent::MediaChanged(vec![
        media("OLD", "MOVIE", 500, "20260303000000"),
        media("RESIZED", "MOVIE", 200, "20260101000000"),
        media("SAME", "MOVIE", 7, "20260101000000"),
    ]));
    library.pump();

    // Details only: no row was deleted or inserted, so that call is not made.
    assert_eq!(
        rig.database.take_writes(),
        vec!["details 10.0.0.1 [OLD#1=500@20260303000000,RESIZED#2=200@20260101000000]"]
    );
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_says_nothing_about_a_file_leaves_its_stored_details_alone() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![stored(1, "CLIP", "MOVIE", 100, "20260101000000")];

    device.say(DeviceEvent::MediaChanged(vec![media(
        "CLIP", "MOVIE", -1, "",
    )]));
    library.pump();

    assert!(rig.database.take_writes().is_empty());
    assert!(spy.drain().is_empty());
}

#[tokio::test(start_paused = true)]
async fn details_go_to_the_first_stored_row_of_a_name_and_are_written_before_the_rest() {
    let (rig, mut library, device, _spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![
        stored(4, "TWICE", "MOVIE", -1, ""),
        stored(9, "TWICE", "MOVIE", -1, ""),
        stored(5, "GONE", "MOVIE", 1, "x"),
    ];

    device.say(DeviceEvent::MediaChanged(vec![media(
        "TWICE", "MOVIE", 10, "t",
    )]));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec![
            "details 10.0.0.1 [TWICE#4=10@t]",
            "media 10.0.0.1 delete[GONE] insert[]",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn an_empty_media_list_deletes_everything_stored() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.media.lock().unwrap() = vec![
        stored(1, "A", "MOVIE", 1, "t"),
        stored(2, "B", "STILL", 1, "t"),
    ];

    device.say(DeviceEvent::MediaChanged(Vec::new()));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec!["media 10.0.0.1 delete[A,B] insert[]"]
    );
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
}

#[tokio::test(start_paused = true)]
async fn templates_and_data_are_brought_in_step_by_name() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.templates.lock().unwrap() = vec![
        stored(1, "KEPT", "TEMPLATE", -1, ""),
        stored(2, "GONE", "TEMPLATE", -1, ""),
    ];
    *rig.database.data.lock().unwrap() = vec![stored(3, "OLDDATA", "DATA", -1, "")];

    device.say(DeviceEvent::TemplateChanged(vec![
        CasparTemplate {
            name: "KEPT".to_string(),
        },
        CasparTemplate {
            name: "NEW".to_string(),
        },
    ]));
    device.say(DeviceEvent::DataChanged(vec![CasparData {
        name: "NEWDATA".to_string(),
    }]));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec![
            "template 10.0.0.1 delete[GONE] insert[NEW]",
            "data 10.0.0.1 delete[OLDDATA] insert[NEWDATA]",
        ]
    );
    assert_eq!(names(spy.drain()), vec!["templateChanged", "dataChanged"]);

    // The same lists again: nothing to do.
    *rig.database.templates.lock().unwrap() = vec![
        stored(1, "KEPT", "TEMPLATE", -1, ""),
        stored(5, "NEW", "TEMPLATE", -1, ""),
    ];
    device.say(DeviceEvent::TemplateChanged(vec![
        CasparTemplate {
            name: "KEPT".to_string(),
        },
        CasparTemplate {
            name: "NEW".to_string(),
        },
    ]));
    library.pump();
    assert!(rig.database.take_writes().is_empty());
    assert!(spy.drain().is_empty());
}

#[tokio::test(start_paused = true)]
async fn names_are_compared_exactly() {
    let (rig, mut library, device, _spy) = one_server();
    *rig.database.templates.lock().unwrap() = vec![stored(1, "Lower", "TEMPLATE", -1, "")];
    device.say(DeviceEvent::TemplateChanged(vec![CasparTemplate {
        name: "LOWER".to_string(),
    }]));
    library.pump();
    assert_eq!(
        rig.database.take_writes(),
        vec!["template 10.0.0.1 delete[Lower] insert[LOWER]"]
    );
}

// difference: core/removed-server-let-go-hand
#[tokio::test(start_paused = true)]
async fn a_removed_server_has_every_library_tree_rebuilt_and_is_no_longer_heard() {
    let (rig, mut library, device, mut spy) = one_server();

    rig.database.set_devices(Vec::new());
    rig.devices.refresh();
    library.pump();
    assert_eq!(
        names(spy.drain()),
        vec!["mediaChanged", "templateChanged", "dataChanged"]
    );

    // The test still holds the server, so it can still speak; nobody answers.
    drop(rig.made.lock().unwrap().drain(..));
    device.say(DeviceEvent::VersionChanged("2.4.0".to_string()));
    library.pump();
    assert!(rig.database.take_writes().is_empty());
}

// -- Thumbnails ---------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn thumbnails_already_stored_start_no_worker() {
    let (rig, mut library, device, mut spy) = one_server();
    *rig.database.thumbnails.lock().unwrap() = vec![ThumbnailModel::new(
        1, "data", "T1", "100", "AMB", "10.0.0.1",
    )];

    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "AMB", "T1", "100",
    )]));
    library.pump();

    assert!(library.thumbnail_workers().is_empty());
    wait(&mut library, 10_000).await;
    assert!(spy.drain().is_empty());
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_thumbnail_is_new_if_its_name_date_or_size_is() {
    let (rig, mut library, device, _spy) = one_server();
    *rig.database.thumbnails.lock().unwrap() = vec![ThumbnailModel::new(
        1, "data", "T1", "100", "AMB", "10.0.0.1",
    )];

    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("AMB", "T1", "100"),
        thumbnail("AMB", "T2", "100"),
        thumbnail("AMB", "T1", "101"),
        thumbnail("OTHER", "T1", "100"),
    ]));
    library.pump();

    assert_eq!(library.thumbnail_workers().len(), 1);
    assert_eq!(library.thumbnail_workers()[0].remaining(), 3);
}

#[tokio::test(start_paused = true)]
async fn no_worker_when_settings_does_not_store_thumbnails() {
    let (rig, mut library, device, _spy) = one_server();
    rig.database.set("StoreThumbnailsInDatabase", "false");
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "AMB", "T1", "100",
    )]));
    library.pump();
    assert!(library.thumbnail_workers().is_empty());
}

#[tokio::test(start_paused = true)]
async fn thumbnails_are_fetched_one_at_a_time_paced_by_the_answers() {
    let (rig, mut library, device, mut spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T2", "20"),
    ]));
    library.pump();

    // The first request waits two seconds.
    wait(&mut library, 1999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);
    assert_eq!(statusbar(spy.drain()), vec!["Retrieving thumbnail ONE..."]);

    // Answered after 100 ms: stored, and the next goes out 250 ms later.
    tokio::time::advance(Duration::from_millis(100)).await;
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG-ONE".to_string()));
    library.pump();
    assert_eq!(
        rig.database.take_writes(),
        vec!["thumbnail 10.0.0.1 ONE data=PNG-ONE timestamp=T1 size=10"]
    );
    wait(&mut library, 249).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE TWO"]);
    assert_eq!(statusbar(spy.drain()), vec!["Retrieving thumbnail TWO..."]);

    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG-TWO".to_string()));
    library.pump();
    assert_eq!(
        rig.database.take_writes(),
        vec!["thumbnail 10.0.0.1 TWO data=PNG-TWO timestamp=T2 size=20"]
    );

    // Nothing left: the Library is told once, and the worker stops.
    wait(&mut library, 250).await;
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
    assert_eq!(library.thumbnail_workers()[0].deadline(), None);
    wait(&mut library, 60_000).await;
    assert!(spy.drain().is_empty());
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_request_is_given_up_on_after_two_seconds() {
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T2", "20"),
    ]));
    library.pump();
    wait(&mut library, 2000).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);

    wait(&mut library, 1999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE TWO"]);
    assert!(rig.database.take_writes().is_empty());
}

// difference: core/thumbnail-answer-arrives-after-two-seconds
#[tokio::test(start_paused = true)]
async fn a_late_answer_is_stored_once_under_the_name_asked_for_last() {
    // Kept from the original: the answer carries no name, so it is taken to
    // be for the latest request, and the worker then stops listening until
    // it asks again.
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T2", "20"),
    ]));
    library.pump();
    wait(&mut library, 2000).await;
    wait(&mut library, 2000).await;
    assert_eq!(
        device.take_calls(),
        vec!["THUMBNAIL RETRIEVE ONE", "THUMBNAIL RETRIEVE TWO"]
    );

    device.say(DeviceEvent::ThumbnailRetrieveChanged(
        "PNG-ONE-LATE".to_string(),
    ));
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG-TWO".to_string()));
    library.pump();

    assert_eq!(
        rig.database.take_writes(),
        vec!["thumbnail 10.0.0.1 TWO data=PNG-ONE-LATE timestamp=T2 size=20"]
    );
}

#[tokio::test(start_paused = true)]
async fn an_answer_nobody_asked_for_is_not_stored() {
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();

    // Before the worker has asked for anything.
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG".to_string()));
    library.pump();
    assert!(rig.database.take_writes().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_server_that_is_down_stops_the_worker_and_the_library_is_told() {
    let (_rig, mut library, device, mut spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();
    device
        .connected
        .store(false, std::sync::atomic::Ordering::SeqCst);

    wait(&mut library, 2000).await;
    assert!(device.take_calls().is_empty());
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
    assert_eq!(library.thumbnail_workers()[0].deadline(), None);
    // The entry is still there; the worker is thrown away by the next refresh.
    assert_eq!(library.thumbnail_workers()[0].remaining(), 1);
}

#[tokio::test(start_paused = true)]
async fn thumbnails_of_a_removed_or_shadow_server_are_dropped_a_quarter_second_apart() {
    let rig = Rig::new();
    rig.database.set("StoreThumbnailsInDatabase", "true");
    let mut shadow = server("Shadow", "10.0.0.3");
    shadow.shadow = "Yes".to_string();
    rig.database.set_devices(vec![shadow]);
    let mut library = LibraryManager::new(rig.services());
    rig.devices.initialize();
    library.pump();
    let device = rig.device(0);
    device
        .connected
        .store(true, std::sync::atomic::Ordering::SeqCst);
    device.take_calls();
    let mut spy = rig.events.subscribe();

    library.thumbnail_changed(
        &[thumbnail("ONE", "T1", "10"), thumbnail("TWO", "T2", "20")],
        &shared(&device),
    );
    assert_eq!(library.thumbnail_workers()[0].remaining(), 2);

    wait(&mut library, 2000).await;
    assert_eq!(library.thumbnail_workers()[0].remaining(), 1);
    wait(&mut library, 250).await;
    assert_eq!(library.thumbnail_workers()[0].remaining(), 0);
    assert!(spy.drain().is_empty());
    wait(&mut library, 250).await;
    assert_eq!(names(spy.drain()), vec!["mediaChanged"]);
    assert!(device.take_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_refresh_throws_away_the_workers_of_the_one_before() {
    let (_rig, mut library, device, mut spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();
    assert_eq!(library.thumbnail_workers().len(), 1);

    library.refresh();
    assert!(library.thumbnail_workers().is_empty());
    device.take_calls();
    spy.drain();

    wait(&mut library, 10_000).await;
    assert!(device.take_calls().is_empty());
    assert!(spy.drain().is_empty());
}

// difference: core/one-thumbnail-worker-per-server
#[tokio::test(start_paused = true)]
async fn a_second_list_from_one_server_joins_the_worker_it_has() {
    // The original starts a second worker here: ONE and TWO are both asked
    // for twice, and both workers store each answer under their own name, so
    // TWO gets ONE's picture.
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T2", "20"),
    ]));
    library.pump();
    wait(&mut library, 2000).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);

    // A second refresh while ONE's answer is still awaited: the list again,
    // ONE still missing, and a new clip.
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T2", "20"),
        thumbnail("THREE", "T3", "30"),
    ]));
    library.pump();
    assert_eq!(library.thumbnail_workers().len(), 1);
    assert_eq!(library.thumbnail_workers()[0].remaining(), 2);

    let mut asked = Vec::new();
    for answer in ["PNG-ONE", "PNG-TWO", "PNG-THREE"] {
        device.say(DeviceEvent::ThumbnailRetrieveChanged(answer.to_string()));
        library.pump();
        wait(&mut library, 250).await;
        asked.extend(device.take_calls());
    }
    assert_eq!(
        asked,
        vec!["THUMBNAIL RETRIEVE TWO", "THUMBNAIL RETRIEVE THREE"]
    );
    assert_eq!(
        rig.database.take_writes(),
        vec![
            "thumbnail 10.0.0.1 ONE data=PNG-ONE timestamp=T1 size=10",
            "thumbnail 10.0.0.1 TWO data=PNG-TWO timestamp=T2 size=20",
            "thumbnail 10.0.0.1 THREE data=PNG-THREE timestamp=T3 size=30",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_finished_worker_starts_again_for_a_later_list() {
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();
    wait(&mut library, 2000).await;
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG-ONE".to_string()));
    library.pump();
    wait(&mut library, 250).await;
    assert_eq!(library.thumbnail_workers()[0].deadline(), None);
    rig.database.take_writes();
    device.take_calls();

    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "TWO", "T2", "20",
    )]));
    library.pump();
    assert_eq!(library.thumbnail_workers().len(), 1);
    // As long as a new worker waits before its first request.
    wait(&mut library, 1999).await;
    assert!(device.take_calls().is_empty());
    wait(&mut library, 1).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE TWO"]);
}

// difference: core/one-thumbnail-worker-per-server
#[tokio::test(start_paused = true)]
async fn a_request_lost_with_its_connection_is_asked_again() {
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();
    wait(&mut library, 2000).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);

    // The connection dropped before the answer: the wait runs out and the
    // worker stops with nothing queued.
    wait(&mut library, 2000).await;
    assert_eq!(library.thumbnail_workers()[0].deadline(), None);
    assert!(!library.thumbnail_workers()[0].waiting_for_answer());

    // On the reconnect the list still has ONE, and ONE is asked for again.
    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    library.pump();
    wait(&mut library, 2000).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG-ONE".to_string()));
    library.pump();
    assert_eq!(
        rig.database.take_writes(),
        vec!["thumbnail 10.0.0.1 ONE data=PNG-ONE timestamp=T1 size=10"]
    );
}

// difference: core/one-thumbnail-worker-per-server
#[tokio::test(start_paused = true)]
async fn a_clip_changed_between_two_lists_is_stored_with_its_newer_size() {
    let (rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T1", "10"),
        thumbnail("TWO", "T1", "100"),
    ]));
    library.pump();
    wait(&mut library, 2000).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);

    // Both files were rendered again: ONE is awaited, TWO is queued.
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("ONE", "T2", "11"),
        thumbnail("TWO", "T2", "120"),
    ]));
    library.pump();
    assert_eq!(library.thumbnail_workers()[0].remaining(), 1);

    for answer in ["PNG-ONE", "PNG-TWO"] {
        device.say(DeviceEvent::ThumbnailRetrieveChanged(answer.to_string()));
        library.pump();
        wait(&mut library, 250).await;
    }
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE TWO"]);
    assert_eq!(
        rig.database.take_writes(),
        vec![
            "thumbnail 10.0.0.1 ONE data=PNG-ONE timestamp=T2 size=11",
            "thumbnail 10.0.0.1 TWO data=PNG-TWO timestamp=T2 size=120",
        ]
    );
}

// difference: core/thumbnail-list-compared-without-pictures
#[tokio::test(start_paused = true)]
async fn the_list_is_compared_without_reading_the_stored_pictures() {
    let (rig, mut library, device, _spy) = one_server();
    *rig.database.thumbnails.lock().unwrap() = vec![ThumbnailModel::new(
        0, "PNG", "T1", "100", "AMB", "10.0.0.1",
    )];
    device.say(DeviceEvent::ThumbnailChanged(vec![
        thumbnail("AMB", "T1", "100"),
        thumbnail("NEW", "T1", "100"),
    ]));
    library.pump();
    assert_eq!(library.thumbnail_workers()[0].remaining(), 1);
    assert_eq!(
        rig.database
            .picture_reads
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

// -- Running on a task --------------------------------------------------------

// difference: core/librarymanager-driven-not-signalled
#[tokio::test(start_paused = true)]
async fn run_drives_the_manager_without_being_pumped() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.database.set("StoreThumbnailsInDatabase", "true");
    rig.database.set("AutoRefreshLibrary", "true");
    rig.database.set("RefreshLibraryInterval", "60");
    let library = LibraryManager::new(rig.services());
    library.initialize();
    rig.devices.initialize();
    let device = rig.device(0);
    let task = tokio::spawn(library.run());

    // The first refresh finds the server not up yet.
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(device.take_calls(), vec!["connect"]);

    device.come_up();
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(device.take_calls(), EVERYTHING);

    device.say(DeviceEvent::ThumbnailChanged(vec![thumbnail(
        "ONE", "T1", "10",
    )]));
    tokio::time::sleep(Duration::from_millis(2010)).await;
    assert_eq!(device.take_calls(), vec!["THUMBNAIL RETRIEVE ONE"]);
    device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG".to_string()));
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(
        rig.database.take_writes(),
        vec!["thumbnail 10.0.0.1 ONE data=PNG timestamp=T1 size=10"]
    );

    // The automatic refresh, a minute after the first.
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(device.take_calls(), EVERYTHING);

    task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_server_that_came_up_before_the_first_refresh_is_asked_once() {
    // Venue acceptance run (item 108): the server's "up" signal was still
    // waiting when the startup refresh ran. The refresh asked for everything
    // and so did the signal. In the original both happen on the GUI thread,
    // so the refresh never sees a server up whose signal is still to come.
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    let mut library = LibraryManager::new(rig.services());
    library.initialize();
    rig.devices.initialize();
    let device = rig.device(0);
    device.take_calls();
    device.come_up();

    library.pump();
    wait(&mut library, 0).await;

    assert_eq!(device.take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn a_refresh_leaves_a_server_whose_up_signal_is_still_waiting_to_that_signal() {
    // The server is up but the library has not heard it yet. In the original
    // the two cannot differ; here the signal is behind, and it asks.
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    let mut library = LibraryManager::new(rig.services());
    rig.devices.initialize();
    library.pump();
    let device = rig.device(0);
    device.take_calls();
    device
        .connected
        .store(true, std::sync::atomic::Ordering::SeqCst);

    library.refresh();
    assert!(device.take_calls().is_empty());

    device.say(DeviceEvent::ConnectionStateChanged { connected: true });
    library.pump();
    assert_eq!(device.take_calls(), EVERYTHING);
}

#[tokio::test(start_paused = true)]
async fn a_down_signal_behind_which_the_server_is_up_again_asks_nothing() {
    // Down and straight back up before the library heard either: only the
    // "up" signal asks, so the server is asked once.
    let (_rig, mut library, device, _spy) = one_server();
    device.say(DeviceEvent::ConnectionStateChanged { connected: false });
    device.come_up();
    library.pump();
    assert_eq!(device.take_calls(), EVERYTHING);
}

// difference: core/auto-refresh-interval-0-refreshes-without
#[tokio::test(start_paused = true)]
async fn an_interval_of_zero_refreshes_without_pause() {
    let (rig, mut library, device, _spy) = one_server();
    // Each refresh sets the interval from settings again, so both say 0.
    rig.database.set("RefreshLibraryInterval", "0");
    rig.events.fire(AutoRefreshLibraryEvent::new(true, 0));
    library.pump();
    assert!(library.auto_refresh_active());
    for _ in 0..3 {
        // Due again at once: every pump without time passing refreshes.
        let calls = device.take_calls();
        assert!(!calls.is_empty());
        assert!(calls.chunks(EVERYTHING.len()).all(|c| c == EVERYTHING));
        assert_eq!(library.next_deadline(), Some(tokio::time::Instant::now()));
        wait(&mut library, 0).await;
    }
}
