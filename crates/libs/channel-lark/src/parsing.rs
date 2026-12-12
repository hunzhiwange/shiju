use super::LarkChannel;
use super::constants::LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT;
use uuid::Uuid;

pub(crate) struct ParsedPostContent {
    pub(crate) text: String,
    pub(crate) mentioned_open_ids: Vec<String>,
}

pub(crate) fn parse_post_content_details(content: &str) -> Option<ParsedPostContent> {
    let parsed = serde_json::from_str::<serde_json::Value>(content).ok()?;

    let locale = parsed
        .get("zh_cn")
        .or_else(|| parsed.get("en_us"))
        .or_else(|| parsed.as_object().and_then(|m| m.values().find(|v| v.is_object())))?;

    let mut text = String::new();
    let mut mentioned_open_ids = Vec::new();

    if let Some(title) = locale.get("title").and_then(|t| t.as_str()).filter(|s| !s.is_empty()) {
        text.push_str(title);
        text.push_str("\n\n");
    }

    if let Some(paragraphs) = locale.get("content").and_then(|c| c.as_array()) {
        for para in paragraphs {
            if let Some(elements) = para.as_array() {
                for el in elements {
                    match el.get("tag").and_then(|t| t.as_str()).unwrap_or("") {
                        "text" => {
                            if let Some(t) = el.get("text").and_then(|t| t.as_str()) {
                                text.push_str(t);
                            }
                        }
                        "a" => {
                            text.push_str(
                                el.get("text")
                                    .and_then(|t| t.as_str())
                                    .filter(|s| !s.is_empty())
                                    .or_else(|| el.get("href").and_then(|h| h.as_str()))
                                    .unwrap_or(""),
                            );
                        }
                        "at" => {
                            let n = el
                                .get("user_name")
                                .and_then(|n| n.as_str())
                                .or_else(|| el.get("user_id").and_then(|i| i.as_str()))
                                .unwrap_or("user");
                            text.push('@');
                            text.push_str(n);
                            if let Some(open_id) = el
                                .get("user_id")
                                .and_then(|i| i.as_str())
                                .map(str::trim)
                                .filter(|id| !id.is_empty())
                            {
                                mentioned_open_ids.push(open_id.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                text.push('\n');
            }
        }
    }

    let result = text.trim().to_string();
    if result.is_empty() {
        None
    } else {
        Some(ParsedPostContent { text: result, mentioned_open_ids })
    }
}

#[allow(dead_code)]
pub(crate) fn parse_post_content(content: &str) -> Option<String> {
    parse_post_content_details(content).map(|details| details.text)
}

pub(crate) fn parse_image_key(content: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(content)
        .ok()
        .and_then(|value| value.get("image_key").and_then(|key| key.as_str()).map(str::to_string))
}

pub(crate) fn strip_at_placeholders(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();

    while let Some((_, ch)) = chars.next() {
        if ch == '@' {
            let rest: String = chars.clone().map(|(_, c)| c).collect();
            if let Some(after) = rest.strip_prefix("_user_") {
                let skip =
                    "_user_".len() + after.chars().take_while(|c| c.is_ascii_digit()).count();
                for _ in 0..=skip {
                    chars.next();
                }
                if chars.peek().map(|(_, c)| *c == ' ').unwrap_or(false) {
                    chars.next();
                }
                continue;
            }
        }
        result.push(ch);
    }
    result
}

fn mention_matches_bot_open_id(mention: &serde_json::Value, bot_open_id: &str) -> bool {
    mention
        .pointer("/id/open_id")
        .or_else(|| mention.pointer("/open_id"))
        .and_then(|v| v.as_str())
        .is_some_and(|value| value == bot_open_id)
}

pub(crate) fn normalize_group_reply_allowed_sender_ids(sender_ids: Vec<String>) -> Vec<String> {
    let mut normalized = sender_ids
        .into_iter()
        .map(|entry| entry.trim().to_string())
        .filter(|entry| !entry.is_empty())
        .collect::<Vec<_>>();
    normalized.sort();
    normalized.dedup();
    normalized
}

fn sender_has_group_reply_override(sender_open_id: &str, allowed_sender_ids: &[String]) -> bool {
    let sender_open_id = sender_open_id.trim();
    if sender_open_id.is_empty() {
        return false;
    }
    allowed_sender_ids.iter().any(|entry| entry == "*" || entry == sender_open_id)
}

pub(crate) fn should_respond_in_group(
    mention_only: bool,
    sender_open_id: &str,
    group_reply_allowed_sender_ids: &[String],
    bot_open_id: Option<&str>,
    mentions: &[serde_json::Value],
    post_mentioned_open_ids: &[String],
) -> bool {
    if sender_has_group_reply_override(sender_open_id, group_reply_allowed_sender_ids) {
        return true;
    }
    if !mention_only {
        return true;
    }
    let Some(bot_open_id) = bot_open_id.filter(|id| !id.is_empty()) else {
        return false;
    };
    if mentions.is_empty() && post_mentioned_open_ids.is_empty() {
        return false;
    }
    mentions.iter().any(|mention| mention_matches_bot_open_id(mention, bot_open_id))
        || post_mentioned_open_ids.iter().any(|id| id.as_str() == bot_open_id)
}

impl LarkChannel {
    pub fn parse_event_payload(&self, payload: &serde_json::Value) -> Vec<super::ChannelMessage> {
        let mut messages = Vec::new();

        let event_type =
            payload.pointer("/header/event_type").and_then(|e| e.as_str()).unwrap_or("");

        if event_type != "im.message.receive_v1" {
            return messages;
        }

        let event = match payload.get("event") {
            Some(e) => e,
            None => return messages,
        };

        let open_id =
            event.pointer("/sender/sender_id/open_id").and_then(|s| s.as_str()).unwrap_or("");

        if open_id.is_empty() {
            return messages;
        }

        if !self.is_user_allowed(open_id) {
            tracing::warn!("Lark: ignoring message from unauthorized user: {open_id}");
            return messages;
        }

        let msg_type =
            event.pointer("/message/message_type").and_then(|t| t.as_str()).unwrap_or("");

        let chat_type = event.pointer("/message/chat_type").and_then(|c| c.as_str()).unwrap_or("");

        let mentions = event
            .pointer("/message/mentions")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();

        let content_str = event.pointer("/message/content").and_then(|c| c.as_str()).unwrap_or("");

        let (text, post_mentioned_open_ids): (String, Vec<String>) = match msg_type {
            "text" => {
                let extracted =
                    serde_json::from_str::<serde_json::Value>(content_str).ok().and_then(|v| {
                        v.get("text")
                            .and_then(|t| t.as_str())
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    });
                match extracted {
                    Some(t) => (t, Vec::new()),
                    None => return messages,
                }
            }
            "post" => match parse_post_content_details(content_str) {
                Some(details) => (details.text, details.mentioned_open_ids),
                None => return messages,
            },
            "image" => (LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT.to_string(), Vec::new()),
            _ => {
                tracing::debug!("Lark: skipping unsupported message type: {msg_type}");
                return messages;
            }
        };

        let bot_open_id = self.resolved_bot_open_id();

        if chat_type == "group"
            && !should_respond_in_group(
                self.mention_only,
                open_id,
                &self.group_reply_allowed_sender_ids,
                bot_open_id.as_deref(),
                &mentions,
                &post_mentioned_open_ids,
            )
        {
            return messages;
        }

        let timestamp = event
            .pointer("/message/create_time")
            .and_then(|t| t.as_str())
            .and_then(|t| t.parse::<u64>().ok())
            .map(|ms| ms / 1000)
            .unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            });

        let chat_id = event.pointer("/message/chat_id").and_then(|c| c.as_str()).unwrap_or(open_id);

        messages.push(super::ChannelMessage {
            instance_id: "default".to_string(),
            id: Uuid::new_v4().to_string(),
            sender: open_id.to_string(),
            reply_target: chat_id.to_string(),
            content: text,
            channel: self.channel_name().to_string(),
            timestamp,
            thread_ts: message_thread(event),
        });

        messages
    }

    pub async fn parse_event_payload_async(
        &self,
        payload: &serde_json::Value,
    ) -> Vec<super::ChannelMessage> {
        let mut messages = Vec::new();

        let event_type =
            payload.pointer("/header/event_type").and_then(|e| e.as_str()).unwrap_or("");
        if event_type != "im.message.receive_v1" {
            return messages;
        }

        let event = match payload.get("event") {
            Some(e) => e,
            None => return messages,
        };

        let open_id =
            event.pointer("/sender/sender_id/open_id").and_then(|s| s.as_str()).unwrap_or("");
        if open_id.is_empty() {
            return messages;
        }

        if !self.is_user_allowed(open_id) {
            tracing::warn!("Lark: ignoring message from unauthorized user: {open_id}");
            return messages;
        }

        let msg_type =
            event.pointer("/message/message_type").and_then(|t| t.as_str()).unwrap_or("");
        let chat_type = event.pointer("/message/chat_type").and_then(|c| c.as_str()).unwrap_or("");

        let mentions = event
            .pointer("/message/mentions")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();

        let content_str = event.pointer("/message/content").and_then(|c| c.as_str()).unwrap_or("");

        let (text, post_mentioned_open_ids): (String, Vec<String>) = match msg_type {
            "text" => {
                let extracted =
                    serde_json::from_str::<serde_json::Value>(content_str).ok().and_then(|v| {
                        v.get("text")
                            .and_then(|t| t.as_str())
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    });
                match extracted {
                    Some(t) => (t, Vec::new()),
                    None => return messages,
                }
            }
            "post" => match parse_post_content_details(content_str) {
                Some(details) => (details.text, details.mentioned_open_ids),
                None => return messages,
            },
            "image" => {
                let text = if let Some(image_key) = parse_image_key(content_str) {
                    match self.fetch_image_marker(&image_key).await {
                        Ok(marker) => marker,
                        Err(error) => {
                            tracing::warn!(
                                "Lark webhook: failed to download image {image_key}: {error}"
                            );
                            LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT.to_string()
                        }
                    }
                } else {
                    tracing::warn!("Lark webhook: image message missing image_key");
                    LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT.to_string()
                };
                (text, Vec::new())
            }
            _ => {
                tracing::debug!("Lark: skipping unsupported message type: {msg_type}");
                return messages;
            }
        };

        let bot_open_id = self.resolved_bot_open_id();

        if chat_type == "group"
            && !should_respond_in_group(
                self.mention_only,
                open_id,
                &self.group_reply_allowed_sender_ids,
                bot_open_id.as_deref(),
                &mentions,
                &post_mentioned_open_ids,
            )
        {
            return messages;
        }

        let timestamp = event
            .pointer("/message/create_time")
            .and_then(|t| t.as_str())
            .and_then(|t| t.parse::<u64>().ok())
            .map(|ms| ms / 1000)
            .unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            });

        let chat_id = event.pointer("/message/chat_id").and_then(|c| c.as_str()).unwrap_or(open_id);

        messages.push(super::ChannelMessage {
            instance_id: "default".to_string(),
            id: Uuid::new_v4().to_string(),
            sender: open_id.to_string(),
            reply_target: chat_id.to_string(),
            content: text,
            channel: self.channel_name().to_string(),
            timestamp,
            thread_ts: message_thread(event),
        });

        messages
    }
}

#[cfg(test)]
#[path = "parsing_tests.rs"]
mod parsing_tests;

pub(super) fn message_thread(event: &serde_json::Value) -> Option<String> {
    ["/message/thread_id", "/message/root_id"]
        .into_iter()
        .filter_map(|path| event.pointer(path).and_then(serde_json::Value::as_str))
        .find(|value| !value.is_empty())
        .map(str::to_string)
}
