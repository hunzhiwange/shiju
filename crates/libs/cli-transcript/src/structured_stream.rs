use super::{TranscriptEntry, TranscriptRole};

pub(crate) fn should_render_structured_stream(draft: &str) -> bool {
    let t = draft.trim();

    !t.is_empty()
        && (t.starts_with("<think")
            || t.contains("\n<think")
            || t.starts_with("tool ")
            || t.contains("\ntool "))
}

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
