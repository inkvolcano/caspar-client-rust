//! OSC remote triggering through the shell's router: a message on the
//! registry reaches the right rows of the open rundowns.

use std::sync::Arc;

use caspar_osc::{OscSubscriptionRegistry, OscValue};
use caspar_rundown::{BasicCommand, Effect, Host, Item, ItemData, Rundown, TriggerBanks};
use caspar_ui::remote::{deliver, RemoteTriggers, Situation};

struct TestHost {
    locked: Vec<(&'static str, i32)>,
}

impl Host for TestHost {
    fn preview_channel(&self, _: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        self.locked.contains(&(device, channel))
    }
    fn in_library(&self, _: &str, _: &str) -> bool {
        true
    }
    fn is_caspar_device(&self, _: &str) -> bool {
        true
    }
    fn show_last_action(&self) -> bool {
        false
    }
    fn active_indicator_per_channel(&self) -> bool {
        true
    }
    fn autostep_mode(&self) -> bool {
        false
    }
    fn time_of_day_ms(&self) -> u32 {
        0
    }
}

fn row(r: &mut Rundown<BasicCommand>, type_name: &str, label: &str, command: BasicCommand) {
    let end = r.tree().child_count(None);
    let data = ItemData::leaf(Item::new(type_name, label, label, "srv", command));
    r.tree_mut().insert_data(None, end, &data, 2);
}

fn remote(uid: &str, channel: i32) -> BasicCommand {
    BasicCommand {
        allow_remote_triggering: true,
        remote_trigger_id: uid.into(),
        channel,
        ..BasicCommand::default()
    }
}

fn fired(r: &mut Rundown<BasicCommand>) -> Vec<String> {
    let effects = r.take_effects();
    let mut out = Vec::new();
    for effect in effects {
        match effect {
            Effect::Execute { item, playout } => {
                out.push(format!("{} {playout:?}", r.tree().item(item).label))
            }
            Effect::PlayoutAction { action, label, .. } => {
                out.push(format!("log {action} {label}"))
            }
            _ => {}
        }
    }
    out
}

// difference: ui/one-subscription-per-address-not-per
// difference: ui/item-osc-triggers-execute-through-rundown
#[test]
fn items_and_banks_over_the_registry() {
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let banks = TriggerBanks::new();
    let mut one = Rundown::new(banks.clone());
    let mut two = Rundown::new(banks.clone());
    row(&mut one, "MOVIE", "intro", remote("cue1", 1));
    row(&mut one, "STILL", "locked", remote("cue1", 2));
    row(&mut two, "TEMPLATE", "lower", remote("cue1", 1));
    row(&mut two, "MOVIE", "banked", BasicCommand::default());
    let banked = two.tree().top_level()[1];
    two.set_current(Some(banked));
    two.assign_bank(4);
    two.take_effects();

    let mut router = RemoteTriggers::new(Arc::clone(&registry));
    router.sync([&one, &two]);
    let addresses = router.addresses();
    assert!(addresses.contains(&"/control/cue1/pause"));
    assert!(addresses.contains(&"/control/cue1/invoke"));
    assert!(addresses.contains(&"/control/bank4/play"));
    assert!(!addresses.contains(&"/control/play"));
    // Three rows answer /control/cue1/play: one subscription for them all.
    assert_eq!(registry.subscriber_count("/control/cue1/play"), 1);

    // A UDP control message carries the sender's address in front.
    registry.dispatch("192.168.1.5/control/cue1/play", &[OscValue::Float(1.0)]);
    registry.dispatch("/control/cue1/pause", &[OscValue::Int(1)]);
    registry.dispatch("/control/bank4/play", &[OscValue::String("1".into())]);
    registry.dispatch("/control/bank4/stop", &[OscValue::Int(0)]);
    let received = router.take();
    assert_eq!(received.len(), 4);
    assert!(router.take().is_empty());

    let host = TestHost {
        locked: vec![("srv", 2)],
    };
    let situation = Situation {
        host: &host,
        active: Some(0),
        preview_active: false,
        mark_used_items: false,
    };
    let acted: Vec<usize> = received
        .iter()
        .map(|r| deliver(r, &mut [&mut one, &mut two], &situation))
        .collect();
    // play: intro and lower (the still is on a locked channel); pause: the
    // movie only (a template has no pause); the bank plays; a button going up
    // does nothing.
    assert_eq!(acted, [2, 1, 1, 0]);
    assert_eq!(
        fired(&mut one),
        [
            "intro Play",
            "log Play (OSC) intro",
            "intro PauseResume",
            "log Pause (OSC) intro"
        ]
    );
    assert_eq!(
        fired(&mut two),
        [
            "lower Play",
            "log Play (OSC) lower",
            "banked Play",
            "log Play (OSC) banked"
        ]
    );
    assert!(two.tree().node(banked).active);

    // The rundown's own controls, once it allows them, act on the tab on
    // screen only.
    one.set_allow_remote_triggering(true);
    two.set_allow_remote_triggering(true);
    let first = one.tree().top_level()[0];
    one.set_current(Some(first));
    two.set_current(Some(banked));
    router.sync([&one, &two]);
    assert!(router.addresses().contains(&"/control/playnowifchannel"));
    registry.dispatch("/control/stop", &[OscValue::Int(1)]);
    for received in router.take() {
        deliver(
            &received,
            &mut [&mut one, &mut two],
            &Situation {
                active: Some(1),
                ..situation
            },
        );
    }
    assert!(fired(&mut one).is_empty());
    assert_eq!(fired(&mut two), ["banked Stop", "log Stop banked"]);

    // Turning the rows off drops their subscriptions.
    let none: [&Rundown<BasicCommand>; 0] = [];
    router.sync(none);
    assert!(router.addresses().is_empty());
    assert_eq!(registry.subscriber_count("/control/cue1/play"), 0);
}

/// Work item 190: a message wakes the window as it is queued, so it is taken
/// on the next frame at once rather than at the next timed repaint.
#[test]
fn a_message_wakes_the_window() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut one = Rundown::new(TriggerBanks::new());
    row(&mut one, "MOVIE", "intro", remote("cue1", 1));
    let woken = Arc::new(AtomicUsize::new(0));
    let mut router = RemoteTriggers::new(Arc::clone(&registry));
    let counter = Arc::clone(&woken);
    router.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    router.sync([&one]);
    registry.dispatch("/control/cue1/play", &[OscValue::Int(1)]);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert_eq!(router.take().len(), 1);
    // An address nothing listens on wakes nobody.
    registry.dispatch("/control/nobody/play", &[OscValue::Int(1)]);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
}
