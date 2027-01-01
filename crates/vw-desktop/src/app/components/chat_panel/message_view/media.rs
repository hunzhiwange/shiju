use crate::app::chat_image_preview;
use crate::app::components::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_muted_text_style,
};
use crate::app::i18n::I18n;
use crate::app::message::chat::media_jobs::{self, AssetAction, Event, JobEntry, SessionKey};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::media_shortcuts::media_operation_badge;
use desktop_chat_view::message_view::parse::hash_chat_content;
use iced::widget::{Row, button, column, container, progress_bar, row, scrollable, svg, text, tooltip};
use iced::{Alignment, Border, Element, Length, Padding, Theme};
use vw_gateway_client::media::{MediaAsset, MediaAssetSource, MediaJobState};

const CONTROL_RADIUS: f32 = 8.0;

pub(in crate::app::components::chat_panel) fn view(app: &App) -> Option<Element<'_, Message>> {
    let (key, jobs) = media_jobs::active_jobs(app)?;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut content = column![].spacing(8).width(Length::Fill);
    for entry in jobs {
        content = content.push(job_view(app, i18n, &key, entry));
    }
    let scrollbar = scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(7);
    Some(
        container(
            scrollable(content)
                .direction(scrollable::Direction::Vertical(scrollbar))
                .anchor_bottom(),
        )
        .width(Length::Fill)
        .max_height(292)
        .padding(Padding::ZERO.bottom(6))
        .into(),
    )
}

fn job_view<'a>(
    app: &App,
    i18n: I18n,
    key: &SessionKey,
    entry: &'a JobEntry,
) -> Element<'a, Message> {
    let id = entry.reference.id;
    let operation = entry.reference.operation;
    let (status_label, progress) = status(i18n, entry);
    let result = entry.result();
    let mut summary = row![
        text(i18n.__(media_jobs::operation_label(operation)).to_owned()).size(14),
        text(status_label)
            .size(13)
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some([asset]) = result.map(|result| result.assets.as_slice())
        && matches!(&asset.source, MediaAssetSource::Stream)
    {
        summary =
            summary.push(text(asset_details(asset)).size(12).style(settings_muted_text_style));
    }
    let mut header = row![
        media_operation_badge(operation),
        container(summary.wrap().vertical_spacing(2)).width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if entry.can_cancel() {
        header = header.push(action(
            i18n,
            "取消",
            Icon::X,
            Some(media_jobs::message(Event::Cancel(key.clone(), id))),
        ));
    }
    if !entry.refreshing
        && !entry.canceling
        && (entry.error.is_some()
            || entry
                .snapshot
                .as_ref()
                .is_some_and(|job| matches!(job.state, MediaJobState::SubmissionUnknown)))
    {
        header = header.push(action(
            i18n,
            "刷新",
            Icon::ArrowRepeat,
            Some(media_jobs::message(Event::Refresh(key.clone(), id))),
        ));
    }

    let mut details: Vec<Element<'a, Message>> = Vec::new();
    if let Some(progress) = progress {
        details.push(progress_bar(0.0..=100.0, f32::from(progress)).girth(3).into());
    }
    if let Some(result) = result {
        if let Some(value) = &result.text {
            let (toggle_label, toggle_icon) = if entry.text_expanded {
                ("收起", Icon::ChevronUp)
            } else {
                ("展开", Icon::ChevronDown)
            };
            let (copy_label, copy_icon) =
                if super::super::utils::is_recent_copy(app, hash_chat_content(value)) {
                    ("已复制", Icon::Check)
                } else {
                    ("复制", Icon::Clipboard)
                };
            header = header
                .push(action(
                    i18n,
                    toggle_label,
                    toggle_icon,
                    Some(media_jobs::message(Event::ToggleResultText(key.clone(), id))),
                ))
                .push(action(i18n, copy_label, copy_icon, Some(Message::CopyCode(value.clone()))));
            if entry.text_expanded {
                details.push(text(value.as_str()).size(14).width(Length::Fill).into());
            }
        }
        let mut gallery = row![].spacing(12);
        let allow_edit = app
            .current_session_runtime_ref()
            .is_some_and(|runtime| runtime.acp_agent.is_none() && !runtime.is_employee_chat());
        for asset in &result.assets {
            let preview = asset_preview(app, i18n, key, entry, asset);
            #[cfg(target_os = "macos")]
            let preview = preview.or_else(|| {
                crate::app::chat_video::view(
                    app, &crate::app::chat_video::Source::Asset { job: id, asset: asset.clone() },
                )
            });
            let actions = asset_buttons(i18n, key, entry, asset, preview.is_some(), allow_edit)
                .wrap()
                .vertical_spacing(4);
            if result.assets.len() == 1 {
                header = header.push(container(actions).max_width(208));
                details.extend(preview);
            } else {
                let tile = match preview {
                    Some(preview) => column![preview, actions],
                    None => column![
                        text(asset_details(asset)).size(13).style(settings_muted_text_style),
                        actions,
                    ],
                };
                gallery = gallery.push(tile.spacing(6));
            }
        }
        if result.assets.len() > 1 {
            details.push(gallery.wrap().vertical_spacing(12).into());
        }
    }

    let content =
        column(std::iter::once(header.into()).chain(details)).spacing(8).width(Length::Fill);
    container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .style(|theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.04).into()),
            border: Border {
                radius: 12.0.into(),
                width: 1.0,
                color: theme.palette().text.scale_alpha(0.10),
            },
            ..Default::default()
        })
        .into()
}

fn asset_details(asset: &MediaAsset) -> String {
    let format = match media_jobs::asset_extension(&asset.mime) {
        "media" => asset.mime.clone(),
        extension => extension.to_ascii_uppercase(),
    };
    match asset
        .duration_ms
        .filter(|duration| *duration > 0)
        .and_then(|duration| i64::try_from(duration).ok())
    {
        Some(duration) => format!("{format} · {}", display_format::duration(duration)),
        None => format,
    }
}

fn asset_preview<'a>(
    app: &App,
    i18n: I18n,
    key: &SessionKey,
    entry: &JobEntry,
    asset: &MediaAsset,
) -> Option<Element<'a, Message>> {
    let id = entry.reference.id;
    let (_, handle) = entry.image_preview(app, key, asset)?;
    Some(chat_image_preview::inline_thumbnail(
        i18n,
        handle?,
        media_jobs::message(Event::Asset(key.clone(), id, asset.id.clone(), AssetAction::Preview)),
    ))
}

fn asset_buttons<'a>(
    i18n: I18n,
    key: &SessionKey,
    entry: &JobEntry,
    asset: &MediaAsset,
    has_preview: bool,
    allow_edit: bool,
) -> Row<'a, Message> {
    let mut buttons = row![].spacing(6).align_y(Alignment::Center);
    if allow_edit && matches!(&asset.source, MediaAssetSource::Image { .. }) {
        buttons = buttons.push(action(
            i18n,
            "继续改图",
            Icon::PencilSquare,
            Some(media_jobs::message(Event::EditImage(
                key.clone(),
                entry.reference.id,
                asset.id.clone(),
            ))),
        ));
    }
    for operation in media_jobs::asset_actions(asset) {
        let event = (!entry.asset_action_busy(&asset.id, operation)).then(|| {
            media_jobs::message(Event::Asset(
                key.clone(),
                entry.reference.id,
                asset.id.clone(),
                operation,
            ))
        });
        let (label, icon) = match operation {
            AssetAction::Preview if has_preview => continue,
            AssetAction::Preview => ("预览图片", Icon::Eye),
            #[cfg(target_os = "macos")]
            AssetAction::Play if has_preview && asset.mime.eq_ignore_ascii_case("video/mp4") => continue,
            AssetAction::Play => ("播放", Icon::Play),
            AssetAction::Save => ("保存", Icon::Download),
            AssetAction::Reveal => {
                let folder = button(action_icon(Icon::FolderOpen, event.is_some()))
                    .padding([5, 8])
                    .style(action_style)
                    .on_press_maybe(event);
                buttons = buttons.push(
                    tooltip(
                        folder,
                        text(i18n.__("打开位置").to_owned()).size(13),
                        tooltip::Position::Top,
                    )
                    .gap(6)
                    .snap_within_viewport(true),
                );
                continue;
            }
        };
        buttons = buttons.push(action(i18n, label, icon, event));
    }
    buttons
}

fn action_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border.radius = CONTROL_RADIUS.into();
    if status == button::Status::Active {
        style.background = None;
    }
    style
}

fn action_icon<'a>(icon: Icon, enabled: bool) -> svg::Svg<'a> {
    icon_svg(icon, 14.0).style(move |theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(if enabled { 0.82 } else { 0.45 })),
    })
}

fn action<'a>(
    i18n: I18n,
    label: &str,
    icon: Icon,
    message: Option<Message>,
) -> iced::widget::Button<'a, Message> {
    button(
        row![action_icon(icon, message.is_some()), text(i18n.__(label).to_owned()).size(13),]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([5, 8])
    .style(action_style)
    .on_press_maybe(message)
}

fn status(i18n: I18n, entry: &JobEntry) -> (String, Option<u8>) {
    if let Some(error) = entry.error {
        return (i18n.__(error).to_owned(), None);
    }
    if entry.canceling {
        return (i18n.__("取消中").to_owned(), None);
    }
    let label = match entry.snapshot.as_ref().map(|job| &job.state) {
        None => "正在查询媒体任务…",
        Some(MediaJobState::Submitted) => "已提交",
        Some(MediaJobState::Running { progress_percent: None }) => "处理中",
        Some(MediaJobState::Running { progress_percent: Some(progress) }) => {
            return (format!("{} {}%", i18n.__("处理中"), progress), Some(*progress));
        }
        Some(MediaJobState::Succeeded { .. }) => "已完成",
        Some(MediaJobState::Failed { code }) => media_jobs::service_error(*code),
        Some(MediaJobState::Canceled) => "已取消",
        Some(MediaJobState::SubmissionUnknown) => "媒体任务提交结果未知",
    };
    (i18n.__(label).to_owned(), None)
}
