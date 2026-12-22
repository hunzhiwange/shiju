use super::editor::{self, Shape, Tool, Zoom};
use super::{Destination, Event, Operation, Popup, Preview, event};
use crate::app::components::system_settings::task_settings::catalog::{
    color_dot, color_picker_panel_on_select,
};
use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_modal_backdrop_style,
    settings_modal_card_style, settings_muted_text_style, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::{
    icon_btn_svg_style, icon_btn_tooltip_style,
};
use desktop_ui_controls::system_settings_common::panels::settings_inactive_view;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Space, button, column, container, image, row, stack, svg, text, tooltip};
use iced::{Alignment, Color, Element, Length, Theme};

pub(super) const TEXT_INPUT: &str = "chat-image-preview-text";

pub(crate) fn inline_thumbnail(
    i18n: I18n,
    handle: image::Handle,
    open: Message,
) -> Element<'static, Message> {
    let thumbnail = container(image(handle).expand(true).border_radius(8))
        .max_width(360)
        .max_height(192);
    let preview = button(thumbnail)
        .padding(2)
        .style(|theme, status| {
            let mut style = action_style(theme, status, false);
            if status == button::Status::Active {
                style.background = None;
            }
            style
        })
        .on_press(open);
    tooltip(preview, text(i18n.__("预览图片").to_owned()).size(13), tooltip::Position::Top)
        .gap(6)
        .padding(6)
        .style(tooltip_dark_style)
        .snap_within_viewport(true)
        .into()
}

pub(in crate::app) fn with_preview<'a>(
    app: &'a App,
    window: Option<iced::window::Id>,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(preview) = app.chat_image_preview.active.as_ref()
        .filter(|preview| preview.gallery.window() == window)
    else {
        return stack![base].into();
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let backdrop = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(settings_modal_backdrop_style);
    let panel = panel(preview, i18n);
    let base = settings_inactive_view(base);
    if preview.pending.is_some() {
        let dialog = crate::app::components::toast::confirm_dialog(
            i18n.__("有未保存的修改"),
            i18n.__("要丢弃对这张图片的修改吗？"),
            i18n.__("丢弃修改"),
            i18n.__("取消"),
            event(Event::Discard),
            event(Event::KeepEditing),
        );
        return stack![base, backdrop, settings_inactive_view(panel), dialog].into();
    }

    stack![base, backdrop, panel].into()
}

fn note_navigation<'a>(
    preview: &Preview,
    i18n: I18n,
    canvas: Element<'a, Message>,
) -> Element<'a, Message> {
    if matches!(preview.gallery.current(), super::Source::NoteAttachment { .. })
        && preview.gallery.items.len() > 1
    {
        let arrows = row![
            preview.previous().map(|action| icon_action(
                Icon::ChevronLeft,
                i18n.__("上一张"),
                Some(action),
                false,
                tooltip::Position::Right,
            )),
            Space::new().width(Length::Fill),
            preview.next().map(|action| icon_action(
                Icon::ChevronRight,
                i18n.__("下一张"),
                Some(action),
                false,
                tooltip::Position::Left,
            )),
        ]
        .align_y(Alignment::Center);
        stack![canvas, container(arrows).center_y(Length::Fill)].into()
    } else {
        canvas
    }
}

fn panel(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let floating = preview.gallery.window().is_some();
    let padding = iced::Padding::new(if floating { 4.0 } else { 12.0 });
    #[cfg(target_os = "macos")]
    let padding = if floating { padding } else { padding.top(crate::app::components::top_bar::TOP_BAR_HEIGHT) };

    let Some(image) = &preview.image else {
        return column![
            header(preview, i18n),
            note_navigation(
                preview,
                i18n,
                container(text(i18n.__(preview.load_error.unwrap_or("正在加载…"))).size(14))
                    .center(Length::Fill)
                    .style(surface_style)
                    .into(),
            ),
        ]
        .spacing(8)
        .padding(padding)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    };

    let canvas = editor::view(
        &preview.editor,
        &image.handle,
        image.image.dimensions(),
        preview.zoom,
        preview.id,
        |edit| event(Event::Canvas(edit)),
        move |value| text_entry(value, i18n),
    );
    let canvas = if matches!(preview.gallery.current(), super::Source::NoteAttachment { .. }) {
        use desktop_ui_controls::text_editor_context_menu::{
            CopyTextContextMenuMessages, wrap_with_copy_context_menu,
        };
        wrap_with_copy_context_menu(
            i18n,
            canvas,
            preview.copy_menu,
            |point| event(Event::CopyMenu(Some(point))),
            CopyTextContextMenuMessages {
                close: event(Event::CopyMenu(None)),
                copy: event(Event::CopyImage),
            },
        )
    } else {
        canvas
    };
    let canvas = note_navigation(preview, i18n, canvas);
    let canvas = if preview.busy.is_some() { settings_inactive_view(canvas) } else { canvas };

    column![
        header(preview, i18n),
        container(canvas).width(Length::Fill).height(Length::Fill).padding(8).style(canvas_style),
        (!floating).then(|| footer(preview, i18n)),
    ]
    .spacing(8)
    .padding(padding)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn text_entry(value: &str, i18n: I18n) -> Element<'static, Message> {
    let input = settings_text_input(i18n.__("输入图片上的文字"), value)
        .id(TEXT_INPUT)
        .on_input(|value| event(Event::TextChanged(value)))
        .on_submit(event(Event::TextConfirmed));
    let confirm = labeled_action(i18n.__("确认"), Some(Event::TextConfirmed));
    let cancel = labeled_action(i18n.__("取消"), Some(Event::TextCanceled));
    container(row![input, confirm, cancel].spacing(6).align_y(Alignment::Center))
        .padding(7)
        .style(surface_style)
        .into()
}

fn header(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let idle = preview.busy.is_none();
    let floating = preview.gallery.window().is_some();
    let mut title = column![text(i18n.__("图片预览")).size(15)].spacing(3);
    let mut controls = row![].spacing(5).align_y(Alignment::Center);
    if let Some(image) = &preview.image {
        let (width, height) = image.image.dimensions();
        let name = image.original.name();
        let detail = format!("{name}  ·  {width} × {height}");
        title = title.push(SingleLineLabel::new(detail, 11.0));
        let zoom = if floating {
            let (label, target) = match preview.zoom {
                Zoom::Fit => ("100%", Zoom::Percent(100)),
                Zoom::Percent(_) => (i18n.__("适合窗口"), Zoom::Fit),
            };
            icon_action(
                Icon::ArrowsFullscreen,
                label,
                idle.then_some(Event::SetZoom(target)),
                false,
                tooltip::Position::Bottom,
            )
        } else {
            zoom_control(preview, i18n)
        };
        controls = controls.push(zoom).push(icon_action(
            Icon::CloudDownload,
            i18n.__("下载图片"),
            idle.then_some(Event::Download),
            false,
            tooltip::Position::Bottom,
        ));
    }
    controls = controls.push(icon_action(
        Icon::X,
        i18n.__("关闭"),
        idle.then_some(Event::Leave(Destination::Close)),
        false,
        tooltip::Position::Bottom,
    ));
    let mut content = row![(!floating).then(|| icon_svg(Icon::Image, 19.0).style(icon_btn_svg_style))];
    let count = preview.gallery.items.len();
    if count > 1 && matches!(preview.gallery.current(), super::Source::NoteAttachment { .. }) {
        content = content.push(text(format!("{} / {count}", preview.gallery.index + 1)).size(13));
    } else if count > 1 {
        let navigation = row![
            icon_action(
                Icon::ChevronLeft,
                i18n.__("上一张"),
                preview.previous().filter(|_| idle),
                false,
                tooltip::Position::Bottom,
            ),
            text(format!("{} / {count}", preview.gallery.index + 1)).size(13),
            icon_action(
                Icon::ChevronRight,
                i18n.__("下一张"),
                preview.next().filter(|_| idle),
                false,
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        content = content.push(navigation);
    }
    if floating {
        return content
            .push(Space::new().width(Length::Fill))
            .push(controls)
            .align_y(Alignment::Center)
            .into();
    }
    let content = content
        .push(container(title).width(Length::Fill))
        .push(controls)
        .align_y(Alignment::Center)
        .spacing(10);
    container(content).padding([4, 10]).width(Length::Fill).style(surface_style).into()
}

fn zoom_control(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let label = match preview.zoom {
        Zoom::Fit => preview
            .fit_percent
            .map_or_else(|| i18n.__("适合窗口").to_owned(), |percent| format!("{percent}%")),
        Zoom::Percent(percent) => format!("{percent}%"),
    };
    let open = preview.popup == Some(Popup::Zoom);
    let trigger = button(
        row![text(label).size(13), icon_svg(Icon::ChevronDown, 10.0).style(icon_btn_svg_style)]
            .align_y(Alignment::Center)
            .spacing(6),
    )
    .padding([9, 10])
    .style(move |theme, status| action_style(theme, status, open))
    .on_press_maybe(preview.busy.is_none().then(|| event(Event::Popup(Popup::Zoom))));
    let menu = [25, 50, 100, 150, 200]
        .into_iter()
        .map(Zoom::Percent)
        .chain(std::iter::once(Zoom::Fit))
        .fold(column![].spacing(3), |items, zoom| {
            let label = match zoom {
                Zoom::Fit => i18n.__("适合窗口").to_owned(),
                Zoom::Percent(percent) => format!("{percent}%"),
            };
            let mut item =
                row![text(label).size(13).width(Length::Fill)].align_y(Alignment::Center);
            if preview.zoom == zoom {
                item = item.push(icon_svg(Icon::Check, 14.0).style(icon_btn_svg_style));
            }
            items.push(
                button(item)
                    .width(Length::Fill)
                    .padding([7, 9])
                    .style(|theme, status| {
                        let mut style = action_style(theme, status, false);
                        style.border.width = 0.0;
                        if status == button::Status::Active {
                            style.background = None;
                        }
                        style
                    })
                    .on_press(event(Event::SetZoom(zoom))),
            )
        });
    popover(
        trigger.into(),
        container(menu)
            .padding(7)
            .width(154)
            .style(|theme| {
                let mut style = surface_style(theme);
                style.border.width = 0.0;
                style
            })
            .into(),
        open,
        false,
    )
}

fn footer(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let idle = preview.busy.is_none();
    let current = preview.editor.tool;
    let mut tools = row![].align_y(Alignment::Center).spacing(5);
    for (icon, label, tool) in [
        (Icon::Cursor, "选择并移动图层", Tool::Select),
        (Icon::Pencil, "画笔", Tool::Pen),
        (Icon::Type, "添加或编辑文字", Tool::Text),
    ] {
        tools = tools.push(icon_action(
            icon,
            i18n.__(label),
            idle.then_some(Event::SetTool(tool)),
            current == tool,
            tooltip::Position::Top,
        ));
    }
    tools = tools.push(shape_control(preview, i18n)).push(color_control(preview, i18n)).push(
        icon_action(
            Icon::Eraser,
            i18n.__("擦除标注"),
            idle.then_some(Event::SetTool(Tool::Eraser)),
            current == Tool::Eraser,
            tooltip::Position::Top,
        ),
    );
    let history = row![
        icon_action(
            Icon::Trash,
            i18n.__("删除图层"),
            (idle && preview.editor.has_selection() && preview.editor.text_draft().is_none())
                .then_some(Event::Delete),
            false,
            tooltip::Position::Top,
        ),
        icon_action(
            Icon::ArrowCounterClockwise,
            i18n.__("撤销"),
            (idle && preview.editor.can_undo()).then_some(Event::Undo),
            false,
            tooltip::Position::Top,
        ),
        icon_action(
            Icon::ArrowClockwise,
            i18n.__("重做"),
            (idle && preview.editor.can_redo()).then_some(Event::Redo),
            false,
            tooltip::Position::Top,
        ),
    ]
    .spacing(5);
    let mut actions = row![tools, history].spacing(10).align_y(Alignment::Center);
    if preview.gallery.current().can_save() {
        let label = if preview.busy == Some(Operation::Save) { "保存中…" } else { "保存" };
        let can_save = idle && (preview.editor.is_dirty() || preview.editor.text_draft().is_some());
        actions = actions.push(
            button(text(i18n.__(label)).size(13))
                .padding([9, 13])
                .style(|theme, status| {
                    let mut style = primary_action_btn_style(theme, status);
                    style.border.radius = 8.0.into();
                    style
                })
                .on_press_maybe(can_save.then(|| event(Event::Save))),
        );
    }
    let mut bar = column![].spacing(6).align_x(Alignment::Center);
    if preview.busy == Some(Operation::Download) {
        bar = bar.push(
            container(text(i18n.__("正在导出图片…")).size(12).style(settings_muted_text_style))
                .padding([6, 10])
                .style(surface_style),
        );
    }
    bar = bar
        .push(container(actions.wrap().align_x(Alignment::Center)).padding(6).style(surface_style));
    container(bar).center_x(Length::Fill).into()
}

fn shape_control(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let open = preview.popup == Some(Popup::Shape);
    let active = matches!(preview.editor.tool, Tool::Shape(_));
    let trigger = icon_action(
        Icon::SquareHalf,
        i18n.__("形状"),
        preview.busy.is_none().then_some(Event::Popup(Popup::Shape)),
        active || open,
        tooltip::Position::Top,
    );
    let shapes = [
        (Shape::Line, Some(Icon::Dash), "直线"),
        (Shape::Arrow, Some(Icon::ArrowRight), "箭头"),
        (Shape::Rectangle, Some(Icon::Square), "矩形"),
        (Shape::Ellipse, Some(Icon::Circle), "椭圆"),
        (Shape::Triangle, Some(Icon::Triangle), "三角形"),
        (Shape::Diamond, Some(Icon::Diamond), "菱形"),
        (Shape::Star, Some(Icon::Star), "星形"),
        (Shape::Heart, None, "心形"),
    ];
    let mut menu = column![].spacing(4);
    for group in shapes.chunks(4) {
        let items = group.iter().map(|&(shape, icon, label)| {
            let content: Element<'_, Message> = icon.map_or_else(
                || text("♡").size(19).into(),
                |icon| icon_svg(icon, 16.0).style(icon_btn_svg_style).into(),
            );
            let control = button(container(content).center_x(18).center_y(18))
                .padding(7)
                .style(move |theme, status| {
                    action_style(theme, status, preview.editor.tool == Tool::Shape(shape))
                })
                .on_press(event(Event::SetTool(Tool::Shape(shape))));
            with_tooltip(control, i18n.__(label), tooltip::Position::Top)
        });
        menu = menu.push(row(items).spacing(4));
    }
    popover(trigger, container(menu).padding(7).style(surface_style).into(), open, true)
}

fn color_control(preview: &Preview, i18n: I18n) -> Element<'_, Message> {
    let open = preview.popup == Some(Popup::Color);
    let trigger = button(color_dot(preview.editor.color, 16.0))
        .padding(9)
        .style(move |theme, status| action_style(theme, status, open))
        .on_press_maybe(preview.busy.is_none().then(|| event(Event::Popup(Popup::Color))));
    let trigger = with_tooltip(trigger, i18n.__("颜色"), tooltip::Position::Top);
    let picker = color_picker_panel_on_select(
        i18n,
        &preview.color_hex,
        |hex| event(Event::ColorDraftChanged(hex)),
        |color| Some(event(Event::SetColor(color))),
        None,
    );
    popover(trigger, picker.into(), open, true)
}

fn popover<'a>(
    trigger: Element<'a, Message>,
    popup: Element<'a, Message>,
    open: bool,
    above: bool,
) -> Element<'a, Message> {
    let overlay = BelowOverlay::new(trigger, popup)
        .show(open)
        .align_right(!above)
        .gap(8.0)
        .within_window()
        .on_close(event(Event::DismissPopup));
    if above { overlay.prefer_above().into() } else { overlay.into() }
}

fn icon_action(
    icon: Icon,
    label: &'static str,
    action: Option<Event>,
    selected: bool,
    position: tooltip::Position,
) -> Element<'static, Message> {
    let enabled = action.is_some();
    let glyph = icon_svg(icon, 17.0).style(move |theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(if enabled { 1.0 } else { 0.45 })),
    });
    let control = button(glyph)
        .padding(8)
        .style(move |theme, status| action_style(theme, status, selected))
        .on_press_maybe(action.map(event));
    with_tooltip(control, label, position)
}

fn with_tooltip<'a>(
    control: button::Button<'a, Message>,
    label: &'static str,
    position: tooltip::Position,
) -> Element<'a, Message> {
    tooltip(control, text(label).size(12), position)
        .gap(6)
        .padding(6)
        .style(icon_btn_tooltip_style)
        .into()
}

fn labeled_action(label: &'static str, action: Option<Event>) -> button::Button<'static, Message> {
    button(text(label).size(13))
        .padding([8, 9])
        .style(|theme, status| action_style(theme, status, false))
        .on_press_maybe(action.map(event))
}

fn action_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    if selected && status != button::Status::Disabled {
        style.background = Some(theme.palette().primary.scale_alpha(0.18).into());
        style.border.color = theme.palette().primary.scale_alpha(0.55);
        style.border.width = 1.0;
    }
    style.border.radius = 8.0.into();
    style
}

fn surface_style(theme: &Theme) -> container::Style {
    let mut style = settings_modal_card_style(theme);
    style.border.radius = 12.0.into();
    style.shadow = iced::Shadow {
        color: Color::BLACK.scale_alpha(0.16),
        offset: iced::Vector::new(0.0, 3.0),
        blur_radius: 12.0,
    };
    style
}

fn canvas_style(theme: &Theme) -> container::Style {
    let background = theme.extended_palette().background;
    container::Style {
        background: Some(background.weak.color.scale_alpha(0.76).into()),
        border: iced::Border {
            radius: 10.0.into(),
            width: 1.0,
            color: background.strong.color.scale_alpha(0.6),
        },
        ..Default::default()
    }
}
