use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tower::ServiceExt;

pub(super) struct Client {
    pub router: Router,
    pub dir: String,
    pub key: String,
}

impl Client {
    pub async fn post(&self, path: &str, body: &Value, replay: bool) -> Response {
        let mut req = Request::post(path)
            .header("content-type", "application/json")
            .header("x-directory", &self.dir)
            .header("x-vw-stream-request-id", &self.key);
        if replay {
            req = req.header("last-event-id", "1");
        }
        let response = self
            .router
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        response
    }
}

pub(super) async fn events(response: Response) -> Vec<Value> {
    let bytes = to_bytes(response.into_body(), 4 << 20).await.unwrap();
    std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

// Hold the HTTP response until the test has observed the durable state and filesystem.
pub(super) struct Call {
    pub body: Value,
    pub reply: oneshot::Sender<Value>,
}

pub(super) struct Endpoint {
    pub url: String,
    pub calls: mpsc::UnboundedReceiver<Call>,
    server: tokio::task::JoinHandle<()>,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.server.abort();
    }
}

pub(super) async fn endpoint() -> Endpoint {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (tx, calls) = mpsc::unbounded_channel();
    let app = Router::new().fallback(axum::routing::get(|| async {
        Json(json!({"data":[{"id":"original"},{"id":"one"},{"id":"two"}]}))
    }).post(move |Json(body): Json<Value>| {
        let tx = tx.clone();
        async move {
            let stream = body["stream"] == true;
            let (reply,rx) = oneshot::channel();
            let _ = tx.send(Call {body,reply});
            let delta = rx.await.unwrap_or_else(|_| json!({"content":"cancelled"}));
            let finish = if delta.get("tool_calls").is_some() {"tool_calls"} else {"stop"};
            let usage = json!({"prompt_tokens":2,"completion_tokens":1,"total_tokens":3});
            if !stream {
                let result = json!({"choices":[{"message":delta,"finish_reason":finish}],"usage":usage});
                return ([("content-type","application/json")], result.to_string());
            }
            let first=json!({"choices":[{"index":0,"delta":delta}]});
            let last=json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":usage});
            ([("content-type","text/event-stream")],format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"))
        }
    }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Endpoint { url, calls, server }
}
