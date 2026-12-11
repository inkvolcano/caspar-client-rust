//! What differs between server versions and reaches the client: the
//! `VERSION` reply stored for the server, the audio levels the Audio Levels
//! panel and the meters subscribe to, and the file recorder's OSC.
//!
//! Run by `.github/workflows/real-server.yml` against 2.3, 2.4 and 2.5; by
//! hand, see tests/real_server/README.md.

mod common;

use std::time::Duration;

use caspar_amcp::commands::{file_recorder_index, start_file_recorder, stop_file_recorder};
use caspar_common::global::osc;
use caspar_core::interfaces::OscValue;
use common::*;

fn filter(template: &str, address: &str, channel: i32, port: u16) -> String {
    template
        .replace("#IPADDRESS#", address)
        .replace("#CHANNEL#", &channel.to_string())
        .replace("#PORT#", &port.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn the_servers_version_is_stored_as_it_answers() {
    let mut probe = Probe::connect().await;
    let answered = probe.ok("VERSION").await.data.trim().to_string();
    let (major, minor) = server_version();
    // Ubuntu's 2.3.3 package says "2.3.2 N/A Dev": its version header was
    // not bumped for the release. The client shows whatever it says.
    assert!(
        answered.starts_with(&format!("{major}.{minor}.")),
        "VERSION: {answered:?}"
    );

    let client = Client::start(&[]).await;
    let stored = until("the stored server version", 20, || {
        let version = client.database.get_device_by_name(SERVER).version;
        (!version.is_empty()).then_some(version)
    })
    .await;
    assert_eq!(stored, answered);
    client.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn audio_levels_and_the_file_recorder_reach_the_clients_filters() {
    let mut probe = Probe::connect().await;
    probe.ok("PLAY 1-10 AMB LOOP").await;
    let client = Client::start(&[]).await;
    let address = client.osc_address();
    let (_a, mut levels) = client.subscribe(&filter(osc::AUDIOCHANNEL_FILTER, &address, 1, 0));

    // 2.5 mixes a channel only while it has a consumer ("Only produce mixed
    // frames on channels which have consumers"), so on a fresh server with no
    // output it sends no levels at all; once a consumer has been added and
    // removed again it carries on sending them. 2.3 and 2.4 always do. At a
    // venue every channel has an output, so the meters work on all three.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut heard_without_consumer = false;
    while levels.try_recv().is_ok() {
        heard_without_consumer = true;
    }
    if server_version() < (2, 5) {
        assert!(heard_without_consumer, "no levels from channel 1");
    } else {
        eprintln!("levels with no consumer on channel 1: {heard_without_consumer}");
    }

    // Record, as the Inspector's File Recorder item does.
    let file = std::env::temp_dir().join("caspar-real-server-recording.mov");
    let _ = std::fs::remove_file(&file);
    let name = file.to_string_lossy().into_owned();
    let port = file_recorder_index(&name);
    let (_p, mut path) =
        client.subscribe(&filter(osc::FILERECORDER_PATH_FILTER, &address, 1, port));
    let (_f, mut frame) =
        client.subscribe(&filter(osc::FILERECORDER_FRAME_FILTER, &address, 1, port));
    let (_s, mut fps) = client.subscribe(&filter(osc::FILERECORDER_FPS_FILTER, &address, 1, port));
    let device = client.devices.device_by_name(SERVER).expect("the server");
    device.write(&start_file_recorder(1, &name, "", false));

    // RundownFileRecorderWidget::pathSubscriptionReceived takes only a path
    // equal to the output name (case ignored), and updateOscWidget shows
    // nothing until a file/fps above 0 has come: both must hold for the row
    // to show its running time.
    let reported = osc_text(&mut path, "OSC: the recorder's file", |_| true).await;
    assert_eq!(
        reported.to_lowercase(),
        name.to_lowercase(),
        "the recorder's file/path is not its output name"
    );
    let rate = within("OSC: the recorder's fps above 0", 10, async {
        loop {
            let arguments = fps.recv().await.expect("the subscription is open");
            let value = match arguments.first() {
                Some(OscValue::Float(f)) => f64::from(*f),
                Some(OscValue::Double(d)) => *d,
                Some(OscValue::Int(i)) => f64::from(*i),
                Some(OscValue::LongLong(i)) => *i as f64,
                _ => 0.0,
            };
            if value > 0.0 {
                break value;
            }
        }
    })
    .await;
    assert!(rate > 0.0);
    let counted = within("OSC: the recorder's frame count", 10, frame.recv())
        .await
        .unwrap();
    assert!(
        matches!(
            counted.first(),
            Some(OscValue::LongLong(_) | OscValue::Int(_))
        ),
        "frame: {counted:?}"
    );
    let volumes = within("OSC: the channel's audio levels", 10, levels.recv())
        .await
        .unwrap();
    assert!(
        !volumes.is_empty() && volumes.iter().all(|v| matches!(v, OscValue::Int(_))),
        "levels: {volumes:?}"
    );

    device.write(&stop_file_recorder(1, &name));
    tokio::time::sleep(Duration::from_millis(500)).await;
    probe.reset().await;
    client.stop();
    let _ = std::fs::remove_file(&file);
}
