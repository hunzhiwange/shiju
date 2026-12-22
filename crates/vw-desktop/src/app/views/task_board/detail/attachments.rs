use super::{discussion, event, muted, muted_icon, property_rows, quiet_action, toolbar};
use crate::app::Message;
use crate::app::components::system_settings_common::icon_svg;
use crate::app::i18n::I18n;
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{
    AttachmentLocation, AttachmentMenuTarget, AttachmentUploadProgress, CommentTarget, Event, State,
};
use desktop_ui_controls::overlays::BelowOverlay;
use iced::widget::{Space, button, column, mouse_area, progress_bar, row, text};
use iced::{Alignment, Element, Length};
use vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto as Attachment;

pub(super) fn trigger(
    i18n: I18n,
    enabled: bool,
    target: Option<CommentTarget>,
) -> Element<'static, Message> {
    discussion::with_tooltip(
        button(icon_svg(Icon::Paperclip, 16.0).style(muted_icon))
            .padding(6)
            .style(quiet_action)
            .on_press_maybe(
                (enabled && !cfg!(target_arch = "wasm32"))
                    .then(|| event(Event::PickAttachment(target))),
            ),
        i18n.__("添加附件"),
    )
}

pub(super) fn view(state: &State, i18n: I18n, editable: bool) -> Option<Element<'_, Message>> {
    let detail = state.data.as_ref()?;
    let drafts = state.comment_drafts.values().flat_map(|draft| draft.file_ids.iter());
    let comments = detail.collaboration.comments.iter().flat_map(|comment| comment.file_ids.iter());
    let linked: std::collections::HashSet<_> = drafts.chain(comments).map(String::as_str).collect();
    let mut files =
        detail.attachments.iter().filter(|file| !linked.contains(file.id.as_str())).peekable();
    let chips = files.peek().is_some().then(|| {
        row(files.map(|file| chip(i18n, state, file, AttachmentLocation::Task, editable)))
            .spacing(5)
            .wrap()
    });
    let upload = progress(state, i18n, None);
    (chips.is_some() || upload.is_some())
        .then(|| column![].extend(chips.map(Element::from)).extend(upload).spacing(8).into())
}

pub(super) fn progress<'a>(
    state: &'a State,
    i18n: I18n,
    target: Option<&CommentTarget>,
) -> Option<Element<'a, Message>> {
    let upload =
        state.attachment_upload.as_ref().filter(|upload| upload.target.as_ref() == target)?;
    Some(upload_progress(upload, i18n))
}

pub(in crate::app) fn upload_progress<'a>(
    upload: &'a AttachmentUploadProgress,
    i18n: I18n,
) -> Element<'a, Message> {
    let saving = upload.sent_bytes == upload.total_bytes;
    let percent = if saving || upload.total_bytes == 0 {
        100
    } else {
        upload.sent_bytes * 100 / upload.total_bytes
    };
    let title =
        i18n.sprintf("上传进度 %u/%u", &[upload.file_index.into(), upload.file_count.into()]);
    let bytes = i18n.sprintf(
        "已上传 %s / %s",
        &[
            transfer_size(upload.sent_bytes as f64).into(),
            transfer_size(upload.total_bytes as f64).into(),
        ],
    );
    let speed =
        i18n.sprintf("速度 %s", &[format!("{}/s", transfer_size(upload.bytes_per_second)).into()]);
    let average = i18n.sprintf(
        "平均 %s",
        &[format!("{}/s", transfer_size(upload.average_bytes_per_second)).into()],
    );
    let mut stats = row![muted(bytes), muted(speed), muted(average)].spacing(8);
    if saving {
        stats = stats.push(muted(i18n.__("正在保存附件…")));
    }
    column![
        row![muted(title), Space::new().width(Length::Fill), text(format!("{percent}%")).size(12)]
            .align_y(Alignment::Center),
        text(upload.name.as_str()).size(13).wrapping(text::Wrapping::WordOrGlyph),
        progress_bar(0.0..=100.0, percent as f32).girth(6.0),
        stats.wrap(),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

pub(in crate::app::views::task_board) fn transfer_size(bytes: f64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * KIB;
    if bytes >= MIB {
        format!("{:.1} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes / KIB)
    } else {
        format!("{bytes:.0} B")
    }
}

pub(super) fn for_ids<'a>(
    state: &'a State,
    ids: &'a [String],
) -> impl Iterator<Item = &'a Attachment> {
    let files = state.data.as_ref().map(|detail| detail.attachments.as_slice()).unwrap_or_default();
    ids.iter().filter_map(move |id| files.iter().find(|file| &file.id == id))
}

pub(super) fn chip<'a>(
    i18n: I18n,
    state: &State,
    attachment: &'a Attachment,
    location: AttachmentLocation,
    editable: bool,
) -> Element<'a, Message> {
    let id = &attachment.id;
    let target = AttachmentMenuTarget { id: id.clone(), location };
    let open = state.attachment_menu.as_ref() == Some(&target);
    let show = event(Event::AttachmentMenu { target: target.clone(), show: true });
    let close = event(Event::AttachmentMenu { target, show: false });
    let open_file = |preview| {
        (!cfg!(target_arch = "wasm32"))
            .then(|| event(Event::OpenTaskAttachment { id: id.clone(), preview }))
    };
    file_chip(
        i18n,
        &attachment.name,
        open,
        show,
        close,
        open_file(false),
        open_file(true),
        None,
        (editable && !state.write_pending())
            .then(|| event(Event::DeleteTaskAttachment(id.clone()))),
    )
}

pub(in crate::app) fn file_chip<'a>(
    i18n: I18n,
    name: &'a str,
    open: bool,
    show: Message,
    close: Message,
    download: Option<Message>,
    preview: Option<Message>,
    insert: Option<Message>,
    delete: Option<Message>,
) -> Element<'a, Message> {
    let anchor = mouse_area(
        button(
            row![
                icon_svg(Icon::Paperclip, 14.0).style(muted_icon),
                text(name).size(13).wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([5, 7])
        .style(quiet_action)
        .on_press(show.clone()),
    )
    .on_enter(show);
    let menu = column![
        toolbar::command(Icon::CloudDownload, i18n.__("下载"), download),
        toolbar::command(Icon::Eye, i18n.__("预览"), preview),
        insert.map(|action| toolbar::command(Icon::Image, i18n.__("插入图片"), Some(action))),
        toolbar::command(Icon::Trash, i18n.__("删除"), delete),
    ]
    .spacing(2);
    BelowOverlay::new(anchor, property_rows::picker_panel(menu, 134.0))
        .show(open)
        .gap(3.0)
        .within_window()
        .capture_outside_click(false)
        .dismiss_on_escape()
        .on_close(close.clone())
        .on_mouse_exit(close)
        .into()
}
