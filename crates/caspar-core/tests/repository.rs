//! A repository rundown's link against a fake RRUP server: it subscribes on
//! connect, hands on ADD and REMOVE, and subscribes again after the
//! repository went away and came back.

use std::time::Duration;

use caspar_core::RepositoryLink;
use caspar_repository::RepositoryChange;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

async fn read_line(reader: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .expect("a line in time")
        .expect("read");
    line
}

async fn next(link: &mut RepositoryLink) -> RepositoryChange {
    tokio::time::timeout(Duration::from_secs(5), link.next_change())
        .await
        .expect("a change in time")
        .expect("device alive")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn subscribes_hands_on_changes_and_resubscribes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut link = RepositoryLink::open_with_retry(
        "http://127.0.0.1:8080/rundowns/web/news-1800",
        port,
        Duration::from_millis(50),
        &tokio::runtime::Handle::current(),
    );
    assert_eq!(link.address(), "127.0.0.1");

    let (socket, _) = listener.accept().await.unwrap();
    let mut server = BufReader::new(socket);
    // The subscribe goes out from the connection-changed slot, which runs
    // when the link is read: start reading changes, then answer.
    let reader = tokio::spawn(async move {
        let mut got = Vec::new();
        got.push(next(&mut link).await);
        got.push(next(&mut link).await);
        (link, got)
    });
    assert_eq!(read_line(&mut server).await, "SUBSCRIBE news-1800 web\r\n");
    server
        .get_mut()
        .write_all(
            b"ADD\r\nstory-1\r\n<items><item><type>GROUP</type></item></items>\r\n\r\n\
              PING\r\n\r\nREMOVE\r\nstory-0\r\n\r\n",
        )
        .await
        .unwrap();
    let (mut link, got) = reader.await.unwrap();
    assert_eq!(
        got,
        vec![
            RepositoryChange::add("story-1", "<items><item><type>GROUP</type></item></items>"),
            RepositoryChange::remove("story-0"),
        ]
    );
    assert!(link.is_connected());

    // The repository restarts: the link reconnects and asks again.
    drop(server);
    let reader = tokio::spawn(async move {
        let change = next(&mut link).await;
        (link, change)
    });
    let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut server = BufReader::new(socket);
    assert_eq!(read_line(&mut server).await, "SUBSCRIBE news-1800 web\r\n");
    server
        .get_mut()
        .write_all(b"REMOVE\r\nstory-1\r\n\r\n")
        .await
        .unwrap();
    let (link, change) = reader.await.unwrap();
    assert_eq!(change, RepositoryChange::remove("story-1"));
    assert!(link.is_connected());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pump_reports_connection_and_changes_without_waiting() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut link = RepositoryLink::open_at(
        "http://localhost/p/r",
        port,
        &tokio::runtime::Handle::current(),
    );
    assert!(link.pump().changes.is_empty());
    let (socket, _) = listener.accept().await.unwrap();
    let mut server = BufReader::new(socket);
    // Wait for the connection to be reported, then pump: that subscribes.
    let mut connected = false;
    for _ in 0..100 {
        if link.pump().connection_changed {
            connected = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(connected);
    assert_eq!(read_line(&mut server).await, "SUBSCRIBE r p\r\n");
    server
        .get_mut()
        .write_all(b"REMOVE\r\na\r\n\r\nREMOVE\r\nb\r\n\r\n")
        .await
        .unwrap();
    let mut changes = Vec::new();
    for _ in 0..100 {
        changes.extend(link.pump().changes);
        if changes.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        changes,
        vec![RepositoryChange::remove("a"), RepositoryChange::remove("b")]
    );
}
