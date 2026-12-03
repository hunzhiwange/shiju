use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, duplex};

async fn line(reader: &mut BufReader<impl AsyncRead + Unpin>) -> Value {
    let bytes = frame(reader, &mut Vec::new()).await.unwrap().unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn windows_stakpak_stdio_keeps_fragmented_acp_frames_while_model_work_is_pending() {
    let (mut host, host_io) = duplex(4096);
    let (mut child, child_io) = duplex(4096);
    let (host_in, host_out) = tokio::io::split(host_io);
    let (child_out, child_in) = tokio::io::split(child_io);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let task = tokio::spawn(async move {
        dispatch(host_in, host_out, child_in, child_out, move |params| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                if params["op"] == "read" {
                    std::future::pending::<()>().await;
                }
                Ok(json!({"closed":true}))
            }
        })
        .await
    });
    child.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"_shiju/stakpak/model\",\"params\":{\"op\":\"read\"}}\n").await.unwrap();
    // Force the model work to begin before interleaving partial ACP traffic.
    while calls.load(Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }
    host.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":").await.unwrap();
    child
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{}}\n")
        .await
        .unwrap();
    let mut host = BufReader::new(host);
    assert_eq!(line(&mut host).await["method"], "session/update");
    host.get_mut()
        .write_all(b"\"session/cancel\",\"params\":{\"sessionId\":\"s\"}}\n")
        .await
        .unwrap();
    let mut child = BufReader::new(child);
    let rejected = line(&mut child).await;
    assert_eq!(rejected["id"], 7);
    assert_eq!(rejected["error"]["message"], "Stakpak model request cancelled");
    assert_eq!(line(&mut child).await["method"], "session/cancel");
    drop(host);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn windows_stakpak_stdio_model_errors_do_not_leak_callback_payloads() {
    let (mut host, host_io) = duplex(4096);
    let (mut child, child_io) = duplex(4096);
    let (hi, ho) = tokio::io::split(host_io);
    let (co, ci) = tokio::io::split(child_io);
    let task = tokio::spawn(async { dispatch(hi, ho, ci, co, |_| async { Err(()) }).await });
    child.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":\"m\",\"method\":\"_shiju/stakpak/model\",\"params\":{\"op\":\"open\"}}\n").await.unwrap();
    let mut child = BufReader::new(child);
    assert_eq!(
        line(&mut child).await,
        json!({"jsonrpc":"2.0","id":"m","error":{
        "code":-32000,"message":"Stakpak model request rejected"}})
    );
    host.shutdown().await.unwrap();
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn windows_stakpak_stdio_rejects_wrong_direction_and_truncated_frames() {
    let mut input = BufReader::new(&b"{\"id\":1}"[..]);
    assert!(frame(&mut input, &mut Vec::new()).await.is_err());
    let mut input = BufReader::new(std::io::Cursor::new(vec![b'x'; LIMIT + 1]));
    assert!(frame(&mut input, &mut Vec::new()).await.is_err());
    let host = &b"{\"method\":\"_shiju/stakpak/model\",\"id\":1}\n"[..];
    let child = tokio::io::empty();
    let result = dispatch(host, tokio::io::sink(), tokio::io::sink(), child, |params| async move {
        assert_eq!(params["op"], "cancel");
        Ok(json!({}))
    })
    .await;
    assert!(result.is_err());
}
