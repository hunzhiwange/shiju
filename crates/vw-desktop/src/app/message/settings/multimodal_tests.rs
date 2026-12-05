// 验证多模态模型选择、OCR 前置条件与图像限制边界。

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
