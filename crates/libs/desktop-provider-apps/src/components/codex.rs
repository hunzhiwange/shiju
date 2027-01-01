use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor;
use super::help::Help;
use crate::{
    Message,
    message::{
        codex::Field,
        edit::{EditMessage, message},
    },
    state::{
        codex::Draft,
        edit::{EditForm, Mode},
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, checkbox, column, row, text, text_input},
};

pub fn fields<'a>(
    form: &'a EditForm,
    draft: &'a Draft,
    help: Help<'_>,
) -> Element<'a, Message> {
    let i18n = help.i18n;
    let enabled = !form.saving;
    let event = |field| message(EditMessage::Codex(field));
    let hint = |value| text(value).size(12).style(settings_muted_text_style);
    let mut editor = repeatable_text_editor(&draft.toml)
        .height(Length::Fixed(190.))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_editor_style_for(enabled));
    if enabled {
        editor = editor.on_action(move |action| event(Field::Toml(action)));
    }
    let editor = desktop_ui_controls::selectable_text::with_config_editor_menu(i18n, &draft.toml, editor);
    let heading = help.group(i18n.__("Codex 配置 · config.toml"), i18n.__("编辑供应商选路与模型字段。"));
    let mut fields = column![editor].spacing(10);
    if draft.has_saved_key {
        fields = fields
            .push(
                checkbox(form.replace_key)
                    .label(i18n.__("替换已保存的密钥"))
                    .style(settings_checkbox_style)
                    .on_toggle_maybe(enabled.then_some(|v| message(EditMessage::Replace(v)))),
            )
            .push(
                checkbox(form.clear_key)
                    .label(i18n.__("清除已保存的密钥"))
                    .style(settings_checkbox_style)
                    .on_toggle_maybe(enabled.then_some(|v| message(EditMessage::Clear(v)))),
            )
            .push(hint(i18n.__("默认保留原密钥。更改 API 地址时请替换或清除密钥。")));
    }
    if !draft.has_saved_key || form.replace_key {
        fields = fields.push(settings_field_label(i18n.__("API 密钥 · OPENAI_API_KEY"))).push(
            text_input(i18n.__("输入新密钥"), &form.key)
                .secure(true)
                .padding(SETTINGS_CONTROL_PADDING)
                .size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_text_input_style)
                .on_input_maybe(enabled.then_some(|v| message(EditMessage::Key(v)))),
        );
    }
    fields = fields.push(settings_divider());
    if let Some(models) = &draft.models {
        fields = fields
            .push(help.field(i18n.__("模型映射"), i18n.__("填写 Codex 菜单显示名和实际请求模型。")))
            .push(hint(i18n.__("模型发现与推荐暂不可用。")));
        for (i, model) in models.iter().enumerate() {
            fields = fields.push(
                row![
                    text_input(i18n.__("菜单显示名"), &model.display_name)
                        .padding(SETTINGS_CONTROL_PADDING)
                        .size(SETTINGS_CONTROL_TEXT_SIZE)
                        .style(settings_text_input_style)
                        .on_input_maybe(enabled.then_some(move |v| event(Field::ModelName(i, v)))),
                    text_input(i18n.__("实际请求模型"), &model.slug)
                        .padding(SETTINGS_CONTROL_PADDING)
                        .size(SETTINGS_CONTROL_TEXT_SIZE)
                        .style(settings_text_input_style)
                        .on_input_maybe(enabled.then_some(move |v| event(Field::ModelId(i, v)))),
                    button(text(i18n.__("移除")).size(SETTINGS_CONTROL_TEXT_SIZE))
                        .padding([7, 12])
                        .style(rounded_action_btn_style)
                        .on_press_maybe(enabled.then_some(event(Field::RemoveModel(i)))),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        fields = fields.push(
            button(text(i18n.__("添加模型")))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(enabled.then_some(event(Field::AddModel))),
        );
    } else {
        fields = fields
            .push(settings_field_label(i18n.__("模型映射")))
            .push(hint(i18n.__("此档案使用外部模型目录，目录内容暂不可编辑。")));
    }

    if !draft.inactive.is_empty() {
        fields =
            fields.push(settings_divider()).push(settings_field_label(i18n.__("不随供应商切换生效的字段")));
        for path in &draft.inactive {
            let path = path.strip_prefix(&["config".into()]).unwrap_or(path).join(".");
            fields = fields.push(
                text(path)
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .style(settings_muted_text_style),
            );
        }
    }
    let fields = fields.push(settings_divider()).push(
        checkbox(draft.apply)
            .label(if matches!(form.mode, Mode::Create) {
                i18n.__("仅在尚无直连供应商时激活")
            } else {
                i18n.__("如果此档案正在直连，同时应用配置")
            })
            .style(settings_checkbox_style)
            .on_toggle_maybe(enabled.then_some(move |v| event(Field::Apply(v)))),
    );
    column![
        column![heading, hint(i18n.__("密钥请在下方单独输入。官方账号授权暂不可用。"))].spacing(6),
        settings_section_content(fields),
    ]
    .spacing(12)
    .width(Length::Fill)
    .into()
}
