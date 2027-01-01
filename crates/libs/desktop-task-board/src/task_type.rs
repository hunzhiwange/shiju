use desktop_assets::assets::Icon;
use desktop_i18n::{I18n, tasks::task_type_label};
use desktop_ui_controls::{system_settings_common::icon_svg, tooltip::tooltip_dark_style};
use iced::widget::{container, row, svg, text, tooltip};
use iced::{Alignment, Color, Element};
use vw_api_agent_scheduler::AgentSchedulerTaskType;

fn appearance(task_type: AgentSchedulerTaskType) -> (&'static str, Icon, Color) {
    use AgentSchedulerTaskType as Type;

    let (icon, rgb) = match task_type {
        Type::Task => (Icon::Check, [34, 108, 191]),
        Type::Requirement => (Icon::ListTask, [104, 67, 183]),
        Type::Story => (Icon::Journals, [31, 124, 76]),
        Type::ProductionBug => (Icon::XCircle, [194, 45, 57]),
        Type::DevelopmentBug => (Icon::Triangle, [180, 69, 42]),
        Type::Architecture => (Icon::Bezier, [86, 72, 150]),
        Type::Design => (Icon::Palette, [174, 53, 127]),
        Type::Backend => (Icon::Terminal, [32, 95, 136]),
        Type::Frontend => (Icon::LayoutTextWindow, [45, 100, 176]),
        Type::Database => (Icon::HddNetwork, [38, 114, 109]),
        Type::Refactor => (Icon::Braces, [117, 76, 155]),
        Type::CodeReview => (Icon::Eye, [24, 123, 138]),
        Type::Testing => (Icon::ClipboardCheck, [39, 119, 93]),
        Type::Implementation => (Icon::Wrench, [148, 89, 35]),
        Type::Release => (Icon::CloudUpload, [16, 121, 128]),
        Type::Rollback => (Icon::ArrowCounterClockwise, [159, 72, 40]),
        Type::Operations => (Icon::Gear, [65, 101, 123]),
        Type::Documentation => (Icon::FileText, [52, 108, 154]),
        Type::Meeting => (Icon::Calendar, [116, 69, 145]),
        Type::Sharing => (Icon::Link45Deg, [45, 120, 79]),
        Type::Announcement => (Icon::Signpost, [158, 93, 22]),
        Type::Notification => (Icon::Bell, [151, 73, 112]),
        Type::Blog => (Icon::Pen, [138, 66, 146]),
    };
    (desktop_task_model::task_type_source(task_type), icon, Color::from_rgb8(rgb[0], rgb[1], rgb[2]))
}

pub fn label(i18n: I18n, task_type: AgentSchedulerTaskType) -> &'static str {
    task_type_label(i18n, appearance(task_type).0)
}

pub fn matching(i18n: I18n, query: &str) -> impl Iterator<Item = AgentSchedulerTaskType> {
    let query = query.trim().to_lowercase();
    AgentSchedulerTaskType::ALL.iter().copied().filter(move |task_type| {
        label(i18n, *task_type).to_lowercase().contains(&query)
            || appearance(*task_type).0.contains(&query)
            || task_type.as_str().contains(&query)
    })
}

pub fn icon<'a, M: 'a>(task_type: AgentSchedulerTaskType) -> Element<'a, M> {
    let (_, icon, color) = appearance(task_type);
    container(icon_svg(icon, 11.0).style(|_, _| svg::Style { color: Some(Color::WHITE) }))
        .center(16)
        .style(move |_| {
            container::Style::default().background(color).border(iced::border::rounded(4))
        })
        .into()
}

pub fn marker<'a, M: 'a>(i18n: I18n, task_type: AgentSchedulerTaskType) -> Element<'a, M> {
    tooltip(icon(task_type), text(label(i18n, task_type)).size(12), tooltip::Position::Top)
        .gap(5)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}

pub fn badge<'a, M: 'a>(i18n: I18n, task_type: AgentSchedulerTaskType) -> Element<'a, M> {
    row![icon(task_type), text(label(i18n, task_type)).size(13)]
        .align_y(Alignment::Center)
        .spacing(6)
        .into()
}
