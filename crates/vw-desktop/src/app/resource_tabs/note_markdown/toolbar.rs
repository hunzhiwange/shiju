use super::super::{
    Message,
    ui::{icon, quiet_button_style},
};
use super::{Command, Format, Menu, TabEvent, Target, Toolbar, View, message as send};
use crate::app::components::system_settings::task_settings::catalog::{
    DEFAULT_COLOR, color_picker_panel_on_select, palette_color,
};
use crate::app::components::system_settings_common::{
    primary_action_btn_style, settings_modal_card_style, settings_muted_text_style,
    settings_segment_button_style,
};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_workspace::views::project::layout::work_resources::resource_tooltip;
use iced::keyboard::{Key, key::Named};
use iced::widget::markdown::HeadingLevel;
use iced::widget::{Space, button, container, row, scrollable, text};
use iced::widget::{column, mouse_area};
use iced::{Alignment, Border, Color, Font, Length, Point, Theme, font};

fn bold() -> Font {
    Font { weight: font::Weight::Semibold, ..Font::DEFAULT }
}

fn tool(kind: Icon, label: &'static str, event: TabEvent) -> View<'static> {
    let control = button(container(icon(kind, 15.0)).center(Length::Fill))
        .width(28)
        .height(28)
        .padding(0)
        .on_press(send(event))
        .style(quiet_button_style);
    resource_tooltip(control, label, None)
}

fn apply(target: Target, format: Format) -> TabEvent {
    target.format(Command::Apply(format))
}

fn menu(target: Target, menu: Menu) -> TabEvent {
    target.format(Command::Menu(menu))
}

fn color_action(target: Target, color: Color) -> Message {
    let [r, g, b, _] = color.into_rgba8();
    send(apply(target, Format::TextColor([r, g, b])))
}

fn color_picker(value: &str, target: Target, i18n: I18n) -> View<'_> {
    let submit = palette_color(value).map(|color| color_action(target, color));
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("应用")).size(13))
            .padding([6, 10])
            .style(primary_action_btn_style)
            .on_press_maybe(submit)
    ];
    color_picker_panel_on_select(
        i18n,
        value,
        move |value| send(target.format(Command::Color(value))),
        move |color| Some(color_action(target, color)),
        Some(footer.into()),
    )
    .into()
}

fn headings(target: Target, i18n: I18n) -> View<'static> {
    use HeadingLevel::*;
    let levels = [
        (H1, "一级标题"),
        (H2, "二级标题"),
        (H3, "三级标题"),
        (H4, "四级标题"),
        (H5, "五级标题"),
        (H6, "六级标题"),
    ];
    let choices = row(levels.into_iter().enumerate().map(|(n, (level, label))| {
        let control = button(text(format!("H{}", n + 1)).size(14).font(bold()))
            .padding([6, 8])
            .style(quiet_button_style)
            .on_press(send(apply(target, Format::Heading(level))));
        resource_tooltip(control, i18n.__(label), None)
    }))
    .wrap()
    .vertical_spacing(2);
    container(choices).width(136).padding(7).style(settings_modal_card_style).into()
}

fn more(target: Target, i18n: I18n) -> View<'static> {
    use Format::*;
    let tools = [
        (Icon::TypeStrikethrough, "删除线", Strikethrough),
        (Icon::Superscript, "上标", Superscript),
        (Icon::Subscript, "下标", Subscript),
        (Icon::Code, "行内代码", InlineCode),
        (Icon::Terminal, "代码块", CodeBlock),
        (Icon::Quote, "引用", Quote),
        (Icon::Link45Deg, "链接", Link),
        (Icon::Image, "插入图片", Image),
        (Icon::ListUl, "无序列表", BulletList),
        (Icon::ListOl, "有序列表", OrderedList),
        (Icon::Dash, "分割线", Rule),
    ];
    let controls = row(tools
        .into_iter()
        .map(|(kind, label, format)| tool(kind, i18n.__(label), apply(target, format))))
    .push(tool(Icon::Table, i18n.__("表格"), menu(target, Menu::Table(2, 2))))
    .spacing(6)
    .wrap()
    .vertical_spacing(4);
    container(controls).width(148).padding(8).style(settings_modal_card_style).into()
}

fn table(target: Target, i18n: I18n, columns: u8, rows: u8) -> View<'static> {
    let grid = column((1..=6).map(|y| {
        row((1..=6).map(|x| {
            let selected = x <= columns && y <= rows;
            mouse_area(
                button(Space::new())
                    .width(18)
                    .height(18)
                    .padding(0)
                    .style(move |theme, status| {
                        settings_segment_button_style(theme, status, selected)
                    })
                    .on_press(send(apply(target, Format::Table { columns: x, rows: y }))),
            )
            .on_enter(send(menu(target, Menu::Table(x, y))))
            .into()
        }))
        .spacing(3)
        .into()
    }))
    .spacing(3);
    let dimensions =
        i18n.sprintf("%u 列 × %u 行", &[usize::from(columns).into(), usize::from(rows).into()]);
    container(
        column![grid, text(dimensions).size(12).style(settings_muted_text_style)]
            .align_x(Alignment::Center)
            .spacing(4),
    )
    .padding(8)
    .style(settings_modal_card_style)
    .into()
}

fn picker<'a>(
    state: &'a Toolbar,
    target: Target,
    i18n: I18n,
    kind: Icon,
    label: &'static str,
    opens: Menu,
    enabled: bool,
) -> View<'a> {
    let value = state.color.as_deref().unwrap_or(DEFAULT_COLOR);
    let active =
        state.menu == opens || (opens == Menu::More && matches!(state.menu, Menu::Table(..)));
    let glyph: View<'static> = if opens == Menu::Color {
        let color = palette_color(value).unwrap_or(Color::BLACK);
        let swatch = container(Space::new().width(16).height(3)).style(move |theme: &Theme| {
            container::Style {
                background: Some(color.into()),
                border: Border {
                    color: theme.palette().text.scale_alpha(0.2),
                    width: 0.5,
                    radius: 1.5.into(),
                },
                ..Default::default()
            }
        });
        column![text("A").size(14).font(bold()), swatch].align_x(Alignment::Center).into()
    } else {
        icon(kind, 15.0).into()
    };
    let trigger = button(container(glyph).center(Length::Fill))
        .width(28)
        .height(28)
        .padding(0)
        .style(quiet_button_style)
        .on_press(send(menu(target, opens)));
    if !enabled || !active {
        return resource_tooltip(trigger, i18n.__(label), None);
    }
    let panel = match state.menu {
        Menu::Heading => headings(target, i18n),
        Menu::Color => color_picker(value, target, i18n),
        Menu::More => more(target, i18n),
        Menu::Table(x, y) => table(target, i18n, x, y),
        Menu::Closed | Menu::Context(_) | Menu::SelectionContext => unreachable!(),
    };
    let panel = scrollable(container(panel).padding([0, 7])).height(Length::Shrink).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    );
    let close = send(menu(target, Menu::Closed));
    PointBelowOverlay::new(trigger, panel)
        .anchor(Point::new(0.0, 28.0))
        .gap(4.0)
        .show(true)
        .within_window()
        .capture_keyboard()
        .capture_outside_click(true)
        .close_on_target_click(true)
        .on_close(close.clone())
        .on_key_press(move |key, modifiers| match key.as_ref() {
            Key::Named(Named::Escape) => Some(close.clone()),
            Key::Named(direction)
                if modifiers.is_empty() && matches!(state.menu, Menu::Table(..)) =>
            {
                let Menu::Table(x, y) = state.menu else { return None };
                let next = match direction {
                    Named::ArrowLeft => Menu::Table((x - 1).max(1), y),
                    Named::ArrowRight => Menu::Table((x + 1).min(6), y),
                    Named::ArrowUp => Menu::Table(x, (y - 1).max(1)),
                    Named::ArrowDown => Menu::Table(x, (y + 1).min(6)),
                    Named::Enter => {
                        return Some(send(apply(target, Format::Table { columns: x, rows: y })));
                    }
                    _ => return None,
                };
                Some(send(menu(target, next)))
            }
            Key::Named(Named::Enter) if modifiers.is_empty() => match state.menu {
                Menu::Color => palette_color(value).map(|color| color_action(target, color)),
                _ => None,
            },
            _ => None,
        })
        .into()
}

pub(in crate::app::resource_tabs) fn view(state: &Toolbar, target: Target, i18n: I18n) -> View<'_> {
    bar(state, target, i18n, true)
}

pub(in crate::app::resource_tabs) fn fixed_bar(
    state: &Toolbar,
    target: Target,
    i18n: I18n,
) -> View<'_> {
    bar(state, target, i18n, state.selection_anchor.is_none())
}

fn bar(state: &Toolbar, target: Target, i18n: I18n, menus: bool) -> View<'_> {
    let command =
        |icon, label: &'static str, format| tool(icon, i18n.__(label), apply(target, format));
    row![
        picker(state, target, i18n, Icon::Type, "标题", Menu::Heading, menus),
        command(Icon::TypeBold, "加粗", Format::Bold),
        command(Icon::TypeItalic, "斜体", Format::Italic),
        command(Icon::TypeUnderline, "下划线", Format::Underline),
        picker(state, target, i18n, Icon::Palette, "文字颜色", Menu::Color, menus),
        command(Icon::PaintBucket, "高亮", Format::Highlight),
        command(Icon::ListTask, "任务列表", Format::TaskList),
        picker(state, target, i18n, Icon::DotsThreeHorizontal, "更多", Menu::More, menus),
    ]
    .width(Length::Fill)
    .wrap()
    .into()
}
