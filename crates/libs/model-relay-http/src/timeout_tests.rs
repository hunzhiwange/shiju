use super::{REQUEST_TIMEOUT, RequestGuard, relay_body};
use axum::body::{Body, Bytes};
use futures_util::{StreamExt, stream};
use std::{io, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use tokio::time::{Instant, advance};
use tokio_util::sync::CancellationToken;

fn response(
    chunks: impl IntoIterator<Item = &'static str>,
    streaming: bool,
    expires: Option<Instant>,
) -> (Body, CancellationToken) {
    let cancel = CancellationToken::new();
    let guard = RequestGuard {
        cancel: cancel.clone(),
        _permit: Arc::new(Semaphore::new(1)).try_acquire_owned().unwrap(),
        usage: None,
    };
    let chunks = chunks.into_iter().map(|s| Ok::<_, io::Error>(Bytes::from_static(s.as_bytes())));
    let body = Body::from_stream(stream::iter(chunks.collect::<Vec<_>>()).chain(stream::pending()));
    (relay_body(body, guard, streaming, Instant::now() + REQUEST_TIMEOUT, expires), cancel)
}

#[tokio::test(start_paused = true)]
async fn active_sse_survives_total_deadlines_and_times_out_only_after_last_event() {
    let chunks = ["data: first\n\n", "da", "ta: second\r\n\r", "\n", "data: third\n\n"];
    let (body, cancel) = response(chunks, true, None);
    let mut stream = body.into_data_stream();
    for (seconds, chunk) in [180, 90, 90, 90, 290].into_iter().zip(chunks) {
        advance(Duration::from_secs(seconds)).await;
        assert_eq!(stream.next().await.unwrap().unwrap().as_ref(), chunk.as_bytes());
    }
    let last_event = Instant::now();
    assert_eq!(stream.next().await.unwrap().unwrap_err().to_string(), "relay timed out");
    assert_eq!(last_event.elapsed().as_secs(), 300);
    assert!(cancel.is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn sse_comments_and_unfinished_events_do_not_extend_first_event_timeout() {
    let start = Instant::now();
    let (body, _) = response([": heartbeat\n\n", "data: partial\n"], true, None);
    let mut stream = body.into_data_stream();
    for _ in 0..2 {
        advance(Duration::from_secs(140)).await;
        stream.next().await.unwrap().unwrap();
    }
    assert_eq!(stream.next().await.unwrap().unwrap_err().to_string(), "relay timed out");
    assert_eq!(start.elapsed().as_secs(), 300);
}

#[tokio::test(start_paused = true)]
async fn events_never_extend_a_binding_or_a_non_stream_request() {
    for (streaming, limit) in [(true, 210), (false, 120)] {
        let start = Instant::now();
        let expires = start + Duration::from_secs(210);
        let (body, cancel) = response(["data: active\n\n"], streaming, Some(expires));
        let mut stream = body.into_data_stream();
        advance(Duration::from_secs(100)).await;
        stream.next().await.unwrap().unwrap();
        assert_eq!(stream.next().await.unwrap().unwrap_err().to_string(), "relay timed out");
        assert_eq!(start.elapsed().as_secs(), limit);
        assert!(cancel.is_cancelled());
    }
}

#[tokio::test(start_paused = true)]
async fn cancellation_interrupts_an_idle_stream_immediately() {
    let (body, cancel) = response([], true, None);
    let start = Instant::now();
    cancel.cancel();
    let error = body.into_data_stream().next().await.unwrap().unwrap_err();
    assert_eq!(error.to_string(), "relay cancelled");
    assert_eq!(start.elapsed(), Duration::ZERO);
}

#[test]
fn sse_event_scanner_handles_split_utf8_bom_bare_cr_and_limit_without_allocating() {
    use super::SseEventScanner;

    let mut scanner = SseEventScanner::default();
    // UTF-8 BOM + multibyte UTF-8 split across chunks
    assert!(!scanner.push(b"\xEF\xBB\xBFdata: \xE4", 1024).unwrap());
    assert!(!scanner.push(b"\xB8\xAD\r\n", 1024).unwrap());
    assert!(scanner.push(b"\r\n", 1024).unwrap());

    // Exact bare "data" line followed by empty line completes event
    assert!(scanner.push(b"data\n\n", 1024).unwrap());

    // Bare CR not followed by LF is rejected
    let mut bad_cr = SseEventScanner::default();
    assert!(bad_cr.push(b"data: bad\rx\n\n", 1024).is_err());

    // Line exceeding limit is rejected
    let mut too_long = SseEventScanner::default();
    assert!(too_long.push(b"data: 1234567890\n", 8).is_err());
}
