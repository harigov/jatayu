//! What a model's server may send at the start of a stream, read the way every
//! answer is: through rig, and the copy of `eventsource-stream` in `vendor/`.

use futures::StreamExt;
use rig_agent::core::http_client::Request;
use rig_agent::core::http_client::sse::{Event, GenericEventSource};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The messages read from a server that answers with `pieces`, each sent by
/// itself.
async fn read(pieces: &'static [&'static [u8]]) -> Vec<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let _ = socket.read(&mut [0; 4096]).await;
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                    Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
        socket.write_all(head.as_bytes()).await.unwrap();
        for piece in pieces {
            socket.write_all(format!("{:x}\r\n", piece.len()).as_bytes()).await.unwrap();
            socket.write_all(piece).await.unwrap();
            socket.write_all(b"\r\n").await.unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        socket.write_all(b"0\r\n\r\n").await.unwrap();
    });
    let request = Request::get(format!("http://{address}/")).body(Vec::<u8>::new()).unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut events = GenericEventSource::new(client, request);
    let mut said = Vec::new();
    while let Some(Ok(event)) = events.next().await {
        if let Event::Message(message) = event {
            said.push(message.data);
        }
    }
    said
}

/// RUSTSEC-2026-0733: as published, `eventsource-stream` panicked here.
#[tokio::test]
async fn a_byte_order_mark_at_the_start_is_left_out() {
    let whole = read(&[b"\xef\xbb\xbfdata: one\n\n", b"data: two\n\n"]).await;
    assert_eq!(whole, ["one", "two"]);
    let in_pieces = read(&[b"\xef", b"\xbb\xbf", b"data: one\n\n"]).await;
    assert_eq!(in_pieces, ["one"]);
    let without = read(&[b"data: one\n\n"]).await;
    assert_eq!(without, ["one"]);
}
