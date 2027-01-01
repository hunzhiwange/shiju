use super::*;
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, danger_action_btn_style, primary_action_btn_style,
    rounded_action_btn_style, settings_muted_text_style, settings_text_editor_style,
    settings_text_input, settings_text_input_style,
};
use chrono::{DateTime, Local};
use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use desktop_workspace::views::project::layout::work_resources::resource_tooltip;
use iced::widget::{
    Space, button, canvas, column, container, grid, responsive, row, rule, stack, svg, text,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Theme, Vector, font, gradient, mouse,
};

use super::super::ui::quiet_button_style;
mod board_layout;
mod content;
mod inspector;
mod paper;
pub(super) use inspector::floating;

type View<'a> = Element<'a, Message>;

const INK: Color = Color::from_rgb8(40, 40, 38);
const FOLDERS: [Folder; 3] = [Folder::Board, Folder::Archive, Folder::Trash];

fn bold() -> Font {
    Font { weight: font::Weight::Semibold, ..Font::DEFAULT }
}

fn icon(kind: Icon) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(kind))
        .width(15)
        .height(15)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

fn paper_color(paper: Paper) -> Color {
    match paper {
        Paper::Lemon => Color::from_rgb8(251, 237, 129),
        Paper::Rose => Color::from_rgb8(246, 174, 195),
        Paper::Sky => Color::from_rgb8(159, 216, 237),
        Paper::Peach => Color::from_rgb8(250, 175, 116),
        Paper::Mint => Color::from_rgb8(179, 226, 165),
        Paper::Ivory => Color::from_rgb8(248, 247, 241),
        Paper::Butter => Color::from_rgb8(253, 244, 191),
        Paper::Coral => Color::from_rgb8(244, 139, 158),
        Paper::Blue => Color::from_rgb8(163, 194, 246),
        Paper::Lime => Color::from_rgb8(207, 231, 133),
        Paper::Lilac => Color::from_rgb8(202, 184, 239),
        Paper::Gray => Color::from_rgb8(219, 221, 222),
    }
}

fn paper_style(
    theme: &Theme,
    paper: Paper,
    selected: bool,
    status: button::Status,
) -> button::Style {
    let base = paper_color(paper);
    let tone = |amount: f32| {
        Color::from_rgb(
            base.r + (1.0 - base.r) * amount,
            base.g + (1.0 - base.g) * amount,
            base.b + (1.0 - base.b) * amount,
        )
    };
    let lift = match status {
        button::Status::Hovered => 6.0,
        button::Status::Pressed => 1.0,
        _ if selected => 4.0,
        _ => 3.0,
    };
    let mut style = rounded_action_btn_style(theme, status);
    style.background =
        Some(gradient::Linear::new(2.25).add_stop(0.0, tone(0.27)).add_stop(1.0, base).into());
    style.text_color = INK;
    style.border = Border {
        color: if selected {
            Color::from_rgb8(13, 121, 243)
        } else {
            Color::BLACK.scale_alpha(0.06)
        },
        width: if selected { 2.0 } else { 1.0 },
        radius: 5.0.into(),
    };
    style.shadow = Shadow {
        color: Color::BLACK.scale_alpha(if theme.extended_palette().is_dark { 0.34 } else { 0.16 }),
        offset: Vector::new(0.0, lift),
        blur_radius: lift * 2.2,
    };
    style
}

struct Dots(Vector);

impl canvas::Program<Message> for Dots {
    type State = (canvas::Cache, std::cell::Cell<Vector>);

    fn draw(
        &self,
        (cache, phase): &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if phase.replace(self.0) != self.0 {
            cache.clear();
        }
        vec![cache.draw(renderer, bounds.size(), |frame| {
            let dots = canvas::Path::new(|path| {
                for y in (0..bounds.height.ceil() as usize).step_by(18) {
                    for x in (0..bounds.width.ceil() as usize).step_by(18) {
                        path.circle(Point::new(x as f32 + self.0.x, y as f32 + self.0.y), 0.9);
                    }
                }
            });
            frame.fill(&dots, Color::from_rgba8(125, 125, 125, 0.27));
        })]
    }
}

fn timestamp(note: &Note, compact: bool) -> String {
    let Some(date) = DateTime::from_timestamp_millis(note.modified) else { return String::new() };
    let local = date.with_timezone(&Local);
    let format = if !compact {
        "%Y-%m-%d  %H:%M"
    } else if local.date_naive() == Local::now().date_naive() {
        "%H:%M"
    } else {
        "%m-%d"
    };
    local.format(format).to_string()
}

fn scroll(content: View<'_>) -> View<'_> {
    scrollable(container(content).padding([0, 7]))
        .height(Length::Fill)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .into()
}

fn tool(kind: Icon, label: &'static str, event: Action, selected: bool) -> View<'static> {
    let control = button(container(icon(kind)).center(Length::Fill))
        .width(28)
        .height(28)
        .on_press(send(event))
        .padding(0)
        .style(move |theme, status| {
            let mut style = quiet_button_style(theme, status);
            if selected {
                style.background = Some(theme.palette().primary.scale_alpha(0.22).into());
            }
            style
        });
    resource_tooltip(control, label, None)
}

fn action(label: &'static str, event: Action) -> View<'static> {
    let danger = matches!(event, Action::Delete(true) | Action::Reload(true));
    button(container(text(label).size(13)).center_x(Length::Fill))
        .padding([8, 6])
        .width(Length::Fill)
        .style(move |theme, status| {
            let mut style = if danger {
                danger_action_btn_style(theme, status)
            } else {
                rounded_action_btn_style(theme, status)
            };
            style.border.radius = 7.0.into();
            style
        })
        .on_press(send(event))
        .into()
}

fn create(i18n: I18n, compact: bool) -> View<'static> {
    let plus = icon(Icon::Plus).style(|_, _| svg::Style { color: Some(Color::WHITE) });
    let label = i18n.__("新建便签");
    let content =
        row![plus, (!compact).then(|| text(label).size(13))].spacing(6).align_y(Alignment::Center);
    let control = button(container(content).center(Length::Fill))
        .padding(0)
        .height(34)
        .width(if compact { Length::Fixed(34.0) } else { Length::Fill })
        .style(primary_action_btn_style)
        .on_press(send(Action::Create));
    if compact { resource_tooltip(control, label, None) } else { control.into() }
}

fn folder_name(folder: Folder) -> &'static str {
    match folder {
        Folder::Board => "便签板",
        Folder::Archive => "已归档",
        Folder::Trash => "回收站",
    }
}

fn folder_button(
    state: &State,
    pane: &Pane,
    folder: Option<Folder>,
    compact: bool,
    i18n: I18n,
) -> View<'static> {
    let kind = match folder {
        Some(Folder::Board) => Icon::Journals,
        Some(Folder::Archive) => Icon::Archive,
        Some(Folder::Trash) => Icon::Trash,
        None => Icon::Grid1x2,
    };
    let count = state
        .board
        .notes
        .iter()
        .filter(|n| folder.map_or(n.folder != Folder::Trash, |f| n.folder == f))
        .count();
    let label = i18n.__(folder.map_or("全部便签", folder_name));
    let selected = if pane.all { folder.is_none() } else { folder == Some(pane.folder) };
    let label_size = 13;
    let icon_size = if compact { 15 } else { label_size };
    let content = row![
        icon(kind).width(icon_size).height(icon_size),
        (!compact).then(|| text(label).size(label_size).width(Length::Fill)),
        (!compact).then(|| text(count.to_string()).size(12).style(settings_muted_text_style)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let control = button(content)
        .padding(if compact { [7, 6] } else { [8, 10] })
        .width(if compact { Length::Shrink } else { Length::Fill })
        .on_press(send(folder.map_or(Action::ShowAll, Action::Browse)))
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border = Border { radius: 7.0.into(), ..Default::default() };
            if selected {
                style.background = Some(
                    Color::from_rgba8(
                        40,
                        133,
                        248,
                        if status == button::Status::Hovered { 0.24 } else { 0.16 },
                    )
                    .into(),
                );
            } else if status == button::Status::Active {
                style.background = None;
            }
            style
        });
    if compact { resource_tooltip(control, label, None) } else { control.into() }
}

fn sidebar(state: &State, pane: &Pane, i18n: I18n) -> View<'static> {
    let folders = column(
        FOLDERS.into_iter().map(|folder| folder_button(state, pane, Some(folder), false, i18n)),
    )
    .push(folder_button(state, pane, None, false, i18n))
    .spacing(4);
    let title =
        row![icon(Icon::Sticky).width(20).height(20), text(i18n.__("便签")).font(bold()).size(18)]
            .spacing(9)
            .align_y(Alignment::Center);
    let side = column![
        container(title).padding([4, 8]),
        create(i18n, false),
        action(i18n.__("新建清单"), Action::Checklist),
        folders,
        Space::new().height(Length::Fill)
    ]
    .padding([16, 12])
    .spacing(10)
    .width(174)
    .height(Length::Fill);
    #[cfg(not(target_arch = "wasm32"))]
    let side = side.push(action(i18n.__("导入 Markdown"), Action::Import));
    side.into()
}

fn batch(command: BatchCommand) -> Message {
    send(Action::Batch(command))
}

fn actions(state: &State, pane: &Pane, single: Option<usize>) -> Vec<note_batch::Item> {
    let contains = |folder| {
        single.map_or_else(
            || pane.batch.selected.iter().any(|&i| state.board.notes[i].folder == folder),
            |i| state.board.notes[i].folder == folder,
        )
    };
    let transfer = |folder| {
        send(single.map_or(Action::BatchMove(folder), |i| Action::MoveFromCard(i, folder)))
    };
    let mut items = Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(index) = single.filter(|&i| state.board.notes[i].folder == Folder::Board) {
        let (label, event) = if state.window_id(index).is_some() {
            ("从桌面隐藏", Action::Hide(index))
        } else {
            ("显示在桌面", Action::Float(index))
        };
        items.push((Icon::Monitor, label, send(event)));
    }
    if contains(Folder::Board) {
        items.push((Icon::Archive, "归档", transfer(Folder::Archive)));
    }
    if contains(Folder::Archive) {
        items.push((Icon::ArrowCounterClockwise, "取消归档", transfer(Folder::Board)));
    }
    if contains(Folder::Trash) {
        items.push((Icon::ArrowCounterClockwise, "恢复", transfer(Folder::Board)));
        if single.is_none() {
            items.push((Icon::Trash, "永久删除", batch(BatchCommand::Delete)));
        }
    } else {
        items.push((Icon::Trash, "移到回收站", transfer(Folder::Trash)));
    }
    if let Some(index) = single {
        items.push((Icon::ListTask, "多选", batch(BatchCommand::Toggle(index))));
    }
    items
}

fn header(state: &State, pane: &Pane, i18n: I18n, wide: bool, total: usize) -> View<'static> {
    let mut header = column![].spacing(10);
    if !wide {
        let folders = row(FOLDERS
            .into_iter()
            .map(|folder| folder_button(state, pane, Some(folder), true, i18n)))
        .push(folder_button(state, pane, None, true, i18n))
        .spacing(1);
        let bar =
            row![folders, Space::new().width(Length::Fill)].align_y(Alignment::Center).spacing(2);
        #[cfg(not(target_arch = "wasm32"))]
        let bar =
            bar.push(tool(Icon::CloudUpload, i18n.__("导入 Markdown"), Action::Import, false));
        header = header.push(
            bar.push(tool(Icon::ListTask, i18n.__("新建清单"), Action::Checklist, false))
                .push(create(i18n, true)),
        );
    }
    let search = settings_text_input(i18n.__("搜索便签"), &pane.query)
        .padding(Padding::from(SETTINGS_CONTROL_PADDING).left(31).right(30))
        .on_input(|value| send(Action::Search(value)))
        .style(|theme, status| {
            let mut style = settings_text_input_style(theme, status);
            style.border.radius = 16.0.into();
            style
        });
    let mut search =
        stack![search, container(icon(Icon::Search)).padding([0, 10]).center_y(Length::Fill)];
    if !pane.query.is_empty() {
        let clear = button(icon(Icon::X))
            .padding(5)
            .style(super::super::ui::quiet_button_style)
            .on_press(send(Action::Search(String::new())));
        search = search.push(
            container(clear).padding([0, 4]).align_right(Length::Fill).center_y(Length::Fill),
        );
    }
    let title = text(i18n.__(if pane.all { "全部便签" } else { folder_name(pane.folder) }))
        .font(bold())
        .size(16);
    let title: View<'static> = if pane.free_layout() {
        let pan = i18n.__("拖动空白处平移画布");
        let hint = if wide && cfg!(not(target_arch = "wasm32")) {
            format!("{pan} · {}", i18n.__("双击在桌面打开"))
        } else {
            pan.to_owned()
        };
        column![title, text(hint).size(11).style(settings_muted_text_style)].spacing(2).into()
    } else {
        title.into()
    };
    let list = tool(
        if pane.list { Icon::Grid1x2 } else { Icon::ListUl },
        i18n.__(if pane.list { "便签板" } else { "列表视图" }),
        Action::ToggleList,
        false,
    );
    let (sort_icon, sort_label) = match pane.sort {
        Sort::Newest => (Icon::Calendar, "按创建时间排序"),
        Sort::Modified => (Icon::Clock, "按修改时间排序"),
        Sort::Title => (Icon::SortAlphaDown, "按标题排序"),
    };
    let controls = row![
        title,
        container(container(search).width(Length::Fill).max_width(222)).align_right(Length::Fill),
        list,
        tool(sort_icon, i18n.__(sort_label), Action::Sort, false)
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let controls = if pane.free_layout() {
        controls.push(tool(
            Icon::ArrowsMove,
            i18n.__("回到画布原点"),
            Action::ResetBoardView,
            false,
        ))
    } else {
        controls
    };
    let selection = pane.batch.toolbar(
        i18n,
        batch,
        actions(state, pane, None),
        pane.folder == Folder::Trash,
        total,
    );
    let header = if wide {
        header.push(controls.push(selection))
    } else {
        header.push(controls).push(container(selection).align_right(Length::Fill))
    };
    header.padding([13, 16]).into()
}

fn empty(pane: &Pane, i18n: I18n) -> View<'static> {
    let label = if !pane.query.trim().is_empty() {
        "没有匹配的便签"
    } else if pane.folder == Folder::Trash {
        "回收站是空的"
    } else if pane.folder == Folder::Archive {
        "暂无归档便签"
    } else {
        let plus =
            icon(Icon::Plus).width(22).height(22).style(|_, _| svg::Style { color: Some(INK) });
        let prompt = column![plus, text(i18n.__("新建便签")).font(bold()).size(15).color(INK)]
            .align_x(Alignment::Center)
            .spacing(9);
        let note = button(container(prompt).center(Length::Fill))
            .width(188)
            .height(134)
            .padding(0)
            .style(|theme, status| paper_style(theme, Paper::Lemon, false, status))
            .on_press(send(Action::Create));
        return container(note).center(Length::Fill).into();
    };
    container(text(i18n.__(label)).size(14).style(settings_muted_text_style))
        .center(Length::Fill)
        .into()
}

fn board<'a>(state: &'a State, pane: &'a Pane, i18n: I18n, wide: bool, split: bool) -> View<'a> {
    let indices = pane.visible(&state.board);
    let total = indices.len();
    let free_layout = pane.free_layout();
    let content: View<'_> = if free_layout {
        responsive(move |size| {
            let cards = board_layout::cards(state, pane, &indices, split, i18n, size);
            if indices.is_empty() { stack![cards, empty(pane, i18n)].into() } else { cards }
        })
        .into()
    } else if indices.is_empty() {
        empty(pane, i18n)
    } else {
        responsive(move |size| {
            let cards = indices.iter().map(|&index| {
                content::card(
                    state,
                    pane,
                    index,
                    split && pane.selected == Some(index),
                    pane.list,
                    i18n,
                )
            });
            let columns = if pane.list { 1 } else { board_layout::columns(size.width) };
            let spacing = if pane.list { 7 } else { 12 };
            let sheets = grid(cards).columns(columns).height(Length::Shrink).spacing(spacing);
            scrollable(container(sheets).padding(20))
                .id(GRID)
                .height(Length::Fill)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .into()
        })
        .into()
    };
    let (x, y) = if free_layout { pane.board_offset } else { (0.0, 0.0) };
    let phase = Vector::new((x + 9.0).rem_euclid(18.0) as f32, (y + 9.0).rem_euclid(18.0) as f32);
    let dots = canvas(Dots(phase)).width(Length::Fill).height(Length::Fill);
    let surface =
        container(stack![dots, content].clip(true)).style(|theme: &Theme| container::Style {
            background: Some(
                if theme.extended_palette().is_dark {
                    Color::from_rgb8(35, 36, 39)
                } else {
                    Color::from_rgb8(228, 229, 231)
                }
                .into(),
            ),
            ..Default::default()
        });
    column![header(state, pane, i18n, wide, total), rule::horizontal(1), surface]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn notice(state: &State, i18n: I18n) -> Option<View<'static>> {
    let (label, control) = match state.sync {
        Sync::SaveFailed => ("便签保存失败", action(i18n.__("重试"), Action::Retry)),
        Sync::Conflict if state.confirm_reload => (
            "放弃未保存的修改？",
            row![
                action(i18n.__("取消"), Action::Reload(false)),
                action(i18n.__("重新加载"), Action::Reload(true)),
            ]
            .spacing(6)
            .into(),
        ),
        Sync::Conflict => (
            "其他设备已更新便签，本次修改尚未保存",
            action(i18n.__("重新加载"), Action::Reload(true)),
        ),
        _ => return None,
    };
    Some(
        row![
            text(i18n.__(label)).size(13).width(Length::Fill),
            container(control).width(if state.confirm_reload { 158 } else { 88 }),
        ]
        .align_y(Alignment::Center)
        .padding([6, 12])
        .spacing(8)
        .into(),
    )
}

pub(in crate::app::resource_tabs) fn view(app: &App, id: u64) -> View<'_> {
    let state = &app.resource_tabs.stickies;
    let pane = state.tabs.get(&state.main, id);
    let i18n = I18n::new(app.general_settings.desktop_locale);
    match state.sync {
        Sync::Idle | Sync::Loading => {
            return container(text(i18n.__("加载中…")).size(14)).center(Length::Fill).into();
        }
        Sync::LoadFailed => {
            let retry = column![
                text(i18n.__("便签加载失败")).size(14),
                action(i18n.__("重试"), Action::Retry),
            ]
            .spacing(12)
            .width(164)
            .align_x(Alignment::Center);
            return container(retry).center(Length::Fill).into();
        }
        _ => {}
    }
    let body = responsive(move |size| {
        let wide = size.width >= 890.0;
        let split = size.width >= 610.0;
        let selected = pane.selected.filter(|_| !pane.batch.active);
        if !split
            && pane.detail
            && let Some(note) = selected
        {
            return inspector::inspector(state, pane, note, i18n, true);
        }
        let mut layout = row![].height(Length::Fill);
        if wide {
            layout = layout.push(sidebar(state, pane, i18n)).push(rule::vertical(1));
        }
        layout = layout.push(board(state, pane, i18n, wide, split));
        if split && let Some(note) = selected {
            layout = layout.push(rule::vertical(1)).push(
                container(inspector::inspector(state, pane, note, i18n, false))
                    .width((size.width * 0.30).clamp(278.0, 380.0)),
            );
        }
        layout.into()
    });
    column![notice(state, i18n), body].into()
}
