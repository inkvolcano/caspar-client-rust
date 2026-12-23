//! Open Rundown from repository and Insert Repository Changes, end to end in
//! the shell's repository host: a fake repository serves the listing and the
//! rundown over HTTP and pushes story changes over RRUP.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use caspar_panel_rundown::{RundownAction, RundownViewModel};
use caspar_rundown::RundownCommand;
use caspar_rundown_tabs::TabId;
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
    config: &Config,
    what: &str,
    mut done: impl FnMut(&RepositoryHost, &CoreRundownVm) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let _ = host.pump(vm, config);
        if done(host, vm) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn stories(vm: &CoreRundownVm, tab: TabId) -> Vec<String> {
    let rundown = vm.rundown_of(tab).unwrap();
    rundown
        .tree()
        .top_level()
        .iter()
        .map(|&id| rundown.tree().command(id).story_id().to_string())
        .collect()
}

fn fired_status(vm: &mut CoreRundownVm) -> Vec<String> {
    vm.take_fired()
        .into_iter()
        .filter_map(|event| match event {
            caspar_core::events::Event::Statusbar(e) => Some(e.message),
            _ => None,
        })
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
    let mut vm = CoreRundownVm::demo_in_memory();
    let demo = vm.active_tab().unwrap();
    host.set_rrup_port(rrup_port);
    assert_eq!(host.take_menu_state(&vm), Some(menu_state(false)));
    assert_eq!(host.take_menu_state(&vm), None, "told once");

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
    vm.take_fired();
    host.accept_dialog(&mut vm, &config);
    assert!(fired_status(&mut vm).contains(&"Opening rundown...".to_string()));
    assert!(!host.dialog_open());

    // The rundown opens in a tab of its own, in front, named after the URL;
    // the rundown that was open keeps its tab and its rows.
    let news = vm.active_tab().unwrap();
    assert_ne!(news, demo);
    assert_eq!(vm.tab_ids(), [demo, news]);
    assert_eq!(vm.rundown_of(demo).unwrap().tree().top_level().len(), 4);
    assert_eq!(vm.workspace().tab(news).unwrap().text(), "news");

    // The rundown downloads into the tab; the first row is current.
    until(&mut host, &mut vm, &config, "the rundown", |h, _| {
        !h.source(news).unwrap().is_loading()
    });
    assert_eq!(host.take_menu_state(&vm), Some(menu_state(true)));
    assert_eq!(stories(&vm, news), ["s1", "s2"]);
    let source = host.source(news).unwrap();
    assert_eq!(source.url(), rundown_url);
    assert_eq!(source.hex_hash().map(str::len), Some(32));
    let tab = &vm.view().panes[0].tabs[1];
    assert_eq!(tab.path, rundown_url);
    assert!(tab.repository);
    assert!(!tab.repository_changes_pending);
    let rundown = vm.rundown_of(news).unwrap();
    assert_eq!(rundown.current(), Some(rundown.tree().top_level()[0]));
    assert!(
        !rundown.is_locked(),
        "pasteXml(data, false, ...) does not lock"
    );

    // The device subscribes with the URL's last two pieces.
    until(&mut host, &mut vm, &config, "the connection", |h, _| {
        h.source(news).unwrap().is_connected()
    });
    let line = lines.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(line, "SUBSCRIBE news web\r\n");

    // The operator goes back to the other rundown. The repository tab keeps
    // its connection: the menus follow the tab in front, the changes still
    // reach the rundown behind it.
    vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
    assert_eq!(vm.active_tab(), Some(demo));
    assert_eq!(host.take_menu_state(&vm), Some(menu_state(false)));

    // A new story, the removal of the current story (held back) and of
    // another story (applied at once).
    let story = format!("<items>{}</items>", movie("breaking", "s3"));
    push.send(
        format!("ADD\r\ns3\r\n{story}\r\n\r\nREMOVE\r\ns1\r\n\r\nREMOVE\r\ns2\r\n\r\n")
            .into_bytes(),
    )
    .unwrap();
    until(&mut host, &mut vm, &config, "the changes", |_, vm| {
        stories(vm, news) == ["s3", "s1"]
    });
    assert!(vm.view().panes[0].tabs[1].repository_changes_pending);
    assert_eq!(vm.rundown_of(demo).unwrap().tree().top_level().len(), 4);

    // Back on the repository tab the operator moves off the story and
    // presses Ins in the rundown: the rundown hands the command to the
    // shell, which gives it to the host.
    vm.apply(RundownAction::SelectTab { pane: 0, index: 1 });
    assert_eq!(host.take_menu_state(&vm), Some(menu_state(true)));
    vm.edit(|r| {
        let s3 = r.tree().top_level()[0];
        r.set_current(Some(s3));
    });
    vm.take_effects();
    vm.apply(RundownAction::Key {
        tab: caspar_panel_rundown::model::TabId(news.0),
        command: caspar_panel_rundown::keys::KeyCommand::ApplyRepositoryChanges,
        held: None,
    });
    assert_eq!(vm.take_shell_commands(), [Command::InsertRepositoryChanges]);
    let handled = host.run(Command::InsertRepositoryChanges, &config, &mut vm);
    assert_eq!(handled, Handled::Yes);
    assert!(vm.take_effects().iter().any(|(tab, e)| *tab == news
        && matches!(
            e,
            caspar_rundown::Effect::Statusbar { message, .. } if message == "Updating rundown..."
        )));
    assert_eq!(stories(&vm, news), ["s3"]);
    assert!(!vm.view().panes[0].tabs[1].repository_changes_pending);

    // The tab closes: its connection goes with it, and the menus go back.
    vm.finish_close(news);
    let _ = host.pump(&mut vm, &config);
    assert_eq!(host.source_count(), 0);
    assert_eq!(host.take_menu_state(&vm), Some(menu_state(false)));
    rt.shutdown_background();
}

// difference: ui/rundown-not-rundown-data-says-so
#[test]
fn a_repository_rundown_that_is_not_rundown_data_says_so() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let http_listener = rt.block_on(async { TcpListener::bind("127.0.0.1:0").await.unwrap() });
    let http_port = http_listener.local_addr().unwrap().port();
    let rundown_url = format!("http://127.0.0.1:{http_port}/rundowns/web/news");
    rt.spawn(http(
        http_listener,
        format!("{rundown_url}\n"),
        "this is not a rundown".to_string(),
    ));

    let mut host = RepositoryHost::on_runtime(rt.handle().clone());
    let mut vm = CoreRundownVm::demo_in_memory();
    let mut config = Config::new();
    config.set(
        "RundownRepository",
        format!("http://127.0.0.1:{http_port}/list"),
    );
    host.run(Command::OpenRundownFromRepository, &config, &mut vm);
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
    host.dialog_mut().unwrap().select(Some(0));
    host.accept_dialog(&mut vm, &config);
    let news = vm.active_tab().unwrap();

    // The download may land while a command is being run, not in a frame:
    // what it has to say must still come out in the next frame.
    std::thread::sleep(Duration::from_millis(300));
    host.run(Command::OpenRundownFromRepository, &config, &mut vm);

    // The original leaves the empty tab without a word; here the status bar
    // names what came.
    let mut said = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while said.is_empty() {
        said.extend(host.pump(&mut vm, &config).into_iter().map(|m| m.text));
        assert!(Instant::now() < deadline, "nothing said");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(said, [format!("{rundown_url} is not rundown data")]);
    assert!(vm.rundown_of(news).unwrap().tree().top_level().is_empty());
}
