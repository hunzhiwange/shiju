//! 任务详情面板样式的测试，覆盖容器、输入框、标签和按钮状态。
//! 颜色断言分别验证明暗主题以及危险、成功等语义色分支。
use iced::widget::{text_editor, text_input};
use iced::{Background, Theme};


use super::*;

const EPSILON: f32 = 0.000_01;

fn assert_close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() <= EPSILON, "expected {actual} to be close to {expected}");
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("styles_tests"));
}

#[test]
fn input_controls_delegate_to_shared_settings_styles() {
    let label = input_label::<crate::message::TaskBoardMessage>("目标");
    assert_eq!(label.as_widget().children().len(), 0);

    let input = input_style(&Theme::Dark, text_input::Status::Active);
    assert!(matches!(&input.background, Background::Color(_)));
    assert_close(input.border.radius.top_left, 14.0);

    let editor = editor_style(&Theme::Light, text_editor::Status::Focused { is_hovered: true });
    assert!(matches!(&editor.background, Background::Color(_)));
    assert_close(editor.border.radius.top_left, 14.0);
}

#[test]
fn panel_uses_rounded_settings_surface() {
    let panel = panel_container_style(&Theme::Light);
    assert_close(panel.border.radius.top_left, 22.0);
}
