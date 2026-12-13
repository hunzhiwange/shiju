use crate::state::*;
use crate::help::*;

use config_tools::MAX_MULTIMODAL_IMAGES;
use desktop_ui_controls::number_input::NumberInput;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_TEXT_SIZE, settings_checkbox_style, settings_divider,
     settings_group_card,
    settings_muted_text_style,  settings_select,
    settings_value_badge,
};
use crate::messages::{MultimodalMessage, SettingsMessage};
use crate::Message;
use desktop_i18n::I18n;
use iced::widget::{checkbox, column, row, text};
use iced::{Alignment, Element, Length};

const NO_IMAGE_MODEL_OPTION: &str = "请选择";
const MODEL_PICKER_WIDTH: f32 = 420.0;

fn number_control<'a>(
    value: u32,
    min: u32,
    max: u32,
    suffix: &'static str,
    on_change: impl Fn(u32) -> Message + 'a,
) -> Element<'a, Message> {
    let display = if suffix.is_empty() { value.to_string() } else { format!("{value} {suffix}") };

    row![
        NumberInput::new(value as f32, min as f32, max as f32, 1.0, 0, 0.15, Message::None, move |raw| {
            on_change(raw.round() as u32)
        })
        .settings_style(),
        settings_value_badge(display),
    ]
    .spacing(16)
    .align_y(Alignment::Center)
    .into()
}

fn bool_control<'a>(
    checked: bool,
    checkbox_label: &'static str,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    checkbox(checked)
        .label(checkbox_label)
        .size(16)
        .text_size(SETTINGS_CONTROL_TEXT_SIZE)
        .on_toggle(on_toggle)
        .style(settings_checkbox_style)
        .into()
}

fn image_model_options<'a>(app: View<'a>) -> Vec<String> {
    std::iter::once(
        desktop_i18n::I18n::new(app.desktop_locale).__(NO_IMAGE_MODEL_OPTION).to_string(),
    )
    .chain(
        app.model_settings
            .providers
            .iter()
            .filter(|provider| !provider.id.trim().is_empty())
            .flat_map(|provider| {
                provider
                    .models
                    .iter()
                    .filter(|model| {
                        model.enabled
                            && !model.id.trim().is_empty()
                            && model.detail["capabilities"]["input"]["image"].as_bool()
                                == Some(true)
                    })
                    .map(|model| format!("{}/{}", provider.id, model.id))
            }),
    )
    .collect()
}

fn image_model_control<'a>(app: View<'a>) -> Element<'a, Message> {
    let options = image_model_options(app);
    let configured = app.multimodal_settings.ocr_model.trim();
    let selected = if configured.is_empty() {
        Some(desktop_i18n::I18n::new(app.desktop_locale).__(NO_IMAGE_MODEL_OPTION).to_string())
    } else {
        options.iter().find(|model| model.as_str() == configured).cloned()
    };
    let has_options = options.len() > 1;
    let configured_is_available = selected.is_some();

    let picker = settings_select(options, selected, move |value| {
        let model = if value != desktop_i18n::I18n::new(app.desktop_locale).__(NO_IMAGE_MODEL_OPTION) { value } else { Default::default() };
        Message::Settings(SettingsMessage::Multimodal(MultimodalMessage::OcrModelChanged(model)))
    })
    .placeholder(desktop_i18n::I18n::new(app.desktop_locale).__("请选择支持图片输入的模型"))
    .width(Length::Fill)
    .menu_min_width(MODEL_PICKER_WIDTH)
    .align_menu_right()
    .option_tooltips();

    let mut status = column![picker].spacing(6);
    if app.model_settings.loading {
        status = status.push(
            text(desktop_i18n::I18n::new(app.desktop_locale).__("正在刷新模型目录…"))
                .size(11)
                .style(settings_muted_text_style),
        );
    }
    if let Some(error) = app.model_settings.save_error.as_deref() {
        status = status.push(
            text(
                desktop_i18n::__!(
                    desktop_i18n::I18n::new(app.desktop_locale),
                    "模型目录刷新失败：%s",
                    error
                )
                .expect("valid image status template"),
            )
            .size(11)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
        );
    }
    if !configured.is_empty() && !has_options {
        status = status.push(
            text(
                desktop_i18n::__!(
                    desktop_i18n::I18n::new(app.desktop_locale),
                    "当前配置：%s（目录中暂无可用匹配项）",
                    configured
                )
                .expect("valid image status template"),
            )
            .size(11)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
        );
    } else if !configured.is_empty() && !configured_is_available {
        status = status.push(
            text(
                desktop_i18n::__!(
                    desktop_i18n::I18n::new(app.desktop_locale),
                    "当前配置：%s（模型未启用或不支持图片输入）",
                    configured
                )
                .expect("valid image status template"),
            )
            .size(11)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
        );
    } else if !has_options {
        status = status.push(
            text(
                desktop_i18n::I18n::new(app.desktop_locale)
                    .__("暂无已启用且明确支持图片输入的模型。"),
            )
            .size(11)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
        );
    }

    status.into()
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, PartialEq)]
struct MediaModelOption {
    model: Option<config_tools::MediaModelRef>,
    label: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Display for MediaModelOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn media_model_option(model: config_tools::MediaModelRef) -> MediaModelOption {
    let provider = model
        .deployment_id
        .rsplit_once(':')
        .map_or(model.deployment_id.as_str(), |(provider, _)| provider);
    let label = format!("{provider}/{}", model.model_id);
    MediaModelOption { model: Some(model), label }
}

#[cfg(not(target_arch = "wasm32"))]
fn media_model_defaults(app: View<'_>) -> Element<'_, Message> {
    use config_tools::{MediaDefaultOperation as DefaultOperation, MediaModelRef};
    use desktop_ui_controls::system_settings_common::settings_flexible_row;
    use vw_api_media::MediaOperation;

    let i18n = I18n::new(app.desktop_locale);
    let state = app.multimodal_settings;
    let catalog = state.media_catalog.as_ref().and_then(|result| result.as_ref().ok());
    let mut rows = column![].spacing(0);
    for (index, (operation, capability, label)) in [
        (DefaultOperation::ImageGenerate, MediaOperation::ImageGenerate, "生图模型"),
        (DefaultOperation::VideoGenerate, MediaOperation::VideoGenerate, "生视频模型"),
        (DefaultOperation::VideoUnderstand, MediaOperation::VideoUnderstand, "视频理解模型"),
        (DefaultOperation::SpeechSynthesize, MediaOperation::SpeechSynthesize, "语音合成模型"),
        (DefaultOperation::AudioTranscribe, MediaOperation::AudioTranscribe, "语音转写模型"),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 {
            rows = rows.push(settings_divider());
        }
        let auto = MediaModelOption { model: None, label: i18n.__("自动选择").to_owned() };
        let options = std::iter::once(auto.clone())
            .chain(
                catalog
                    .into_iter()
                    .flat_map(|catalog| &catalog.models)
                    .filter(|model| model.operations.contains(&capability))
                    .map(|model| {
                        media_model_option(MediaModelRef {
                            deployment_id: model.deployment_id.clone(),
                            model_id: model.model_id.clone(),
                        })
                    }),
            )
            .collect::<Vec<_>>();
        let selected = state.media_models.get(&operation).cloned().map_or(auto, media_model_option);
        let unavailable = catalog.is_some() && !options.contains(&selected);
        let no_models = catalog.is_some() && options.len() == 1 && !unavailable;
        let mut control = column![
            settings_select(options, Some(selected), move |option| {
                Message::Settings(SettingsMessage::Multimodal(
                    MultimodalMessage::MediaModelChanged { operation, model: option.model },
                ))
            })
            .width(Length::Fill)
            .menu_min_width(MODEL_PICKER_WIDTH)
            .align_menu_right()
            .option_tooltips()
            .disabled(state.saving_media_model || state.media_catalog.is_none())
        ]
        .spacing(6);
        if let Some(status) = if unavailable {
            Some("当前媒体模型不可用")
        } else if no_models {
            Some("没有支持当前操作的媒体模型")
        } else {
            None
        } {
            control = control.push(text(i18n.__(status)).size(11).style(settings_muted_text_style));
        }
        rows = rows.push(settings_flexible_row(i18n.__(label), "", MODEL_PICKER_WIDTH, control));
    }

    let off = i18n.__("关闭");
    let mut models = vec![off.to_owned()];
    let available = state.embedding_models.as_ref().and_then(|result| result.as_ref().ok());
    if let Some(ids) = available {
        models.extend(ids.iter().cloned());
    }
    let selected = if state.embedding_model.is_empty() { off.to_owned() } else { state.embedding_model.clone() };
    let missing = !models.contains(&selected);
    let mut control = column![
        settings_select(models, Some(selected), move |value| {
            let model = if value == off { String::new() } else { value };
            Message::Settings(SettingsMessage::Multimodal(MultimodalMessage::EmbeddingModelChanged(model)))
        })
        .width(Length::Fill)
        .menu_min_width(MODEL_PICKER_WIDTH)
        .align_menu_right()
        .option_tooltips()
        .disabled(state.saving_media_model || state.embedding_models.is_none())
    ].spacing(6);
    if state.embedding_models.is_some() && (missing || available.is_none_or(Vec::is_empty)) {
        control = control.push(text(i18n.__("暂无可用的向量模型，请检查模型连接。")).size(11).style(settings_muted_text_style));
    }
    rows = rows.push(settings_divider()).push(settings_flexible_row(
        i18n.__("向量模型"), i18n.__("用于知识库的语义检索。"), MODEL_PICKER_WIDTH, control,
    ));

    let mut content = column![
        settings_group_heading_with_help(
            app.render_help,
            i18n,
            app.app_theme,
            i18n.__("媒体任务默认模型"),
            i18n.__("聊天中未指定媒体模型时，网关按这里的设置选用模型。列表只显示当前网关已启用、且提供商为当前账号开放了对应接口的模型。"),
        ),
        settings_group_card(rows),
    ]
    .spacing(8);
    if let Some(Err(status)) = &state.media_catalog {
        content = content.push(text(i18n.__(status)).size(12).style(settings_muted_text_style));
    }

    content.into()
}

pub fn view<'a>(app: View<'a>) -> Element<'a, Message> {
    let s = &app.multimodal_settings;
    let i18n = I18n::new(app.desktop_locale);
    let theme = app.app_theme;
    let help_row = |label, description, control| {
        settings_flexible_row_with_help(app.render_help, i18n, theme, label, description, 220.0, control)
    };

    let content = column![
        settings_group_heading_with_help(app.render_help, i18n,
            theme,
            i18n.__("图像输入限制"),
            i18n.__("优先使用本地附件。可限制每次请求的图片数量和单张大小，并选择是否允许抓取远程图片。"),
        ),
        settings_group_card(
            column![
                help_row(
                    i18n.__("最大图片数量"),
                    i18n.__("单次请求最多允许上传的图片数。"),
                    number_control(
                        s.max_images,
                        1,
                        MAX_MULTIMODAL_IMAGES as u32,
                        i18n.__("张"),
                        |value| {
                            Message::Settings(SettingsMessage::Multimodal(
                                MultimodalMessage::MaxImagesChanged(value),
                            ))
                        },
                    ),
                ),
                settings_divider(),
                help_row(
                    i18n.__("单张图片大小上限"),
                    i18n.__("每张图片允许的最大体积。"),
                    number_control(s.max_image_size_mb, 1, 20, "MB", |value| {
                        Message::Settings(SettingsMessage::Multimodal(
                            MultimodalMessage::MaxImageSizeMbChanged(value),
                        ))
                    }),
                ),
                settings_divider(),
                help_row(
                    i18n.__("远程图片"),
                    i18n.__("本地附件始终可用。"),
                    bool_control(s.allow_remote_fetch, i18n.__("允许抓取远程图片"), |value| {
                        Message::Settings(SettingsMessage::Multimodal(
                            MultimodalMessage::AllowRemoteFetchToggled(value),
                        ))
                    }),
                ),
            ]
            .spacing(0),
        ),
        column![
            settings_group_heading_with_help(app.render_help, i18n,
                theme,
                i18n.__("大模型视觉理解（含文字识别）"),
                i18n.__("使用多模态大模型识别图片文字并生成视觉摘要，再交给主模型处理。"),
            ),
            text(i18n.__("分析结果为有界、不可信的附件数据，可能省略图片细节。"))
                .size(13)
                .style(settings_muted_text_style),
        ]
        .spacing(6),
        settings_group_card(
            column![
                help_row(
                    i18n.__("模型支持图片"),
                    i18n.__("开启后优先由当前大模型直接理解图片，不先转换为文字和视觉摘要。"),
                    bool_control(
                        s.model_supports_images,
                        i18n.__("由当前模型直接处理图片"),
                        |value| {
                            Message::Settings(SettingsMessage::Multimodal(
                                MultimodalMessage::ModelSupportsImagesToggled(value),
                            ))
                        },
                    ),
                ),
                settings_divider(),
                help_row(
                    i18n.__("启用视觉模型分析"),
                    i18n.__("无需本地 Python OCR 库。"),
                    column![
                        bool_control(
                            s.ocr_enabled,
                            i18n.__("由多模态大模型分析图片附件"),
                            |value| {
                                Message::Settings(SettingsMessage::Multimodal(
                                    MultimodalMessage::OcrEnabledToggled(value),
                                ))
                            },
                        ),
                        text(i18n.__("关闭“模型支持图片”时使用下方图片模型。"))
                            .size(13)
                            .style(settings_muted_text_style),
                    ]
                    .spacing(6)
                    .into(),
                ),
                settings_divider(),
                settings_flexible_row_with_help(
                    app.render_help,
                    i18n,
                    theme,
                    i18n.__("图片模型"),
                    i18n.__("选择用于文字识别和视觉摘要的多模态大模型；只显示已启用且明确支持图片输入的 provider/model。"),
                    MODEL_PICKER_WIDTH,
                    image_model_control(app),
                ),
            ]
            .spacing(0),
        ),
    ]
    .spacing(16)
    .width(Length::Fill);

    #[cfg(not(target_arch = "wasm32"))]
    let content = content.push(media_model_defaults(app));

    content.into()
}

#[derive(Clone, Copy)]
pub struct View<'a> {
pub multimodal_settings: &'a MultimodalSettingsState,
pub model_settings: &'a desktop_settings_providers::state::ModelSettingsState,
pub desktop_locale: config_ui::DesktopLocale,
pub app_theme: &'a iced::Theme,
pub render_help: HelpRenderer,
}
#[cfg(test)]
#[path = "system_settings_multimodal_tests.rs"]
mod system_settings_multimodal_tests;
