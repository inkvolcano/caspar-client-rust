//! Open Rundown from repository and Insert Repository Changes, end to end in
//! the shell's repository host: a fake repository serves the listing and the
//! rundown over HTTP and pushes story changes over RRUP.

use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use caspar_rundown::RundownCommand;
use caspar_ui::config::Config;
use caspar_ui::host::repository::{menu_state, Handled, RepositoryHost};
use caspar_ui::menu::Command;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn movie(label: &str, story: &str) -> String {
    format!(
        "<item><type>MOVIE</type><devicename>Server</devicename><label>{label}</label>\
         <name>{label}</name><storyid>{story}</storyid></item>"
    )
}

/// Serves `/list` and `/rundowns/web/news` until the runtime stops.
async fn http(listener: TcpListener, listing: String, rundown: String) {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let (listing, rundown) = (listing.clone(), rundown.clone());
        tokio::spawn(async move {
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut buf).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => request.extend_from_slice(&buf[..n]),
                }
            }
            let text = String::from_utf8_lossy(&request);
            let path = text.split(' ').nth(1).unwrap_or("").to_string();
            let body = if path == "/list" { listing } else { rundown };
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(reply.as_bytes()).await;
            let _ = socket.shutdown().await;
        });
    }
}

/// One RRUP client: every line it sends goes to `lines`, everything on
/// `push` is written to it.
async fn rrup(
    listener: TcpListener,
    lines: std_mpsc::Sender<String>,
    mut push: mpsc::UnboundedReceiver<Vec<u8>>,
) {
    let (socket, _) = listener.accept().await.unwrap();
    let (read, mut write) = socket.into_split();
    tokio::spawn(async move {
        let mut read = BufReader::new(read);
        loop {
            let mut line = String::new();
            match read.read_line(&mut line).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let _ = lines.send(line);
                }
            }
        }
    });
    while let Some(bytes) = push.recv().await {
        write.write_all(&bytes).await.unwrap();
    }
}

fn until(host: &mut RepositoryHost, what: &str, mut done: impl FnMut(&RepositoryHost) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        host.pump();
        if done(host) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn stories(host: &RepositoryHost) -> Vec<String> {
    let rundown = &host.active().unwrap().rundown;
    rundown
        .tree()
        .top_level()
        .iter()
        .map(|&id| rundown.tree().command(id).story_id().to_string())
        .collect()
}

#[test]
fn open_from_repository_then_apply_and_insert_changes() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (http_listener, rrup_listener) = rt.block_on(async {
        (
            TcpListener::bind("127.0.0.1:0").await.unwrap(),
            TcpListener::bind("127.0.0.1:0").await.unwrap(),
        )
    });
    let http_port = http_listener.local_addr().unwrap().port();
    let rrup_port = rrup_listener.local_addr().unwrap().port();
    let rundown_url = format!("http://127.0.0.1:{http_port}/rundowns/web/news");
    let rundown_xml = format!(
        "<items>{}{}</items>",
        movie("opener", "s1"),
        movie("weather", "s2")
    );
    rt.spawn(http(http_listener, format!("{rundown_url}\n"), rundown_xml));
    let (lines_tx, lines) = std_mpsc::channel();
    let (push, push_rx) = mpsc::unbounded_channel();
    rt.spawn(rrup(rrup_listener, lines_tx, push_rx));

    let mut host = RepositoryHost::on_runtime(rt.handle().clone());
    host.set_rrup_port(rrup_port);
    assert_eq!(host.take_menu_state(), Some(menu_state(false)));

    // File > Open Rundown from repository...: the listing comes from the
    // RundownRepository setting.
    let mut config = Config::new();
    config.set(
        "RundownRepository",
        format!("http://127.0.0.1:{http_port}/list"),
    );
    let (handled, _) = host.run(Command::OpenRundownFromRepository, &config);
    assert_eq!(handled, Handled::Yes);
    assert!(host.dialog_open());
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let dialog = host.dialog_mut().unwrap();
        dialog.poll();
        if !dialog.rows().is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "no listing");
        std::thread::sleep(Duration::from_millis(10));
    }
    let dialog = host.dialog_mut().unwrap();
    assert_eq!(dialog.rows()[0].name, "news");
    dialog.select(Some(0));
    let opening = host.accept_dialog();
    assert_eq!(opening[0].text, "Opening rundown...");
    assert!(!host.dialog_open());
    assert_eq!(host.take_menu_state(), Some(menu_state(true)));

    // The rundown downloads; the first row is current.
    until(&mut host, "the rundown", |h| {
        !h.active().unwrap().source.is_loading()
    });
    assert_eq!(stories(&host), ["s1", "s2"]);
    let tab = host.active().unwrap();
    assert_eq!(tab.source.url(), rundown_url);
    assert_eq!(tab.source.hex_hash().map(str::len), Some(32));
    assert_eq!(
        tab.rundown.current(),
        Some(tab.rundown.tree().top_level()[0])
    );
    assert!(
        !tab.rundown.is_locked(),
        "pasteXml(data, false, ...) does not lock"
    );

    // The device subscribes with the URL's last two pieces.
    until(&mut host, "the connection", |h| {
        h.active().unwrap().source.is_connected()
    });
    let line = lines.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(line, "SUBSCRIBE news web\r\n");

    // A new story, the removal of the selected story (held back) and of
    // another story (applied at once).
    let story = format!("<items>{}</items>", movie("breaking", "s3"));
    push.send(
        format!("ADD\r\ns3\r\n{story}\r\n\r\nREMOVE\r\ns1\r\n\r\nREMOVE\r\ns2\r\n\r\n")
            .into_bytes(),
    )
    .unwrap();
    until(&mut host, "the changes", |h| stories(h) == ["s3", "s1"]);
    assert!(host.active().unwrap().rundown.has_repository_changes());

    // The operator moves off the story and presses Ins.
    let tab = host.active_mut().unwrap();
    let s3 = tab.rundown.tree().top_level()[0];
    tab.rundown.set_current(Some(s3));
    let (handled, statuses) = host.run(Command::InsertRepositoryChanges, &config);
    assert_eq!(handled, Handled::Yes);
    assert_eq!(
        statuses.first().map(|s| s.text.as_str()),
        Some("Updating rundown...")
    );
    assert_eq!(stories(&host), ["s3"]);
    assert!(!host.active().unwrap().rundown.has_repository_changes());

    // Another rundown becomes active: the menus go back.
    host.set_active(None);
    assert_eq!(host.take_menu_state(), Some(menu_state(false)));
    rt.shutdown_background();
}
