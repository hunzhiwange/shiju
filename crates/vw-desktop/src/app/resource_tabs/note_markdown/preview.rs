use super::super::ui::icon;
use super::{Document, Line, Message, View};
use crate::app::components::markdown_editor::{Script, inline_text};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::{
    FragmentId, SelectedContent, Selection, read_only_media_block, selectable_image,
};
use iced::widget::{Space, button, column, container, row, stack, svg, text};
use iced::{Border, Color, Font, Length, Padding, font};

fn check(checked: bool, action: Option<Message>, ink: Color) -> View<'static> {
    let marker = icon(if checked { Icon::CheckSquare } else { Icon::Square }, 15.0)
        .style(move |_, _| svg::Style { color: Some(ink) });
    button(marker)
        .padding(2)
        .on_press_maybe(action)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| ink.scale_alpha(0.12).into()),
            border: Border { radius: 3.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn rich_line(
    spans: Vec<text::Span<'static, String>>,
    scripts: Vec<Option<Script>>,
    size: f32,
    selection: Option<(Selection, FragmentId)>,
) -> View<'static> {
    inline_text(spans, scripts, size, selection).map(|url| {
        if url.starts_with("~/") || std::path::Path::new(&url).is_absolute() {
            crate::app::message::preview::open_markdown_path(url)
        } else {
            Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(url)))
        }
    })
}

fn table_row(
    line: Line,
    ink: Color,
    size: f32,
    selection: Option<(Selection, FragmentId)>,
) -> View<'static> {
    let mut spans = line.spans.into_iter();
    let mut scripts = line.scripts.into_iter();
    let mut start = 0;
    let columns = line.cells.len();
    let cells = row(line.cells.into_iter().enumerate().map(|(column, end)| {
        let count = end - start;
        start = end;
        let content = if count == 0 {
            Space::new().height(size * 1.3).into()
        } else {
            rich_line(
                spans.by_ref().take(count).collect(),
                scripts.by_ref().take(count).collect(),
                size,
                selection.as_ref().map(|(s, id)| (s.clone(), FragmentId { column, ..*id })),
            )
        };
        container(content).width(Length::Fill).padding([3, 4]).clip(true).into()
    }))
    .width(Length::Fill);
    // Size the row to its tallest cell before drawing equal-height borders.
    let grid = row((0..columns).map(|_| {
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: line.header.then(|| ink.scale_alpha(0.08).into()),
                border: Border { color: ink.scale_alpha(0.26), width: 0.5, ..Default::default() },
                ..Default::default()
            })
            .into()
    }));
    stack![cells, grid].width(Length::Fill).into()
}

pub(in crate::app::resource_tabs) fn rendered(
    doc: &Document,
    ink: Color,
    dark: bool,
    limit: usize,
    empty: &'static str,
    toggle: impl Fn(usize) -> Option<Message>,
    picture: impl Fn(&str) -> Option<(View<'static>, String)>,
    i18n: I18n,
    copy: impl Fn(SelectedContent) -> Message + 'static,
) -> View<'static> {
    let selection = Selection::default();
    let compact = limit != usize::MAX;
    let link = if dark { Color::from_rgb8(125, 191, 255) } else { Color::from_rgb8(0, 73, 146) };
    let mut body = column![].width(Length::Fill);
    if doc.lines.is_empty() {
        body = body.push(text(empty).color(ink.scale_alpha(0.74)).size(15));
    }
    for (number, mut line) in doc.lines.iter().take(limit).cloned().enumerate() {
        let fragment = FragmentId { section: 0, row: number, column: 0 };
        let selected = (!compact).then(|| (selection.clone(), fragment));
        if number > 0 && (line.cells.is_empty() || line.header) {
            body = body.push(Space::new().height(if compact { 3 } else { 7 }));
        }
        if !compact
            && let Some(id) = &line.image
            && let Some((image, label)) = picture(id)
        {
            let picture = selectable_image(image, selection.clone(), fragment, id, &label);
            // Keep both margins outside the click and selection bounds.
            body = body.push(
                row![
                    Space::new().width(Length::FillPortion(1)),
                    container(picture).center_x(Length::FillPortion(3)),
                    Space::new().width(Length::FillPortion(1)),
                ]
                .width(Length::Fill),
            );
            continue;
        }
        if !compact && line.code {
            let code = line.spans.iter().map(|span| span.text.as_ref()).collect::<String>();
            let diagram = desktop_ui_controls::mermaid::preview(
                line.code_language.as_deref(),
                &code,
                dark,
            );
            body = body.push(desktop_ui_controls::code_copy::code_copy(code, i18n));
            if let Some(diagram) = diagram {
                body = body.push(diagram);
                continue;
            }
        }
        let title = line.heading.is_some()
            || (compact
                && number == 0
                && line.cells.is_empty()
                && line.task.is_none()
                && line.prefix.is_empty()
                && !line.code);
        let size = match (compact, line.heading) {
            (true, _) if title => 16.0,
            (true, _) => 14.0,
            (false, Some(level)) => 24.0 - f32::from(level) * 1.5,
            _ => 15.0,
        };
        let done = line.task.is_some_and(|id| doc.tasks[id].checked);
        let mut parts =
            row![].spacing(4).padding(Padding::ZERO.left((line.depth.min(4) * 12) as f32));
        if let Some(task) = line.task {
            parts = parts.push(check(done, toggle(task), ink));
        } else if !line.prefix.is_empty() {
            parts = parts.push(text(std::mem::take(&mut line.prefix)).size(size).color(ink));
        }
        if line.quote {
            parts = parts.push(text("│").color(ink.scale_alpha(0.6)).size(size));
        }
        if title {
            for span in &mut line.spans {
                span.font.get_or_insert(Font::DEFAULT).weight = font::Weight::Bold;
            }
        }
        if compact {
            let mut remaining = 140;
            for span in &mut line.spans {
                if let Some((offset, _)) = span.text.char_indices().nth(remaining) {
                    span.text = span.text[..offset].to_owned().into();
                }
                remaining -= span.text.chars().count();
            }
        }
        for span in &mut line.spans {
            let color = span.color.unwrap_or(if span.link.is_some() { link } else { ink });
            if dark && let Some(highlight) = &mut span.highlight {
                highlight.background = if highlight.background
                    == iced::Background::Color(Color::BLACK.scale_alpha(0.08))
                {
                    ink.scale_alpha(0.12).into()
                } else {
                    Color::from_rgba8(255, 205, 36, 0.25).into()
                };
            }
            span.color = Some(if done { color.scale_alpha(0.55) } else { color });
        }
        if !line.cells.is_empty() {
            body = body.push(table_row(line, ink, size, selected));
        } else {
            body = body.push(parts.push(rich_line(line.spans, line.scripts, size, selected)));
        }
    }
    if compact {
        body.into()
    } else {
        read_only_media_block(body.into(), selection, i18n, doc.selection_id.clone(), copy)
    }
}
