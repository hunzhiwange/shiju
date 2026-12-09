use super::*;
use serde_json::json;

fn message(role: ChatRole, content: impl Into<String>) -> ChatMessage {
    ChatMessage {
        role,
        content: content.into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

#[test]
fn this_question_reuses_the_picture_after_generation_and_related_replies() {
    let id = MediaJobId::new_v4();
    let payload = json!({ "metadata": {
        "media_job": { "id": id, "operation": "image_generate", "session_id": "chat" },
    }});
    let mut history = vec![
        message(ChatRole::User, "生成一个狗"),
        message(ChatRole::Assistant, format!("tool media_submit\n{payload}\n")),
    ];
    let reference = image_reference("这个是？").unwrap();
    assert_eq!(recent_image_jobs(history.iter(), reference), vec![id]);

    history.push(message(ChatRole::User, "这是什么？"));
    history.push(message(ChatRole::Assistant, "这是只狗。"));
    assert_eq!(recent_image_jobs(history.iter(), reference), vec![id]);

    history.push(message(ChatRole::User, "今天有什么安排？"));
    history.push(message(ChatRole::Assistant, "先看日历。"));
    assert!(recent_image_jobs(history.iter(), reference).is_empty());
    assert_eq!(
        recent_image_jobs(history.iter(), image_reference("帮我描述刚生成的图").unwrap()),
        vec![id],
    );
}

#[test]
fn legacy_image_job_is_resolved_without_reusing_other_media_jobs() {
    let id = MediaJobId::new_v4();
    let image_result = json!({"id": id, "operation": "image_edit"}).to_string();
    let voice_result = json!({"id": MediaJobId::new_v4(), "operation": "speech_synthesize"});
    let trace = format!(
        "tool media_submit\n{}\ntool media_submit\n{}\n",
        json!({"output": image_result}),
        json!({"output": voice_result.to_string()}),
    );
    assert_eq!(image_job_references(&trace), vec![id]);
    assert!(image_reference("这个是？\n\n[IMAGE:/tmp/new.png]").is_none());
    assert!(image_reference("今天有什么安排？").is_none());
}

#[test]
fn batch_trace_retains_every_image_job_for_follow_up_edits() {
    let first = MediaJobId::new_v4();
    let second = MediaJobId::new_v4();
    let payload = json!({"metadata": {"media_jobs": [
        {"id": first, "operation": "image_generate"},
        {"id": MediaJobId::new_v4(), "operation": "video_generate"},
        {"id": second, "operation": "image_edit"},
    ]}});
    assert_eq!(
        image_job_references(&format!("tool media_status\n{payload}")),
        vec![first, second],
    );
}
