//! The Inspector's media line (`MediaInfoClient::request`): what the server's
//! media scanner says about the selected clip, asked on the scanner port the
//! server's own `casparcg.config` names (`ServerConfigFile::scannerPort`).
//!
//! [`MediaInfoClient`] (caspar-ops) keeps the answers and builds the request;
//! the client is the one the ops host empties on a Library refresh. This
//! module picks the port, runs the fetch off the UI thread and hands the
//! answer back on a later frame, as the original's reply slot does.

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use caspar_common::server_config_file::{self, ScannerPorts};
use caspar_ops::deps::Devices;
use caspar_ops::media_info_client::{self, FetchRequest, Lookup, MediaInfoClient};
use caspar_panel_inspector::deps::{MediaInfo, Pending};

type Answer = Option<(u16, Vec<u8>)>;

/// The lookups in flight and the scanner ports, between frames.
#[derive(Default)]
pub struct MediaLookups {
    /// `MediaInfoClient::getInstance()`, shared with the ops host.
    pub client: Arc<Mutex<MediaInfoClient>>,
    ports: ScannerPorts,
    inflight: HashMap<String, (FetchRequest, mpsc::Receiver<Answer>)>,
}

impl MediaLookups {
    /// Lookups on `client`.
    pub fn on(client: Arc<Mutex<MediaInfoClient>>) -> Self {
        Self {
            client,
            ..Self::default()
        }
    }

    /// One frame's answer for `media_name` on `device_name`. `executable`
    /// finds a server's executable (its config sits beside it);
    /// `setting` is the ScannerPort setting.
    #[allow(clippy::too_many_arguments)]
    pub fn lookup(
        &mut self,
        devices: &dyn Devices,
        executable: impl FnOnce(&str) -> Option<String>,
        setting: &str,
        device_name: &str,
        media_name: &str,
        still: bool,
        now_ms: i64,
    ) -> Pending<Option<MediaInfo>> {
        self.lookup_with(
            devices,
            executable,
            setting,
            device_name,
            media_name,
            still,
            now_ms,
            |request| media_info_client::fetch(&request),
        )
    }

    /// [`MediaLookups::lookup`] with the fetch given (tests).
    #[allow(clippy::too_many_arguments)]
    pub fn lookup_with(
        &mut self,
        devices: &dyn Devices,
        executable: impl FnOnce(&str) -> Option<String>,
        setting: &str,
        device_name: &str,
        media_name: &str,
        still: bool,
        now_ms: i64,
        fetch: impl FnOnce(FetchRequest) -> Answer + Send + 'static,
    ) -> Pending<Option<MediaInfo>> {
        let mut client = self.client.lock().unwrap_or_else(|p| p.into_inner());
        // The port goes on the request below; it is not part of the key.
        let lookup = client.request(devices, 0, device_name, media_name, still, now_ms);
        let mut request = match lookup {
            Lookup::Done { text, known } => {
                return Pending::Ready(Some(MediaInfo { text, known }));
            }
            Lookup::Fetch(request) => request,
        };
        if let Some((sent, rx)) = self.inflight.get(&request.key) {
            return match rx.try_recv() {
                Ok(answer) => {
                    let sent = sent.clone();
                    self.inflight.remove(&request.key);
                    let (text, known) = client.answered(&sent, answer.ok_or(()), now_ms);
                    Pending::Ready(Some(MediaInfo { text, known }))
                }
                Err(mpsc::TryRecvError::Empty) => Pending::Waiting,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.inflight.remove(&request.key);
                    Pending::Waiting
                }
            };
        }
        // ServerConfigFile::scannerPort, remembered a minute per server.
        let port = self.ports.get(device_name, now_ms, || {
            let document = executable(device_name)
                .map(|exe| server_config_file::load(&exe))
                .unwrap_or_default();
            server_config_file::scanner_port(&document, setting)
        });
        request.port = u16::try_from(port).unwrap_or(8000);
        let (tx, rx) = mpsc::channel();
        let sent = request.clone();
        std::thread::Builder::new()
            .name("media-info".into())
            .spawn(move || {
                let _ = tx.send(fetch(sent));
            })
            .ok();
        self.inflight.insert(request.key.clone(), (request, rx));
        Pending::Waiting
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_ops::deps::DeviceInfo;

    struct One;
    impl Devices for One {
        fn models(&self) -> Vec<DeviceInfo> {
            vec![DeviceInfo {
                name: "A".into(),
                address: "10.0.0.1".into(),
                ..DeviceInfo::default()
            }]
        }
        fn is_connected(&self, _: &str) -> bool {
            true
        }
        fn is_channel_locked(&self, _: &str, _: i32) -> bool {
            false
        }
        fn library_names(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
    }

    fn wait(
        lookups: &mut MediaLookups,
        exe: &Option<String>,
        setting: &str,
        ports: &Arc<Mutex<Vec<u16>>>,
    ) -> MediaInfo {
        for _ in 0..500 {
            let seen = ports.clone();
            let exe = exe.clone();
            match lookups.lookup_with(
                &One,
                |_| exe,
                setting,
                "A",
                "clip",
                false,
                0,
                move |r| {
                    seen.lock().unwrap().push(r.port);
                    None
                },
            ) {
                Pending::Ready(Some(info)) => return info,
                Pending::Ready(None) => panic!("no answer"),
                Pending::Waiting => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        }
        panic!("no answer in time");
    }

    #[test]
    fn the_scanner_port_comes_from_the_servers_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("casparcg.config"),
            "<configuration><amcp><media-server><port>8123</port></media-server></amcp></configuration>",
        )
        .unwrap();
        let exe = Some(dir.path().join("casparcg").to_string_lossy().into_owned());
        let ports = Arc::new(Mutex::new(Vec::new()));
        let mut lookups = MediaLookups::default();
        let info = wait(&mut lookups, &exe, "9000", &ports);
        assert_eq!(*ports.lock().unwrap(), [8123]);
        assert_eq!(info.text, "The scanner on 10.0.0.1:8123 did not answer");
        assert!(!info.known);
        // Answered: the next frame is the cache's, nothing fetched.
        assert!(matches!(
            lookups.lookup_with(
                &One,
                |_| None,
                "",
                "A",
                "clip",
                false,
                1,
                |_| panic!("fetched")
            ),
            Pending::Ready(Some(_))
        ));
    }

    #[test]
    fn without_a_config_the_setting_then_8000() {
        let ports = Arc::new(Mutex::new(Vec::new()));
        let mut lookups = MediaLookups::default();
        wait(&mut lookups, &None, "9000", &ports);
        let mut lookups = MediaLookups::default();
        wait(&mut lookups, &None, "", &ports);
        assert_eq!(*ports.lock().unwrap(), [9000, 8000]);
    }
}
