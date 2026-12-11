//! The AutoPlay hand-over when layer 10 has just been playing the same clip:
//! a hand-over that trusted a report of the earlier run would cut the new one
//! short. (`RundownMovieWidget` only takes a set of reports with this item's
//! file name; the clip is the same file both times here, so the name alone
//! does not tell the runs apart.)
//!
//! Seen once while writing `osc_timers`: the still came 1.8 s after the key
//! press instead of about 4.4 s.

mod common;

use std::sync::Arc;
use std::time::Duration;

use caspar_onair::{CoreEnv, CoreHost, Event, OnAir, OnAirEvents, Output};
use caspar_rundown::{ActionSource, ItemId, PlayoutType};
use common::*;
use tokio::time::Instant;

/// The show on air, the movie's OSC fed to it as the widget's slots do.
struct Chain {
    on_air: Arc<OnAir<caspar_commands::Command>>,
    events: OnAirEvents,
    group: ItemId,
    movie: ItemId,
    feeder: tokio::task::JoinHandle<()>,
    path: tokio::sync::mpsc::UnboundedReceiver<Vec<caspar_core::interfaces::OscValue>>,
    _subscriptions: Vec<caspar_core::interfaces::OscSubscription>,
    _path: caspar_core::interfaces::OscSubscription,
}

impl Chain {
    fn start(client: &Client) -> Chain {
        let rundown = open_show();
        let group = row(&rundown, "Chain");
        let movie = row(&rundown, "Chain clip");
        let env = CoreEnv::new(Arc::clone(&client.database), client.devices.clone());
        let host = CoreHost::new(env.clone(), Arc::clone(&client.events));
        let (on_air, events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
        let on_air = Arc::new(on_air);
        let (subscriptions, mut movie_osc) = subscribe_movie(client, movie, 1, 10);
        let feeder = {
            let on_air = Arc::clone(&on_air);
            tokio::spawn(async move {
                while let Some((item, message)) = movie_osc.recv().await {
                    on_air.movie_osc(item, message);
                }
            })
        };
        let (path_subscription, path) = client.subscribe(&format!(
            "{}/channel/1/stage/layer/10/foreground/file/path",
            client.osc_address()
        ));
        Chain {
            on_air,
            events,
            group,
            movie,
            feeder,
            path,
            _subscriptions: subscriptions,
            _path: path_subscription,
        }
    }

    /// F2 on the group; how long until the still is on layer 10, and the
    /// movie's progress reports meanwhile.
    async fn play(&mut self) -> (Duration, Vec<caspar_onair::MovieOscUpdate>) {
        while self.events.try_recv().is_ok() {}
        while self.path.try_recv().is_ok() {}
        let pressed = Instant::now();
        self.on_air.execute(
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(self.group),
            false,
        );
        osc_text(&mut self.path, "OSC: the clip on layer 10", |p| {
            p == "media/AMB.mp4"
        })
        .await;
        osc_text(&mut self.path, "OSC: the still after the clip", |p| {
            p == "media/CARD.png"
        })
        .await;
        let handed_over = pressed.elapsed();
        let mut progress = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let Event::Item(Output::MovieProgress { item, update }) = event {
                if item == self.movie {
                    progress.push(update);
                }
            }
        }
        (handed_over, progress)
    }

    fn stop(self) {
        self.feeder.abort();
    }
}

fn assert_full_length(run: &str, handed_over: Duration, progress: &[caspar_onair::MovieOscUpdate]) {
    assert!(
        handed_over >= Duration::from_millis(3_500) && handed_over < Duration::from_millis(5_500),
        "{run}: the still came {handed_over:?} after the key press; progress: {progress:#?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn the_same_chain_twice_in_a_row_hands_over_at_the_end_both_times() {
    if skip_without_clips("the_same_chain_twice_in_a_row_hands_over_at_the_end_both_times") {
        return;
    }
    let mut probe = Probe::connect().await;
    probe.reset().await;
    let client = Client::start(&[]).await;
    let mut chain = Chain::start(&client);

    let (first, progress) = chain.play().await;
    assert_full_length("first run", first, &progress);
    // At once, while the still from the first run is on the layer and the
    // movie item still holds the first run's last reports.
    let (second, progress) = chain.play().await;
    assert_full_length("second run", second, &progress);

    chain.stop();
    probe.reset().await;
    client.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn a_chain_started_over_the_same_clip_near_its_end_waits_for_its_own_end() {
    if skip_without_clips("a_chain_started_over_the_same_clip_near_its_end_waits_for_its_own_end") {
        return;
    }
    let mut probe = Probe::connect().await;
    probe.reset().await;
    let client = Client::start(&[]).await;
    let mut chain = Chain::start(&client);

    // The same clip is already on layer 10, 3 s in (1 s left), and the movie
    // item hears its reports - its subscriptions are there before it plays,
    // as the widget's are.
    probe.ok("PLAY 1-10 AMB").await;
    tokio::time::sleep(Duration::from_secs(3)).await;

    let (handed_over, progress) = chain.play().await;
    assert_full_length("over a running clip", handed_over, &progress);

    chain.stop();
    probe.reset().await;
    client.stop();
}
