use super::*;

#[test]
fn cosyvoice_assembles_inline_audio_and_ignores_the_final_url() {
    let mut audio = Vec::new();
    for event in [
        b"event:result\n".as_slice(),
        br#"data:{"output":{"type":"sentence-synthesis","audio":{"data":"SUQz"}}}"#,
        br#"data: {"output":{"type":"sentence-synthesis","audio":{"data":"YXVkaW8="}}}"#,
        br#"data:{"output":{"type":"sentence-end","audio":{"data":""}}}"#,
    ] {
        assert!(!append_event(event, &mut audio).unwrap());
    }
    assert!(append_event(
        br#"data:{"output":{"finish_reason":"stop","audio":{"url":"https://example.test/output.mp3"}}}"#,
        &mut audio,
    ).unwrap());
    assert_eq!(audio, b"ID3audio");
}

#[test]
fn cosyvoice_rejects_a_completion_with_no_audio() {
    let result = append_event(br#"data:{"output":{"finish_reason":"stop"}}"#, &mut Vec::new());
    assert!(matches!(result, Err(MediaFailure::Upstream)));
}
