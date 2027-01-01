#[derive(Clone)]
pub enum Event { Close, SelectProvider(String), Extract, Edit(iced::widget::text_editor::Action), RetryRead, AdoptExtracted, Preview, Save }
fn message(event: Event) -> Message { Message::Snippets(event) }
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor;
use super::help::Help;
use crate::{Message, state::snippets::*};
use iced::{
    Element, Length,
    widget::{button, column, row, text},
};
use vw_api_app_identity::AppId;

#[derive(Clone, PartialEq, Eq)]
struct ProviderOption {
    id: String,
    name: String,
}

impl std::fmt::Display for ProviderOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.name, self.id)
    }
}

fn action(
    label: &'static str,
    event: Event,
    enabled: bool,
    primary: bool,
) -> Element<'static, Message> {
    button(text(label))
        .padding([8, 14])
        .style(if primary { primary_action_btn_style } else { rounded_action_btn_style })
        .on_press_maybe(enabled.then(|| message(event)))
        .into()
}

pub fn card<'a>(
    snapshot: Option<&'a crate::state::list::Snapshot>,
    form: &'a Form,
    app: AppId,
    help: Help<'_>,
) -> Element<'a, Message> {
    let i18n = help.i18n;
    let ready = form.pending.is_none();
    let can_close = form.pending != Some(Operation::Save);
    let close = if can_close { message(Event::Close) } else { Message::None };
    let header = settings_modal_header(
        help.heading(i18n.__("公共配置片段"), i18n.__("保存后更新应用的公共片段。"), 28),
        settings_close_button(close.clone()),
    );
    let mut body = column![].spacing(12);
    if form.loaded {
        let options: Vec<_> = snapshot
            .iter()
            .flat_map(|snapshot| &snapshot.catalog.rows)
            .map(|row| ProviderOption {
                id: row.provider.id.clone(),
                name: row.provider.name.clone(),
            })
            .collect();
        if !options.is_empty() {
            let selected = options
                .iter()
                .find(|option| Some(&option.id) == form.provider_id.as_ref())
                .cloned();
            body = body.push(text(i18n.__("从已保存的供应商提取")).size(16)).push(
                row![
                    settings_select(options, selected, |option| message(Event::SelectProvider(
                        option.id
                    )))
                    .placeholder(i18n.__("选择供应商"))
                    .width(Length::Fill)
                    .disabled(!ready),
                    action(i18n.__("提取"), Event::Extract, ready && form.provider_id.is_some(), false),
                ]
                .spacing(8),
            );
        }
        let mut editor = repeatable_text_editor(&form.draft)
            .height(Length::Fixed(240.))
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_editor_style_for(ready));
        if ready {
            editor = editor.on_action(|action| message(Event::Edit(action)));
        }
        let editor = desktop_ui_controls::selectable_text::with_config_editor_menu(i18n, &form.draft, editor);
        body = body
            .push(help.heading(
                if app == AppId::Codex { i18n.__("片段草稿 · TOML") } else { i18n.__("片段草稿 · JSON") },
                i18n.__("预览展示服务端校验和规范化后的内容。"),
                16,
            ))
            .push(text(i18n.__("留空可清除已保存的片段。")).size(13).style(settings_muted_text_style))
            .push(editor);
    } else if ready {
        body = body.push(action(i18n.__("重试读取"), Event::RetryRead, true, false));
    }
    if let Some(operation) = form.pending {
        let progress = match operation {
            Operation::Read => i18n.__("正在读取公共片段…"),
            Operation::Extract => i18n.__("正在提取公共片段…"),
            Operation::Preview => i18n.__("正在校验草稿…"),
            Operation::Save => i18n.__("正在保存公共片段…"),
        };
        body = body.push(text(progress).size(13));
    }
    if let Some(error) = &form.error {
        body = body.push(settings_panel(text(i18n.format("请求失败　%s", &[(error.to_string()).into()]).expect("valid display template")).size(13)));
    }
    if let Some((operation, snippet)) = &form.preview {
        let extracted = *operation == Operation::Extract;
        let mut result = column![
            text(if extracted { i18n.__("提取预览") } else { i18n.__("服务预览") }).size(16),
            text(snippet.content.as_deref().unwrap_or(i18n.__("（空片段）"))).size(14),
        ]
        .spacing(8)
        .width(Length::Fill);
        if extracted {
            result = result.push(action(i18n.__("用提取结果替换草稿"), Event::AdoptExtracted, ready, false));
        }
        body = body.push(settings_panel(result));
    }
    let footer = row![
        action(i18n.__("取消"), Event::Close, can_close, false),
        action(i18n.__("服务预览"), Event::Preview, ready && form.loaded, false),
        action(i18n.__("保存片段"), Event::Save, ready && form.loaded, true),
    ]
    .spacing(10);
    let card = settings_modal_layout(header, body.width(Length::Fill), Some(footer.into()))
        .width(700)
        .height(655);
    card.into()
}
