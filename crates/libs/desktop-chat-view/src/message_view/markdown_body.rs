use super::markdown::*;
use super::markdown_links::LinkTarget;
use super::markdown_rich::{Inline, MarkdownTable};
use super::markdown_selection::{self, FragmentId, FragmentStyle, Selection, SelectionMessage};
use super::styles::{MESSAGE_TEXT_SIZE, message_body_text_color};
use desktop_chat_tools::tool_text_support::{
    READ_ONLY_EDITOR_MAX_HEIGHT, chat_text_font, read_only_text_style,
};
use desktop_ui_controls::text_editor_scroll_panel::pass_wheel_to_parent;
use iced::widget::{column, rule, text_editor};
use iced::{Element, Length, Theme};
use std::{collections::HashMap, rc::Rc};

pub struct WorkspaceLinks<'a, M> {
    pub visible: Rc<dyn Fn(&LinkTarget) -> Option<LinkTarget> + 'a>,
    pub open: Rc<dyn Fn(Option<usize>, LinkTarget) -> M + 'a>,
    pub thumbnail: Rc<dyn Fn(usize, &LinkTarget) -> Option<Element<'a, M>> + 'a>,
    pub inline_video: Option<Rc<dyn Fn(usize, &LinkTarget) -> Option<Element<'a, M>> + 'a>>,
}
impl<M> Clone for WorkspaceLinks<'_, M> {
    fn clone(&self) -> Self {
        Self {
            visible: self.visible.clone(),
            open: self.open.clone(),
            thumbnail: self.thumbnail.clone(),
            inline_video: self.inline_video.clone(),
        }
    }
}
pub struct MarkdownView<'a, M> {
    pub theme: Theme,
    pub editors: &'a HashMap<u128, text_editor::Content>,
    pub session_id: Option<&'a str>,
    pub selected: bool,
    pub links: WorkspaceLinks<'a, M>,
    pub editor_action: Rc<dyn Fn(usize, usize, usize, text_editor::Action) -> M + 'a>,
    pub code_block: Rc<dyn Fn(Option<&'a str>, &'a str, Element<'a, M>) -> Element<'a, M> + 'a>,
}
pub fn inline_spans<'a, M>(
    spans: &'a [Inline],
    theme: &Theme,
    links: &WorkspaceLinks<'_, M>,
) -> Vec<iced::widget::text::Span<'a, LinkTarget>> {
    super::markdown_rich::inline_spans(spans, theme, |target| (links.visible)(target))
}
use iced::widget::rich_text;
use iced::widget::text::{LineHeight, Wrapping};
use iced::{Color, Font};
fn markdown_block_view<'a, M: SelectionMessage + 'static>(
    view: &MarkdownView<'a, M>,
    msg_idx: usize,
    block_idx: usize,
    section: &'a [MarkdownBlock],
    selection: &Selection,
    links: &WorkspaceLinks<'a, M>,
) -> Element<'a, M> {
    let block = &section[0];
    let theme = view.theme.clone();
    let size = block_text_size(&block.kind);
    let font = if matches!(block.kind, MarkdownBlockKind::Heading(_)) {
        iced::Font { weight: iced::font::Weight::Bold, ..chat_text_font() }
    } else {
        markdown_block_font(block)
    };
    let body_color = message_body_text_color(&theme, false);

    match &block.kind {
        MarkdownBlockKind::Table(table) => {
            return table_view(
                table,
                &theme,
                body_color,
                links.clone(),
                Some(msg_idx),
                Some((selection.clone(), block_idx)),
            );
        }
        MarkdownBlockKind::Rule => return rule::horizontal(1).into(),
        _ => {}
    }

    if matches!(&block.kind, MarkdownBlockKind::Paragraph)
        && let Some(first) = block.inline.first()
        && let Some(target) = &first.target
        && block.inline.iter().all(|span| span.image && span.target.as_ref() == Some(target))
        && let Some(thumbnail) = (links.thumbnail)(msg_idx, target)
    {
        return thumbnail;
    }

    let spans = if section.len() > 1 {
        vec![iced::widget::span(markdown_editor_text(section))]
    } else if block.inline.is_empty() {
        vec![iced::widget::span(block.text.as_str())]
    } else {
        inline_spans(&block.inline, &theme, links)
    };
    let links = links.clone();
    let editor = markdown_selection::fragment(
        selection.clone(),
        FragmentId { section: block_idx, row: 0, column: 0 },
        spans,
        FragmentStyle {
            size,
            color: Some(body_color),
            font,
            width: Length::Fill,
            align: iced::widget::text::Alignment::Default,
        },
        move |target| (links.open)(Some(msg_idx), target),
    );

    crate::message_view::markdown::decorate_block(
        block,
        editor,
        body_color,
        |language, code, editor| (view.code_block)(language, code, editor),
    )
}

pub fn markdown_body_view<'a, M: SelectionMessage + 'static>(
    view: &MarkdownView<'a, M>,
    msg_idx: usize,
    text_idx: usize,
    blocks: &'a [MarkdownBlock],
) -> Element<'a, M> {
    let editor_action = view.editor_action.clone();
    let mut body = column![].spacing(markdown_visual_contract().block_spacing).width(Length::Fill);
    let key = markdown_block_key(msg_idx, text_idx, 0);
    if !blocks.is_empty()
        && blocks.iter().all(MarkdownBlock::joins_prose)
        && let Some(content) = view.editors.get(&key)
    {
        let body_color = message_body_text_color(&view.theme.clone(), false);
        body = body.push(pass_wheel_to_parent(
            text_editor(content)
                .on_action(move |action| (editor_action)(msg_idx, text_idx, 0, action))
                .size(MESSAGE_TEXT_SIZE)
                .font(chat_text_font())
                .padding(0)
                .height(Length::Shrink)
                .max_height(READ_ONLY_EDITOR_MAX_HEIGHT)
                .line_height(iced::widget::text::LineHeight::Relative(1.6))
                .style(move |theme, _| read_only_text_style(theme, body_color)),
        ));
        return markdown_selection::area(
            body.into(),
            Selection::default(),
            view.session_id,
            view.selected,
            msg_idx,
            text_idx,
        );
    }

    let selection = Selection::default();
    let links = view.links.clone();
    for (index, section) in markdown_sections(blocks).enumerate() {
        body = body.push(markdown_block_view(view, msg_idx, index, section, &selection, &links));
    }
    if let Some(inline_video) = &links.inline_video
        && let Some(video) = blocks
            .iter()
            .flat_map(|block| {
                let table_spans = match &block.kind {
                    MarkdownBlockKind::Table(table) => Some(&table.rows),
                    _ => None,
                };
                block.inline.iter().chain(table_spans.into_iter().flatten().flatten().flatten())
            })
            .filter_map(|span| span.target.as_ref())
            .find_map(|target| inline_video(msg_idx, target))
    {
        body = body.push(video);
    }
    markdown_selection::area(
        body.into(),
        selection,
        view.session_id,
        view.selected,
        msg_idx,
        text_idx,
    )
}

pub fn table_view<'a, M: SelectionMessage + 'static>(
    data: &'a MarkdownTable,
    theme: &Theme,
    body_color: Color,
    links: WorkspaceLinks<'a, M>,
    msg_idx: Option<usize>,
    selection: Option<(Selection, usize)>,
) -> Element<'a, M> {
    let theme = theme.clone();
    super::markdown_rich::table_view(data, move |row, column, content, cell_width, alignment| {
        let font = if row == 0 {
            Font { weight: iced::font::Weight::Bold, ..chat_text_font() }
        } else {
            chat_text_font()
        };
        let spans = inline_spans(content, &theme, &links);
        let links = links.clone();
        let on_link = move |target| (links.open)(msg_idx, target);
        if let Some((selection, section)) = &selection {
            markdown_selection::fragment(
                selection.clone(),
                FragmentId { section: *section, row, column },
                spans,
                FragmentStyle {
                    size: MESSAGE_TEXT_SIZE,
                    color: Some(body_color),
                    font,
                    width: cell_width,
                    align: alignment.into(),
                },
                on_link,
            )
        } else {
            rich_text(spans)
                .size(MESSAGE_TEXT_SIZE)
                .color(body_color)
                .font(font)
                .width(cell_width)
                .align_x(alignment)
                .line_height(LineHeight::Relative(1.6))
                .wrapping(Wrapping::WordOrGlyph)
                .on_link_click(on_link)
                .into()
        }
    })
}
