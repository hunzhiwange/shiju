use crate::messages::SettingsMessage;
use crate::multimodal::update;
#[test]
fn update_ignores_messages_for_other_settings_sections() {
    let mut app = crate::state::MultimodalSettingsState {
        max_images: 7,
        max_image_size_mb: 12,
        allow_remote_fetch: true,
        save_error: Some("keep".to_string()),
        ..Default::default()
    };

    let _ = update(&mut app, SettingsMessage::Hooks(crate::messages::HooksMessage::CatalogRefresh));

    assert_eq!(app.max_images, 7);
    assert_eq!(app.max_image_size_mb, 12);
    assert!(app.allow_remote_fetch);
    assert_eq!(app.save_error.as_deref(), Some("keep"));
}
