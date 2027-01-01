use desktop_assets::assets::{Icon, get_icon};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_error_banner,
    white_label_button_background,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Column, Row, Space, Stack, button, canvas, column, container, image, responsive, row, rule,
    scrollable, svg, text,
};
use iced::theme::palette::mix;
use iced::{Alignment, Border, Color, Element, Font, Length, Radians, Theme, border, gradient};

use crate::app::message::view::ViewMessage;
use crate::app::{App, Message};

use super::api::{self, Activity, Employee, Summary, Trend};
use super::portraits;
use super::trend::{Chart, Metric};
use super::{Event, Page, State};

pub(super) type Item<'a> = Element<'a, Message>;

pub(super) struct Palette {
    ground: Color,
    pub surface: Color,
    pub header: Color,
    pub border: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub blue: Color,
    green: Color,
    red: Color,
}

impl Palette {
    pub fn new(theme: &Theme) -> Self {
        if theme.extended_palette().is_dark {
            return Self {
                ground: Color::from_rgb8(12, 21, 32),
                surface: Color::from_rgb8(20, 34, 48),
                header: Color::from_rgb8(25, 43, 58),
                border: Color::from_rgb8(56, 82, 102),
                ink: Color::from_rgb8(231, 242, 251),
                muted: Color::from_rgb8(164, 188, 204),
                accent: Color::from_rgb8(96, 224, 218),
                blue: Color::from_rgb8(145, 190, 255),
                green: Color::from_rgb8(129, 215, 167),
                red: Color::from_rgb8(255, 156, 151),
            };
        }
        Self {
            ground: Color::from_rgb8(239, 245, 250),
            surface: Color::from_rgb8(252, 254, 255),
            header: Color::from_rgb8(231, 241, 248),
            border: Color::from_rgb8(195, 213, 225),
            ink: Color::from_rgb8(17, 41, 62),
            muted: Color::from_rgb8(70, 97, 118),
            accent: Color::from_rgb8(0, 112, 119),
            blue: Color::from_rgb8(34, 85, 160),
            green: Color::from_rgb8(34, 108, 74),
            red: Color::from_rgb8(164, 53, 58),
        }
    }
}

pub(crate) fn view(app: &App) -> Item<'_> {
    layout(app, app.digital_employees.page, true)
}

pub(crate) fn standalone(app: &App, page: Page) -> Item<'_> {
    layout(app, page, false)
}

fn layout(app: &App, selected: Page, sidebar: bool) -> Item<'_> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let state = &app.digital_employees;
    responsive(move |size| {
        let body = content(app, selected);
        let base = if sidebar {
            crate::app::views::project::with_session_sidebar(app, body)
        } else {
            body
        };
        let account = app.account.active_account();
        match (selected, account) {
            (Page::Tasks, Some(_)) => super::tasks_view::overlays(i18n, base, &state.tasks, size.width),
            (Page::Shared, Some(_)) => super::shared_view::overlay(i18n, base, &state.shared, size.width),
            (Page::Assistants, Some(account)) => super::assistants_view::overlay(i18n,
                base,
                &state.assistants,
                account.profile().map(|profile| profile.name()),
                size.height,
            ),
            _ => base,
        }
    })
    .into()
}

pub(crate) fn page_content(app: &App) -> Item<'_> {
    content(app, app.digital_employees.page)
}

fn content(app: &App, selected: Page) -> Item<'_> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let account = app.account.active_account();
    let profile_name = account.and_then(|account| account.profile()).map(|profile| profile.name());
    let actor = account.map(|_| profile_name.unwrap_or(i18n.__("你好")));
    let state = &app.digital_employees;
    responsive(move |size| {
        let pad = if size.width >= 880.0 { 24.0 } else { 14.0 };
        let width = (size.width - 2.0 * (pad + 7.0)).max(0.0);
        let tabs = container(
            row![
                page_tab(i18n.__("工作台"), Icon::Home, Page::Workbench, selected),
                page_tab(i18n.__("任务看板"), Icon::Grid1x2, Page::Board, selected),
                page_tab(i18n.__("任务中心"), Icon::ClipboardCheck, Page::Tasks, selected),
                page_tab(i18n.__("私有员工"), Icon::PersonCircle, Page::Assistants, selected),
                page_tab(i18n.__("共享员工"), Icon::Person, Page::Shared, selected),
                page_tab(i18n.__("工作流程"), Icon::GitBranch, Page::Workflows, selected),
            ]
            .spacing(4)
            .wrap(),
        )
        .width(Length::Fill)
        .padding(5)
        .style(panel_style);
        let mut page = Column::new().spacing(20);
        if selected == Page::Workbench {
            page = page.push(heading(i18n, state, actor, width));
        }
        if selected == Page::Shared {
            page = page.push(super::shared_view::view(i18n,
                &state.shared,
                state.tasks.departments.as_deref(),
                actor.is_some(),
                width,
            ));
        } else if actor.is_none() {
            page = page.push(page_notice(
                column![
                    label(i18n.__("登录识矩后查看数字员工"), 14, Tone::Ink),
                    action(
                        i18n.__("登录识矩"),
                        None,
                        Some(Message::Account(Box::new(
                            crate::app::message::AccountMessage::StartBrowserLogin
                        ))),
                        true
                    ),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            ));
        } else if selected == Page::Tasks {
            page = page.push(super::tasks_view::view(i18n, &state.tasks, width));
        } else if selected == Page::Assistants {
            page = page.push(super::assistants_view::view(i18n, &state.assistants, width, profile_name));
        } else if selected == Page::Workflows {
            page = page.push(super::workflows_view::view(i18n,
                &state.workflows,
                state.tasks.departments.as_deref(),
                width,
            ));
        } else if selected == Page::Board {
            page = page.push(super::board_view::view(i18n,
                &state.board,
                width,
                app.main_window_id.is_some(),
            ));
        } else if let Some(error) = &state.error {
            page = page.push(settings_error_banner(error.render(i18n)));
        } else if let Some(summary) = &state.summary {
            if summary.partial {
                page = page.push(label(i18n.__("部分工作台数据暂不可用"), 13, Tone::Red));
            }
            page = page
                .push(kpis(i18n, summary, width))
                .push(panel_pair(decisions(i18n, summary), roster(i18n, summary), width))
                .push(panel_pair(
                    trends(i18n, summary.trend.as_ref(), state.trend_values),
                    activity(i18n, summary, width >= 1260.0),
                    width,
                ));
        } else if state.loading {
            page = page.push(page_notice(label(i18n.__("正在加载工作台…"), 14, Tone::Muted)));
        }
        let padding = iced::Padding::new(pad + 7.0).top(pad).bottom(0.0);
        let mut layout = column![container(tabs).padding(padding).width(Length::Fill)];
        if super::is_fullscreen(app) {
            layout = layout.push(
                container(super::board_view::header(i18n, &state.board, width, true))
                    .padding(padding.top(20.0))
                    .width(Length::Fill),
            );
        }
        let layout = layout.push(
            scrollable(
                container(page.width(Length::Fill))
                    .padding(padding.top(18).bottom(24)),
            )
            .id(iced::widget::Id::new(super::board::SCROLL_ID))
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(Direction::Vertical(
                Scrollbar::new().width(4).scroller_width(4).margin(3),
            )),
        );
        container(layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme| {
                let colors = Palette::new(theme);
                container::Style::default().background(
                    gradient::Linear::new(Radians(0.4))
                        .add_stop(0.0, colors.ground)
                        .add_stop(1.0, mix(colors.ground, colors.header, 0.65)),
                )
            })
            .into()
    })
    .into()
}

fn page_tab(title: &'static str, glyph: Icon, page: Page, active: Page) -> Item<'static> {
    let selected = page == active;
    let tone = if selected { Tone::Accent } else { Tone::Muted };
    button(row![icon(glyph, 15, tone), strong(title, 13, tone)].spacing(7).align_y(Alignment::Center))
        .padding([9, 12])
        .on_press(event(Event::SelectPage(page)))
        .style(move |theme, status| segment_style(theme, status, selected))
        .into()
}

fn heading<'a>(
    i18n: desktop_i18n::I18n,
    state: &'a State,
    actor: Option<&str>,
    width: f32,
) -> Item<'a> {
    let subtitle = match (actor, state.summary.as_deref()) {
        (Some(name), Some(data)) => {
            let pending = data.other_todos().count() + data.decision_inbox.len();
            if pending > 0 {
                i18n.format("%s，%s 件事等你处理", &[format!("{}", name).into(), format!("{}", pending).into()]).expect("valid workbench template")
            } else {
                i18n.format("%s，这是你现在需要关注的事", &[format!("{}", name).into()]).expect("valid workbench template")
            }
        }
        (Some(name), None) => name.to_owned(),
        (None, _) => i18n.__("识矩数字员工").to_owned(),
    };
    let narrow = width < 610.0;
    let title = column![
        strong(i18n.__("工作台"), if narrow { 27 } else { 34 }, Tone::Ink),
        label(subtitle, 14, Tone::Muted),
    ]
    .spacing(7)
    .width(Length::Fill);
    let actions = row![
        action(
            if state.loading { i18n.__("刷新中") } else { i18n.__("刷新") },
            Some(Icon::ArrowRepeat),
            (actor.is_some() && !state.loading).then(|| event(Event::Refresh)),
            false
        ),
        action(
            i18n.__("派新任务"),
            Some(Icon::ArrowRight),
            actor.map(|_| event(Event::NewTask(String::new()))),
            true
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let content: Item<'_> = if narrow {
        column![title, actions.wrap()].spacing(14).into()
    } else {
        row![title, actions].spacing(18).align_y(Alignment::Center).into()
    };
    container(content)
        .padding(if narrow { 18 } else { 24 })
        .width(Length::Fill)
        .style(|theme| feature_style(theme, Tone::Accent))
        .into()
}

fn kpis(i18n: desktop_i18n::I18n, summary: &Summary, width: f32) -> Item<'_> {
    let kpi = &summary.kpi;
    let pending = kpi.pending_human_total.or(kpi.approvals_pending);
    let rate = match (kpi.tasks_total, kpi.tasks_success_rate) {
        (Some(0), _) | (_, None) => "—".to_owned(),
        (_, Some(rate)) => format!("{:.1}%", rate * 100.0),
    };
    let employees = stat(
        i18n.__("共享员工"),
        count(kpi.employees_total),
        kpi.employees_active.map(|n| i18n.format("%s 名在岗", &[format!("{}", n).into()]).expect("valid workbench template")),
        Icon::Person,
        Tone::Accent,
        event(Event::SelectPage(Page::Shared)),
    );
    let running = stat(
        i18n.__("执行中任务"),
        count(kpi.tasks_running),
        kpi.tasks_total.map(|n| i18n.format("共 %s 个任务", &[format!("{}", n).into()]).expect("valid workbench template")),
        Icon::ArrowRepeat,
        Tone::Green,
        web("/tasks?phase=executing", None),
    );
    let waiting = stat(
        i18n.__("等人处理"),
        count(pending),
        Some(i18n.__("审批、补材料、转人工").to_owned()),
        Icon::Clock,
        if pending.unwrap_or(0) > 0 { Tone::Warning } else { Tone::Green },
        web("/tasks?phase=waiting_human", None),
    );
    let success = stat(
        i18n.__("任务成功率"),
        rate,
        kpi.tasks_completed_today.map(|n| i18n.format("今日完成 %s", &[format!("{}", n).into()]).expect("valid workbench template")),
        Icon::Speedometer2,
        Tone::Blue,
        web("/tasks?phase=done", None),
    );
    if width >= 900.0 {
        row![employees, running, waiting, success].spacing(20).into()
    } else if width >= 490.0 {
        column![row![employees, running].spacing(12), row![waiting, success].spacing(12)]
            .spacing(12)
            .into()
    } else {
        column![employees, running, waiting, success].spacing(10).into()
    }
}

fn stat<'a>(
    title: &'static str,
    value: String,
    hint: Option<String>,
    glyph: Icon,
    tone: Tone,
    message: Message,
) -> Item<'a> {
    let badge = container(icon(glyph, 18, tone))
        .width(38)
        .height(38)
        .center(38)
        .style(move |theme| tint_style(theme, tone, 8.0));
    button(
        column![
            row![
                badge,
                strong(title, 13, Tone::Ink).width(Length::Fill),
                icon(Icon::ArrowRight, 13, Tone::Muted),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
            strong(value, 29, Tone::Ink),
            hint.map(|hint| label(hint, 12, Tone::Muted)),
        ]
        .spacing(7)
        .width(Length::Fill),
    )
    .padding(16)
    .width(Length::Fill)
    .on_press(message)
    .style(move |theme, status| {
        let mut style = selection_style(theme, status, tone, false);
        if status == button::Status::Active {
            style.background = feature_style(theme, tone).background;
        }
        style
    })
    .into()
}

fn panel_pair<'a>(left: Item<'a>, right: Item<'a>, width: f32) -> Item<'a> {
    if width < 880.0 {
        return column![card(left), card(right)].spacing(16).into();
    }
    let content = row![
        container(left).width(Length::FillPortion(7)),
        container(right).width(Length::FillPortion(5)),
    ]
    .spacing(20);
    let surfaces = row![
        container(Space::new())
            .width(Length::FillPortion(7))
            .height(Length::Fill)
            .style(|theme| panel_style(theme)),
        container(Space::new())
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .style(|theme| panel_style(theme)),
    ]
    .spacing(20)
    .width(Length::Fill)
    .height(Length::Fill);
    Stack::new().push(content).push_under(surfaces).into()
}

fn panel<'a>(
    title: &'static str,
    glyph: Option<Icon>,
    count: Option<usize>,
    trailing: Item<'a>,
    content: Item<'a>,
) -> Item<'a> {
    let mut header = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        header = header.push(icon(glyph, 16, Tone::Muted));
    }
    let mut header = header.push(strong(title, 15, Tone::Ink));
    if let Some(count) = count {
        header = header.push(label(count.to_string(), 12, Tone::Muted));
    }
    let header = header.push(Space::new().width(Length::Fill)).push(trailing);
    column![header, content,].padding(16).spacing(14).width(Length::Fill).into()
}

fn decisions(i18n: desktop_i18n::I18n, summary: &Summary) -> Item<'_> {
    let total = summary.other_todos().count() + summary.decision_inbox.len();
    let admin =
        summary.scope.as_ref().and_then(|scope| scope.role_hint.as_deref()) == Some("tenant_admin");
    let trailing = link(if admin { i18n.__("各部门待办汇总 →") } else { i18n.__("全部任务 →") }, web("/tasks", None));
    let mut body = Column::new().spacing(12);
    if total == 0 {
        body = body.push(label(
            if summary.partial {
                i18n.__("待办数据可能未完整加载")
            } else {
                i18n.__("眼下没有需要你处理的事")
            },
            13,
            Tone::Muted,
        ));
    }
    for item in &summary.decision_inbox {
        let caption = if item.sla_breached { i18n.__("已超时") } else { i18n.__("待处理") };
        let action_label = match item.waiting_type.as_str() {
            "WAITING_APPROVAL" | "approval" => i18n.__("处理审批"),
            "WAITING_INPUT" | "supplemental_input" => i18n.__("补充材料"),
            _ => i18n.__("查看任务"),
        };
        body = body.push(
            container(
                column![
                    row![
                        status_label(
                            caption,
                            if item.sla_breached { Tone::Red } else { Tone::Warning }
                        ),
                        Space::new().width(Length::Fill),
                        label(
                            i18n.format("已等 %s 分钟", &[format!("{}", item.waiting_duration_ms / 60_000).into()]).expect("valid workbench template"),
                            12,
                            Tone::Muted
                        ),
                    ]
                    .align_y(Alignment::Center),
                    strong(item.task_name.as_str(), 14, Tone::Ink),
                    label(task_ref(i18n, &item.task_id), 12, Tone::Muted),
                    label(item.decision_summary.as_str(), 13, Tone::Ink),
                    label(item.impact_hint.as_str(), 12, Tone::Muted),
                    row![
                        label(i18n.format("卡在 %s", &[format!("{}", item.blocked_step).into()]).expect("valid workbench template"), 12, Tone::Muted)
                            .width(Length::Fill),
                        action(
                            action_label,
                            None,
                            Some(web("/tasks", Some(("task", &item.task_id)))),
                            true
                        ),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(7)
                .padding(12),
            )
            .style(|theme| tint_style(theme, Tone::Muted, 8.0)),
        );
    }
    let kinds = [
        ("approval", i18n.__("待审批"), Tone::Warning),
        ("supplemental_input", i18n.__("待补充材料"), Tone::Warning),
        ("incident", i18n.__("运行事故"), Tone::Red),
        ("failed_operation", i18n.__("执行失败"), Tone::Red),
        ("sla_breached", i18n.__("SLA 超时"), Tone::Red),
        ("human_takeover", i18n.__("人工接管"), Tone::Warning),
    ];
    for (kind, title, tone) in kinds {
        let todos: Vec<_> = summary.other_todos().filter(|todo| todo.kind == kind).collect();
        if todos.is_empty() {
            continue;
        }
        let mut group = column![
            container(
                row![
                    status_label(title, tone),
                    Space::new().width(Length::Fill),
                    label(i18n.format("%s 条", &[format!("{}", todos.len()).into()]).expect("valid workbench template"), 12, Tone::Muted),
                ]
                .align_y(Alignment::Center)
            )
            .padding([5, 9]),
        ];
        for todo in todos.iter().take(3) {
            let reference = todo.task_id.as_deref().map(|id| task_ref(i18n, id)).unwrap_or_default();
            group = group.push(row_button(
                row![
                    label(todo.title.as_str(), 13, Tone::Ink).width(Length::Fill),
                    label(reference, 11, Tone::Muted),
                    icon(Icon::ArrowRight, 12, Tone::Muted),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                web(&todo.href, todo.task_id.as_deref().map(|id| ("task", id))),
            ));
        }
        if todos.len() > 3 {
            let (destination, place) = if kind == "incident" {
                ("/monitoring", i18n.__("运行情况"))
            } else {
                ("/tasks", i18n.__("任务中心"))
            };
            group = group.push(link(
                i18n.format("还有 %s 条，去%s处理", &[format!("{}", todos.len() - 3).into(), format!("{}", place).into()]).expect("valid workbench template"),
                web(destination, None),
            ));
        }
        body = body.push(group);
    }
    panel(i18n.__("等你拍板"), Some(Icon::CheckSquare), (total > 0).then_some(total), trailing, body.into())
}

fn roster(i18n: desktop_i18n::I18n, summary: &Summary) -> Item<'_> {
    let (trailing, content) = match &summary.roster {
        Some(roster) if !roster.rows.is_empty() => {
            let items = separated(roster.rows.iter().take(8).map(|person| employee(i18n, person)));
            let content =
                column![items, label(i18n.__("执行员工由任务主管在工作流程里安排。"), 12, Tone::Muted),]
                    .spacing(10);
            (
                label(
                    i18n.format("%s 人在干活 · %s 人可接单", &[format!("{}", roster.working_total).into(), format!("{}", roster.available_total).into()]).expect("valid workbench template"),
                    12,
                    Tone::Muted,
                )
                .into(),
                content.into(),
            )
        }
        Some(_) => (Space::new().into(), label(i18n.__("还没有在岗的共享员工"), 13, Tone::Muted).into()),
        None => {
            (Space::new().into(), label(i18n.__("工位信息暂不可用，请稍后刷新"), 13, Tone::Muted).into())
        }
    };
    panel(i18n.__("员工在忙什么"), Some(Icon::Person), None, trailing, content)
}

fn employee(i18n: desktop_i18n::I18n, person: &Employee) -> Item<'_> {
    let manager = person.agent_kind == "manager";
    let avatar = portrait_frame(portraits::avatar(&person.name, manager), 36.0, Tone::Accent);
    let who = row![
        avatar,
        column![
            strong(person.name.as_str(), 14, Tone::Ink),
            label(if manager { i18n.__("任务主管") } else { i18n.__("执行员工") }, 12, Tone::Muted),
        ]
        .spacing(3),
    ]
    .align_y(Alignment::Center)
    .spacing(8);
    let status: Item<'_> =
        if matches!(person.runtime.status.as_str(), "enabling" | "disabling" | "none") {
            label(person.runtime.label.as_str(), 12, Tone::Muted).into()
        } else if person.state == "abnormal" {
            label(
                format!(
                    "{} · {}",
                    person.runtime.cause.as_deref().unwrap_or(i18n.__("运行异常")),
                    person.runtime.next_action.as_deref().unwrap_or(i18n.__("去查看详情"))
                ),
                12,
                Tone::Red,
            )
            .into()
        } else if let Some(task) =
            person.current_work.as_ref().filter(|_| person.state == "working")
        {
            column![
                link(task.task_name.as_str(), web("/tasks", Some(("task", &task.task_id)))),
                label(format!("{}% · {}", task.progress_pct, task.current_step), 12, Tone::Muted),
            ]
            .into()
        } else {
            let status = if manager {
                person.availability.as_deref().unwrap_or(i18n.__("随时可接单"))
            } else {
                i18n.__("等主管安排")
            };
            let mut idle =
                row![label(status, 12, Tone::Muted).width(Length::Fill)].align_y(Alignment::Center);
            if manager && person.state == "available" && person.can_dispatch {
                idle = idle.push(action(
                    i18n.__("派活"),
                    None,
                    Some(web("/tasks", Some(("manager", &person.employee_id)))),
                    false,
                ));
            }
            idle.into()
        };
    container(column![who, status].spacing(7)).padding([9, 0]).width(Length::Fill).into()
}

fn trends(i18n: desktop_i18n::I18n, trend: Option<&Trend>, values: [bool; 2]) -> Item<'_> {
    let content = if let Some(trend) = trend.filter(|trend| !trend.days.is_empty()) {
        column![
            series(i18n, trend, Metric::Tasks, values[0]),
            series(i18n, trend, Metric::SuccessRate, values[1]),
        ]
        .spacing(14)
        .into()
    } else {
        label(i18n.__("趋势数据暂不可用"), 13, Tone::Muted).into()
    };
    panel(i18n.__("近 14 天"), None, None, Space::new().into(), content)
}

fn series(i18n: desktop_i18n::I18n, trend: &Trend, metric: Metric, values: bool) -> Item<'_> {
    let header = row![
        strong(metric.title(i18n), 13, Tone::Ink).width(Length::Fill),
        action(
            if values { i18n.__("看图表") } else { i18n.__("看数值") },
            None,
            Some(event(Event::ToggleValues(metric))),
            false
        ),
    ]
    .align_y(Alignment::Center);
    let detail: Item<'_> = if values {
        separated(trend.days.iter().enumerate().map(|(index, day)| {
            container(row![
                label(day.as_str(), 12, Tone::Muted).width(Length::Fill),
                label(metric.format(metric.value(trend, index), i18n), 12, Tone::Ink),
            ])
            .width(Length::Fill)
            .padding([5, 10])
            .into()
        }))
        .into()
    } else {
        canvas(Chart { trend, metric, i18n }).width(Length::Fill).height(192).into()
    };
    column![header, detail].spacing(4).into()
}

fn activity(i18n: desktop_i18n::I18n, summary: &Summary, wide: bool) -> Item<'_> {
    let mut content = Column::new().spacing(10);
    if summary.recent_activity.is_empty() {
        content = content.push(label(
            if summary.partial { i18n.__("任务动态暂不可用") } else { i18n.__("还没有任务动态") },
            13,
            Tone::Muted,
        ));
    } else {
        let header = activity_cells(
            label(i18n.__("任务"), 12, Tone::Muted).into(),
            label(i18n.__("当前步骤"), 12, Tone::Muted).into(),
            label(i18n.__("状态"), 12, Tone::Muted).into(),
            label(i18n.__("更新"), 12, Tone::Muted).into(),
            wide,
        );
        let header: Item<'_> = container(header).padding([12, 9]).width(Length::Fill).into();
        content =
            content
                .push(separated(std::iter::once(header).chain(
                    summary.recent_activity.iter().take(8).map(|r| activity_item(i18n, r, wide)),
                )));
    }
    if summary
        .scope
        .as_ref()
        .and_then(|scope| scope.role_hint.as_deref())
        .is_some_and(|role| matches!(role, "tenant_admin" | "dept_manager"))
    {
        content = content.push(
            row![
                label(i18n.__("模型费用以模型服务用量记录为准。"), 12, Tone::Muted),
                link(i18n.__("查看套餐与用量 →"), web("/usage", None)),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .wrap(),
        );
    }
    panel(
        i18n.__("最近动态"),
        Some(Icon::BarChartFill),
        None,
        link(i18n.__("任务中心 →"), web("/tasks", None)),
        content.into(),
    )
}

fn activity_item(i18n: desktop_i18n::I18n, item: &Activity, wide: bool) -> Item<'_> {
    let title = column![
        label(item.summary.as_deref().unwrap_or("—"), 13, Tone::Ink),
        label(task_ref(i18n, &item.id), 11, Tone::Muted),
    ]
    .spacing(3);
    let (status, tone) = match item.kind.as_deref().unwrap_or_default() {
        "SUCCEEDED" => (i18n.__("已成功"), Tone::Green),
        "FAILED" => (i18n.__("已失败"), Tone::Red),
        "RUNNING" => (i18n.__("执行中"), Tone::Blue),
        "QUEUED" => (i18n.__("排队中"), Tone::Muted),
        "SCHEDULED" => (i18n.__("已计划"), Tone::Muted),
        "WAITING_APPROVAL" => (i18n.__("待审批"), Tone::Warning),
        "WAITING_INPUT" => (i18n.__("待补材料"), Tone::Warning),
        "HUMAN_TAKEOVER" => (i18n.__("人工接管"), Tone::Warning),
        "CANCEL_REQUESTED" => (i18n.__("取消中"), Tone::Muted),
        "CANCELLED" => (i18n.__("已取消"), Tone::Muted),
        "REJECTED" => (i18n.__("已拒绝"), Tone::Red),
        _ => ("—", Tone::Muted),
    };
    row_button(
        activity_cells(
            title.into(),
            label(item.current_step.as_deref().unwrap_or("—"), 12, Tone::Muted).into(),
            status_label(status, tone),
            label(format_time(item.at.as_deref()), 12, Tone::Muted).into(),
            wide,
        ),
        web("/tasks", Some(("task", &item.id))),
    )
}

fn activity_cells<'a>(
    title: Item<'a>,
    step: Item<'a>,
    status: Item<'a>,
    time: Item<'a>,
    wide: bool,
) -> Item<'a> {
    if wide {
        return row![
            container(title).width(Length::FillPortion(7)),
            container(step).width(Length::FillPortion(4)),
            container(status).width(Length::FillPortion(3)),
            container(time).width(Length::FillPortion(6)),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into();
    }
    column![
        row![container(title).width(Length::Fill), status].spacing(7).align_y(Alignment::Center),
        Row::new().push(step).push(time).spacing(7).wrap(),
    ]
    .spacing(4)
    .into()
}

fn event(event: Event) -> Message {
    Message::DigitalEmployees(Box::new(event))
}

pub(super) fn web(route: &str, query: Option<(&str, &str)>) -> Message {
    if route.split('?').next() == Some("/tasks") {
        if let Some(("manager", employee)) = query {
            return event(Event::NewTask(employee.to_owned()));
        }
        let url = reqwest::Url::parse(&api::console_url(route, query)).expect("fixed console URL");
        let mut phase = super::tasks::Phase::All;
        let mut id = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "task" if !value.is_empty() => id = Some(value.into_owned()),
                "phase" => {
                    phase = match value.as_ref() {
                        "queued" => super::tasks::Phase::Queued,
                        "running" | "executing" => super::tasks::Phase::Running,
                        "waiting" | "waiting_human" => super::tasks::Phase::Waiting,
                        "done" | "ended" => super::tasks::Phase::Ended,
                        _ => super::tasks::Phase::All,
                    }
                }
                _ => {}
            }
        }
        return event(Event::TaskRoute(phase, id));
    }
    Message::View(Box::new(ViewMessage::OpenUrlExternal(api::console_url(route, query))))
}

fn count(value: Option<u64>) -> String {
    value.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

pub(super) fn task_ref(i18n: desktop_i18n::I18n, id: &str) -> String {
    let short = match (id.get(..8), id.get(id.len().saturating_sub(4)..)) {
        (Some(first), Some(last)) if id.len() > 14 => format!("{first}…{last}"),
        _ => id.to_owned(),
    };
    i18n.format("编号 %s", &[format!("{}", short).into()]).expect("valid workbench template")
}

pub(super) fn format_time(value: Option<&str>) -> String {
    value
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|date| date.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "—".into())
}

pub(super) fn chat_action(i18n: desktop_i18n::I18n, message: Option<Message>) -> Item<'static> {
    action(i18n.__("聊天"), Some(Icon::ChatTextFill), message, false)
}

pub(super) fn action<'a>(
    title: &'static str,
    glyph: Option<Icon>,
    message: Option<Message>,
    primary: bool,
) -> Item<'a> {
    let mut body = Row::new().spacing(6).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        let color = match (message.is_some(), primary) {
            (false, _) => Tone::Muted,
            (true, true) => Tone::White,
            (true, false) => Tone::Ink,
        };
        body = body.push(icon(glyph, 14, color));
    }
    button(body.push(text(title).size(14)))
        .padding([8, 12])
        .on_press_maybe(message)
        .style(move |theme, status| {
            if primary {
                let mut style = primary_action_btn_style(theme, status);
                if status != button::Status::Disabled {
                    let base = white_label_button_background(Palette::new(theme).accent);
                    let shade = match status {
                        button::Status::Pressed => 0.25,
                        button::Status::Hovered => 0.12,
                        _ => 0.0,
                    };
                    style.background = Some(mix(base, Color::BLACK, shade).into());
                    style.text_color = Color::WHITE;
                }
                style.border.radius = 9.0.into();
                style
            } else {
                selection_style(theme, status, Tone::Accent, false)
            }
        })
        .into()
}

fn row_button<'a>(body: impl Into<Item<'a>>, message: Message) -> Item<'a> {
    button(body)
        .on_press(message)
        .width(Length::Fill)
        .padding([11, 9])
        .style(|theme, status| {
            let colors = Palette::new(theme);
            button::Style {
                text_color: colors.ink,
                background: (status != button::Status::Active)
                    .then(|| colors.border.scale_alpha(0.32).into()),
                ..Default::default()
            }
        })
        .into()
}

pub(super) fn link<'a>(
    title: impl iced::widget::text::IntoFragment<'a>,
    message: Message,
) -> Item<'a> {
    button(strong(title, 12, Tone::Accent))
        .on_press(message)
        .padding([5, 3])
        .style(|theme, status| {
            let colors = Palette::new(theme);
            button::Style {
                text_color: colors.ink,
                background: (status != button::Status::Active)
                    .then(|| colors.accent.scale_alpha(0.10).into()),
                border: border::rounded(4),
                ..Default::default()
            }
        })
        .into()
}

pub(super) fn page_notice<'a>(content: impl Into<Item<'a>>) -> Item<'a> {
    container(content).center_x(Length::Fill).padding([36, 16]).style(panel_style).into()
}

pub(super) fn page_header<'a>(content: impl Into<Item<'a>>, tone: Tone) -> Item<'a> {
    container(content)
        .padding(18)
        .width(Length::Fill)
        .style(move |theme| feature_style(theme, tone))
        .into()
}

pub(super) fn status_label<'a>(title: &'a str, tone: Tone) -> Item<'a> {
    let dot = container(Space::new()).width(6).height(6).style(move |theme| {
        container::Style::default().background(tone.color(theme)).border(border::rounded(3))
    });
    row![dot, label(title, 12, tone)].spacing(6).align_y(Alignment::Center).into()
}

pub(super) fn count_badge(
    title: &'static str,
    value: Option<u64>,
    glyph: Icon,
    tone: Tone,
) -> Item<'static> {
    let tone = if value.unwrap_or_default() == 0 { Tone::Muted } else { tone };
    container(
        row![icon(glyph, 14, tone), label(title, 12, Tone::Muted), strong(count(value), 16, tone)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([5, 9])
    .style(move |theme| tint_style(theme, tone, 8.0))
    .into()
}

pub(super) fn segment<'a>(
    title: impl iced::widget::text::IntoFragment<'a>,
    selected: bool,
    message: Message,
) -> Item<'a> {
    button(text(title).size(13))
        .padding([7, 10])
        .on_press(message)
        .style(move |theme, status| segment_style(theme, status, selected))
        .into()
}

fn segment_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let colors = Palette::new(theme);
    let mut style = selection_style(theme, status, Tone::Accent, selected);
    if status == button::Status::Active && !selected {
        style.background = None;
        style.border.color = Color::TRANSPARENT;
    }
    style.text_color = if selected { colors.accent } else { colors.muted };
    style
}

pub(super) fn segmented(content: Item<'_>) -> Item<'_> {
    container(content)
        .padding(3)
        .style(|theme| {
            panel_style(theme).background(Palette::new(theme).header)
        })
        .into()
}

pub(super) fn card<'a>(content: impl Into<Item<'a>>) -> Item<'a> {
    container(content).width(Length::Fill).style(|theme| panel_style(theme)).into()
}

pub(super) fn panel_style(theme: &Theme) -> container::Style {
    let colors = Palette::new(theme);
    container::Style::default().background(colors.surface).border(Border {
        color: colors.border,
        width: 1.0,
        radius: 14.0.into(),
    })
}

pub(super) fn feature_style(theme: &Theme, tone: Tone) -> container::Style {
    let colors = Palette::new(theme);
    let accent = tone.color(theme);
    let fill = gradient::Linear::new(Radians(0.95))
        .add_stop(0.0, mix(colors.surface, accent, 0.06))
        .add_stop(0.62, colors.surface)
        .add_stop(1.0, mix(colors.header, colors.blue, 0.045));
    let mut style = panel_style(theme).background(fill);
    style.border.color = mix(colors.border, accent, 0.2);
    style
}

pub(super) fn selection_style(
    theme: &Theme,
    status: button::Status,
    tone: Tone,
    selected: bool,
) -> button::Style {
    let colors = Palette::new(theme);
    let accent = tone.color(theme);
    let mut style = rounded_action_btn_style(theme, status);
    let tint_strength: f32 = if theme.extended_palette().is_dark { 0.24 } else { 1.0 };
    let tint = |amount: f32| mix(colors.surface, accent, amount * tint_strength);
    let fill = match status {
        button::Status::Active if selected => tint(0.13),
        button::Status::Active => colors.surface,
        button::Status::Hovered => tint(if selected { 0.21 } else { 0.12 }),
        button::Status::Pressed => tint(0.24),
        button::Status::Disabled => colors.header,
    };
    style.background = Some(fill.into());
    style.text_color = if status == button::Status::Disabled { colors.muted } else { colors.ink };
    style.border = Border {
        radius: 9.0.into(),
        width: 1.0,
        color: if selected || matches!(status, button::Status::Hovered | button::Status::Pressed) {
            accent
        } else {
            colors.border
        },
    };
    style
}

pub(super) fn portrait_frame(handle: Option<image::Handle>, size: f32, tone: Tone) -> Item<'static> {
    let portrait: Item<'_> = match handle {
        Some(handle) => image(handle).width(size).height(size).into(),
        None => icon(Icon::Person, (size / 2.0) as u16, tone).into(),
    };
    let diameter = size + 8.0;
    container(portrait)
        .center(diameter)
        .style(move |theme| {
            let accent = tone.color(theme);
            tint_style(theme, tone, diameter / 2.0).border(Border {
                radius: (diameter / 2.0).into(),
                width: 1.0,
                color: accent.scale_alpha(0.5),
            })
        })
        .into()
}

pub(super) fn table_header_style(theme: &Theme) -> container::Style {
    container::Style::default()
        .background(Palette::new(theme).header)
        .border(border::rounded(border::top(14)))
}

pub(super) fn divider<'a>() -> Item<'a> {
    rule::horizontal(1)
        .style(|theme| rule::Style {
            color: Palette::new(theme).border.scale_alpha(0.62),
            radius: 0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        })
        .into()
}

fn separated<'a>(items: impl IntoIterator<Item = Item<'a>>) -> Column<'a, Message> {
    let mut column = Column::new().width(Length::Fill);
    for (index, item) in items.into_iter().enumerate() {
        if index != 0 {
            column = column.push(divider());
        }
        column = column.push(item);
    }
    column
}

pub(super) fn tint_style(theme: &Theme, tone: Tone, radius: f32) -> container::Style {
    container::Style::default()
        .background(tone.color(theme).scale_alpha(0.12))
        .border(border::rounded(radius))
}

pub(super) fn icon(glyph: Icon, size: u16, tone: Tone) -> svg::Svg<'static> {
    let size = f32::from(size);
    svg(get_icon(glyph))
        .width(size)
        .height(size)
        .style(move |theme, _| svg::Style { color: Some(tone.color(theme)) })
}

pub(super) fn label<'a>(
    value: impl iced::widget::text::IntoFragment<'a>,
    size: u16,
    tone: Tone,
) -> iced::widget::Text<'a> {
    text(value)
        .size(f32::from(size))
        .style(move |theme| iced::widget::text::Style { color: Some(tone.color(theme)) })
}

pub(super) fn strong<'a>(
    value: impl iced::widget::text::IntoFragment<'a>,
    size: u16,
    tone: Tone,
) -> iced::widget::Text<'a> {
    label(value, size, tone)
        .font(Font { weight: iced::font::Weight::Bold, ..Font::with_name(crate::fonts::ui_font_name()) })
}

#[derive(Clone, Copy)]
pub(super) enum Tone {
    Ink,
    Muted,
    Accent,
    Green,
    Red,
    Blue,
    Warning,
    White,
}

impl Tone {
    pub(super) fn color(self, theme: &Theme) -> Color {
        let p = Palette::new(theme);
        match self {
            Self::Ink => p.ink,
            Self::Muted => p.muted,
            Self::Accent => p.accent,
            Self::Green => p.green,
            Self::Red => p.red,
            Self::Blue => p.blue,
            Self::Warning => {
                if theme.extended_palette().is_dark {
                    Color::from_rgb8(252, 199, 110)
                } else {
                    Color::from_rgb8(135, 78, 12)
                }
            }
            Self::White => Color::WHITE,
        }
    }
}
