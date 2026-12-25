//! The server is killed and started again in the middle of a show (work
//! item 325), with the client's own engine (`caspar-onair` over
//! `caspar-core`'s connection) playing.
//!
//! What the C++ client does, and so what this expects (the command-level
//! timeline is held to the original by the autoplay oracle's restart cases,
//! `crates/caspar-onair/tests/timeline_oracle.rs`):
//!
//! - the drop is seen at once; the client tries again every 5 s and is back
//!   within 5 s of the server answering again;
//! - what is played while the server is gone is lost, and not sent once it
//!   is back: the restarted server shows nothing the client did not send it
//!   after the reconnect;
//! - an AutoPlay chain whose movie was playing when the server died waits for
//!   that movie's end, which the restarted server never reports, so the rest
//!   of the chain does not play by itself;
//! - played again after the reconnect, the rows go to air as usual.
//!
//! The server is the one `server/start.sh` started; this test kills it by
//! the pid in `$CASPAR_WORK/server.pid` and starts it again there, writing
//! the new pid back so `stop.sh` still stops it.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_onair::{CoreEnv, CoreHost, OnAir};
use caspar_rundown::{ActionSource, PlayoutType};
use common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The client's reconnect interval (`AmcpDevice::scheduleReconnect`).
const RECONNECT: Duration = Duration::from_secs(5);

fn work() -> PathBuf {
    PathBuf::from(
        std::env::var_os("CASPAR_WORK").expect(
            "CASPAR_WORK names the folder start.sh ran the server in (the workflow sets it)",
        ),
    )
}

fn server_pid() -> String {
    std::fs::read_to_string(work().join("server.pid"))
        .expect("server.pid in CASPAR_WORK")
        .trim()
        .to_string()
}

/// `kill -9`: the server dies as in a crash, without closing anything
/// itself; the kernel resets its connections.
fn kill_server() {
    let status = std::process::Command::new("kill")
        .args(["-9", &server_pid()])
        .status()
        .unwrap();
    assert!(status.success(), "kill -9 the server");
}

/// Starts the server again as start.sh does (same folder, config, display).
/// It must outlive the test (the next test files use it, stop.sh ends it),
/// so it is not waited for.
#[allow(clippy::zombie_processes)]
fn start_server() {
    let work = work();
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(work.join("server.log"))
        .unwrap();
    let mut command = std::process::Command::new(server_command());
    command
        .arg("casparcg.config")
        .current_dir(&work)
        .stdout(log.try_clone().unwrap())
        .stderr(log);
    if std::env::var_os("DISPLAY").is_none() && work.join("xvfb.pid").exists() {
        command.env("DISPLAY", ":99");
    }
    let child = command.spawn().expect("the server starts");
    std::fs::write(work.join("server.pid"), child.id().to_string()).unwrap();
}

/// The last lines the server wrote, for a failure's message: why it did not
/// start is only there.
fn end_of_log() -> String {
    let log = std::fs::read(work().join("server.log")).unwrap_or_default();
    let log = String::from_utf8_lossy(&log);
    let lines: Vec<&str> = log.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

/// Whether the server answers AMCP and lists the clip (start.sh's check).
async fn server_answers() -> bool {
    let Ok(Ok(mut socket)) = tokio::time::timeout(
        Duration::from_millis(500),
        TcpStream::connect((HOST, AMCP_PORT)),
    )
    .await
    else {
        return false;
    };
    if socket.write_all(b"CLS\r\n").await.is_err() {
        return false;
    }
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while let Ok(Ok(n)) = tokio::time::timeout_at(deadline, socket.read(&mut buffer)).await {
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
        if String::from_utf8_lossy(&bytes).contains("\"AMB\"") {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn a_server_restart_mid_show_loses_what_was_played_while_it_was_down() {
    let mut probe = Probe::connect().await;
    probe.reset().await;
    drop(probe);

    let client = Client::start(&[]).await;
    let connected = || {
        client
            .devices
            .device_by_name(SERVER)
            .is_some_and(|device| device.is_connected())
    };
    let rundown = open_show();
    let (chain, clip, card) = (
        row(&rundown, "Chain"),
        row(&rundown, "Clip"),
        row(&rundown, "Card"),
    );
    let env = CoreEnv::new(Arc::clone(&client.database), client.devices.clone());
    let host = CoreHost::new(env.clone(), Arc::clone(&client.events));
    let (on_air, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
    let play = |row| on_air.execute(PlayoutType::Play, ActionSource::KeyPress, Some(row), false);

    // The chain's clip (AMB, 4 s, layer 10) is on air when the server dies.
    // (On 2.3 the clip cannot open, but the layer holds its transition, which
    // is all this test needs: the reconnect does not depend on the clip.)
    play(chain);
    let mut probe = Probe::connect().await;
    until_layer(&mut probe, 10, movie_producer()).await;
    drop(probe);
    tokio::time::sleep(Duration::from_millis(1_000)).await;

    kill_server();
    let killed = Instant::now();
    until("the client to see the server go", 5, || {
        (!connected()).then_some(())
    })
    .await;
    assert!(
        killed.elapsed() < Duration::from_secs(2),
        "the drop was seen {:?} after the kill",
        killed.elapsed()
    );

    // Played while the server is gone: lost, as in the original.
    play(card);
    tokio::time::sleep(Duration::from_millis(500)).await;

    start_server();
    let started = Instant::now();
    while !server_answers().await {
        assert!(
            started.elapsed() < Duration::from_secs(90),
            "the restarted server did not answer within 90 s; the end of its log:\n{}",
            end_of_log()
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let answering = Instant::now();
    until("the client to reconnect", 10, || connected().then_some(())).await;
    let back = Instant::now();
    assert!(
        back.duration_since(answering) <= RECONNECT + Duration::from_secs(1),
        "back {:?} after the server answered; the client tries every 5 s",
        back.duration_since(answering)
    );

    // Nothing was sent to make up for the outage: the restarted server shows
    // neither the card played while it was down nor the chain's still (its
    // clip's end never came), after a while longer than the chain would
    // have taken.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut probe = Probe::connect().await;
    assert_eq!(
        probe.layer(1, 10).await,
        Layer::default(),
        "layer 10 after the restart"
    );
    assert_eq!(
        probe.layer(1, 30).await,
        Layer::default(),
        "layer 30 after the restart"
    );
    let info = probe.ok("INFO 1").await.data;
    assert!(
        !info.contains("<producer>image</producer>")
            && !info.contains(&format!("<producer>{}</producer>", movie_producer())),
        "the restarted server plays something the client did not send it after the reconnect:\n{info}"
    );

    // Played again: on air as usual.
    play(clip);
    until_layer(&mut probe, 10, movie_producer()).await;
    play(card);
    until_layer(&mut probe, 30, "image").await;

    probe.reset().await;
    drop(on_air);
    client.stop();
}

/// Waits until `layer` of channel 1 has `producer` on its foreground.
async fn until_layer(probe: &mut Probe, layer: i32, producer: &str) {
    within(&format!("{producer} on layer {layer}"), 10, async {
        loop {
            if probe.layer(1, layer).await.producer == producer {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
}
