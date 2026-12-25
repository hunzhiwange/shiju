use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::preview_settings;
use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::{
    FragmentId, FragmentStyle, Selection, SelectionMessage, fragment_with_layout, read_only_area,
};
use desktop_ui_controls::system_settings_common::settings_checkbox_style;
use iced::alignment::Horizontal;
use iced::widget::image::{Handle, Image};
use iced::widget::scrollable::Direction;
use iced::widget::text::{self as text_style, LineHeight, Span, Wrapping};
use iced::widget::{checkbox, column, container, markdown, rich_text, row, scrollable, span, text};
use iced::{ContentFit, Element, Font, Length, Pixels, Theme};
use pulldown_cmark::{Event, Options, Parser, Tag};

mod inline;

#[derive(Debug, Clone, Copy)]
pub struct TaskToggle {
    pub index: usize,
    pub checked: bool,
}

impl TaskToggle {
    // Resolve against the original Markdown, before inline tags are normalized.
    pub(crate) fn offset(self, source: &str) -> Option<usize> {
        let (done, range) = Parser::new_ext(source, MARKDOWN_OPTIONS)
            .into_offset_iter()
            .filter_map(|(event, range)| match event {
                Event::TaskListMarker(done) => Some((done, range)),
                _ => None,
            })
            .nth(self.index)?;
        let offset = range.end.checked_sub(2)?;
        (done != self.checked
            && matches!(source.get(offset..range.end), Some(" ]" | "x]" | "X]" | "\t]")))
        .then_some(offset)
    }

    pub(crate) fn marker(self) -> &'static str {
        if self.checked { "x" } else { " " }
    }

    pub fn apply(self, mut source: String) -> Option<String> {
        let offset = self.offset(&source)?;
        source.replace_range(offset..offset + 1, self.marker());
        Some(source)
    }
}

#[derive(Clone)]
enum PreviewAction {
    Link(markdown::Uri),
    LocalPath(String),
    Toggle(TaskToggle),
}

impl PreviewAction {
    fn link(self) -> markdown::Uri {
        match self {
            Self::Link(url) | Self::LocalPath(url) => url,
            Self::Toggle(_) => unreachable!("read-only preview has no toggle handler"),
        }
    }
}

use inline::{InlineMarkers, PreviewText, mark_inline_styles};
pub use inline::{InlineStyles, Script, inline_text};

const MARKDOWN_OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS)
    .union(Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS);

#[derive(Debug, Clone, Default)]
pub struct PreviewDocument {
    items: Vec<markdown::Item>,
    markers: Option<InlineMarkers>,
    image_urls: Vec<String>,
}

impl PreviewDocument {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn image_urls(&self) -> &[String] {
        &self.image_urls
    }
}

pub fn parse_preview(source: &str) -> PreviewDocument {
    let normalized = mark_inline_styles(source);
    let source = normalized.as_ref().map_or(source, |(source, _)| source.as_str());
    let items = markdown::parse(source).collect();
    let image_urls = image_urls(source);
    PreviewDocument { items, image_urls, markers: normalized.map(|(_, markers)| markers) }
}

fn image_urls(source: &str) -> Vec<String> {
    if !source.contains("![") {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    Parser::new_ext(source, MARKDOWN_OPTIONS)
        .filter_map(|event| {
            let Event::Start(Tag::Image { dest_url, .. }) = event else { return None };
            seen.insert(dest_url.clone()).then(|| dest_url.into_string())
        })
        .collect()
}

pub fn preview<'a>(
    document: &'a PreviewDocument,
    settings: impl Into<markdown::Settings>,
    image_handle: impl Fn(&str) -> Option<Handle> + 'a,
) -> Element<'a, markdown::Uri> {
    preview_content(
        &document.items,
        document.markers.as_ref(),
        settings,
        false,
        LineHeight::default(),
        image_handle,
        I18n::new(Default::default()),
        None,
        false,
    )
    .map(PreviewAction::link)
}

pub fn selectable_preview<'a, Message: SelectionMessage + 'a>(
    document: &'a PreviewDocument,
    source: impl Into<Cow<'a, str>>,
    theme: &Theme,
    paragraph_height: LineHeight,
    i18n: I18n,
    image_handle: impl Fn(&str) -> Option<Handle> + 'a,
    on_link: impl Fn(markdown::Uri) -> Message + 'a,
    on_path: impl Fn(String) -> Message + 'a,
    on_toggle: Option<impl Fn(TaskToggle) -> Message + 'a>,
) -> Element<'a, Message> {
    let selection = Selection::default();
    let body = preview_content(
        &document.items,
        document.markers.as_ref(),
        markdown::Settings::with_text_size(14, theme),
        theme.extended_palette().is_dark,
        paragraph_height,
        image_handle,
        i18n,
        Some(selection.clone()),
        on_toggle.is_some(),
    )
    .map(move |action| match action {
        PreviewAction::Link(url) => on_link(url),
        PreviewAction::LocalPath(path) => on_path(path),
        PreviewAction::Toggle(toggle) => {
            on_toggle.as_ref().map_or_else(Message::none, |send| send(toggle))
        }
    });
    read_only_area(body, selection, source, i18n, None)
}

pub fn selectable_markdown<'a, Message: SelectionMessage + 'a>(
    items: &'a [markdown::Item],
    source: &'a str,
    theme: &Theme,
    i18n: I18n,
    on_link: impl Fn(markdown::Uri) -> Message + 'a,
    on_path: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let selection = Selection::default();
    let body = preview_content(
        items,
        None,
        markdown::Settings::with_text_size(14, theme),
        theme.extended_palette().is_dark,
        LineHeight::default(),
        |_| None,
        i18n,
        Some(selection.clone()),
        false,
    )
    .map(move |action| match action {
        PreviewAction::LocalPath(path) => on_path(path),
        action => on_link(action.link()),
    });
    read_only_area(body, selection, source, i18n, None)
}

fn preview_content<'a>(
    items: &'a [markdown::Item],
    markers: Option<&'a InlineMarkers>,
    settings: impl Into<markdown::Settings>,
    dark: bool,
    paragraph_height: LineHeight,
    image_handle: impl Fn(&str) -> Option<Handle> + 'a,
    i18n: I18n,
    selection: Option<Selection>,
    editable: bool,
) -> Element<'a, PreviewAction> {
    markdown::view_with(
        items,
        preview_settings(settings),
        &PreviewViewer {
            dark,
            i18n,
            markers,
            paragraph_height,
            image_handle,
            selection,
            next_section: Cell::new(0),
            next_task: editable.then(|| Cell::new(0)),
        },
    )
}

fn render_spans<'a>(
    spans: Arc<[Span<'static, markdown::Uri>]>,
    size: Pixels,
    font: Font,
    line_height: LineHeight,
    wrapping: Wrapping,
    selection: Option<(Selection, FragmentId)>,
) -> Element<'a, markdown::Uri> {
    if let Some((selection, id)) = selection {
        return fragment_with_layout(
            selection,
            id,
            spans.to_vec(),
            FragmentStyle {
                size: size.0,
                color: None,
                font,
                width: Length::Shrink,
                align: text_style::Alignment::Default,
            },
            line_height,
            wrapping,
            std::convert::identity,
        );
    }
    rich_text(spans)
        .size(size)
        .font(font)
        .line_height(line_height)
        .wrapping(wrapping)
        .on_link_click(std::convert::identity)
        .into()
}

// Iced marks inline code with a highlight. Fenced code and images use separate views.
pub(super) fn link_inline_paths(
    spans: &mut Arc<[Span<'static, markdown::Uri>]>,
    style: markdown::Style,
) -> HashMap<String, String> {
    use desktop_ui_controls::selectable_text::markdown_links::LinkTarget;

    let mut paths = HashMap::new();
    for index in 0..spans.len() {
        let part = &spans[index];
        if part.highlight.is_none() || part.link.is_some() {
            continue;
        }
        let Some(path) = LinkTarget::inline_local_path(&part.text) else { continue };
        // Keep generated click targets distinct from author-supplied Markdown destinations.
        let mut key = format!("inline-path:{index}");
        while spans.iter().any(|span| span.link.as_ref() == Some(&key)) {
            key.push('_');
        }
        let part = &mut Arc::make_mut(spans)[index];
        part.highlight = None;
        part.padding = Default::default();
        part.color = Some(style.link_color);
        part.underline = true;
        part.link = Some(key.clone());
        paths.insert(key, path);
    }
    paths
}

struct PreviewViewer<'a, ResolveImage> {
    dark: bool,
    i18n: I18n,
    markers: Option<&'a InlineMarkers>,
    paragraph_height: LineHeight,
    image_handle: ResolveImage,
    selection: Option<Selection>,
    next_section: Cell<usize>,
    next_task: Option<Cell<usize>>,
}

impl<ResolveImage: Fn(&str) -> Option<Handle>> PreviewViewer<'_, ResolveImage> {
    fn text(&self, body: &markdown::Text, style: markdown::Style) -> PreviewText {
        PreviewText::new(body.spans(style), self.markers)
    }

    fn inline_view<'a>(
        &self,
        body: &markdown::Text,
        style: markdown::Style,
        size: Pixels,
        height: LineHeight,
    ) -> Element<'a, PreviewAction> {
        let mut text = self.text(body, style);
        let paths = link_inline_paths(&mut text.spans, style);
        text.view(size, height, self.next_fragment()).map(move |url| {
            if let Some(path) = paths.get(&url) {
                PreviewAction::LocalPath(path.clone())
            } else {
                PreviewAction::Link(url)
            }
        })
    }

    fn next_fragment(&self) -> Option<(Selection, FragmentId)> {
        let selection = self.selection.as_ref()?.clone();
        let section = self.next_section.get();
        self.next_section.set(section + 1);
        Some((selection, FragmentId { section, row: 0, column: 0 }))
    }

    fn task_list<'a>(
        &self,
        settings: markdown::Settings,
        start: Option<u64>,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, PreviewAction>
    where
        Self: 'a,
    {
        let size = settings.text_size;
        let numbering = start.map(|first| {
            let last = first.saturating_add(bullets.len().saturating_sub(1) as u64);
            let digits = last.max(1).ilog10() + 1;
            (first, size * (digits as f32 * 0.65 + 0.5))
        });
        let item_settings = markdown::Settings { spacing: settings.spacing * 0.6, ..settings };
        let lines = bullets.iter().enumerate().map(|(index, bullet)| {
            let (items, checked) = match bullet {
                markdown::Bullet::Point { items } => (items, None),
                markdown::Bullet::Task { items, done } => (items, Some(*done)),
            };
            let number: Option<Element<'a, PreviewAction>> = numbering.map(|(first, width)| {
                text(format!("{}.", first.saturating_add(index as u64)))
                    .size(size)
                    .line_height(self.paragraph_height)
                    .width(width)
                    .wrapping(Wrapping::None)
                    .align_x(Horizontal::Right)
                    .into()
            });
            let marker = checked.map(|is_checked| {
                let toggle = self.next_task.as_ref().map(|next| {
                    let index = next.get();
                    next.set(index + 1);
                    move |checked| PreviewAction::Toggle(TaskToggle { index, checked })
                });
                container(
                    checkbox(is_checked)
                        .size(size)
                        .on_toggle_maybe(toggle)
                        .style(settings_checkbox_style),
                )
                .center_y(self.paragraph_height.to_absolute(size))
                .into()
            });
            let marker = marker.or_else(|| {
                start
                    .is_none()
                    .then(|| text("•").size(size).line_height(self.paragraph_height).into())
            });
            row(number.into_iter().chain(marker))
                .push(markdown::view_with(items, item_settings, self))
                .spacing(settings.spacing)
                .into()
        });
        let indent = if start.is_none() { settings.spacing.0 } else { 0.0 };
        column(lines).padding([0.0, indent]).spacing(settings.spacing * 0.75).into()
    }
}

impl<'a, ResolveImage> markdown::Viewer<'a, PreviewAction> for PreviewViewer<'a, ResolveImage>
where
    ResolveImage: Fn(&str) -> Option<Handle> + 'a,
{
    fn on_link_click(url: markdown::Uri) -> PreviewAction {
        PreviewAction::Link(url)
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        body: &markdown::Text,
    ) -> Element<'a, PreviewAction> {
        self.inline_view(body, settings.style, settings.text_size, self.paragraph_height)
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        body: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, PreviewAction> {
        let size = match level {
            markdown::HeadingLevel::H1 => settings.h1_size,
            markdown::HeadingLevel::H2 => settings.h2_size,
            markdown::HeadingLevel::H3 => settings.h3_size,
            markdown::HeadingLevel::H4 => settings.h4_size,
            markdown::HeadingLevel::H5 => settings.h5_size,
            markdown::HeadingLevel::H6 => settings.h6_size,
        };
        let top = if index > 0 { settings.text_size / 2.0 } else { Pixels::ZERO };
        container(
            self.inline_view(body, settings.style, size, LineHeight::default()),
        )
        .padding(iced::padding::top(top))
        .into()
    }

    fn unordered_list(
        &self,
        settings: markdown::Settings,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, PreviewAction> {
        if bullets.iter().any(|bullet| matches!(bullet, markdown::Bullet::Task { .. })) {
            self.task_list(settings, None, bullets)
        } else {
            markdown::unordered_list(self, settings, bullets)
        }
    }

    fn ordered_list(
        &self,
        settings: markdown::Settings,
        start: u64,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, PreviewAction> {
        if bullets.iter().any(|bullet| matches!(bullet, markdown::Bullet::Task { .. })) {
            self.task_list(settings, Some(start), bullets)
        } else {
            markdown::ordered_list(self, settings, start, bullets)
        }
    }

    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        title: &'a str,
        alt: &markdown::Text,
    ) -> Element<'a, PreviewAction> {
        if let Some(handle) = (self.image_handle)(url) {
            let image =
                container(Image::new(handle).content_fit(ContentFit::Contain)).max_height(320);
            return iced::widget::mouse_area(image)
                .interaction(iced::mouse::Interaction::Pointer)
                .on_press(PreviewAction::Link(url.clone()))
                .into();
        }

        let mut label = self.text(alt, settings.style);
        if label.spans.iter().all(|span| span.text.trim().is_empty()) {
            let fallback = if title.trim().is_empty() { url.as_str() } else { title };
            label = PreviewText::new(Arc::from([span(fallback.to_owned())]), None);
        }
        for span in Arc::make_mut(&mut label.spans) {
            if !url.is_empty() {
                span.link = Some(url.clone());
                span.underline = true;
                span.color = Some(settings.style.link_color);
            }
        }
        container(
            label
                .view(settings.text_size, LineHeight::default(), self.next_fragment())
                .map(PreviewAction::Link),
        )
        .padding(settings.spacing.0)
        .class(<Theme as markdown::Catalog>::code_block())
        .into()
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, PreviewAction> {
        if let Some(diagram) = desktop_ui_controls::mermaid::preview(language, code, self.dark) {
            return container(column![
                desktop_ui_controls::code_copy::code_copy(code, self.i18n),
                diagram,
            ])
            .width(Length::Fill)
            .padding(settings.code_size / 4)
            .class(<Theme as markdown::Catalog>::code_block())
            .into();
        }
        let font = settings.style.code_block_font;
        let spans = if lines.is_empty() {
            vec![span(code.strip_suffix('\n').unwrap_or(code).to_owned())]
        } else {
            let mut spans = Vec::new();
            for (index, line) in lines.iter().enumerate() {
                if index > 0 {
                    spans.push(span("\n"));
                }
                spans.extend(line.spans(settings.style).iter().cloned());
            }
            for span in &mut spans {
                if let Some(span_font) = &mut span.font {
                    span_font.family = font.family;
                }
            }
            spans
        };
        let content = render_spans(
            spans.into(),
            settings.code_size,
            font,
            LineHeight::default(),
            Wrapping::None,
            self.next_fragment(),
        );
        let body = scrollable(container(content.map(PreviewAction::Link)).padding(settings.code_size))
            .direction(Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ));
        container(column![
            desktop_ui_controls::code_copy::code_copy(code, self.i18n),
            body,
        ])
        .width(Length::Fill)
        .padding(settings.code_size / 4)
        .class(<Theme as markdown::Catalog>::code_block())
        .into()
    }
}
