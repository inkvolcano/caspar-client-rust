//! A movie's progress and its AutoPlay hand-over, driven by the real
//! server's OSC: the group "Chain" plays a 4 s clip with AutoPlay and then a
//! still. Nothing tells the client when the clip ends but the server's own
//! `file/time` reports, which reach the movie item the way
//! `RundownMovieWidget` subscribes to them (`caspar_onair::osc::filters`).

mod common;

use std::sync::Arc;
use std::time::Duration;

use caspar_core::deps::{OscSubscription, OscValue};
use caspar_onair::{osc::filters, CoreEnv, CoreHost, Event, MovieOscMessage, OnAir, Output};
use caspar_rundown::{ActionSource, ItemId, PlayoutType};
use common::*;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// `QVariant::toDouble`, as the movie widget reads its OSC arguments.
fn to_double(value: Option<&OscValue>) -> f64 {
    match value {
        Some(OscValue::Bool(b)) => f64::from(u8::from(*b)),
        Some(OscValue::Int(i)) => f64::from(*i),
        Some(OscValue::LongLong(l)) => *l as f64,
        Some(OscValue::Float(f)) => f64::from(*f),
        Some(OscValue::Double(d)) => *d,
        Some(OscValue::String(s)) => s.trim().parse().unwrap_or(0.0),
        None => 0.0,
    }
}

/// The movie item's four subscriptions (`configureOscSubscriptions`), each
/// turned into the message its slot reads: time and clip take two doubles,
/// the frame rate the first, the name a string.
fn subscribe_movie(
    client: &Client,
    item: ItemId,
    channel: i32,
    layer: i32,
) -> (
    Vec<OscSubscription>,
    mpsc::UnboundedReceiver<(ItemId, MovieOscMessage)>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    let [time, clip, fps, name] = filters(&client.osc_address(), channel, layer);
    let mut subscriptions = Vec::new();
    let mut add = |path: String, read: fn(&[OscValue]) -> MovieOscMessage| {
        let tx = tx.clone();
        subscriptions.push(OscSubscription::new(
            &client.registry,
            &path,
            move |_, arguments| {
                let _ = tx.send((item, read(arguments)));
            },
        ));
    };
    add(time, |a| MovieOscMessage::Time {
        time: to_double(a.first()),
        total: to_double(a.get(1)),
    });
    add(clip, |a| MovieOscMessage::Clip {
        clip_in: to_double(a.first()),
        length: to_double(a.get(1)),
    });
    add(fps, |a| {
        MovieOscMessage::FramesPerSecond(to_double(a.first()))
    });
    add(name, |a| {
        MovieOscMessage::Name(match a.first() {
            Some(OscValue::String(s)) => s.clone(),
            _ => String::new(),
        })
    });
    (subscriptions, rx)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn the_servers_osc_drives_progress_and_the_autoplay_hand_over() {
    let mut probe = Probe::connect().await;
    probe.reset().await;

    let client = Client::start(&[]).await;
    let rundown = open_show();
    let group = row(&rundown, "Chain");
    let movie = row(&rundown, "Chain clip");

    let env = CoreEnv::new(Arc::clone(&client.database), client.devices.clone());
    let host = CoreHost::new(env.clone(), Arc::clone(&client.events));
    let (on_air, mut events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
    let on_air = Arc::new(on_air);

    // The server's reports go to the movie item, as the widget's slots pass
    // them on.
    let (_subscriptions, mut movie_osc) = subscribe_movie(&client, movie, 1, 10);
    let feeder = {
        let on_air = Arc::clone(&on_air);
        tokio::spawn(async move {
            while let Some((item, message)) = movie_osc.recv().await {
                on_air.movie_osc(item, message);
            }
        })
    };
    let (_p, mut producer) = client.subscribe(&format!(
        "{}/channel/1/stage/layer/10/foreground/producer",
        client.osc_address()
    ));

    // F2 on the group: the clip, the head of the chain, goes to air.
    let pressed = Instant::now();
    on_air.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(group),
        false,
    );
    osc_text(&mut producer, "OSC: the clip on layer 10", |p| {
        p == "ffmpeg"
    })
    .await;

    // Then, with nothing but the server's OSC to go on, the still.
    osc_text(&mut producer, "OSC: the still after the clip", |p| {
        p == "image"
    })
    .await;
    let handed_over = pressed.elapsed();
    let layer = probe.layer(1, 10).await;
    assert_eq!(
        (layer.producer.as_str(), layer.path.as_str()),
        ("image", "media/CARD.png")
    );
    // What the movie item made of the reports: its progress, as the
    // Rundown's progress bar and the Activity panel show it.
    let mut progress = Vec::new();
    let mut commands = Vec::new();
    while let Ok(event) = events.try_recv() {
        match event {
            Event::Item(Output::MovieProgress { item, update }) if item == movie => {
                progress.push(update);
            }
            Event::Send { command, .. } => commands.push(command),
            _ => {}
        }
    }
    // The clip is 4 s; the hand-over comes as it ends, not before it has
    // played and not long after (OSC batches come every OscRefreshRate ms).
    eprintln!(
        "hand-over after {handed_over:?}; first {:?}; last {:?}",
        progress.first(),
        progress.last()
    );
    assert!(
        handed_over >= Duration::from_millis(3_500) && handed_over < Duration::from_millis(5_500),
        "the still came {handed_over:?} after the key press; progress: {progress:#?}"
    );

    assert!(
        progress.len() >= 5,
        "only {} progress updates from the server's OSC",
        progress.len()
    );
    for update in &progress {
        assert_eq!(update.length, 4.0, "{update:?}");
        assert_eq!(update.frames_per_second, 50.0, "{update:?}");
        assert!(
            (update.elapsed + update.remaining - 4.0).abs() < 1e-6,
            "{update:?}"
        );
    }
    assert!(
        progress
            .windows(2)
            .all(|pair| pair[1].elapsed >= pair[0].elapsed),
        "time went backwards: {progress:?}"
    );
    let last = progress.last().unwrap();
    assert!(last.remaining < 0.5, "the last report was {last:?}");
    // One command per item: the clip, then the still.
    assert_eq!(commands.len(), 2, "{commands:?}");

    // The still holds the chain for its 2000 ms, and has nothing after it
    // in the group: then the chain is over and nothing else is sent.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let mut after = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Send { command, .. } = event {
            after.push(command);
        }
    }
    assert_eq!(after, Vec::<String>::new(), "sent after the chain ended");
    assert!(on_air.read(|rundown| rundown.auto_play_queues().is_empty()));

    feeder.abort();
    drop(on_air);
    probe.reset().await;
    client.stop();
}
