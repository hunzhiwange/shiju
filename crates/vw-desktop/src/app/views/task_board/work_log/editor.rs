use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use chrono::{Datelike, Weekday};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::detail::time_tracking::Draft;
use desktop_task_board::task_type;
use desktop_task_board::work_log::{DURATION_INPUT_ID, Editor, Event, SEARCH_INPUT_ID};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_error_banner, settings_field_label, settings_modal_header, settings_modal_layout,
    settings_modal_overlay_with_escape, settings_muted_text_style, settings_text_editor,
    settings_text_input,
};
use iced::widget::{Column, Space, button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Color, Element, Font, Length, font};

use super::super::style;

const SEMIBOLD: Font = Font { weight: font::Weight::Semibold, ..Font::DEFAULT };
const TWO_COLUMN_MIN_WIDTH: f32 = 600.0;

pub(in crate::app::views::task_board) fn modal<'a>(
    app: &'a App,
    editor: &'a Editor,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Draft::Log(draft) = &editor.draft else {
        return base;
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = message(Event::CloseEditor);
    let can_save = !editor.pending && editor.task_id.is_some();
    let title = i18n.__(if editor.editing { "编辑工作日志" } else { "记录工时" });
    let weekday = i18n.__(match editor.date.weekday() {
        Weekday::Mon => "周一",
        Weekday::Tue => "周二",
        Weekday::Wed => "周三",
        Weekday::Thu => "周四",
        Weekday::Fri => "周五",
        Weekday::Sat => "周六",
        Weekday::Sun => "周日",
    });
    let date = row![
        icon_svg(Icon::Calendar, 14.0).style(style::muted_icon),
        muted(format!("{} · {weekday}", editor.date.format("%Y-%m-%d"))),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let header = settings_modal_header(
        column![text(title).size(20).font(SEMIBOLD), date].spacing(5),
        settings_close_button(close.clone()),
    );

    let body = responsive(move |size| {
        let wide = size.width >= TWO_COLUMN_MIN_WIDTH;
        let task = column![
            settings_field_label(i18n.__("关联任务")),
            task_control(app, i18n, editor, if wide { 192 } else { 124 }),
        ]
        .spacing(7);

        let mut duration = settings_text_input("1h 30m", &draft.spent).id(DURATION_INPUT_ID);
        let mut description =
            settings_text_editor(&draft.description).height(if wide { 128 } else { 96 });
        if !editor.pending {
            duration = duration.on_input(|value| message(Event::Duration(value)));
            description = description.on_action(|action| message(Event::Description(action)));
        }
        let description = desktop_ui_controls::selectable_text::with_text_area_menu(
            i18n, &draft.description, description,
        );
        if can_save {
            duration = duration.on_submit(message(Event::Save));
        }
        let fields = column![
            column![
                settings_field_label(i18n.__("工时")),
                duration,
                muted(i18n.__("纯数字按小时计算，例如 8.5。最多支持 3 位小数。")),
            ]
            .spacing(6),
            column![
                row![settings_field_label(i18n.__("工作描述")), muted(i18n.__("（可选）"))]
                    .spacing(6)
                    .align_y(Alignment::Center),
                description,
            ]
            .spacing(7),
        ]
        .spacing(16);

        if wide {
            row![task.width(Length::FillPortion(5)), fields.width(Length::FillPortion(6))]
                .spacing(24)
                .width(Length::Fill)
                .into()
        } else {
            column![task.width(Length::Fill), fields.width(Length::Fill)]
                .spacing(16)
                .width(Length::Fill)
                .into()
        }
    })
    .height(Length::Shrink);

    let actions = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe((!editor.pending).then(|| close.clone())),
        button(text(i18n.__(if editor.pending { "保存中…" } else { "保存" })).size(13))
            .padding([8, 14])
            .style(primary_action_btn_style)
            .on_press_maybe(can_save.then(|| message(Event::Save))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let footer = Column::new()
        .extend(editor.error.as_deref().map(|error| settings_error_banner(i18n.__(error))))
        .push(actions)
        .spacing(9);
    let card = settings_modal_layout(header, body, Some(footer.into()))
        .width(Length::Fill)
        .max_width(860)
        .height(500);
    settings_modal_overlay_with_escape(base, close, card)
}

fn task_control<'a>(
    app: &'a App,
    i18n: I18n,
    editor: &'a Editor,
    results_height: u32,
) -> Element<'a, Message> {
    if let Some(id) = editor.task_id.as_deref() {
        let title = editor.task_title.as_deref().unwrap_or(id);
        let color = app
            .task_board
            .task_board_tasks
            .iter()
            .find(|task| task.id == id)
            .and_then(task_title_color);
        let mut selected = row![
            icon_svg(Icon::ClipboardCheck, 17.0).style(style::muted_icon),
            task_label(id, title, color),
        ]
        .spacing(9)
        .align_y(Alignment::Center);
        if !editor.editing {
            selected = selected.push(
                button(text(i18n.__("更换任务")).size(12))
                    .padding([5, 9])
                    .style(rounded_action_btn_style)
                    .on_press_maybe((!editor.pending).then(|| message(Event::ClearTask))),
            );
        }
        return container(selected)
            .padding([8, 10])
            .width(Length::Fill)
            .style(style::filter_group_surface)
            .into();
    }

    let query = editor.query.trim().to_lowercase();
    let mut tasks = super::recent_tasks(app);
    if !query.is_empty() {
        tasks.sort_by_key(|task| !task.id.eq_ignore_ascii_case(&query));
    }
    let matches: Vec<_> = tasks
        .into_iter()
        .filter_map(|task| {
            let title = task_title(task);
            (query.is_empty()
                || task.id.to_lowercase().contains(&query)
                || title.to_lowercase().contains(&query))
            .then_some((task, title))
        })
        .take(if query.is_empty() { 8 } else { 32 })
        .collect();
    let mut search = settings_text_input(i18n.__("搜索任务名称或编号…"), &editor.query)
        .id(SEARCH_INPUT_ID)
        .on_input(|value| message(Event::SearchTask(value)));
    if let Some((task, _)) = matches.first()
        && !query.is_empty()
        && (matches.len() == 1 || task.id.eq_ignore_ascii_case(&query))
    {
        search = search.on_submit(message(Event::SelectTask(task.id.clone())));
    }

    let mut results = Column::new().spacing(2).width(Length::Fill);
    if matches.is_empty() {
        let empty = if app.task_board.task_board_loading {
            "正在加载任务…"
        } else if query.is_empty() {
            "暂无任务"
        } else {
            "没有符合条件的任务"
        };
        results = results.push(container(muted(i18n.__(empty))).padding([8, 7]));
    } else {
        for (task, title) in matches {
            results = results.push(
                button(
                    row![
                        task_type::marker(i18n, task.task_type),
                        task_status_marker(task.status),
                        task_label(&task.id, &title, task_title_color(task)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(9),
                )
                .width(Length::Fill)
                .padding([5, 7])
                .style(style::quiet_action)
                .on_press(message(Event::SelectTask(task.id.clone()))),
            );
        }
    }
    let results = container(
        scrollable(container(results).padding([0, 7]).width(Length::Fill))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .height(Length::Shrink),
    )
    .max_height(results_height)
    .width(Length::Fill);
    let label = i18n.__(if query.is_empty() { "最近任务" } else { "搜索结果" });
    column![
        search,
        container(
            column![container(muted(label)).padding([3, 14]), results]
                .spacing(3)
                .width(Length::Fill)
        )
        .padding([4, 0])
        .width(Length::Fill)
        .style(style::filter_group_surface),
    ]
    .spacing(6)
    .into()
}

fn task_label<'a>(id: &str, title: &str, color: Option<Color>) -> Element<'a, Message> {
    let mut label =
        column![SingleLineLabel::new(title.to_owned(), 13.0).font(SEMIBOLD).color_maybe(color)];
    if id != title {
        label = label.push(container(SingleLineLabel::new(id.to_owned(), 11.0)).style(
            |theme: &iced::Theme| container::Style {
                text_color: Some(theme.palette().text.scale_alpha(0.68)),
                ..container::Style::default()
            },
        ));
    }
    label.spacing(2).width(Length::Fill).into()
}

fn muted<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(value).size(12).style(settings_muted_text_style)
}

fn message(event: Event) -> Message {
    TaskBoardMessage::WorkLog(event).into()
}
