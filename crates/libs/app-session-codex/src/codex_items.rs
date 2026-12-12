use std::borrow::Cow;
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde::de::{self, Deserializer, IgnoredAny, SeqAccess, Visitor};
use serde::Deserialize;
use serde_json::Value;

use vw_api_external_session::{
    ContentRef, DiffFile, DiffOp, DiffSummary, ImageRef, ImageSource, SessionBlock, ToolKind,
    ToolStatus,
};

use app_session_core::blocks::{
    count_diff_lines, kind_from_codex_parsed_cmd, one_line_title, preview, preview_chars,
    refine_shell_kind, saturating_u32, title_mcp, title_path, title_shell, title_web, Preview,
    INPUT_PREVIEW_CHARS,
};
use app_session_core::pi_jsonl::JsonlSpan;

pub(super) fn escape_pointer_token(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Str<'a>(pub Cow<'a, str>);

impl Str<'_> {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Str<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrVisitor;
        impl<'de> Visitor<'de> for StrVisitor {
            type Value = Str<'de>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(Str(Cow::Borrowed(v)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Str(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(Str(Cow::Owned(v)))
            }
        }
        deserializer.deserialize_str(StrVisitor)
    }
}

pub(super) fn opt_str<'s>(value: &'s Option<Str<'_>>) -> Option<&'s str> {
    value.as_ref().map(Str::as_str)
}

#[derive(Debug, Deserialize)]
pub(super) struct ContentItem<'a> {
    #[serde(rename = "type", default, borrow)]
    pub ty: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub text: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub image_url: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub data: Option<Str<'a>>,
    #[serde(rename = "mimeType", default, borrow)]
    pub mime_type: Option<Str<'a>>,
}

impl ContentItem<'_> {
    pub fn kind(&self) -> &str {
        opt_str(&self.ty).unwrap_or_default()
    }
}

#[derive(Debug)]
pub(super) enum Contents<'a> {
    Text(Str<'a>),
    Items(Vec<ContentItem<'a>>),
}

impl<'de: 'a, 'a> Deserialize<'de> for Contents<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ContentsVisitor;
        impl<'de> Visitor<'de> for ContentsVisitor {
            type Value = Contents<'de>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string or an array of content items")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(Contents::Text(Str(Cow::Borrowed(v))))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Contents::Text(Str(Cow::Owned(v.to_owned()))))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(Contents::Text(Str(Cow::Owned(v))))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(Contents::Items(Vec::new()))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(Contents::Items(Vec::new()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<ContentItem<'de>>()? {
                    items.push(item);
                }
                Ok(Contents::Items(items))
            }
            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Contents::Items(Vec::new()))
            }
        }
        deserializer.deserialize_any(ContentsVisitor)
    }
}

impl Contents<'_> {
    pub fn texts(&self) -> Vec<(Option<usize>, &str)> {
        match self {
            Contents::Text(text) => vec![(None, text.as_str())],
            Contents::Items(items) => items
                .iter()
                .enumerate()
                .filter(|(_, item)| !matches!(item.kind(), "input_image" | "image"))
                .filter_map(|(i, item)| opt_str(&item.text).map(|t| (Some(i), t)))
                .collect(),
        }
    }

    pub fn joined_text(&self, sep: &str) -> String {
        self.texts()
            .into_iter()
            .map(|(_, t)| t)
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join(sep)
    }

    pub fn text_pointer(&self, field: &str) -> String {
        let texts = self.texts();
        match texts.as_slice() {
            [(Some(i), _)] => format!("{field}/{i}/text"),
            _ => field.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct ItemDuration {
    #[serde(default)]
    pub secs: u64,
    #[serde(default)]
    pub nanos: u64,
}

impl ItemDuration {
    pub fn as_ms(&self) -> u64 {
        self.secs * 1000 + self.nanos / 1_000_000
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct ParsedCmd<'a> {
    #[serde(rename = "type", default, borrow)]
    pub ty: Option<Str<'a>>,
}

#[derive(Debug, Deserialize)]
pub(super) struct McpResult<'a> {
    #[serde(default, borrow)]
    pub content: Option<Contents<'a>>,
    #[serde(rename = "isError", default)]
    pub is_error: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawItem<'a> {
    #[serde(rename = "type", borrow)]
    pub ty: Str<'a>,
    #[serde(default, borrow)]
    pub id: Option<Str<'a>>,
    #[serde(default)]
    pub command: Option<Value>,
    #[serde(default, borrow)]
    pub cwd: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub parsed_cmd: Option<Vec<ParsedCmd<'a>>>,
    #[serde(default, borrow)]
    pub status: Option<Str<'a>>,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub duration: Option<ItemDuration>,
    #[serde(default, borrow)]
    pub aggregated_output: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub source: Option<Str<'a>>,
    #[serde(default)]
    pub changes: Option<serde_json::Map<String, Value>>,
    #[serde(default, borrow)]
    pub server: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub tool: Option<Str<'a>>,
    #[serde(default)]
    pub arguments: Option<Value>,
    #[serde(default, borrow)]
    pub result: Option<McpResult<'a>>,
    #[serde(default, borrow)]
    pub path: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub kind: Option<Str<'a>>,
    #[serde(default, borrow)]
    pub query: Option<Str<'a>>,
    #[serde(default)]
    pub action: Option<Value>,
    #[serde(default, borrow)]
    pub phase: Option<Str<'a>>,
}

#[derive(Debug, Clone)]
pub(super) enum ItemRecord {
    Command(CommandInfo),
    FileChange(FileChangeInfo),
    Mcp(McpInfo),
    ImageView { id: String, path: String },
    Web(WebInfo),
}

#[derive(Debug, Clone)]
pub(super) struct CommandInfo {
    pub id: String,
    pub command: String,
    pub cwd: Option<String>,
    pub kind: ToolKind,
    pub status: ToolStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub output: Preview,
    pub output_ref: Option<ContentRef>,
    pub output_head: String,
    pub by_user: bool,
}

#[derive(Debug, Clone)]
pub(super) struct FileChangeInfo {
    pub id: String,
    pub diff: DiffSummary,
    pub status: ToolStatus,
}

#[derive(Debug, Clone)]
pub(super) struct McpInfo {
    pub id: String,
    pub server: String,
    pub tool: String,
    pub detail: Option<String>,
    pub input: String,
    pub status: ToolStatus,
    pub duration_ms: Option<u64>,
    pub output: Preview,
    pub output_ref: Option<ContentRef>,
    pub images: Vec<ImageRef>,
}

#[derive(Debug, Clone)]
pub(super) struct WebInfo {
    pub id: String,
    pub title: String,
    pub input: String,
}

pub(super) fn status_from_str(status: &str) -> ToolStatus {
    match status {
        "completed" | "success" | "succeeded" => ToolStatus::Success,
        "failed" | "error" | "declined" | "rejected" => ToolStatus::Error,
        "interrupted" | "cancelled" | "canceled" | "aborted" => ToolStatus::Interrupted,
        "in_progress" | "pending" | "running" => ToolStatus::Pending,
        _ => ToolStatus::Unknown,
    }
}


mod commands;
pub(super) use commands::*;

mod artifacts;
pub(super) use artifacts::*;

mod records;
