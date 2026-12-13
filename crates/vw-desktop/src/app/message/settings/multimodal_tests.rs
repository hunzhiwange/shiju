use super::*;
use crate::app::App;

fn app() -> App {
    App::new().0
}



#[test]
fn multimodal_changes_schedule_persistence_tasks() {
    let mut app = app();

    for message in [
        MultimodalMessage::MaxImagesChanged(4),
        MultimodalMessage::MaxImageSizeMbChanged(8),
        MultimodalMessage::AllowRemoteFetchToggled(true),
        MultimodalMessage::ModelSupportsImagesToggled(true),
        MultimodalMessage::OcrModelChanged("provider/model".to_string()),
        MultimodalMessage::OcrEnabledToggled(true),
    ] {
        let task = update(&mut app, SettingsMessage::Multimodal(message));
        assert!(iced_runtime::task::into_stream(task.collect()).is_some());
    }
}

#[test]
fn embedding_model_selection_waits_for_the_current_gateway() {
    let mut app = app();
    let model = "fixture/text-embedding-v4".to_string();
    app.multimodal_settings.embedding_model.clear();
    app.multimodal_settings.embedding_models = Some(Ok(vec![model.clone()]));
    let request = app.multimodal_settings.media_catalog_request;
    let _ = update(&mut app, SettingsMessage::Multimodal(
        MultimodalMessage::EmbeddingModelChanged(model.clone()),
    ));
    assert!(app.multimodal_settings.embedding_model.is_empty());
    for response in [request.wrapping_add(1), request] {
        let _ = update(&mut app, SettingsMessage::Multimodal(
            MultimodalMessage::EmbeddingModelSaved {
                request: response,
                model: model.clone(),
                result: Ok(()),
            },
        ));
        assert_eq!(app.multimodal_settings.embedding_model == model, response == request);
    }
}
