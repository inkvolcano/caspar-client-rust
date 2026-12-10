//! Open Rundown from repository and Insert Repository Changes, end to end in
//! the shell's repository host: a fake repository serves the listing and the
//! rundown over HTTP and pushes story changes over RRUP.

use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use caspar_panel_rundown::RundownViewModel;
use caspar_rundown::RundownCommand;
use caspar_ui::config::Config;
use caspar_ui::host::repository::{menu_state, Handled, RepositoryHost};
use caspar_ui::menu::Command;
use caspar_ui::rundown_vm::CoreRundownVm;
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

fn until(
    host: &mut RepositoryHost,
    vm: &mut CoreRundownVm,
    what: &str,
    mut done: impl FnMut(&RepositoryHost, &CoreRundownVm) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        host.pump(vm);
        if done(host, vm) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn stories(vm: &CoreRundownVm) -> Vec<String> {
    let rundown = vm.rundown();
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
    let mut vm = CoreRundownVm::demo();
    host.set_rrup_port(rrup_port);
    assert_eq!(host.take_menu_state(), Some(menu_state(false).to_vec()));

    // File > Open Rundown from repository...: the listing comes from the
    // RundownRepository setting.
    let mut config = Config::new();
    config.set(
        "RundownRepository",
        format!("http://127.0.0.1:{http_port}/list"),
    );
    let handled = host.run(Command::OpenRundownFromRepository, &config, &mut vm);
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
    let opening = host.accept_dialog(&mut vm);
    assert_eq!(opening[0].text, "Opening rundown...");
    assert!(!host.dialog_open());
    // Reload Rundown is off while the rundown downloads.
    let mut opened = menu_state(true).to_vec();
    opened.push((Command::ReloadRundown, false));
    assert_eq!(host.take_menu_state(), Some(opened));

    // The rundown downloads into the tab, which was emptied and now carries
    // the URL; the first row is current.
    until(&mut host, &mut vm, "the rundown", |h, _| {
        !h.source().unwrap().is_loading()
    });
    assert_eq!(stories(&vm), ["s1", "s2"]);
    // doOpenRundownFromUrl: ReloadRundownMenuEvent(true).
    assert_eq!(
        host.take_menu_state(),
        Some(vec![(Command::ReloadRundown, true)])
    );
    let source = host.source().unwrap();
    assert_eq!(source.url(), rundown_url);
    assert_eq!(source.hex_hash().map(str::len), Some(32));
    let tab = &vm.view().panes[0].tabs[0];
    assert_eq!(tab.path, rundown_url);
    assert!(tab.repository);
    assert!(!tab.repository_changes_pending);
    assert_eq!(
        vm.rundown().current(),
        Some(vm.rundown().tree().top_level()[0])
    );
    assert!(
        !vm.rundown().is_locked(),
        "pasteXml(data, false, ...) does not lock"
    );

    // The device subscribes with the URL's last two pieces.
    until(&mut host, &mut vm, "the connection", |h, _| {
        h.source().unwrap().is_connected()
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
    until(&mut host, &mut vm, "the changes", |_, vm| {
        stories(vm) == ["s3", "s1"]
    });
    assert!(vm.view().panes[0].tabs[0].repository_changes_pending);

    // The operator moves off the story and presses Ins in the rundown: the
    // rundown hands the command to the shell, which gives it to the host.
    vm.edit(|r| {
        let s3 = r.tree().top_level()[0];
        r.set_current(Some(s3));
    });
    vm.take_effects();
    vm.apply(caspar_panel_rundown::RundownAction::Key {
        tab: caspar_panel_rundown::model::TabId(1),
        command: caspar_panel_rundown::keys::KeyCommand::ApplyRepositoryChanges,
    });
    assert_eq!(vm.take_shell_commands(), [Command::InsertRepositoryChanges]);
    let handled = host.run(Command::InsertRepositoryChanges, &config, &mut vm);
    assert_eq!(handled, Handled::Yes);
    assert!(vm.take_effects().iter().any(|e| matches!(
        e,
        caspar_rundown::Effect::Statusbar { message, .. } if message == "Updating rundown..."
    )));
    assert_eq!(stories(&vm), ["s3"]);
    assert!(!vm.view().panes[0].tabs[0].repository_changes_pending);

    // Another rundown takes the tab: the menus go back.
    host.forget();
    assert_eq!(host.take_menu_state(), Some(menu_state(false).to_vec()));
    rt.shutdown_background();
}
