use agent_client_protocol::{ContentBlock, Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptContent {
    Text(String),
    ResourceLink {
        name: String,
        uri: String,
        mime_type: Option<String>,
    },
}

pub fn prompt_content(blocks: Vec<ContentBlock>) -> Result<Vec<PromptContent>> {
    blocks
        .into_iter()
        .map(|block| match block {
            ContentBlock::Text(text) => Ok(PromptContent::Text(text.text)),
            ContentBlock::ResourceLink(link) => Ok(PromptContent::ResourceLink {
                name: link.name,
                uri: link.uri,
                mime_type: link.mime_type,
            }),
            ContentBlock::Image(_) => Err(unsupported_content("image")),
            ContentBlock::Audio(_) => Err(unsupported_content("audio")),
            ContentBlock::Resource(_) => Err(unsupported_content("embedded resource")),
            _ => Err(unsupported_content("unknown")),
        })
        .collect()
}

fn unsupported_content(kind: &str) -> Error {
    Error::invalid_params().data(serde_json::json!({
        "reason": format!("{kind} prompt content is not advertised by this Agent")
    }))
}
