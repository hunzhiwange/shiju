use super::*;
use std::collections::VecDeque;
use std::sync::Mutex;

struct MockPtyWsIo {
    pty_id: String,
    inbound: VecDeque<PtyWsInbound>,
    writes: Vec<String>,
    sent: Vec<serde_json::Value>,
    output_buffer: Arc<Mutex<String>>,
    emit_bus_on_write: bool,
}

impl PtyWsIo for MockPtyWsIo {
    async fn recv(&mut self) -> Option<PtyWsInbound> {
        self.inbound.pop_front()
    }

    async fn send_text(&mut self, text: String) -> bool {
        let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid pty json");
        self.sent.push(parsed);
        true
    }

    async fn write_pty(&mut self, text: &str) {
        self.writes.push(text.to_owned());
        if self.emit_bus_on_write {
            let cursor = {
                let mut buf = self.output_buffer.lock().unwrap();
                buf.push_str(text);
                buf.len()
            };
            let _ = agent_bus::publish(
                pty::pty::event::DATA,
                serde_json::json!({ "id": self.pty_id, "data": text, "cursor": cursor }),
                None,
            );
        }
    }

    async fn read_pty(&mut self, cursor: i64) -> Option<(String, usize)> {
        let buf = self.output_buffer.lock().unwrap();
        let start = usize::try_from(cursor.max(0)).unwrap_or(0);
        if start >= buf.len() {
            Some((String::new(), buf.len()))
        } else {
            Some((buf[start..].to_string(), buf.len()))
        }
    }
}

#[tokio::test]
async fn pty_ws_loop_delivers_output_without_starvation_during_continuous_input() {
    let pty_id = "pty-continuous-input-test".to_string();
    let mut inbound = VecDeque::new();
    for i in 0..64 {
        inbound.push_back(PtyWsInbound::Text(format!("k{i};")));
    }
    // Keep the channel open briefly after input bursts so final notification can drain.
    inbound.push_back(PtyWsInbound::Close);

    let mut io = MockPtyWsIo {
        pty_id: pty_id.clone(),
        inbound,
        writes: Vec::new(),
        sent: Vec::new(),
        output_buffer: Arc::new(Mutex::new(String::new())),
        emit_bus_on_write: true,
    };

    // Long fallback interval proves output delivery is driven by Notify events, not 50ms polling.
    drive_pty_ws_loop(&mut io, &pty_id, 0, Duration::from_secs(60)).await;

    assert!(!io.writes.is_empty(), "continuous input frames should be written to PTY");
    assert!(
        !io.sent.is_empty(),
        "PTY output must be delivered during continuous input without waiting for fallback poll"
    );
    let combined: String =
        io.sent.iter().filter_map(|msg| msg.get("data").and_then(|v| v.as_str())).collect();
    assert!(!combined.is_empty());
}

#[tokio::test]
async fn pty_ws_loop_flushes_existing_backlog_immediately_on_connect() {
    let pty_id = "pty-backlog-test".to_string();
    let mut io = MockPtyWsIo {
        pty_id: pty_id.clone(),
        inbound: VecDeque::from([PtyWsInbound::Close]),
        writes: Vec::new(),
        sent: Vec::new(),
        output_buffer: Arc::new(Mutex::new("initial backlog".to_string())),
        emit_bus_on_write: false,
    };

    drive_pty_ws_loop(&mut io, &pty_id, 0, Duration::from_secs(60)).await;

    assert_eq!(io.sent.len(), 1);
    assert_eq!(io.sent[0]["type"], "data");
    assert_eq!(io.sent[0]["data"], "initial backlog");
    assert_eq!(io.sent[0]["cursor"], 15);
}
