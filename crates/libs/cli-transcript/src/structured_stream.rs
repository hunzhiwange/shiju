//! 将带思考或工具标记的流式草稿并入转录视图。

use super::{TranscriptEntry, TranscriptRole};

/// 检测去除首尾空白后，是否有位于文本开头或换行后的 `<think` / `tool ` 标记。
pub(crate) fn should_render_structured_stream(draft: &str) -> bool {
    let t = draft.trim();

    !t.is_empty()
        && (t.starts_with("<think")
            || t.contains("\n<think")
            || t.starts_with("tool ")
            || t.contains("\ntool "))
}

/// 结构化草稿作为助手条目追加，并返回空草稿，避免视图重复显示。
/// 普通草稿保持独立返回；此处仅组装条目，格式化由后续转录渲染负责。
pub fn build_streaming_transcript_view(
    transcript: &[TranscriptEntry],
    draft: &str,
    expand_tool_details: bool,
) -> (Vec<TranscriptEntry>, String) {
    if !should_render_structured_stream(draft) {
        return (transcript.to_vec(), draft.to_string());
    }

    let _ = expand_tool_details;
    let mut streaming_view = transcript.to_vec();
    streaming_view.push(TranscriptEntry::new(TranscriptRole::Assistant, draft.to_string()));

    (streaming_view, String::new())
}
