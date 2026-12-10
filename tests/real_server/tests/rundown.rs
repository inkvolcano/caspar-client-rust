//! A rundown played on a real server by the client's engine (`caspar-onair`
//! over `caspar-core`'s connection): a movie, a still, a template, a mixer
//! change, a channel route and a clear. After each item the test asks the
//! server what it is doing - `INFO`, `MIXER ... OPACITY`, the template's own
//! report of what it was given - and listens to what it says over OSC.
//! Nothing here checks the command text; the oracles and `caspar-e2e` do
//! that. This checks that the server does what the operator meant.

mod common;

use std::sync::Arc;

use caspar_core::interfaces::OscValue;
use caspar_onair::{CoreEnv, CoreHost, Event, OnAir};
use caspar_rundown::{ActionSource, PlayoutType};
use common::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn each_item_type_does_on_the_server_what_it_says() {
    let mut probe = Probe::connect().await;
    probe.reset().await;
    let mut reports = template_reports().await;

    let client = Client::start(&[]).await;
    let address = client.osc_address();
    let osc = |path: &str| client.subscribe(&format!("{address}{path}"));

    let rundown = open_show();
    let item = |label: &str| row(&rundown, label);
    let (clip, card, strap, dim, route, clear) = (
        item("Clip"),
        item("Card"),
        item("Strap"),
        item("Dim strap"),
        item("Route"),
        item("Clear"),
    );
    let env = CoreEnv::new(Arc::clone(&client.database), client.devices.clone());
    let host = CoreHost::new(env.clone(), Arc::clone(&client.events));
    let (on_air, mut events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
    let play = |row| on_air.execute(PlayoutType::Play, ActionSource::KeyPress, Some(row), false);

    // What the client sent, for the failure messages.
    let mut sent: Vec<String> = Vec::new();
    let mut take_sent = |events: &mut caspar_onair::OnAirEvents| {
        while let Ok(event) = events.try_recv() {
            if let Event::Send { command, .. } = event {
                sent.push(command);
            }
        }
        sent.join("\n")
    };

    // -- Movie ---------------------------------------------------------------
    let (_p, mut producer_10) = osc("/channel/1/stage/layer/10/foreground/producer");
    let (_n, mut name_10) = osc("/channel/1/stage/layer/10/foreground/file/name");
    if plays_clips() {
        play(clip);
        let movie = movie_producer();
        assert_eq!(
            osc_text(&mut producer_10, "OSC: layer 10 playing the clip", |p| p
                == movie)
            .await,
            movie
        );
        let name = reported_name("AMB", "mp4");
        assert_eq!(
            osc_text(&mut name_10, "OSC: layer 10 playing AMB", |n| n == name).await,
            name
        );
        let layer = probe.layer(1, 10).await;
        assert_eq!(
            (
                layer.producer.as_str(),
                layer.name.as_str(),
                layer.path.as_str()
            ),
            (movie, name.as_str(), "media/AMB.mp4"),
            "sent:\n{}",
            take_sent(&mut events)
        );
        assert_eq!(layer.time.get(1), Some(&4.0), "the clip is 4 s long");
    } else {
        eprintln!(
            "this server cannot play clips (see common::plays_clips): the movie is not played"
        );
    }

    // -- Still ---------------------------------------------------------------
    let (_p, mut producer_30) = osc("/channel/1/stage/layer/30/foreground/producer");
    play(card);
    osc_text(&mut producer_30, "OSC: layer 30 showing the still", |p| {
        p == "image"
    })
    .await;
    let layer = probe.layer(1, 30).await;
    assert_eq!(
        (layer.producer.as_str(), layer.path.as_str()),
        ("image", "media/CARD.png"),
        "sent:\n{}",
        take_sent(&mut events)
    );

    // -- Template ------------------------------------------------------------
    if has_html() {
        let (_p, mut producer_20) = osc("/channel/1/stage/layer/20/foreground/producer");
        play(strap);
        osc_text(
            &mut producer_20,
            "OSC: layer 20 running the template",
            |p| p == "html",
        )
        .await;
        let layer = probe.layer(1, 20).await;
        assert_eq!(layer.producer, "html", "sent:\n{}", take_sent(&mut events));
        assert!(layer.path.ends_with("/template/REPORT.html"), "{layer:?}");
        // The template itself says what it was given, then that it was played:
        // CG ADD with play-on-load is update and play, in that order.
        let calls: Vec<(String, String)> = next_reports(&mut reports, 2)
            .await
            .into_iter()
            .map(|(_, call, data)| (call, data))
            .collect();
        assert_eq!(
            calls,
            [
                ("update".to_string(), r#"{"f0":"Real server"}"#.to_string()),
                ("play".to_string(), String::new()),
            ],
            "sent:\n{}",
            take_sent(&mut events)
        );
    } else {
        eprintln!("no HTML producer on this server: the template is not played");
    }

    // -- Mixer ---------------------------------------------------------------
    play(dim);
    let mut value = String::new();
    for _ in 0..50 {
        value = probe.ok("MIXER 1-20 OPACITY").await.data;
        if value.trim() == "0.5" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(value.trim(), "0.5", "sent:\n{}", take_sent(&mut events));
    // The other layers are as they were.
    assert_eq!(probe.ok("MIXER 1-10 OPACITY").await.data.trim(), "1");

    // -- Route ---------------------------------------------------------------
    let (_r, mut routed) = osc("/channel/2/stage/layer/10/foreground/route/channel");
    let (_p, mut producer_2_10) = osc("/channel/2/stage/layer/10/foreground/producer");
    play(route);
    osc_text(&mut producer_2_10, "OSC: channel 2 routing", |p| {
        p == "route"
    })
    .await;
    // 2.3 says only that it is a route, not of which channel (in OSC or INFO).
    let source = if server_version() >= (2, 4) {
        let from = within("OSC: channel 2 routing a channel", 10, routed.recv())
            .await
            .unwrap();
        assert_eq!(from, vec![OscValue::Int(1)]);
        "1"
    } else {
        ""
    };
    let layer = probe.layer(2, 10).await;
    assert_eq!(
        (layer.producer.as_str(), layer.route_channel.as_str()),
        ("route", source),
        "sent:\n{}",
        take_sent(&mut events)
    );

    // -- Clear ---------------------------------------------------------------
    play(clear);
    let mut left = Vec::new();
    for _ in 0..50 {
        left.clear();
        for layer in [10, 20, 30] {
            let on = probe.layer(1, layer).await.producer;
            if !on.is_empty() && on != "empty" {
                left.push((layer, on));
            }
        }
        if left.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(
        left.is_empty(),
        "channel 1 still has {left:?}; sent:\n{}",
        take_sent(&mut events)
    );
    // Only channel 1: the route on channel 2 stays.
    assert_eq!(probe.layer(2, 10).await.producer, "route");

    drop(on_air);
    probe.reset().await;
    client.stop();
}
