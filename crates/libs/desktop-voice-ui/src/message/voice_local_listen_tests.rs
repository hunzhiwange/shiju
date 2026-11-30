use super::*;
use audio_capture::FRAME_SAMPLES;

#[test]
fn local_voice_turn_keeps_short_onset_and_submits_after_pause() {
    let mut turn = Turn::default();
    for _ in 0..150 {
        assert!(turn.push(&[0; FRAME_SAMPLES]).is_none());
    }
    let speech = [1000; FRAME_SAMPLES];
    for _ in 0..6 {
        assert!(turn.push(&speech).is_none());
    }
    for _ in 1..PAUSE_SAMPLES / FRAME_SAMPLES {
        assert!(turn.push(&[0; FRAME_SAMPLES]).is_none());
    }
    let pcm = turn.push(&[0; FRAME_SAMPLES]).unwrap();
    assert_eq!(pcm.iter().filter(|&&sample| sample != 0).count(), 6 * FRAME_SAMPLES);
    assert_eq!(pcm.len(), PRE_ROLL_SAMPLES + 3 * FRAME_SAMPLES + PAUSE_SAMPLES);
}

#[test]
fn local_voice_turn_discards_clicks_and_keeps_listening() {
    let mut turn = Turn::default();
    for _ in 0..ONSET_SAMPLES / FRAME_SAMPLES {
        assert!(turn.push(&[1000; FRAME_SAMPLES]).is_none());
    }
    for _ in 0..PAUSE_SAMPLES / FRAME_SAMPLES {
        assert!(turn.push(&[0; FRAME_SAMPLES]).is_none());
    }
    assert!(!turn.started);
    assert!(turn.finish().is_none());
}
