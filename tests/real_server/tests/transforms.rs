//! Every embedded transform on a real server, one item at a time.
//!
//! Each case is a rundown of one row whose item carries one transform (or
//! one set of them), read from the rundown file's XML and played by the
//! client's engine. The layer it plays on was left full of odd mixer values,
//! and so were its neighbours. Then the server is asked:
//!
//! - it refused nothing the client sent;
//! - `MIXER` queries give the item's value for what it sets, and the
//!   server's default for everything else;
//! - the neighbouring layers and the other channel are as they were;
//! - a picture taken off the channel shows the item where
//!   `TransformData::outline` says and in the colours the settings give.
//!
//! The picture is the point of it: the values alone looked right while a
//! rotated item was three quarters off the screen.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_amcp::notify::DeviceEvent;
use caspar_commands::transform::{
    Anchor, Clip, Crop, Entrance, Fill, Levels, Perspective, BLEND_NAMES,
};
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::TransformData;
use caspar_core::interfaces::{OscValue, SharedDevice};
use caspar_core::Subscription;
use caspar_onair::{CoreEnv, CoreHost, Event, OnAir};
use caspar_rundown::{ActionSource, CommandRundown, PlayoutType, TriggerBanks};
use common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LAYER: i32 = 10;
/// Layers the item must not touch.
const NEIGHBOURS: [&str; 3] = ["1-9", "1-11", "2-10"];
const ASPECT: f32 = 16.0 / 9.0;

// ---------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------

fn only(set: impl FnOnce(&mut TransformData)) -> TransformData {
    let mut t = TransformData::default();
    set(&mut t);
    t
}

const SMALL: Fill = Fill {
    x: 0.1,
    y: 0.2,
    scale_x: 0.5,
    scale_y: 0.4,
    mipmap: false,
};

fn entrance(property: &str, from: f32, to: f32, duration: i32, tween: &str) -> Entrance {
    Entrance {
        property: property.into(),
        from,
        to,
        duration,
        tween: tween.into(),
    }
}

/// Each property by itself, then the ways they work on each other.
fn cases() -> Vec<(&'static str, TransformData)> {
    let anchor = |x, y| Some(Anchor { x, y });
    let half = Fill {
        x: 0.5,
        y: 0.5,
        scale_x: 0.5,
        scale_y: 0.5,
        mipmap: false,
    };
    vec![
        ("fill", only(|t| t.fill = Some(SMALL))),
        (
            "fill, mirrored",
            only(|t| {
                t.fill = Some(Fill {
                    x: 1.0,
                    scale_x: -1.0,
                    ..Fill::default()
                })
            }),
        ),
        (
            "fill, partly off screen",
            only(|t| {
                t.fill = Some(Fill {
                    x: -0.3,
                    y: 0.6,
                    ..Fill::default()
                })
            }),
        ),
        (
            "fill with mipmap",
            only(|t| {
                t.fill = Some(Fill {
                    mipmap: true,
                    ..SMALL
                })
            }),
        ),
        (
            "clip",
            only(|t| {
                t.clip = Some(Clip {
                    x: 0.2,
                    y: 0.1,
                    width: 0.5,
                    height: 0.6,
                })
            }),
        ),
        (
            "crop",
            only(|t| {
                t.crop = Some(Crop {
                    left: 0.1,
                    top: 0.2,
                    right: 0.8,
                    bottom: 0.7,
                })
            }),
        ),
        ("anchor", only(|t| t.anchor = anchor(0.5, 0.5))),
        ("anchor, off centre", only(|t| t.anchor = anchor(0.2, 0.9))),
        ("rotation 45", only(|t| t.rotation = Some(45.0))),
        ("rotation 90", only(|t| t.rotation = Some(90.0))),
        ("rotation -30", only(|t| t.rotation = Some(-30.0))),
        ("rotation 180", only(|t| t.rotation = Some(180.0))),
        (
            "perspective",
            only(|t| {
                t.perspective = Some(Perspective {
                    ul_x: 0.1,
                    ul_y: 0.1,
                    ur_x: 0.8,
                    ur_y: 0.0,
                    lr_x: 0.9,
                    lr_y: 0.9,
                    ll_x: 0.0,
                    ll_y: 0.7,
                    mipmap: false,
                })
            }),
        ),
        ("opacity", only(|t| t.opacity = Some(0.35))),
        ("opacity 0", only(|t| t.opacity = Some(0.0))),
        ("brightness", only(|t| t.brightness = Some(0.4))),
        ("brightness above 1", only(|t| t.brightness = Some(1.3))),
        ("contrast", only(|t| t.contrast = Some(0.5))),
        ("contrast above 1", only(|t| t.contrast = Some(1.5))),
        ("saturation", only(|t| t.saturation = Some(0.3))),
        ("saturation 0", only(|t| t.saturation = Some(0.0))),
        ("volume", only(|t| t.volume = Some(0.25))),
        (
            "levels",
            only(|t| {
                t.levels = Some(Levels {
                    min_in: 0.1,
                    max_in: 0.9,
                    gamma: 1.4,
                    min_out: 0.2,
                    max_out: 0.8,
                })
            }),
        ),
        // Together.
        (
            "rotation about a corner",
            only(|t| {
                t.rotation = Some(20.0);
                t.anchor = anchor(0.0, 1.0);
            }),
        ),
        (
            "a small picture turned about its middle",
            only(|t| {
                t.fill = Some(half);
                t.anchor = anchor(0.5, 0.5);
                t.rotation = Some(30.0);
            }),
        ),
        (
            "crop, turned and clipped",
            only(|t| {
                t.fill = Some(half);
                t.crop = Some(Crop {
                    left: 0.0,
                    top: 0.0,
                    right: 0.75,
                    bottom: 1.0,
                });
                t.clip = Some(Clip {
                    x: 0.0,
                    y: 0.3,
                    width: 1.0,
                    height: 0.4,
                });
                t.rotation = Some(-45.0);
            }),
        ),
        (
            "every colour setting",
            only(|t| {
                t.opacity = Some(0.8);
                t.brightness = Some(1.2);
                t.contrast = Some(0.7);
                t.saturation = Some(0.6);
            }),
        ),
        // An entrance, where it ends.
        (
            "opacity entrance alone",
            only(|t| t.entrance = Some(entrance("opacity", 0.0, 1.0, 10, "Linear"))),
        ),
        (
            "opacity entrance over an opacity",
            only(|t| {
                t.opacity = Some(0.2);
                t.entrance = Some(entrance("opacity", 0.0, 0.6, 10, "EaseOutSine"));
            }),
        ),
        (
            "rotation entrance into a small picture",
            only(|t| {
                t.fill = Some(half);
                t.entrance = Some(entrance("rotation", 90.0, 15.0, 10, "EaseInOutExponential"));
            }),
        ),
    ]
}

// ---------------------------------------------------------------------------
// The items
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Content {
    Still,
    Movie,
    Template,
    Html,
    Scroller,
    Audio,
}

/// Where the HTML item's page is served.
const PAGE_PORT: u16 = 5298;

impl Content {
    fn available(self) -> bool {
        match self {
            Content::Still | Content::Scroller => true,
            Content::Movie | Content::Audio => plays_clips(),
            Content::Template | Content::Html => has_html(),
        }
    }

    fn xml(self) -> String {
        let (kind, name, own) = match self {
            Content::Still => ("STILL", "CORNERS", String::new()),
            Content::Movie => ("MOVIE", "QUARTERS", String::new()),
            Content::Template => ("TEMPLATE", "CORNERS", "<flashlayer>1</flashlayer>".into()),
            Content::Html => (
                "HTML",
                "Page",
                format!("<url>http://{HOST}:{PAGE_PORT}/</url>"),
            ),
            Content::Scroller => ("IMAGESCROLLER", "TALL", "<speed>30</speed>".into()),
            Content::Audio => ("AUDIO", "QUARTERS", String::new()),
        };
        format!(
            "<type>{kind}</type><devicename>{SERVER}</devicename><label>Item</label>\
             <name>{name}</name><channel>1</channel><videolayer>{LAYER}</videolayer>{own}"
        )
    }
}

/// A rundown file: a group holding one item (Extract works in a group).
fn rundown_of(content: Content, transform: &TransformData) -> CommandRundown {
    let mut writer = XmlWriter::to_string_target();
    transform.write_properties(&mut writer);
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
         <allowremotetriggering>false</allowremotetriggering>\
         <item><type>GROUP</type><label>Group</label><expanded>true</expanded><items>\
         <item>{}{}</item></items></item></items>",
        content.xml(),
        writer.into_string()
    );
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&xml).expect("the rundown opens");
    rundown.take_effects();
    rundown
}

async fn serve_the_page() {
    let listener = tokio::net::TcpListener::bind((HOST, PAGE_PORT))
        .await
        .unwrap_or_else(|e| panic!("port {PAGE_PORT} for the HTML item's page: {e}"));
    let page = include_str!("../server/template/CORNERS.html");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = socket.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    page.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(page.as_bytes()).await;
            });
        }
    });
}

// ---------------------------------------------------------------------------
// The stage: the client, the server and what is on it
// ---------------------------------------------------------------------------

struct Stage {
    probe: Probe,
    client: Client,
    device: SharedDevice,
    snaps: PathBuf,
    taken: usize,
}

impl Stage {
    async fn set() -> Stage {
        let mut probe = Probe::connect().await;
        probe.reset().await;
        let client = Client::start(&[]).await;
        let device = client.devices.device_by_name(SERVER).expect("the server");
        let work = std::env::var_os("CASPAR_WORK")
            .expect("CASPAR_WORK names the folder start.sh ran the server in");
        let snaps = PathBuf::from(work).join("media/snaps");
        std::fs::create_dir_all(&snaps).unwrap();
        Stage {
            probe,
            client,
            device,
            snaps,
            taken: 0,
        }
    }

    async fn strike(mut self) {
        self.probe.reset().await;
        let _ = std::fs::remove_dir_all(&self.snaps);
        self.client.stop();
    }

    /// An empty stage where every layer has odd mixer values, as after other
    /// items.
    async fn dirty(&mut self) {
        self.probe.reset().await;
        for layer in ["1-9", "1-10", "1-11", "2-10"] {
            for value in [
                "FILL 0.3 0.1 0.6 0.7",
                "CLIP 0.05 0.05 0.8 0.85",
                "CROP 0.1 0.15 0.9 0.95",
                "ANCHOR 0.3 0.4",
                "ROTATION 12",
                "PERSPECTIVE 0.1 0 0.9 0 1 0.9 0 1",
                "OPACITY 0.9",
                "BRIGHTNESS 0.8",
                "CONTRAST 0.7",
                "SATURATION 0.6",
                "VOLUME 0.45",
                "LEVELS 0.1 0.9 1.2 0.1 0.8",
                "BLEND Screen",
            ] {
                self.probe.ok(&format!("MIXER {layer} {value}")).await;
            }
        }
    }

    /// Plays every row of the rundown's group from the top and waits until
    /// the server has answered all of it. Gives back what was sent, and what
    /// the server refused.
    async fn play(&mut self, rundown: CommandRundown) -> (Vec<String>, Vec<String>) {
        let rows = {
            let tree = rundown.tree();
            tree.children(Some(tree.top_level()[0])).to_vec()
        };
        let mut replies = self.device.subscribe();
        let env = CoreEnv::new(
            Arc::clone(&self.client.database),
            self.client.devices.clone(),
        );
        let host = CoreHost::new(env.clone(), Arc::clone(&self.client.events));
        let (on_air, mut events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
        for row in rows {
            on_air.execute(PlayoutType::Play, ActionSource::KeyPress, Some(row), false);
        }
        let mut sent = Vec::new();
        let mut refused = Vec::new();
        let mut answered = 0;
        within("the server's replies", 10, async {
            while sent.is_empty() || answered < sent.len() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                while let Ok(event) = events.try_recv() {
                    if let Event::Send { command, .. } = event {
                        sent.push(command);
                    }
                }
                take(&mut replies, |event| match event {
                    DeviceEvent::Received(_) => answered += 1,
                    DeviceEvent::CommandFailed { line, .. } => refused.push(line),
                    _ => {}
                });
            }
        })
        .await;
        (sent, refused)
    }

    async fn number(&mut self, layer: &str, property: &str) -> f32 {
        self.values(layer, property).await[0]
    }

    async fn values(&mut self, layer: &str, property: &str) -> Vec<f32> {
        let reply = self.probe.ok(&format!("MIXER {layer} {property}")).await;
        reply
            .data
            .split_whitespace()
            .map(|n| n.parse().unwrap_or_else(|_| panic!("{property}: {n}")))
            .collect()
    }

    /// Everything the mixer says about a layer.
    async fn mixer(&mut self, layer: &str) -> Vec<(&'static str, Vec<f32>)> {
        let mut all = Vec::new();
        for property in [
            "FILL",
            "CLIP",
            "CROP",
            "ANCHOR",
            "ROTATION",
            "PERSPECTIVE",
            "OPACITY",
            "BRIGHTNESS",
            "CONTRAST",
            "SATURATION",
            "VOLUME",
            "LEVELS",
            "KEYER",
        ] {
            all.push((property, self.values(layer, property).await));
        }
        let blend = self.blend(layer).await;
        let index = BLEND_NAMES
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&blend));
        all.push(("BLEND", vec![index.map_or(-1.0, |i| i as f32)]));
        all
    }

    async fn blend(&mut self, layer: &str) -> String {
        let reply = self.probe.ok(&format!("MIXER {layer} BLEND")).await;
        reply.data.trim().replace('_', "")
    }

    /// A picture of channel 1 as it is now.
    async fn picture(&mut self) -> image::RgbaImage {
        self.taken += 1;
        let name = format!("{}-{}", std::process::id(), self.taken);
        self.probe.ok(&format!("ADD 1 IMAGE snaps/{name}")).await;
        let file = self.snaps.join(format!("{name}.png"));
        // The server writes it in the background: read it until it is whole.
        let picture = until("the server's picture", 10, || {
            let bytes = std::fs::read(&file).ok()?;
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()
        })
        .await;
        let _ = std::fs::remove_file(&file);
        picture.to_rgba8()
    }

    /// Takes pictures until `look` finds nothing wrong, for as long as
    /// content may take to come up; else what was wrong with the last one.
    async fn looks(&mut self, look: impl Fn(&image::RgbaImage) -> Vec<String>) -> Vec<String> {
        let start = Instant::now();
        loop {
            let picture = self.picture().await;
            let wrong = look(&picture);
            if wrong.is_empty() || start.elapsed() > Duration::from_secs(4) {
                if !wrong.is_empty() {
                    if let Some(folder) = std::env::var_os("TRANSFORM_PICTURES") {
                        let file = format!("{}.png", self.taken);
                        let _ = picture.save(PathBuf::from(folder).join(file));
                    }
                }
                return wrong;
            }
        }
    }
}

fn take(replies: &mut Subscription<DeviceEvent>, mut with: impl FnMut(DeviceEvent)) {
    while let Some(event) = replies.try_recv() {
        with(event);
    }
}

// ---------------------------------------------------------------------------
// What should be there
// ---------------------------------------------------------------------------

/// What the mixer should say of an item with this transform once its
/// entrance has ended. An item with an entrance and nothing else sets only
/// the entrance's property; `before` is what the layer had.
fn expected_mixer(
    t: &TransformData,
    before: &[(&'static str, Vec<f32>)],
) -> Vec<(&'static str, Vec<f32>)> {
    let mut all = if t.has_any_transform() {
        let (fill, anchor) = t.placement();
        let clip = t.clip.unwrap_or_default();
        let crop = t.crop.unwrap_or_default();
        let p = t.perspective.unwrap_or_default();
        let l = t.levels.unwrap_or_default();
        vec![
            ("FILL", vec![fill.x, fill.y, fill.scale_x, fill.scale_y]),
            ("CLIP", vec![clip.x, clip.y, clip.width, clip.height]),
            ("CROP", vec![crop.left, crop.top, crop.right, crop.bottom]),
            ("ANCHOR", vec![anchor.x, anchor.y]),
            ("ROTATION", vec![t.rotation.unwrap_or(0.0)]),
            (
                "PERSPECTIVE",
                vec![
                    p.ul_x, p.ul_y, p.ur_x, p.ur_y, p.lr_x, p.lr_y, p.ll_x, p.ll_y,
                ],
            ),
            ("OPACITY", vec![t.opacity.unwrap_or(1.0)]),
            ("BRIGHTNESS", vec![t.brightness.unwrap_or(1.0)]),
            ("CONTRAST", vec![t.contrast.unwrap_or(1.0)]),
            ("SATURATION", vec![t.saturation.unwrap_or(1.0)]),
            ("VOLUME", vec![t.volume.unwrap_or(1.0)]),
            (
                "LEVELS",
                vec![l.min_in, l.max_in, l.gamma, l.min_out, l.max_out],
            ),
            ("KEYER", vec![f32::from(u8::from(t.keyer == Some(true)))]),
            ("BLEND", vec![t.blend_mode.unwrap_or(0) as f32]),
        ]
    } else {
        before.to_vec()
    };
    if let Some(e) = &t.entrance {
        let entry = all
            .iter_mut()
            .find(|(property, _)| property.eq_ignore_ascii_case(&e.property));
        entry.expect("a property the mixer has").1 = vec![e.to];
    }
    all
}

fn differences(
    wanted: &[(&'static str, Vec<f32>)],
    got: &[(&'static str, Vec<f32>)],
) -> Vec<String> {
    wanted
        .iter()
        .zip(got)
        .filter(|((_, w), (_, g))| {
            w.len() != g.len() || w.iter().zip(g).any(|(w, g)| (w - g).abs() > 0.0005)
        })
        .map(|((name, w), (_, g))| format!("{name} is {g:?}, not {w:?}"))
        .collect()
}

type Rgb = [f32; 3];

/// CORNERS' colours: upper left, upper right, lower right, lower left.
const CORNERS: [Rgb; 4] = [
    [200.0, 60.0, 40.0],
    [40.0, 180.0, 70.0],
    [50.0, 80.0, 210.0],
    [210.0, 190.0, 60.0],
];

/// What the levels and then the colour settings make of a colour.
fn coloured(t: &TransformData, colour: Rgb) -> Rgb {
    let ended = |property: &str, own: Option<f32>| match &t.entrance {
        Some(e) if e.property == property => e.to,
        _ => own.unwrap_or(1.0),
    };
    let l = t.levels.unwrap_or_default();
    let c = colour.map(|v| {
        let v = ((v / 255.0 - l.min_in) / (l.max_in - l.min_in)).clamp(0.0, 1.0);
        l.min_out + (l.max_out - l.min_out) * v.powf(1.0 / l.gamma)
    });
    let c = c.map(|v| v * ended("brightness", t.brightness));
    // 2.5.0 hands its shader green's share for blue as well (`shader.cpp`
    // passes `value1` twice), so blue turns to a much lighter grey there.
    let blue = if server_version() == (2, 5) {
        0.7152
    } else {
        0.0722
    };
    let grey = 0.2126 * c[0] + 0.7152 * c[1] + blue * c[2];
    let (saturation, contrast) = (
        ended("saturation", t.saturation),
        ended("contrast", t.contrast),
    );
    c.map(|v| grey + (v - grey) * saturation)
        .map(|v| 0.5 + (v - 0.5) * contrast)
        .map(|v| v.clamp(0.0, 1.0) * 255.0)
}

/// What is wrong with a picture of an item with this transform. Points
/// within a hundredth of the screen of an edge are not looked at.
fn picture_faults(
    picture: &image::RgbaImage,
    content: Content,
    t: &TransformData,
    tolerance: f32,
) -> Vec<String> {
    const EDGE: f32 = 0.01;
    let corners = t.outline(ASPECT);
    let crop = t.crop.unwrap_or_default();
    let clip = t.clip.unwrap_or_default();
    let opacity = match &t.entrance {
        Some(e) if e.property == "opacity" => e.to,
        _ => t.opacity.unwrap_or(1.0),
    };
    let mut faults = Vec::new();
    let mut check = |x: f32, y: f32, wanted: Option<Rgb>| {
        let pixel = picture
            .get_pixel(
                ((x * picture.width() as f32) as u32).min(picture.width() - 1),
                ((y * picture.height() as f32) as u32).min(picture.height() - 1),
            )
            .0
            .map(f32::from);
        let fault = match wanted {
            // Nothing there: transparent.
            None => pixel[3] > 2.0,
            Some(colour) => {
                (pixel[3] - opacity * 255.0).abs() > 3.0
                    || (0..3).any(|i| (pixel[i] - colour[i]).abs() > tolerance)
            }
        };
        if fault {
            let wanted = wanted.map(|c| (c.map(f32::round), opacity));
            faults.push(format!("at {x:.3} {y:.3}: {pixel:?}, not {wanted:?}"));
        }
    };
    let colour_at = |tx: f32, ty: f32| -> Rgb {
        if content == Content::Scroller {
            return coloured(t, CORNERS[0]);
        }
        let corner = match (tx < 0.5, ty < 0.5) {
            (true, true) => 0,
            (false, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        coloured(t, CORNERS[corner])
    };

    // How far inside (positive) or outside an outline a point is, for either
    // way round (a negative scale mirrors it).
    let inside = |corners: &[(f32, f32); 4], x: f32, y: f32| -> f32 {
        let sides = || (0..4).map(|i| (corners[i], corners[(i + 1) % 4]));
        let area: f32 = sides().map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
        sides()
            .map(|(a, b)| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let cross = dx * (y - a.1) - dy * (x - a.0);
                cross * area.signum() / dx.hypot(dy).max(1e-6)
            })
            .fold(f32::INFINITY, f32::min)
    };
    // The picture that scrolls is longer than the screen and the server does
    // not cut it off at the fill: it runs on past the top and bottom, how far
    // depends on where it has got to.
    let reach = if content == Content::Scroller {
        let [ul, ur, lr, ll] = corners;
        let past = |from: (f32, f32), to: (f32, f32)| {
            (to.0 + 9.0 * (to.0 - from.0), to.1 + 9.0 * (to.1 - from.1))
        };
        [past(ll, ul), past(lr, ur), past(ur, lr), past(ul, ll)]
    } else {
        corners
    };
    let in_clip = |x: f32, y: f32| {
        (x - clip.x)
            .min(y - clip.y)
            .min(clip.x + clip.width - x)
            .min(clip.y + clip.height - y)
    };
    let shows = opacity > 0.0;
    let straight = t.perspective.is_none();

    for column in 0..48 {
        for row in 0..27 {
            let (x, y) = ((column as f32 + 0.5) / 48.0, (row as f32 + 0.5) / 27.0);
            let depth = inside(&corners, x, y).min(in_clip(x, y));
            let nowhere = inside(&reach, x, y).min(in_clip(x, y)) < -EDGE;
            if depth < EDGE && !nowhere {
                continue;
            }
            if nowhere || !shows {
                check(x, y, None);
                continue;
            }
            if !straight {
                // Which part of a picture out of true shows here is the
                // server's sum; its corners are looked at below.
                continue;
            }
            let (o, r, d) = (corners[0], corners[1], corners[3]);
            let (ax, ay) = (r.0 - o.0, r.1 - o.1);
            let (bx, by) = (d.0 - o.0, d.1 - o.1);
            let det = ax * by - bx * ay;
            let s = ((x - o.0) * by - bx * (y - o.1)) / det;
            let v = (ax * (y - o.1) - ay * (x - o.0)) / det;
            let tx = crop.left + s * (crop.right - crop.left);
            let ty = crop.top + v * (crop.bottom - crop.top);
            let seam = (tx - 0.5).abs() < 0.03 || (ty - 0.5).abs() < 0.03;
            if seam && content != Content::Scroller {
                continue;
            }
            check(x, y, Some(colour_at(tx, ty)));
        }
    }
    if !straight && shows {
        let middle = corners
            .iter()
            .fold((0.0, 0.0), |m, c| (m.0 + c.0 / 4.0, m.1 + c.1 / 4.0));
        for (i, c) in corners.iter().enumerate() {
            let at = |a: f32, b: f32| a + (b - a) * 0.12;
            check(
                at(c.0, middle.0),
                at(c.1, middle.1),
                Some(coloured(t, CORNERS[i])),
            );
        }
    }
    faults
}

/// Plays one item with one transform and lists everything wrong.
async fn faults_of(stage: &mut Stage, content: Content, t: &TransformData) -> Vec<String> {
    stage.dirty().await;
    // An entrance alone leaves the other mixer values as they are, so that
    // one starts from a clean layer.
    if !t.has_any_transform() {
        stage.probe.ok("MIXER 1-10 CLEAR").await;
    }
    let before = stage.mixer("1-10").await;
    let mut neighbours = Vec::new();
    for layer in NEIGHBOURS {
        neighbours.push(stage.mixer(layer).await);
    }

    let (sent, refused) = stage.play(rundown_of(content, t)).await;
    // `MIXER ... MIPMAP` went away with server 2.2; the client still sends it
    // when Mipmap is ticked, for older ones. The refusal does no harm: the
    // rest is checked below.
    let mipmap = t.fill.is_some_and(|f| f.mipmap);
    let mut faults: Vec<String> = refused
        .into_iter()
        .skip(usize::from(mipmap))
        .map(|line| format!("the server refused: {line}"))
        .collect();
    if t.entrance.is_some() {
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    faults.extend(differences(
        &expected_mixer(t, &before),
        &stage.mixer("1-10").await,
    ));
    for (layer, before) in NEIGHBOURS.iter().zip(&neighbours) {
        let now = stage.mixer(layer).await;
        faults.extend(
            differences(before, &now)
                .into_iter()
                .map(|fault| format!("{layer}: {fault}")),
        );
    }
    // The server draws a scroller's picture as a row of tiles and crops, bends
    // and (in 2.4) turns each about its own place, so those come out in
    // pieces. Nothing a client sends changes that; there only the mixer's
    // values are held to the item.
    let turns = t.rotation.is_some() || t.outline(ASPECT)[0].1 != t.outline(ASPECT)[1].1;
    let in_tiles =
        content == Content::Scroller && (t.crop.is_some() || t.perspective.is_some() || turns);
    if content != Content::Audio && !in_tiles {
        // A clip and a page are not colour for colour what was drawn.
        let tolerance = match content {
            Content::Still | Content::Scroller => 3.0,
            _ => 12.0,
        };
        let mut wrong = stage
            .looks(|picture| picture_faults(picture, content, t, tolerance))
            .await;
        if wrong.len() > 4 {
            let more = wrong.len() - 4;
            wrong.truncate(4);
            wrong.push(format!("and {more} more points"));
        }
        faults.extend(wrong);
    }
    if !faults.is_empty() {
        faults.push(format!("sent:\n      {}", sent.join("\n      ")));
    }
    faults
}

fn report(all: Vec<(String, Vec<String>)>) {
    let failed: Vec<String> = all
        .iter()
        .filter(|(_, faults)| !faults.is_empty())
        .map(|(name, faults)| format!("{name}\n    {}", faults.join("\n    ")))
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {} are not as they should be:\n\n{}",
        failed.len(),
        all.len(),
        failed.join("\n\n")
    );
    eprintln!("{} cases are as they should be", all.len());
}

async fn every_case_on(content: Content) {
    if !content.available() {
        eprintln!("this server cannot play a {content:?} item; skipped");
        return;
    }
    if content == Content::Html {
        serve_the_page().await;
    }
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (name, t) in cases() {
        let faults = faults_of(&mut stage, content, &t).await;
        all.push((format!("{content:?}, {name}"), faults));
    }
    stage.strike().await;
    report(all);
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

macro_rules! every_transform_on {
    ($($test:ident: $content:ident,)*) => {$(
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        #[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
        async fn $test() {
            every_case_on(Content::$content).await;
        }
    )*};
}

every_transform_on! {
    every_transform_on_a_still: Still,
    every_transform_on_a_movie: Movie,
    every_transform_on_a_template: Template,
    every_transform_on_a_web_page: Html,
    every_transform_on_an_image_scroller: Scroller,
    every_transform_on_an_audio_clip: Audio,
}

/// How loud channel 1 is, from the server's own level reports.
async fn loudness(levels: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<OscValue>>) -> f64 {
    // What was already on its way, and the first frames of the change.
    tokio::time::sleep(Duration::from_millis(500)).await;
    while levels.try_recv().is_ok() {}
    let mut loudest: f64 = 0.0;
    for _ in 0..10 {
        let report = within("an audio level", 10, levels.recv()).await.unwrap();
        loudest = loudest.max(to_double(report.first()).abs());
    }
    loudest
}

/// The volume is heard, on the two items that have sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn the_embedded_volume_is_heard() {
    // 2.5 reports no levels on a channel that has no output (README.md).
    if !plays_clips() || server_version() >= (2, 5) {
        eprintln!("this server plays no clip or reports no levels here; skipped");
        return;
    }
    let mut stage = Stage::set().await;
    let address = stage.client.osc_address();
    let (_subscription, mut levels) = stage
        .client
        .subscribe(&format!("{address}/channel/1/mixer/audio/volume"));
    let mut all = Vec::new();
    for content in [Content::Movie, Content::Audio] {
        let mut heard = Vec::new();
        for t in [
            TransformData::default(),
            only(|t| t.volume = Some(1.0)),
            only(|t| t.volume = Some(0.5)),
            only(|t| t.volume = Some(0.0)),
            only(|t| t.entrance = Some(entrance("volume", 0.0, 0.25, 10, "Linear"))),
        ] {
            stage.probe.reset().await;
            stage.play(rundown_of(content, &t)).await;
            heard.push(loudness(&mut levels).await);
        }
        let full = heard[0];
        let mut faults = Vec::new();
        if full < 1.0 {
            faults.push(format!("no sound at all: {heard:?}"));
        }
        for (got, wanted) in heard.iter().zip([1.0, 1.0, 0.5, 0.0, 0.25]) {
            if (got / full - wanted).abs() > 0.03 {
                faults.push(format!("{} of full volume, not {wanted}", got / full));
            }
        }
        all.push((format!("{content:?}, volume"), faults));
    }
    stage.strike().await;
    report(all);
}

/// An entrance runs from its From to its To, whatever the layer had before
/// and whether or not the item sets anything else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn every_entrance_runs_from_its_from_to_its_to() {
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (property, from, to) in [
        ("opacity", 0.0, 0.8),
        ("rotation", -90.0, 30.0),
        ("brightness", 0.1, 1.1),
        ("contrast", 0.2, 1.2),
        ("saturation", 0.0, 1.0),
        ("volume", 0.05, 0.95),
        // And down.
        ("opacity", 1.0, 0.1),
    ] {
        for with_others in [false, true] {
            let t = only(|t| {
                t.entrance = Some(entrance(property, from, to, 50, "Linear"));
                if with_others {
                    t.fill = Some(SMALL);
                }
            });
            stage.dirty().await;
            let (sent, refused) = stage.play(rundown_of(Content::Still, &t)).await;
            // How far along it is, 0 at From and 1 at To, as it runs.
            let query = property.to_uppercase();
            let start = Instant::now();
            let mut seen: Vec<f32> = Vec::new();
            while start.elapsed() < Duration::from_millis(1600) {
                let value = stage.number("1-10", &query).await;
                seen.push((value - from) / (to - from));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let mut faults: Vec<String> = refused;
            if seen[0] > 0.35 {
                faults.push(format!("first seen {} of the way", seen[0]));
            }
            if seen.iter().any(|v| !(-0.001..=1.001).contains(v)) {
                faults.push("went outside From and To".into());
            }
            if seen.windows(2).any(|w| w[1] < w[0] - 0.001) {
                faults.push("went back".into());
            }
            if !seen.iter().any(|v| (0.3..0.7).contains(v)) {
                faults.push("never seen half way".into());
            }
            if (seen.last().unwrap() - 1.0).abs() > 0.001 {
                faults.push(format!("ended {} of the way", seen.last().unwrap()));
            }
            if !faults.is_empty() {
                faults.push(format!("{seen:?}"));
                faults.push(format!("sent:\n      {}", sent.join("\n      ")));
            }
            let with = if with_others { "with a fill" } else { "alone" };
            all.push((format!("{property} {from} to {to}, {with}"), faults));
        }
    }
    stage.strike().await;
    report(all);
}

/// Every curve an entrance offers is one the server knows, and bends the way
/// its name says: below a straight run on the way in, above it on the way
/// out. Beside it on the next layer another item runs straight.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn every_entrance_curve_bends_as_it_is_called() {
    const FRAMES: i32 = 40;
    let mut kinds = Vec::new();
    // The Inspector's list (`ENTRANCE_TWEENS`).
    for shape in [
        "Quad",
        "Cubic",
        "Quart",
        "Quint",
        "Sine",
        "Exponential",
        "Circ",
        "Elastic",
        "Back",
        "Bounce",
    ] {
        // Where each half of the run lies: -1 below straight, 1 above.
        for (way, first, second) in [
            ("EaseIn", -1.0, -1.0),
            ("EaseOut", 1.0, 1.0),
            ("EaseInOut", -1.0, 1.0),
            ("EaseOutIn", 1.0, -1.0),
        ] {
            kinds.push((format!("{way}{shape}"), first, second));
        }
    }
    kinds.push(("Linear".into(), 0.0, 0.0));
    kinds.push(("EaseNone".into(), 0.0, 0.0));

    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (tween, first, second) in kinds {
        stage.probe.reset().await;
        let t = |tween: &str| {
            only(|t| t.entrance = Some(entrance("brightness", 2.0, 3.0, FRAMES, tween)))
        };
        let straight = rundown_of(Content::Still, &t("Linear"));
        let mut rundown = rundown_of(Content::Still, &t(&tween));
        // The straight one, as the item above in the same group.
        let group = rundown.tree().top_level()[0];
        let source = straight
            .tree()
            .children(Some(straight.tree().top_level()[0]))[0];
        let mut reference = straight.tree().item(source).clone();
        reference.command.set_videolayer(LAYER + 1);
        rundown.tree_mut().insert(Some(group), 0, reference);

        let (_, refused) = stage.play(rundown).await;
        // How far the curve is from the straight run, by how far that is.
        let mut halves = [(0.0, 0), (0.0, 0)];
        loop {
            let along = stage.number("1-11", "BRIGHTNESS").await - 2.0;
            let curve = stage.number("1-10", "BRIGHTNESS").await - 2.0;
            if along >= 0.999 {
                break;
            }
            if along > 0.05 && (along - 0.5).abs() > 0.05 && along < 0.95 {
                let half = &mut halves[usize::from(along > 0.5)];
                *half = (half.0 + curve - along, half.1 + 1);
            }
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let end = stage.number("1-10", "BRIGHTNESS").await;

        let mut faults: Vec<String> = refused;
        if (end - 3.0).abs() > 0.001 {
            faults.push(format!("ended at {end}, not 3"));
        }
        for (name, (sum, count), way) in
            [("first", halves[0], first), ("second", halves[1], second)]
        {
            if count < 5 {
                faults.push(format!("only {count} looks at the {name} half"));
                continue;
            }
            let bend = sum / count as f32;
            let right = if way == 0.0 {
                bend.abs() < 0.04
            } else {
                bend * way > 0.02
            };
            if !right {
                faults.push(format!("the {name} half is {bend:.3} from straight"));
            }
        }
        all.push((tween, faults));
    }
    stage.strike().await;
    assert_eq!(all.len(), 42);
    report(all);
}

/// The backdrop the blend modes work on, on a layer below the item.
const BACKDROP: Rgb = [96.0, 144.0, 192.0];

/// The colour every blend mode is tried on is each quarter of the still; the
/// ones with a plain formula are held to it, and all are the server's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn every_blend_mode_is_the_server_s() {
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (index, name) in BLEND_NAMES.iter().enumerate() {
        stage.dirty().await;
        // Only the backdrop and the item are to be seen.
        stage.probe.ok("MIXER 1-5 CLEAR").await;
        stage.probe.ok("PLAY 1-5 #FF6090C0").await;
        let t = only(|t| t.blend_mode = Some(index as i32));
        let (_, refused) = stage.play(rundown_of(Content::Still, &t)).await;
        let mut faults: Vec<String> = refused;
        let blend = stage.blend("1-10").await;
        if !blend.eq_ignore_ascii_case(name) {
            faults.push(format!("the server says {blend}"));
        }
        let formula: Option<fn(f32, f32) -> f32> = match *name {
            "Normal" => Some(|_, f| f),
            "Lighten" => Some(|b, f| b.max(f)),
            "Darken" => Some(|b, f| b.min(f)),
            "Multiply" => Some(|b, f| b * f),
            "Average" => Some(|b, f| (b + f) / 2.0),
            "Add" => Some(|b, f| (b + f).min(1.0)),
            "Subtract" => Some(|b, f| (b + f - 1.0).max(0.0)),
            "Difference" => Some(|b, f| (b - f).abs()),
            "Negation" => Some(|b, f| 1.0 - (1.0 - b - f).abs()),
            "Exclusion" => Some(|b, f| b + f - 2.0 * b * f),
            "Screen" => Some(|b, f| 1.0 - (1.0 - b) * (1.0 - f)),
            _ => None,
        };
        let wrong = stage
            .looks(|picture| {
                let mut wrong = Vec::new();
                let mut same = true;
                for (i, (x, y)) in [(320, 180), (960, 180), (960, 540), (320, 540)]
                    .into_iter()
                    .enumerate()
                {
                    let pixel = picture.get_pixel(x, y).0.map(f32::from);
                    let far = |wanted: Rgb| (0..3).any(|c| (pixel[c] - wanted[c]).abs() > 3.0);
                    same &= !far(CORNERS[i]) || !far(BACKDROP);
                    if let Some(formula) = formula {
                        let wanted: Rgb = std::array::from_fn(|c| {
                            formula(BACKDROP[c] / 255.0, CORNERS[i][c] / 255.0) * 255.0
                        });
                        if far(wanted) {
                            wrong.push(format!("quarter {i}: {pixel:?}, not {wanted:?}"));
                        }
                    }
                }
                // The server knows Soft_Light but draws it as Normal (2.4 and
                // 2.5 have its line in shader.frag commented out).
                if formula.is_none() && same && *name != "SoftLight" {
                    wrong.push("the picture is not blended".into());
                }
                wrong
            })
            .await;
        faults.extend(wrong);
        all.push((format!("blend mode {name}"), faults));
    }
    stage.strike().await;
    report(all);
}

/// An item that is a key is not seen; the layer above shows only through it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn a_keyer_item_cuts_the_layer_above() {
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for keyer in [true, false] {
        stage.probe.reset().await;
        stage.probe.ok("PLAY 1-11 #FF6090C0").await;
        stage.probe.ok("MIXER 1-11 FILL 0 0 1 0.5").await;
        // The key covers the left half.
        let t = only(|t| {
            t.keyer = Some(keyer);
            t.fill = Some(Fill {
                scale_x: 0.5,
                ..Fill::default()
            });
        });
        let (_, refused) = stage.play(rundown_of(Content::Still, &t)).await;
        let mut faults: Vec<String> = refused;
        let wrong = stage
            .looks(|picture| {
                // Above left, above right, below left, below right.
                let seen = [(80, 90), (960, 90), (80, 540), (960, 540)]
                    .map(|(x, y)| picture.get_pixel(x, y).0[3] > 2);
                let wanted = if keyer {
                    [true, false, false, false]
                } else {
                    [true, true, true, false]
                };
                if seen == wanted {
                    Vec::new()
                } else {
                    vec![format!("seen in {seen:?}, not {wanted:?}")]
                }
            })
            .await;
        faults.extend(wrong);
        all.push((format!("keyer {keyer}"), faults));
    }
    stage.strike().await;
    report(all);
}

/// Extract Transforms: the rows it makes, played from the top with the item
/// last, give the picture and mixer values the item gave by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn extracted_rows_look_as_the_item_did() {
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (name, t) in cases() {
        // What has no row (perspective, levels) stays in the item, and the
        // rows play without a mipmap refusal of their own to count.
        let has_row = t.has_any_transform()
            && t.perspective.is_none()
            && t.levels.is_none()
            && t.entrance.is_none()
            && !t.fill.is_some_and(|f| f.mipmap);
        if !has_row {
            continue;
        }
        stage.probe.reset().await;
        let mut rundown = rundown_of(Content::Still, &t);
        let item = {
            let tree = rundown.tree();
            tree.children(Some(tree.top_level()[0]))[0]
        };
        rundown.select(Some(item), &[item]);
        let rows = rundown.extract_transforms().expect("transforms to extract");
        assert!(rows > 0, "{name}");
        rundown.take_effects();
        let (sent, refused) = stage.play(rundown).await;
        let mut faults: Vec<String> = refused;
        faults.extend(differences(
            &expected_mixer(&t, &[]),
            &stage.mixer("1-10").await,
        ));
        let mut wrong = stage
            .looks(|picture| picture_faults(picture, Content::Still, &t, 3.0))
            .await;
        wrong.truncate(4);
        faults.extend(wrong);
        if !faults.is_empty() {
            faults.push(format!("sent:\n      {}", sent.join("\n      ")));
        }
        all.push((format!("extracted, {name}"), faults));
    }
    stage.strike().await;
    report(all);
}
