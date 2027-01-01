use super::editor::{self, Shape, Tool, Zoom};
use super::{Destination, Event, Operation, Popup, Preview, event};
use crate::app::components::system_settings::task_settings::catalog::{
    color_dot, color_picker_panel_on_select,
};
use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, glass_container_style, glass_surface,
    resolve_glass_tokens,
};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::panels::settings_inactive_view;
use desktop_ui_controls::tooltip::{tooltip_dark_style, tooltip_glass_style};
use iced::widget::{
    Space, button, column, container, image, opaque, row, stack, svg, text, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme};

pub(super) const TEXT_INPUT: &str = "chat-image-preview-text";

pub(crate) fn inline_thumbnail(
    i18n: I18n,
    handle: image::Handle,
    open: Message,
) -> Element<'static, Message> {
    let thumbnail =
        container(image(handle).expand(true).border_radius(8)).max_width(360).max_height(192);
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
    let Some(preview) =
        app.chat_image_preview.active.as_ref().filter(|preview| preview.gallery.window() == window)
    else {
        return stack![base].into();
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let tokens = &app.appearance.glass_tokens;
    let backdrop_style = preview_backdrop_style(tokens);
    let backdrop = opaque(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| backdrop_style),
    );
    let panel = panel(preview, i18n, tokens);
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
    capsule_tokens: &ResolvedGlassTokens,
    canvas: Element<'a, Message>,
) -> Element<'a, Message> {
    if matches!(preview.gallery.current(), super::Source::NoteAttachment { .. })
        && preview.gallery.items.len() > 1
    {
        let arrow = |icon, label, action, pos| {
            capsule_surface(
                capsule_icon_action(icon, label, Some(action), false, pos, capsule_tokens),
                capsule_tokens,
                999.0,
                Padding::from(2),
            )
        };
        let arrows = row![
            preview.previous().map(|action| arrow(
                Icon::ChevronLeft,
                i18n.__("上一张"),
                action,
                tooltip::Position::Right,
            )),
            Space::new().width(Length::Fill),
            preview.next().map(|action| arrow(
                Icon::ChevronRight,
                i18n.__("下一张"),
                action,
                tooltip::Position::Left,
            )),
        ]
        .padding([0, 8])
        .align_y(Alignment::Center);
        stack![canvas, container(arrows).center_y(Length::Fill)].into()
    } else {
        canvas
    }
}

fn panel<'a>(
    preview: &'a Preview,
    i18n: I18n,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let floating = preview.gallery.window().is_some();
    let capsule_tokens = preview_capsule_tokens(tokens);
    let padding = Padding::new(if floating { 4.0 } else { 12.0 });
    #[cfg(target_os = "macos")]
    let padding = if floating {
        padding
    } else {
        padding.top(crate::app::components::top_bar::TOP_BAR_HEIGHT)
    };

    let Some(image) = &preview.image else {
        let status_style = elevated_surface_style(tokens);
        return column![
            header(preview, i18n, tokens, &capsule_tokens),
            note_navigation(
                preview,
                i18n,
                &capsule_tokens,
                container(text(i18n.__(preview.load_error.unwrap_or("正在加载…"))).size(14))
                    .center(Length::Fill)
                    .style(move |_| status_style)
                    .into(),
            ),
        ]
        .spacing(8)
        .padding(padding)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    };

    let entry_tokens = tokens.clone();
    let canvas = editor::view(
        &preview.editor,
        &image.handle,
        image.image.dimensions(),
        preview.zoom,
        preview.id,
        |edit| event(Event::Canvas(edit)),
        move |value| text_entry(value, i18n, &entry_tokens),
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
                note_text: None,
                close: event(Event::CopyMenu(None)),
                copy: event(Event::CopyImage),
            },
        )
    } else {
        canvas
    };
    let canvas = note_navigation(preview, i18n, &capsule_tokens, canvas);
    let canvas = if preview.busy.is_some() { settings_inactive_view(canvas) } else { canvas };
    let canvas_container_style = preview_canvas_style(tokens);

    column![
        header(preview, i18n, tokens, &capsule_tokens),
        container(canvas)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(8)
            .style(move |_| canvas_container_style),
        (!floating || preview.gallery.current().can_save())
            .then(|| footer(preview, i18n, tokens, &capsule_tokens)),
    ]
    .spacing(8)
    .padding(padding)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn text_entry(value: &str, i18n: I18n, tokens: &ResolvedGlassTokens) -> Element<'static, Message> {
    let input = settings_text_input(i18n.__("输入图片上的文字"), value)
        .id(TEXT_INPUT)
        .on_input(|value| event(Event::TextChanged(value)))
        .on_submit(event(Event::TextConfirmed));
    let confirm = labeled_action(i18n.__("确认"), Some(Event::TextConfirmed));
    let cancel = labeled_action(i18n.__("取消"), Some(Event::TextCanceled));
    elevated_popover_surface(
        row![input, confirm, cancel].spacing(6).align_y(Alignment::Center).into(),
        tokens,
        Padding::from(7),
    )
}

fn header<'a>(
    preview: &'a Preview,
    i18n: I18n,
    tokens: &ResolvedGlassTokens,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let idle = preview.busy.is_none();
    let floating = preview.gallery.window().is_some();
    let primary_text = capsule_tokens.text_primary;
    let muted_text = capsule_tokens.text_muted;
    let mut title = column![text(i18n.__("图片预览")).size(15).color(primary_text)].spacing(3);
    let mut controls = row![].spacing(5).align_y(Alignment::Center);
    if let Some(image) = &preview.image {
        let (width, height) = image.image.dimensions();
        let name = image.original.name();
        let detail = format!("{name}  ·  {width} × {height}");
        title = title.push(SingleLineLabel::new(detail, 11.0).color_maybe(Some(muted_text)));
        let zoom = if floating {
            let (label, target) = match preview.zoom {
                Zoom::Fit => ("100%", Zoom::Percent(100)),
                Zoom::Percent(_) => (i18n.__("适合窗口"), Zoom::Fit),
            };
            capsule_icon_action(
                Icon::ArrowsFullscreen,
                label,
                idle.then_some(Event::SetZoom(target)),
                false,
                tooltip::Position::Bottom,
                capsule_tokens,
            )
        } else {
            zoom_control(preview, i18n, tokens, capsule_tokens)
        };
        controls = controls.push(zoom).push(capsule_icon_action(
            Icon::CloudDownload,
            i18n.__("下载图片"),
            idle.then_some(Event::Download),
            false,
            tooltip::Position::Bottom,
            capsule_tokens,
        ));
    }
    controls = controls.push(capsule_icon_action(
        Icon::X,
        i18n.__("关闭"),
        idle.then_some(Event::Leave(Destination::Close)),
        false,
        tooltip::Position::Bottom,
        capsule_tokens,
    ));
    let mut content = row![(!floating).then(|| {
        icon_svg(Icon::Image, 19.0)
            .style(move |_theme: &Theme, _| svg::Style { color: Some(primary_text) })
    })];
    let count = preview.gallery.items.len();
    if count > 1 && matches!(preview.gallery.current(), super::Source::NoteAttachment { .. }) {
        content = content.push(
            text(format!("{} / {count}", preview.gallery.index + 1)).size(13).color(primary_text),
        );
    } else if count > 1 {
        let navigation = row![
            capsule_icon_action(
                Icon::ChevronLeft,
                i18n.__("上一张"),
                preview.previous().filter(|_| idle),
                false,
                tooltip::Position::Bottom,
                capsule_tokens,
            ),
            text(format!("{} / {count}", preview.gallery.index + 1)).size(13).color(primary_text),
            capsule_icon_action(
                Icon::ChevronRight,
                i18n.__("下一张"),
                preview.next().filter(|_| idle),
                false,
                tooltip::Position::Bottom,
                capsule_tokens,
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        content = content.push(navigation);
    }
    if floating {
        let floating_controls =
            capsule_surface(controls.into(), capsule_tokens, 999.0, Padding::from([3, 8]));
        return content
            .push(Space::new().width(Length::Fill))
            .push(floating_controls)
            .align_y(Alignment::Center)
            .into();
    }
    let content = content
        .push(container(title).width(Length::Fill))
        .push(controls)
        .align_y(Alignment::Center)
        .spacing(10);
    container(capsule_surface(
        container(content).width(Length::Fill).into(),
        capsule_tokens,
        20.0,
        Padding::from([6, 12]),
    ))
    .width(Length::Fill)
    .into()
}

fn zoom_control<'a>(
    preview: &'a Preview,
    i18n: I18n,
    tokens: &ResolvedGlassTokens,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let label = match preview.zoom {
        Zoom::Fit => preview
            .fit_percent
            .map_or_else(|| i18n.__("适合窗口").to_owned(), |percent| format!("{percent}%")),
        Zoom::Percent(percent) => format!("{percent}%"),
    };
    let open = preview.popup == Some(Popup::Zoom);
    let primary_text = capsule_tokens.text_primary;
    let trigger = button(
        row![
            text(label).size(13).color(primary_text),
            icon_svg(Icon::ChevronDown, 10.0)
                .style(move |_theme: &Theme, _| svg::Style { color: Some(primary_text) }),
        ]
        .align_y(Alignment::Center)
        .spacing(6),
    )
    .padding([7, 10])
    .style(move |theme, status| capsule_action_style(theme, status, open, primary_text))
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
        container(elevated_popover_surface(
            container(menu).width(Length::Fill).into(),
            tokens,
            Padding::from(7),
        ))
        .width(154)
        .into(),
        open,
        false,
    )
}

fn footer<'a>(
    preview: &'a Preview,
    i18n: I18n,
    tokens: &ResolvedGlassTokens,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let idle = preview.busy.is_none();
    let current = preview.editor.tool;
    let mut tools = row![].align_y(Alignment::Center).spacing(5);
    for (icon, label, tool) in [
        (Icon::Cursor, "选择并移动图层", Tool::Select),
        (Icon::Pencil, "画笔", Tool::Pen),
        (Icon::Type, "添加或编辑文字", Tool::Text),
    ] {
        tools = tools.push(capsule_icon_action(
            icon,
            i18n.__(label),
            idle.then_some(Event::SetTool(tool)),
            current == tool,
            tooltip::Position::Top,
            capsule_tokens,
        ));
    }
    tools = tools
        .push(shape_control(preview, i18n, tokens, capsule_tokens))
        .push(color_control(preview, i18n, capsule_tokens))
        .push(capsule_icon_action(
            Icon::Eraser,
            i18n.__("擦除标注"),
            idle.then_some(Event::SetTool(Tool::Eraser)),
            current == Tool::Eraser,
            tooltip::Position::Top,
            capsule_tokens,
        ));
    let mut actions = tools
        .push(capsule_icon_action(
            Icon::Trash,
            i18n.__("删除图层"),
            (idle && preview.editor.has_selection() && preview.editor.text_draft().is_none())
                .then_some(Event::Delete),
            false,
            tooltip::Position::Top,
            capsule_tokens,
        ))
        .push(capsule_icon_action(
            Icon::ArrowCounterClockwise,
            i18n.__("撤销"),
            (idle && preview.editor.can_undo()).then_some(Event::Undo),
            false,
            tooltip::Position::Top,
            capsule_tokens,
        ))
        .push(capsule_icon_action(
            Icon::ArrowClockwise,
            i18n.__("重做"),
            (idle && preview.editor.can_redo()).then_some(Event::Redo),
            false,
            tooltip::Position::Top,
            capsule_tokens,
        ));
    if preview.gallery.current().can_save() {
        let label = if preview.busy == Some(Operation::Save) { "保存中…" } else { "保存" };
        let can_save = idle && (preview.editor.is_dirty() || preview.editor.text_draft().is_some());
        actions = actions.push(
            button(text(i18n.__(label)).size(13))
                .padding([8, 14])
                .style(|theme, status| {
                    let mut style = primary_action_btn_style(theme, status);
                    style.border.radius = 999.0.into();
                    style
                })
                .on_press_maybe(can_save.then(|| event(Event::Save))),
        );
    }
    let mut bar = column![].spacing(6).align_x(Alignment::Center);
    if preview.busy == Some(Operation::Download) {
        bar = bar.push(capsule_surface(
            text(i18n.__("正在导出图片…")).size(12).color(capsule_tokens.text_muted).into(),
            capsule_tokens,
            999.0,
            Padding::from([6, 12]),
        ));
    }
    bar = bar.push(capsule_surface(
        actions.wrap().align_x(Alignment::Center).into(),
        capsule_tokens,
        22.0,
        Padding::from([6, 10]),
    ));
    container(bar).center_x(Length::Fill).into()
}

fn shape_control<'a>(
    preview: &'a Preview,
    i18n: I18n,
    tokens: &ResolvedGlassTokens,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let open = preview.popup == Some(Popup::Shape);
    let active = matches!(preview.editor.tool, Tool::Shape(_));
    let trigger = capsule_icon_action(
        Icon::SquareHalf,
        i18n.__("形状"),
        preview.busy.is_none().then_some(Event::Popup(Popup::Shape)),
        active || open,
        tooltip::Position::Top,
        capsule_tokens,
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
            with_tooltip(control, i18n.__(label), tooltip::Position::Top, tokens)
        });
        menu = menu.push(row(items).spacing(4));
    }
    popover(trigger, elevated_popover_surface(menu.into(), tokens, Padding::from(7)), open, true)
}

fn color_control<'a>(
    preview: &'a Preview,
    i18n: I18n,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let open = preview.popup == Some(Popup::Color);
    let primary_text = capsule_tokens.text_primary;
    let trigger = button(color_dot(preview.editor.color, 16.0))
        .padding(8)
        .style(move |theme, status| capsule_action_style(theme, status, open, primary_text))
        .on_press_maybe(preview.busy.is_none().then(|| event(Event::Popup(Popup::Color))));
    let trigger = with_tooltip(trigger, i18n.__("颜色"), tooltip::Position::Top, capsule_tokens);
    let picker = color_picker_panel_on_select(
        i18n,
        &preview.color_hex,
        |hex| event(Event::ColorDraftChanged(hex)),
        |color| Some(event(Event::SetColor(color))),
        None,
    );
    popover(trigger, opaque(picker), open, true)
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

fn capsule_icon_action(
    icon: Icon,
    label: &'static str,
    action: Option<Event>,
    selected: bool,
    position: tooltip::Position,
    capsule_tokens: &ResolvedGlassTokens,
) -> Element<'static, Message> {
    let enabled = action.is_some();
    let text_color = capsule_tokens.text_primary;
    let glyph = icon_svg(icon, 17.0).style(move |_theme: &Theme, _| svg::Style {
        color: Some(text_color.scale_alpha(if enabled { 0.94 } else { 0.38 })),
    });
    let control = button(glyph)
        .padding(8)
        .style(move |theme, status| capsule_action_style(theme, status, selected, text_color))
        .on_press_maybe(action.map(event));
    with_tooltip(control, label, position, capsule_tokens)
}

fn with_tooltip<'a>(
    control: button::Button<'a, Message>,
    label: &'static str,
    position: tooltip::Position,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let tip_style = tooltip_glass_style(tokens);
    tooltip(control, text(label).size(12), position)
        .gap(6)
        .padding(6)
        .style(move |_| tip_style)
        .into()
}

fn labeled_action(label: &'static str, action: Option<Event>) -> button::Button<'static, Message> {
    button(text(label).size(13))
        .padding([8, 9])
        .style(|theme, status| action_style(theme, status, false))
        .on_press_maybe(action.map(event))
}

fn preview_backdrop_style(tokens: &ResolvedGlassTokens) -> container::Style {
    container::Style {
        background: Some(Background::Color(tokens.modal_backdrop)),
        ..Default::default()
    }
}

pub(super) fn preview_capsule_tokens(tokens: &ResolvedGlassTokens) -> ResolvedGlassTokens {
    if tokens.is_dark {
        tokens.clone()
    } else {
        resolve_glass_tokens(&Theme::Dark, None, tokens.quality_mode, false, false)
    }
}

fn capsule_surface<'a>(
    content: Element<'a, Message>,
    capsule_tokens: &ResolvedGlassTokens,
    radius: f32,
    padding: Padding,
) -> Element<'a, Message> {
    let config = GlassSurfaceConfig {
        elevation: GlassElevation::Elevated,
        radius,
        show_top_specular: true,
        padding,
        ..Default::default()
    };
    opaque(glass_surface(content, capsule_tokens, config))
}

fn elevated_popover_surface<'a>(
    content: Element<'a, Message>,
    tokens: &ResolvedGlassTokens,
    padding: Padding,
) -> Element<'a, Message> {
    let config = GlassSurfaceConfig {
        elevation: GlassElevation::Elevated,
        radius: tokens.radius_md.clamp(12.0, 16.0),
        show_top_specular: true,
        padding,
        ..Default::default()
    };
    opaque(glass_surface(content, tokens, config))
}

pub(super) fn capsule_action_style(
    theme: &Theme,
    status: button::Status,
    selected: bool,
    text_color: Color,
) -> button::Style {
    let primary = theme.palette().primary;
    let background = if selected && status != button::Status::Disabled {
        Some(Background::Color(primary.scale_alpha(0.28)))
    } else {
        match status {
            button::Status::Hovered => Some(Background::Color(Color::WHITE.scale_alpha(0.14))),
            button::Status::Pressed => Some(Background::Color(Color::WHITE.scale_alpha(0.22))),
            _ => None,
        }
    };
    let border = if selected && status != button::Status::Disabled {
        Border { width: 1.0, color: primary.scale_alpha(0.62), radius: 999.0.into() }
    } else {
        Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() }
    };
    button::Style {
        background,
        text_color: if status == button::Status::Disabled {
            text_color.scale_alpha(0.38)
        } else {
            text_color
        },
        border,
        ..Default::default()
    }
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

fn elevated_surface_style(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_md.clamp(12.0, 16.0))
}

fn preview_canvas_style(tokens: &ResolvedGlassTokens) -> container::Style {
    container::Style {
        background: Some(Background::Color(tokens.canvas_bg.scale_alpha(0.86))),
        border: Border {
            radius: tokens.radius_md.clamp(10.0, 14.0).into(),
            width: 1.0,
            color: tokens.hairline,
        },
        ..Default::default()
    }
}
