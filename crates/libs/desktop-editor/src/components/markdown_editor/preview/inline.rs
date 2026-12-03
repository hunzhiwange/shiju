use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use desktop_ui_controls::selectable_text::markdown_selection::{FragmentId, Selection};
use iced::widget::text::{LineHeight, Span, Wrapping};
use iced::widget::{container, markdown, pin, rich_text, stack};
use iced::{Color, Element, Font, Pixels};
use pulldown_cmark::{Event, Parser, TagEnd};

use super::{MARKDOWN_OPTIONS, render_spans};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineTag {
    Underline,
    Superscript,
    Subscript,
    Span(Option<u32>),
}

#[derive(Debug, Clone, Copy)]
enum Boundary {
    Open(InlineTag),
    Close(InlineTag),
}

const MARKER_RANGES: [RangeInclusive<char>; 3] =
    ['\u{e000}'..='\u{f8ff}', '\u{f0000}'..='\u{ffffd}', '\u{100000}'..='\u{10fffd}'];

#[derive(Debug, Clone)]
pub(super) struct InlineMarkers(HashMap<char, Boundary>);

type RichSpan = Span<'static, markdown::Uri>;

fn inline_boundary(html: &str) -> Option<Boundary> {
    let boundary = match html {
        "<u>" => Boundary::Open(InlineTag::Underline),
        "</u>" => Boundary::Close(InlineTag::Underline),
        "<sup>" => Boundary::Open(InlineTag::Superscript),
        "</sup>" => Boundary::Close(InlineTag::Superscript),
        "<sub>" => Boundary::Open(InlineTag::Subscript),
        "</sub>" => Boundary::Close(InlineTag::Subscript),
        "</span>" => Boundary::Close(InlineTag::Span(None)),
        _ => {
            let rest = html.strip_prefix("<span")?;
            if html.ends_with("/>")
                || !rest.starts_with(|ch: char| ch == '>' || ch.is_ascii_whitespace())
            {
                return None;
            }
            // 跟踪其他 span 的嵌套边界，但只给严格匹配的十六进制颜色生成标记。
            let color = html
                .strip_prefix("<span style=\"color:#")
                .and_then(|value| value.strip_suffix("\">"))
                .filter(|value| {
                    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
                .and_then(|value| u32::from_str_radix(value, 16).ok());
            Boundary::Open(InlineTag::Span(color))
        }
    };
    Some(boundary)
}

fn same_tag_kind(left: InlineTag, right: InlineTag) -> bool {
    std::mem::discriminant(&left) == std::mem::discriminant(&right)
}

pub(super) fn mark_inline_styles(source: &str) -> Option<(String, InlineMarkers)> {
    if !["</u>", "</sup>", "</sub>", "</span>"].iter().any(|tag| source.contains(*tag)) {
        return None;
    }

    // 转换解析器识别的成对行内标签，保留代码、转义文本和其他 HTML 的原有行为。
    let mut openings = Vec::new();
    let mut boundaries: Vec<(Range<usize>, Boundary)> = Vec::new();
    let mut used_markers = HashSet::new();
    for (event, range) in Parser::new_ext(source, MARKDOWN_OPTIONS).into_offset_iter() {
        match event {
            Event::InlineHtml(html) => match inline_boundary(html.as_ref()) {
                Some(Boundary::Open(tag)) => openings.push((range, tag)),
                Some(Boundary::Close(tag))
                    if openings.last().is_some_and(|(_, open)| same_tag_kind(*open, tag)) =>
                {
                    if let Some((opening, open)) = openings.pop()
                        && open != InlineTag::Span(None)
                    {
                        boundaries.extend([
                            (opening, Boundary::Open(open)),
                            (range, Boundary::Close(tag)),
                        ]);
                    }
                }
                _ => {}
            },
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::TableCell | TagEnd::Item,
            ) => {
                openings.clear();
            }
            Event::Text(value) | Event::Code(value) => {
                used_markers.extend(
                    value.chars().filter(|ch| MARKER_RANGES.iter().any(|range| range.contains(ch))),
                );
            }
            _ => {}
        }
    }
    if boundaries.is_empty() {
        return None;
    }

    // 用文档里没有出现的字符传递边界。实体保留邻接处的 Markdown 标点语义。
    let mut available = MARKER_RANGES.into_iter().flatten().filter(|ch| !used_markers.contains(ch));
    let mut markers = HashMap::with_capacity(boundaries.len());
    let mut normalized = String::with_capacity(source.len());
    let mut offset = 0;
    boundaries.sort_unstable_by_key(|(range, _)| range.start);
    for (range, boundary) in boundaries {
        let marker = available.next()?;
        markers.insert(marker, boundary);
        normalized.push_str(&source[offset..range.start]);
        normalized.push_str(&format!("&#{};", marker as u32));
        offset = range.end;
    }
    normalized.push_str(&source[offset..]);
    Some((normalized, InlineMarkers(markers)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Super,
    Sub,
}

pub(super) struct PreviewText {
    pub(super) spans: Arc<[RichSpan]>,
    scripts: Vec<Option<Script>>,
}

impl PreviewText {
    pub(super) fn new(spans: Arc<[RichSpan]>, markers: Option<&InlineMarkers>) -> Self {
        let Some(markers) = markers.filter(|markers| {
            spans.iter().any(|span| span.text.contains(|ch| markers.0.contains_key(&ch)))
        }) else {
            return Self { spans, scripts: Vec::new() };
        };

        let mut fragments = Vec::with_capacity(spans.len());
        let mut active = Vec::new();
        for original in spans.iter() {
            let mut offset = 0;
            for (index, marker) in original.text.char_indices() {
                let Some(boundary) = markers.0.get(&marker) else { continue };
                if index > offset {
                    fragments.push(styled_fragment(original, offset..index, &active));
                }
                match *boundary {
                    Boundary::Open(tag) => active.push(tag),
                    Boundary::Close(tag)
                        if active.last().is_some_and(|open| same_tag_kind(*open, tag)) =>
                    {
                        active.pop();
                    }
                    Boundary::Close(_) => {}
                }
                offset = index + marker.len_utf8();
            }
            if offset < original.text.len() {
                fragments.push(styled_fragment(original, offset..original.text.len(), &active));
            }
        }
        let (spans, scripts): (Vec<_>, Vec<_>) = fragments.into_iter().unzip();
        Self { spans: spans.into(), scripts }
    }

    pub(super) fn view<'a>(
        mut self,
        size: Pixels,
        selection: Option<(Selection, FragmentId)>,
    ) -> Element<'a, markdown::Uri> {
        let has_super = self.scripts.contains(&Some(Script::Super));
        let has_sub = self.scripts.contains(&Some(Script::Sub));
        if !has_super && !has_sub {
            return render_spans(
                self.spans,
                size,
                Font::DEFAULT,
                LineHeight::default(),
                Wrapping::WordOrGlyph,
                selection,
            );
        }

        let line_height = size * 1.5;
        for (span, script) in Arc::make_mut(&mut self.spans).iter_mut().zip(&self.scripts) {
            if script.is_some() {
                span.size = Some(size * 0.74);
                span.line_height = Some(line_height.into());
            }
        }

        // Iced spans share a baseline. Give every layer the same text metrics: the Stack
        // uses the base's measured width, which cosmic-text can re-wrap without moving breaks.
        // The base provides one continuous selection across regular text and scripts.
        let raise = if has_super { size.0 * 0.26 } else { 0.0 };
        let lower = if has_sub { size.0 * 0.16 } else { 0.0 };
        let selectable = selection.is_some();
        let base = if selectable {
            render_spans(
                self.layer_spans(None, true).into(),
                size,
                Font::DEFAULT,
                line_height.into(),
                Wrapping::WordOrGlyph,
                selection,
            )
        } else {
            self.layer(None, size, line_height, true)
        };
        let base = container(base).padding(iced::padding::top(raise).bottom(lower));
        let mut layers = stack![base];
        if has_super {
            layers =
                layers.push(pin(self.layer(Some(Script::Super), size, line_height, !selectable)));
        }
        if has_sub {
            layers = layers.push(
                pin(self.layer(Some(Script::Sub), size, line_height, !selectable)).y(raise + lower),
            );
        }
        layers.into()
    }

    fn layer<'a>(
        &self,
        visible: Option<Script>,
        size: Pixels,
        line_height: Pixels,
        interactive: bool,
    ) -> Element<'a, markdown::Uri> {
        let spans = self.layer_spans(visible, false);
        let has_link = interactive && spans.iter().any(|span| span.link.is_some());
        let text =
            rich_text(spans).size(size).line_height(line_height).wrapping(Wrapping::WordOrGlyph);
        if has_link { text.on_link_click(std::convert::identity).into() } else { text.into() }
    }

    fn layer_spans(&self, visible: Option<Script>, keep_links: bool) -> Vec<RichSpan> {
        self.spans
            .iter()
            .cloned()
            .zip(&self.scripts)
            .map(|(mut span, &script)| {
                if script != visible {
                    span.color = Some(Color::TRANSPARENT);
                    if !keep_links {
                        span.link = None;
                    }
                    span.highlight = None;
                    span.underline = false;
                    span.strikethrough = false;
                }
                span
            })
            .collect()
    }
}

fn styled_fragment(
    original: &RichSpan,
    range: Range<usize>,
    active: &[InlineTag],
) -> (RichSpan, Option<Script>) {
    let mut span = original.clone();
    span.text = original.text[range].to_owned().into();
    span.underline |= active.contains(&InlineTag::Underline);
    if let Some(rgb) = active.iter().rev().find_map(|tag| match tag {
        InlineTag::Span(rgb) => *rgb,
        _ => None,
    }) {
        let [_, red, green, blue] = rgb.to_be_bytes();
        span.color = Some(Color::from_rgb8(red, green, blue));
        span.underline |= span.link.is_some();
    }
    let script = active.iter().rev().find_map(|tag| match tag {
        InlineTag::Superscript => Some(Script::Super),
        InlineTag::Subscript => Some(Script::Sub),
        InlineTag::Underline | InlineTag::Span(_) => None,
    });
    (span, script)
}
