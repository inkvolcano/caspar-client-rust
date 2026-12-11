//! `Widgets/ReferenceCapture`: "From Preview" - a reference picture taken
//! from a server's preview channel, by NDI or by a still the server writes
//! (`reference_capture_rules` says which).
//!
//! The original answers once through a callback on the GUI thread, driven by
//! timers. Here a capture is a value that is polled: [`ReferenceCapture::poll`]
//! returns the answer once, when there is one. Dropping the capture is the
//! original's "the Inspector moved on": nothing more happens.

use crate::services::reference_capture_rules::{self as rules, Plan, Route, Setting, Situation};
use crate::services::{reference_image, NdiEvent, NdiReceiver, NdiReceiverOptions, Services};
use std::path::{Path, PathBuf};

const NDI_DISCOVERY_MS: i64 = 4000;
const NDI_FRAME_MS: i64 = 5000;
const STILL_WAIT_MS: i64 = 8000;
const DISCOVERY_POLL_MS: i64 = 250;
const STILL_POLL_MS: i64 = 200;

/// The answer: the picture as a data URI ready for the item, or why there is
/// none; and, with a picture, how it was taken.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Captured {
    /// The picture as a `data:` URI, or empty.
    pub picture: String,
    /// Why there is none, or empty.
    pub problem: String,
    /// How it was taken.
    pub how: String,
}

impl Captured {
    fn problem(problem: String) -> Self {
        Self {
            problem,
            ..Self::default()
        }
    }
}

/// `ReferenceCapture::setting()`.
pub fn setting(services: &Services) -> Setting {
    rules::setting_from(&services.settings.get("ReferencePictureSource"))
}

/// `ReferenceCapture::setSetting()`.
pub fn set_setting(services: &Services, setting: Setting) {
    services
        .settings
        .set("ReferencePictureSource", rules::setting_text(setting));
}

/// The channel a capture reads: the server's preview channel, else the item's own.
pub fn channel_for(services: &Services, device_name: &str, item_channel: i32) -> i32 {
    match services.devices.model(device_name) {
        Some(model) if model.preview_channel > 0 => model.preview_channel,
        _ => item_channel,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// What a channel's config says about its NDI output.
pub struct DeclaredNdi {
    /// The config could be read at all.
    pub config_read: bool,
    /// The channel has an `<ndi>` consumer.
    pub declared: bool,
    /// That consumer's `<name>`, possibly empty.
    pub name: String,
}

/// The NDI output the server's casparcg.config declares for a channel
/// (consumers/ndi). Reads the file only; NDI is not started.
pub fn declared_ndi_name(services: &Services, device_name: &str, channel: i32) -> DeclaredNdi {
    let mut result = DeclaredNdi::default();
    let Some(root) = services.server_config.load(device_name) else {
        return result;
    };
    result.config_read = true;

    let channels = root
        .child("channels")
        .map(|c| c.elements("channel"))
        .unwrap_or_default();
    if channel < 1 || channel as usize > channels.len() {
        return result;
    }

    if let Some(ndi) = channels[channel as usize - 1].find("consumers/ndi") {
        result.declared = true;
        result.name = ndi.value("name");
    }
    result
}

/// What is known about the channel, read now.
pub fn situation_for(services: &Services, device_name: &str, channel: i32) -> Situation {
    let mut s = Situation {
        channel,
        server: device_name.to_string(),
        ..Situation::default()
    };

    let Some(model) = services.devices.model(device_name) else {
        return s;
    };

    // The channel's NDI output, from the server's own casparcg.config.
    let declared = declared_ndi_name(services, device_name, channel);
    s.ndi_name = declared.name;
    s.config_read = declared.config_read;
    s.ndi_declared = declared.declared;

    s.ndi_available = !services.safe_start && services.ndi.initialize();
    if s.ndi_declared && s.ndi_available {
        s.ndi_source = rules::find_source(&services.ndi.sources(), &s.ndi_name);
    }

    let media_path = model.media_path.trim();
    s.media_folder_set = !media_path.is_empty()
        && Path::new(media_path).is_absolute()
        && Path::new(media_path).is_dir();
    s
}

enum Stage {
    /// NDI has just started and may not have seen the source yet.
    Discovering {
        since: i64,
        last_look: i64,
        setting: Setting,
    },
    Ndi {
        receiver: Box<dyn NdiReceiver>,
        source: String,
        since: i64,
    },
    Still {
        path: PathBuf,
        since: i64,
        last_look: i64,
        last_size: i64,
    },
    Done(Option<Captured>),
}

/// Takes a reference picture of a channel: from its NDI output, else a still the server prints.
pub struct ReferenceCapture {
    services: Services,
    device_name: String,
    channel: i32,
    stage: Stage,
}

impl ReferenceCapture {
    /// `ReferenceCapture::capture`.
    pub fn start(services: &Services, device_name: &str, item_channel: i32, now: i64) -> Self {
        let channel = channel_for(services, device_name, item_channel);
        let mut capture = Self {
            services: services.clone(),
            device_name: device_name.to_string(),
            channel,
            stage: Stage::Done(None),
        };

        if channel <= 0 {
            capture.finish(Captured::problem(
                "The item has no channel to take a picture of.".to_string(),
            ));
            return capture;
        }

        let situation = situation_for(services, device_name, channel);

        // NDI discovery may not have seen the source yet when NDI has just
        // started: give it a few seconds before deciding there is none.
        let chosen = setting(services);
        if situation.ndi_declared
            && situation.ndi_available
            && situation.ndi_source.is_empty()
            && chosen != Setting::Server
        {
            capture.stage = Stage::Discovering {
                since: now,
                last_look: now,
                setting: chosen,
            };
            return capture;
        }

        capture.follow(rules::plan(chosen, &situation), &situation, now);
        capture
    }

    fn finish(&mut self, captured: Captured) {
        self.stage = Stage::Done(Some(captured));
    }

    fn follow(&mut self, plan: Plan, situation: &Situation, now: i64) {
        match plan.route {
            Route::Ndi => self.capture_ndi(&situation.ndi_source, now),
            Route::Server => self.capture_still(now),
            Route::None => self.finish(Captured::problem(format!(
                "Nothing to take a picture from: {}",
                plan.why
            ))),
        }
    }

    fn capture_ndi(&mut self, source_name: &str, now: i64) {
        // A receiver of its own, for one frame - the same way an NDI viewer
        // runs one - stopped as soon as the frame is in.
        let options = NdiReceiverOptions {
            source: source_name.to_string(),
            muted: true,
            ..NdiReceiverOptions::default()
        };
        match self.services.ndi.open(options) {
            Some(receiver) => {
                self.stage = Stage::Ndi {
                    receiver,
                    source: source_name.to_string(),
                    since: now,
                }
            }
            None => self.finish(Captured::problem("NDI is not available here.".to_string())),
        }
    }

    fn capture_still(&mut self, now: i64) {
        let model = self.services.devices.model(&self.device_name);
        let connected = self.services.devices.has_device(&self.device_name)
            && self.services.devices.is_connected(&self.device_name);
        let Some(model) = model.filter(|_| connected) else {
            self.finish(Captured::problem(format!(
                "{} is not connected, so it cannot write a still.",
                self.device_name
            )));
            return;
        };

        let name = rules::still_name(now);
        let path = Path::new(model.media_path.trim()).join(format!("{name}.png"));
        self.services.devices.send_command(
            &self.device_name,
            &rules::still_command(self.channel, &name),
        );

        // The server writes the file on a thread of its own: wait until it is
        // there and has stopped growing, then read it and take it away again -
        // it is this client's file, made a moment ago, not anything of the
        // server's.
        self.stage = Stage::Still {
            path,
            since: now,
            last_look: now,
            last_size: -1,
        };
    }

    /// The answer, once. `None` while there is none yet, and ever after.
    pub fn poll(&mut self, now: i64) -> Option<Captured> {
        let stage = std::mem::replace(&mut self.stage, Stage::Done(None));
        match stage {
            Stage::Done(answer) => answer,

            Stage::Discovering {
                since,
                last_look,
                setting,
            } => {
                if now - last_look < DISCOVERY_POLL_MS {
                    self.stage = Stage::Discovering {
                        since,
                        last_look,
                        setting,
                    };
                    return None;
                }
                let situation = situation_for(&self.services, &self.device_name, self.channel);
                if situation.ndi_source.is_empty() && now - since < NDI_DISCOVERY_MS {
                    self.stage = Stage::Discovering {
                        since,
                        last_look: now,
                        setting,
                    };
                    return None;
                }
                self.follow(rules::plan(setting, &situation), &situation, now);
                self.poll(now)
            }

            Stage::Ndi {
                mut receiver,
                source,
                since,
            } => {
                for event in receiver.poll() {
                    if let NdiEvent::VideoFrame(frame) = event {
                        receiver.request_stop();
                        let picture = frame
                            .to_image()
                            .map(|image| reference_image::encode(&image))
                            .unwrap_or_default();
                        return Some(if picture.is_empty() {
                            Captured::problem(format!(
                                "The NDI frame from {source} could not be used as a picture."
                            ))
                        } else {
                            Captured {
                                picture,
                                problem: String::new(),
                                how: format!("NDI, {source}"),
                            }
                        });
                    }
                }
                if now - since >= NDI_FRAME_MS {
                    receiver.request_stop();
                    return Some(Captured::problem(format!(
                        "No frame came from the NDI source {source} within {} seconds.",
                        NDI_FRAME_MS / 1000
                    )));
                }
                self.stage = Stage::Ndi {
                    receiver,
                    source,
                    since,
                };
                None
            }

            Stage::Still {
                path,
                since,
                last_look,
                last_size,
            } => {
                if now - last_look < STILL_POLL_MS {
                    self.stage = Stage::Still {
                        path,
                        since,
                        last_look,
                        last_size,
                    };
                    return None;
                }
                let size = std::fs::metadata(&path)
                    .map(|m| m.len() as i64)
                    .unwrap_or(-1);
                let settled = size > 0 && size == last_size;

                if !settled && now - since < STILL_WAIT_MS {
                    self.stage = Stage::Still {
                        path,
                        since,
                        last_look: now,
                        last_size: size,
                    };
                    return None;
                }

                if !settled {
                    let folder = path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    return Some(Captured::problem(format!(
                        "{} did not write a still of channel {} to {} within {} seconds.",
                        self.device_name,
                        self.channel,
                        folder,
                        STILL_WAIT_MS / 1000
                    )));
                }

                let image = image::open(&path).ok();
                let _ = std::fs::remove_file(&path);
                let picture = image
                    .map(|image| reference_image::encode(&image))
                    .unwrap_or_default();
                Some(if picture.is_empty() {
                    Captured::problem(format!(
                        "The still from {} could not be read as a picture.",
                        self.device_name
                    ))
                } else {
                    Captured {
                        picture,
                        problem: String::new(),
                        how: format!(
                            "a still from {}, channel {}",
                            self.device_name, self.channel
                        ),
                    }
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Frame;
    use crate::services::mock::Mocks;
    use crate::services::{NdiRuntime, Settings};
    use std::sync::Arc;

    fn with_server(media_path: &str) -> Mocks {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks
            .devices
            .update("Main", |d| d.model.media_path = media_path.to_string());
        mocks
    }

    #[test]
    fn the_setting_is_kept_as_the_original_keeps_it() {
        let mocks = Mocks::default();
        let services = mocks.services();
        assert_eq!(
            setting(&services),
            Setting::Automatic,
            "Automatic when unset"
        );
        set_setting(&services, Setting::Ndi);
        assert_eq!(mocks.settings.get("ReferencePictureSource"), "ndi");
        set_setting(&services, Setting::Automatic);
        assert_eq!(mocks.settings.get("ReferencePictureSource"), "auto");
    }

    #[test]
    fn the_preview_channel_is_the_one_read_when_the_server_has_one() {
        let mocks = with_server("");
        let services = mocks.services();
        assert_eq!(
            channel_for(&services, "Main", 2),
            2,
            "the item's own channel otherwise"
        );
        mocks
            .devices
            .update("Main", |d| d.model.preview_channel = 1);
        assert_eq!(channel_for(&services, "Main", 2), 1);
        assert_eq!(channel_for(&services, "Nobody", 3), 3);
    }

    #[test]
    fn the_ndi_output_is_read_from_the_servers_config() {
        let mocks = with_server("");
        let services = mocks.services();
        assert_eq!(
            declared_ndi_name(&services, "Main", 1),
            DeclaredNdi::default(),
            "no config to read"
        );

        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1"), None, Some("")]);
        assert_eq!(
            declared_ndi_name(&services, "Main", 1),
            DeclaredNdi {
                config_read: true,
                declared: true,
                name: "Channel 1".to_string()
            }
        );
        assert_eq!(
            declared_ndi_name(&services, "Main", 2),
            DeclaredNdi {
                config_read: true,
                declared: false,
                name: String::new()
            }
        );
        assert_eq!(
            declared_ndi_name(&services, "Main", 3),
            DeclaredNdi {
                config_read: true,
                declared: true,
                name: String::new()
            }
        );
        assert_eq!(
            declared_ndi_name(&services, "Main", 4),
            DeclaredNdi {
                config_read: true,
                declared: false,
                name: String::new()
            },
            "a channel the config does not have"
        );
    }

    #[test]
    fn an_item_with_no_channel_is_answered_at_once() {
        let mocks = with_server("");
        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 0, 0);
        assert_eq!(
            capture.poll(0).unwrap().problem,
            "The item has no channel to take a picture of."
        );
        assert!(capture.poll(1).is_none(), "the answer comes once");
    }

    #[test]
    fn with_nothing_to_take_it_from_both_reasons_are_given() {
        let mocks = with_server("");
        mocks.server_config.set_ndi_outputs("Main", &[None, None]);
        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 2, 0);
        assert_eq!(
            capture.poll(0).unwrap().problem,
            "Nothing to take a picture from: channel 2 of Main has no NDI output in its casparcg.config, and no media folder \
             is set for Main (Settings > Servers), so a still it writes cannot be read back."
        );
        assert!(mocks.devices.take_sent().is_empty());
    }

    // difference: preview/reference-images-png-files-written-image
    #[test]
    fn ndi_gives_the_first_frame_of_the_channels_output() {
        let mocks = with_server("");
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1"), Some("Channel 2")]);
        mocks.ndi.initialize();
        mocks.ndi.set_sources(&["PLAYOUT (Channel 2)"]);

        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 2, 1000);
        assert!(capture.poll(1100).is_none(), "waiting for a frame");
        let opened = mocks.ndi.opened();
        assert_eq!(opened.len(), 1);
        assert!(opened[0].source == "PLAYOUT (Channel 2)" && opened[0].muted);

        mocks.ndi.send(
            "PLAYOUT (Channel 2)",
            NdiEvent::VideoFrame(Arc::new(Frame {
                width: 640,
                height: 360,
                rgba: vec![255; 640 * 360 * 4],
            })),
        );
        let answer = capture.poll(1200).expect("the frame is the answer");
        // Written by the `image` crate: a PNG, as the original's QImage gave.
        assert!(answer.picture.starts_with("data:image/png;base64,"));
        assert_eq!(answer.how, "NDI, PLAYOUT (Channel 2)");
        let back = reference_image::decode(&answer.picture).unwrap();
        assert_eq!(
            (back.width(), back.height()),
            (480, 270),
            "stored at the reference picture's size"
        );
        assert!(
            mocks.ndi.receivers.lock().unwrap()[0]
                .state
                .stopped
                .load(std::sync::atomic::Ordering::Relaxed),
            "and the receiver is stopped"
        );
    }

    #[test]
    fn an_ndi_source_that_sends_nothing_is_given_five_seconds() {
        let mocks = with_server("");
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1")]);
        mocks.ndi.initialize();
        mocks.ndi.set_sources(&["PLAYOUT (Channel 1)"]);

        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 1, 0);
        assert!(capture.poll(4999).is_none());
        assert_eq!(
            capture.poll(5000).unwrap().problem,
            "No frame came from the NDI source PLAYOUT (Channel 1) within 5 seconds."
        );
    }

    #[test]
    fn a_source_not_seen_yet_is_waited_for_then_the_still_is_used() {
        let folder = tempfile::tempdir().unwrap();
        let mocks = with_server(folder.path().to_str().unwrap());
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1")]);

        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 1, 0);
        assert!(
            capture.poll(300).is_none() && capture.poll(3900).is_none(),
            "discovery is given four seconds"
        );
        assert!(mocks.devices.take_sent().is_empty());

        assert!(capture.poll(4200).is_none());
        assert_eq!(
            mocks.devices.take_sent(),
            vec![(
                "Main".to_string(),
                "ADD 1 IMAGE casparcg-client-reference-4200".to_string()
            )],
            "then the server is asked for a still"
        );
    }

    #[test]
    fn a_source_that_turns_up_while_waiting_is_used() {
        let mocks = with_server("");
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Channel 1")]);
        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 1, 0);
        assert!(capture.poll(300).is_none());
        mocks.ndi.set_sources(&["PLAYOUT (Channel 1)"]);
        assert!(capture.poll(600).is_none());
        assert_eq!(mocks.ndi.opened().len(), 1);
    }

    #[test]
    fn the_servers_still_is_read_once_it_has_stopped_growing_and_then_removed() {
        let folder = tempfile::tempdir().unwrap();
        let mocks = with_server(folder.path().to_str().unwrap());
        mocks.settings.set("ReferencePictureSource", "server");

        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 2, 77);
        assert_eq!(
            mocks.devices.take_sent(),
            vec![(
                "Main".to_string(),
                "ADD 2 IMAGE casparcg-client-reference-77".to_string()
            )]
        );
        let path = folder.path().join("casparcg-client-reference-77.png");
        assert!(capture.poll(300).is_none(), "not written yet");

        image::RgbImage::from_pixel(1920, 1080, image::Rgb([10, 200, 10]))
            .save(&path)
            .unwrap();
        assert!(
            capture.poll(520).is_none(),
            "seen once: it may still be growing"
        );
        let answer = capture.poll(740).expect("the same size twice: it is whole");
        assert!(
            answer.picture.starts_with("data:image/jpeg;base64,"),
            "{}",
            answer.problem
        );
        assert_eq!(answer.how, "a still from Main, channel 2");
        assert!(!path.exists(), "the client's own file is taken away again");
    }

    #[test]
    fn a_still_that_never_comes_is_given_eight_seconds() {
        let folder = tempfile::tempdir().unwrap();
        let mocks = with_server(folder.path().to_str().unwrap());
        mocks.settings.set("ReferencePictureSource", "server");
        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 2, 0);
        assert!(capture.poll(7900).is_none());
        let problem = capture.poll(8100).unwrap().problem;
        assert!(
            problem.starts_with("Main did not write a still of channel 2 to ")
                && problem.ends_with(" within 8 seconds."),
            "{problem}"
        );
    }

    #[test]
    fn a_server_that_is_not_connected_cannot_write_a_still() {
        let folder = tempfile::tempdir().unwrap();
        let mocks = with_server(folder.path().to_str().unwrap());
        mocks.devices.update("Main", |d| d.connected = false);
        mocks.settings.set("ReferencePictureSource", "server");
        let mut capture = ReferenceCapture::start(&mocks.services(), "Main", 2, 0);
        assert_eq!(
            capture.poll(0).unwrap().problem,
            "Main is not connected, so it cannot write a still."
        );
    }
}
