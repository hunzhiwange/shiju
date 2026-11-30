use super::*;

#[test]
fn local_voice_system_language_matches_the_explicit_preferred_language() {
    let (system, explicit) = autoreleasepool(|_| {
        let preferred = preferred_system_language().unwrap();
        let system = recognizer(None).map(|recognizer| recognition_state(&recognizer).language);
        let explicit =
            recognizer(Some(&preferred)).map(|recognizer| recognition_state(&recognizer).language);
        (system, explicit)
    });
    assert_eq!(system, explicit);
}
