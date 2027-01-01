use serde::{Deserialize, Serialize};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FILES: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: usize,
}

impl Attachment {
    pub fn valid(&self) -> bool {
        let name = &self.name;
        self.size <= MAX_BYTES
            && self.id.len() == 32
            && self.id.bytes().all(|b| b.is_ascii_hexdigit())
            && !name.trim().is_empty()
            && name.len() <= 255
            && !name.ends_with(['.', ' '])
            && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !name.chars().any(char::is_control)
    }
}

#[cfg(not(target_arch = "wasm32"))]
const PATH: &str = "/v1/desktop/note-files";

#[cfg(not(target_arch = "wasm32"))]
impl crate::GatewayDesktopSettingsClient {
    pub async fn upload_note_file(
        &self,
        kind: &str,
        name: &str,
        content: Vec<u8>,
        mut progress: impl FnMut(usize) + Send + 'static,
    ) -> Result<Attachment, String> {
        let endpoint = self.transport.endpoint();
        let content = bytes::Bytes::from(content);
        let size = content.len();
        let chunks = (0..size).step_by(65536).map(move |offset| {
            let end = (offset + 65536).min(size);
            progress(end);
            Ok::<_, std::convert::Infallible>(content.slice(offset..end))
        });
        let request = self
            .transport
            .native_transport()?
            .post(format!("{}{PATH}", endpoint.base_url()))
            .query(&[("kind", kind), ("name", name)])
            .header("content-type", "application/octet-stream")
            .header("content-length", size.to_string())
            .body(reqwest::Body::wrap_stream(futures_util::stream::iter(chunks)));
        let response =
            gateway_http::apply_request_context(request, endpoint).send().await.map_err(|err| {
                gateway_http::transport_error("POST", endpoint, PATH, err.without_url())
            })?;
        let file: Attachment =
            gateway_http::parse_json_response("POST", endpoint, PATH, response).await?;
        if !file.valid() || file.name != name || file.size != size {
            return Err("invalid attachment".into());
        }
        Ok(file)
    }

    pub async fn download_note_file(
        &self,
        kind: &str,
        file: &Attachment,
    ) -> Result<Vec<u8>, String> {
        if !file.valid() {
            return Err("invalid attachment".into());
        }
        let endpoint = self.transport.endpoint();
        let request = self
            .transport
            .native_transport()?
            .get(format!("{}{PATH}", endpoint.base_url()))
            .query(&[("kind", kind), ("id", file.id.as_str())]);
        let mut response =
            gateway_http::apply_request_context(request, endpoint).send().await.map_err(|err| {
                gateway_http::transport_error("GET", endpoint, PATH, err.without_url())
            })?;
        if !response.status().is_success() {
            return Err(gateway_http::response_error("GET", endpoint, PATH, response).await);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "attachment read failed")? {
            if chunk.len() > file.size - bytes.len() {
                return Err("invalid attachment size".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.len() != file.size {
            return Err("incomplete attachment".into());
        }
        Ok(bytes)
    }
}
