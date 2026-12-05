//! 定义桌面应用共享的数据模型和 UI 状态结构。

pub use session_ui_types::{
    ChatMessage, ChatRole, ChatSession, ChatSessionMeta, ChatSessionStep, SessionTodoItem,
    ThinkTiming, TokenUsage, ToolTiming,
};

pub use desktop_chat_view::message_view::ParsedChatBlock;

pub use desktop_chat_view::render_cache::{ChatRenderCacheEntry, ToolBlockRenderMetadata, ToolCardTextSource};

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;
