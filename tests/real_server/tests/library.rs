//! The Library from a real server: what `CLS`, `TLS` and `THUMBNAIL LIST`
//! give lands in the client's database, and the thumbnails come one by one
//! through the `ThumbnailWorker` with `THUMBNAIL RETRIEVE`.
//!
//! Run by `.github/workflows/real-server.yml`; by hand, start the server with
//! `tests/real_server/server/start.sh` and run
//! `cargo test -p caspar-real-server -- --ignored --test-threads=1`.

mod common;

use base64::Engine;
use common::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn media_templates_and_thumbnails_come_from_the_server() {
    // What the server says it has, asked on a connection of the test's own.
    let mut probe = Probe::connect().await;
    let cls = probe.ok("CLS").await.data;
    let tls = probe.ok("TLS").await.data;
    let thumbnails = probe.ok("THUMBNAIL LIST").await.data;
    assert!(cls.contains("\"AMB\"  MOVIE"), "CLS: {cls}");
    assert!(cls.contains("\"CARD\"  STILL"), "CLS: {cls}");
    assert!(tls.lines().any(|line| line == "REPORT"), "TLS: {tls}");

    let client = Client::start(&[("StoreThumbnailsInDatabase", "true")]).await;
    let database = &client.database;

    // -- CLS: every clip, with its type, size and timestamp ---------------
    let media = until("the media list", 20, || {
        let rows = database.get_library_media_by_device_address(HOST);
        (rows.len() == cls.lines().count()).then_some(rows)
    })
    .await;
    let mut listed: Vec<(String, String, i64, Option<String>)> = media
        .iter()
        .map(|row| {
            (
                row.name.clone(),
                row.r#type.clone(),
                row.size,
                row.timestamp.clone(),
            )
        })
        .collect();
    listed.sort();
    // The server's own lines, `"NAME"  TYPE  SIZE  TIMESTAMP  FRAMES  RATE`.
    let mut expected: Vec<(String, String, i64, Option<String>)> = cls
        .lines()
        .map(|line| {
            let (name, rest) = line[1..].split_once('"').unwrap();
            let fields: Vec<&str> = rest.split_whitespace().collect();
            (
                name.to_string(),
                fields[0].to_string(),
                fields[1].parse().unwrap(),
                Some(fields[2].to_string()),
            )
        })
        .collect();
    expected.sort();
    assert_eq!(listed, expected);
    for row in &media {
        assert_eq!(row.device_name, SERVER, "{}", row.name);
    }

    // -- TLS: the templates -------------------------------------------------
    let templates = until("the template list", 20, || {
        let rows = database.get_library_template_by_device_address(HOST);
        (rows.len() == tls.lines().count()).then_some(rows)
    })
    .await;
    let mut names: Vec<(&str, &str)> = templates
        .iter()
        .map(|row| (row.name.as_str(), row.r#type.as_str()))
        .collect();
    names.sort();
    assert_eq!(names, [("CORNERS", "TEMPLATE"), ("REPORT", "TEMPLATE")]);

    // -- THUMBNAIL LIST + RETRIEVE: one picture per clip ----------------------
    // (By name: when the server's list comes twice while the pictures are being
    // fetched, one can be stored twice.)
    let stored = until("every thumbnail", 30, || {
        let rows = database.get_thumbnail_by_device_address(HOST);
        let is_stored = |line: &str| {
            let name = line[1..].split('"').next().unwrap();
            rows.iter()
                .any(|row| row.name == name && !row.data.is_empty())
        };
        thumbnails.lines().all(is_stored).then_some(rows)
    })
    .await;
    for line in thumbnails.lines() {
        // "AMB" 20261210T071141 8510
        let (name, rest) = line[1..].split_once('"').unwrap();
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let row = stored
            .iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("no thumbnail stored for {name}"));
        assert_eq!(row.timestamp, fields[0], "{name}");
        assert_eq!(row.size, fields[1], "{name}");

        // What was stored is the server's picture: a PNG the scanner made
        // 256 pixels wide, of a 16:9 frame (TALL is ten screens high).
        let png = base64::engine::general_purpose::STANDARD
            .decode(row.data.trim())
            .unwrap_or_else(|e| panic!("{name}: thumbnail is not base64: {e}"));
        let picture = image::load_from_memory(&png)
            .unwrap_or_else(|e| panic!("{name}: thumbnail is not a picture: {e}"));
        let height = if name == "TALL" { 1440 } else { 144 };
        assert_eq!((picture.width(), picture.height()), (256, height), "{name}");

        // The same bytes the server gives when asked directly.
        let direct = probe.ok(&format!("THUMBNAIL RETRIEVE {name}")).await.data;
        assert_eq!(row.data.trim(), direct.trim(), "{name}");
    }

    // The still's thumbnail is red, the clip's is not: each landed under its
    // own name.
    let colour = |name: &str| {
        let row = stored.iter().find(|row| row.name == name).unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode(row.data.trim())
            .unwrap();
        image::load_from_memory(&png)
            .unwrap()
            .to_rgb8()
            .get_pixel(128, 72)
            .0
    };
    let card = colour("CARD");
    assert!(
        card[0] > 200 && card[1] < 50 && card[2] < 50,
        "CARD {card:?}"
    );
    assert_ne!(colour("AMB"), card);

    client.stop();
}
