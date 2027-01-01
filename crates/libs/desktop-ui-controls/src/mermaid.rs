//! Local preview of fenced Mermaid code. Keep the original code for copying and fallback.
use iced::widget::svg;
use iced::{Element, Length};
use std::cell::RefCell;
use std::collections::VecDeque;

struct Entry {
    source: String,
    dark: bool,
    handle: Option<svg::Handle>,
}

thread_local! {
    static CACHE: RefCell<VecDeque<Entry>> = const { RefCell::new(VecDeque::new()) };
}

pub fn is_mermaid(language: &str) -> bool {
    language.split_whitespace().next().is_some_and(|s| s.eq_ignore_ascii_case("mermaid"))
}

fn render(source: &str, dark: bool) -> Option<svg::Handle> {
    // Use the application's palette and fonts, ignoring source theme directives.
    let theme = if dark { mermaid_svg::Theme::dark() } else { mermaid_svg::Theme::default_theme() }
        .with_font("Arial, PingFang SC, Microsoft YaHei, Noto Sans CJK SC, sans-serif");
    let diagram = mermaid_svg::parse(source).ok()?;
    let svg = mermaid_svg::render_diagram_with(&diagram, &theme).ok()?;
    (svg.len() <= 1024 * 1024).then(|| svg::Handle::from_memory(svg.into_bytes()))
}

#[derive(Clone, Copy, Debug)]
pub enum ExportFormat {
    Svg,
    Png,
}

#[derive(Clone, Debug)]
pub struct Export {
    pub handle: svg::Handle,
    pub dark: bool,
    pub format: ExportFormat,
}

pub fn preview<'a, M: 'a>(
    language: Option<&str>,
    code: &str,
    dark: bool,
) -> Option<Element<'a, M>> {
    preview_with_handle(language, code, dark).map(|(view, _)| view)
}

pub fn preview_with_handle<'a, M: 'a>(
    language: Option<&str>,
    code: &str,
    dark: bool,
) -> Option<(Element<'a, M>, svg::Handle)> {
    if !language.is_some_and(is_mermaid) || code.len() > 16 * 1024 {
        return None;
    }
    let source = code.trim();
    if source.is_empty() || source.lines().count() > 256 {
        return None;
    }
    // Cache failures too, so incomplete or invalid input isn't retried every frame.
    let handle = CACHE.with_borrow_mut(|cache| {
        if let Some(index) = cache.iter().position(|e| e.dark == dark && e.source == source) {
            let entry = cache.remove(index)?;
            let handle = entry.handle.clone();
            cache.push_front(entry);
            return handle;
        }
        let handle = std::panic::catch_unwind(|| render(source, dark)).ok().flatten();
        if cache.len() >= 32 {
            cache.pop_back();
        }
        cache.push_front(Entry { source: source.to_owned(), dark, handle: handle.clone() });
        handle
    })?;
    Some((svg(handle.clone()).width(Length::Fill).height(Length::Shrink).into(), handle))
}

#[cfg(test)]
#[path = "mermaid_tests.rs"]
mod tests;
