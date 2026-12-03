use desktop_assets::assets::Icon;
use desktop_i18n::{I18n, tasks::task_type_label};
use desktop_ui_controls::{system_settings_common::icon_svg, tooltip::tooltip_dark_style};
use iced::widget::{container, row, svg, text, tooltip};
use iced::{Alignment, Color, Element};
use vw_api_agent_scheduler::AgentSchedulerTaskType;

fn appearance(task_type: AgentSchedulerTaskType) -> (&'static str, Icon, Color) {
    use AgentSchedulerTaskType as Type;

    let (label, icon, rgb) = match task_type {
        Type::Task => ("任务", Icon::Check, [34, 108, 191]),
        Type::Requirement => ("需求", Icon::ListTask, [104, 67, 183]),
        Type::Story => ("故事", Icon::Journals, [31, 124, 76]),
        Type::ProductionBug => ("线上缺陷", Icon::XCircle, [194, 45, 57]),
        Type::DevelopmentBug => ("开发缺陷", Icon::Triangle, [180, 69, 42]),
        Type::Architecture => ("架构", Icon::Bezier, [86, 72, 150]),
        Type::Design => ("设计", Icon::Palette, [174, 53, 127]),
        Type::Backend => ("后端", Icon::Terminal, [32, 95, 136]),
        Type::Frontend => ("前端", Icon::LayoutTextWindow, [45, 100, 176]),
        Type::Database => ("数据库", Icon::HddNetwork, [38, 114, 109]),
        Type::Refactor => ("重构", Icon::Braces, [117, 76, 155]),
        Type::CodeReview => ("代码审核", Icon::Eye, [24, 123, 138]),
        Type::Testing => ("测试", Icon::ClipboardCheck, [39, 119, 93]),
        Type::Implementation => ("实施", Icon::Wrench, [148, 89, 35]),
        Type::Release => ("上线", Icon::CloudUpload, [16, 121, 128]),
        Type::Rollback => ("回滚", Icon::ArrowCounterClockwise, [159, 72, 40]),
        Type::Operations => ("运维", Icon::Gear, [65, 101, 123]),
        Type::Documentation => ("文档", Icon::FileText, [52, 108, 154]),
        Type::Meeting => ("会议", Icon::Calendar, [116, 69, 145]),
        Type::Sharing => ("分享", Icon::Link45Deg, [45, 120, 79]),
        Type::Announcement => ("公告", Icon::Signpost, [158, 93, 22]),
        Type::Notification => ("通知", Icon::Bell, [151, 73, 112]),
        Type::Blog => ("博客", Icon::Pen, [138, 66, 146]),
    };
    (label, icon, Color::from_rgb8(rgb[0], rgb[1], rgb[2]))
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
