use std::collections::HashMap;

use iced::widget::{
    Id, Space, button, column, container, mouse_area, opaque, row, scrollable, stack,
};
use iced::widget::{text, text_input};
use iced::{Background, Color, Element, Length, Theme};

use crate::message::SearchMessage;
type Message = SearchMessage;

mod keyboard;
mod result_scroll;
pub use result_scroll::{reset_scroll, reveal_result};

pub struct ViewData<'a> {
    pub search_text: &'a str,
    pub files: &'a [String],
    pub projects: Vec<&'a str>,
    pub sessions: Vec<SessionSearchMatch>,
    pub selected_result: Option<usize>,
    pub labels: [&'static str; 5],
}

pub struct CachedViewData<'a> {
    pub search_text: &'a str,
    pub files: &'a [String],
    pub projects: &'a [String],
    pub sessions: &'a [SessionSearchMatch],
    pub selected_result: Option<usize>,
    pub labels: [&'static str; 5],
}

impl ViewData<'_> {
    pub fn result_count(&self) -> usize {
        if self.search_text.trim().is_empty() {
            return 0;
        }
        self.files.len() + self.projects.len() + self.sessions.len()
    }

    pub fn selected_message(&self) -> Option<Message> {
        let index = self.selected_result.filter(|&index| index < self.result_count())?;
        if let Some(file) = self.files.get(index) {
            return Some(Message::SelectFile(file.clone()));
        }
        let index = index - self.files.len();
        if let Some(project) = self.projects.get(index) {
            return Some(Message::SelectProject((*project).to_owned()));
        }
        self.sessions
            .get(index - self.projects.len())
            .map(|session| Message::SelectSession(session.id.clone()))
    }
}

impl CachedViewData<'_> {
    pub fn result_count(&self) -> usize {
        if self.search_text.trim().is_empty() {
            return 0;
        }
        self.files.len() + self.projects.len() + self.sessions.len()
    }

    pub fn selected_message(&self) -> Option<Message> {
        let index = self.selected_result.filter(|&index| index < self.result_count())?;
        if let Some(file) = self.files.get(index) {
            return Some(Message::SelectFile(file.clone()));
        }
        let index = index - self.files.len();
        if let Some(project) = self.projects.get(index) {
            return Some(Message::SelectProject(project.clone()));
        }
        self.sessions
            .get(index - self.projects.len())
            .map(|session| Message::SelectSession(session.id.clone()))
    }
}

const SEARCH_PANEL_SCROLLBAR_WIDTH: f32 = 4.0;
const SEARCH_PANEL_SCROLLBAR_GUTTER: f32 = 12.0;

pub fn input_id() -> Id {
    Id::new("global_search_input")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSearchMatch {
    pub id: String,
    pub title: String,
    pub preview: Option<String>,
    pub directory: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SearchResultsCache {
    projects_query: String,
    projects_version: u64,
    projects_valid: bool,
    projects: Vec<String>,
    sessions_query: String,
    sessions_version: u64,
    sessions_valid: bool,
    sessions: Vec<SessionSearchMatch>,
    project_recomputes: u64,
    session_recomputes: u64,
}

impl SearchResultsCache {
    pub fn invalidate(&mut self) {
        self.invalidate_projects();
        self.invalidate_sessions();
    }

    pub fn invalidate_projects(&mut self) {
        self.projects_valid = false;
        self.projects_query.clear();
        self.projects.clear();
    }

    pub fn invalidate_sessions(&mut self) {
        self.sessions_valid = false;
        self.sessions_query.clear();
        self.sessions.clear();
    }

    pub fn refresh_projects(
        &mut self,
        query: &str,
        projects_version: u64,
        projects: &[String],
    ) -> bool {
        let needle = query.trim().to_ascii_lowercase();
        if self.projects_valid
            && self.projects_version == projects_version
            && self.projects_query == needle
        {
            return false;
        }
        self.projects_query = needle;
        self.projects_version = projects_version;
        self.projects_valid = true;
        if self.projects_query.is_empty() {
            self.projects.clear();
            return true;
        }
        self.projects = matching_projects_with_needle(projects, &self.projects_query)
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.project_recomputes = self.project_recomputes.wrapping_add(1);
        true
    }

    pub fn refresh_sessions(
        &mut self,
        query: &str,
        sessions_version: u64,
        sessions: &[session_info::Info],
        previews: &HashMap<String, String>,
        title: impl Fn(&session_info::Info) -> String,
    ) -> bool {
        let needle = query.trim().to_ascii_lowercase();
        if self.sessions_valid
            && self.sessions_version == sessions_version
            && self.sessions_query == needle
        {
            return false;
        }
        self.sessions_query = needle;
        self.sessions_version = sessions_version;
        self.sessions_valid = true;
        if self.sessions_query.is_empty() {
            self.sessions.clear();
            return true;
        }
        self.sessions =
            matching_sessions_with_needle(sessions, previews, title, &self.sessions_query);
        self.session_recomputes = self.session_recomputes.wrapping_add(1);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn refresh(
        &mut self,
        query: &str,
        projects_version: u64,
        projects: &[String],
        sessions_version: u64,
        sessions: &[session_info::Info],
        previews: &HashMap<String, String>,
        title: impl Fn(&session_info::Info) -> String,
    ) -> bool {
        let updated_projects = self.refresh_projects(query, projects_version, projects);
        let updated_sessions =
            self.refresh_sessions(query, sessions_version, sessions, previews, title);
        updated_projects || updated_sessions
    }

    pub fn projects(&self) -> &[String] {
        &self.projects
    }

    pub fn project_refs(&self) -> Vec<&str> {
        self.projects.iter().map(String::as_str).collect()
    }

    pub fn sessions(&self) -> &[SessionSearchMatch] {
        &self.sessions
    }

    pub fn project_recompute_count(&self) -> u64 {
        self.project_recomputes
    }

    pub fn session_recompute_count(&self) -> u64 {
        self.session_recomputes
    }
}

pub(super) fn result_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    selected: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let colors = match status {
        _ if selected => palette.primary.weak,
        iced::widget::button::Status::Hovered => palette.background.weak,
        iced::widget::button::Status::Pressed => palette.background.strong,
        _ => palette.background.base,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(colors.color)),
        text_color: colors.text,
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
        ..Default::default()
    }
}

fn result_button<'a>(
    content: impl Into<Element<'a, Message>>,
    action: Message,
    index: usize,
    selected: Option<usize>,
) -> Element<'a, Message> {
    container(
        button(content).width(Length::Fill).on_press(action).style(move |theme, status| {
            result_button_style(theme, status, selected == Some(index))
        }),
    )
    .id(result_scroll::row_id(index))
    .into()
}

pub(super) fn search_input_style(
    theme: &Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let palette = theme.extended_palette();
    let is_focused = matches!(status, iced::widget::text_input::Status::Focused { .. });
    let is_hovered = matches!(status, iced::widget::text_input::Status::Hovered)
        || matches!(status, iced::widget::text_input::Status::Focused { is_hovered: true });
    let border_color = if is_focused {
        palette.primary.base.color
    } else if is_hovered {
        palette.background.strong.color
    } else {
        palette.background.weak.color
    };

    iced::widget::text_input::Style {
        background: Background::Color(palette.background.base.color),
        border: iced::Border { width: 1.0, color: border_color, radius: 8.0.into() },
        icon: palette.background.base.text.scale_alpha(0.65),
        placeholder: palette.background.strong.text.scale_alpha(0.70),
        value: palette.background.base.text,
        selection: palette.primary.base.color.scale_alpha(0.30),
    }
}

pub fn contains_ascii_lower(haystack: &str, needle_lower: &str) -> bool {
    let needle = needle_lower.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.iter().any(u8::is_ascii_uppercase) {
        return false;
    }
    let haystack = haystack.as_bytes();
    if haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len();
    for start in 0..=limit {
        if haystack[start].to_ascii_lowercase() != first {
            continue;
        }
        let mut matched = true;
        for offset in 1..needle.len() {
            if haystack[start + offset].to_ascii_lowercase() != needle[offset] {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

fn matching_projects_with_needle<'a>(projects: &'a [String], needle: &str) -> Vec<&'a str> {
    if needle.is_empty() {
        return Vec::new();
    }
    projects
        .iter()
        .filter(|path| contains_ascii_lower(path, needle))
        .take(8)
        .map(String::as_str)
        .collect()
}

pub fn matching_projects<'a>(projects: &'a [String], query: &str) -> Vec<&'a str> {
    let needle = query.trim().to_ascii_lowercase();
    matching_projects_with_needle(projects, &needle)
}

fn matching_sessions_with_needle(
    sessions: &[session_info::Info],
    previews: &HashMap<String, String>,
    title: impl Fn(&session_info::Info) -> String,
    needle: &str,
) -> Vec<SessionSearchMatch> {
    if needle.is_empty() {
        return Vec::new();
    }

    sessions
        .iter()
        .filter(|session| session.is_user_navigable())
        .filter_map(|session| {
            let preview = previews.get(&session.id).map(String::as_str).unwrap_or_default();
            let resolved_title = if contains_ascii_lower(&session.title, needle)
                || contains_ascii_lower(preview, needle)
                || contains_ascii_lower(&session.directory, needle)
                || contains_ascii_lower(&session.id, needle)
            {
                title(session)
            } else {
                let computed = title(session);
                if !contains_ascii_lower(&computed, needle) {
                    return None;
                }
                computed
            };
            Some(SessionSearchMatch {
                id: session.id.clone(),
                title: resolved_title,
                preview: previews.get(&session.id).cloned(),
                directory: session.directory.clone(),
            })
        })
        .take(8)
        .collect()
}

pub fn matching_sessions(
    sessions: &[session_info::Info],
    previews: &HashMap<String, String>,
    title: impl Fn(&session_info::Info) -> String,
    query: &str,
) -> Vec<SessionSearchMatch> {
    let needle = query.trim().to_ascii_lowercase();
    matching_sessions_with_needle(sessions, previews, title, &needle)
}

fn overlay_shell<'a>(
    search_text: &'a str,
    labels: [&'static str; 5],
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let close = Message::Toggle(false);
    let input = text_input(labels[0], search_text)
        .id(input_id())
        .on_input(Message::InputChanged)
        .on_submit(Message::SelectCurrent)
        .padding([8, 10])
        .size(14)
        .style(search_input_style);

    let close_btn = button(text(labels[1]).size(12))
        .on_press(close.clone())
        .padding([8, 12])
        .style(|theme: &Theme, status| {
            let palette = theme.extended_palette();
            let background = match status {
                iced::widget::button::Status::Hovered => palette.background.weak.color,
                iced::widget::button::Status::Pressed => palette.background.strong.color,
                _ => palette.background.base.color,
            };
            iced::widget::button::Style {
                background: Some(Background::Color(background)),
                text_color: palette.background.base.text,
                border: iced::Border {
                    width: 1.0,
                    color: palette.background.strong.color,
                    radius: 8.0.into(),
                },
                ..Default::default()
            }
        });

    let card = container(
        column![row![input, close_btn].spacing(8).align_y(iced::Alignment::Center), body]
            .spacing(10),
    )
    .width(Length::Fixed(680.0))
    .height(Length::Fixed(460.0))
    .padding(14)
    .style(|theme: &Theme| {
        let palette = theme.extended_palette();
        container::Style {
            background: Some(Background::Color(palette.background.base.color)),
            text_color: Some(palette.background.base.text),
            border: iced::Border {
                width: 1.0,
                color: palette.background.strong.color,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    });

    let scrim = opaque(
        mouse_area(container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| {
            container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                ..Default::default()
            }
        }))
        .on_press(close),
    );

    let modal: Element<'_, Message> = container(mouse_area(card).on_press(Message::Ignore))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .padding(iced::Padding::default().top(54).right(0).bottom(0).left(0))
        .into();

    stack![scrim, modal, Element::new(keyboard::Arrows)].into()
}

pub fn overlay<'a>(app: ViewData<'a>) -> Element<'a, Message> {
    let search_text = app.search_text;
    let labels = app.labels;
    overlay_shell(search_text, labels, view(app))
}

pub fn overlay_cached<'a>(app: CachedViewData<'a>) -> Element<'a, Message> {
    let search_text = app.search_text;
    let labels = app.labels;
    overlay_shell(search_text, labels, view_cached(app))
}

fn render_results_view<'a>(
    search_text: &'a str,
    files: &'a [String],
    projects: impl ExactSizeIterator<Item = &'a str>,
    sessions: impl ExactSizeIterator<Item = &'a SessionSearchMatch>,
    selected_result: Option<usize>,
    labels: [&'static str; 5],
) -> Element<'a, Message> {
    if search_text.trim().is_empty() {
        return container(Space::new().height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let mut content = column![].spacing(8);

    if !files.is_empty() {
        content = content.push(text(labels[2]));

        for (index, path) in files.iter().enumerate() {
            content = content.push(result_button(
                text(path.clone()),
                Message::SelectFile(path.clone()),
                index,
                selected_result,
            ));
        }
    }

    let project_len = projects.len();
    let session_start = files.len() + project_len;

    if project_len > 0 {
        content = content.push(text(labels[3]));

        for (index, path) in projects.enumerate() {
            content = content.push(result_button(
                text(path),
                Message::SelectProject(path.to_owned()),
                files.len() + index,
                selected_result,
            ));
        }
    }

    if sessions.len() > 0 {
        content = content.push(text(labels[4]));

        for (index, session) in sessions.enumerate() {
            let mut label = column![text(session.title.clone())].spacing(2);
            if let Some(preview) =
                session.preview.as_deref().filter(|value| !value.trim().is_empty())
            {
                label = label.push(text(preview.to_owned()).size(12));
            }
            if !session.directory.trim().is_empty() {
                label = label.push(text(session.directory.clone()).size(11));
            }

            content = content.push(result_button(
                label,
                Message::SelectSession(session.id.clone()),
                session_start + index,
                selected_result,
            ));
        }
    }

    scrollable(container(content).width(Length::Fill).padding(iced::Padding::default().right(4.0)))
        .id(result_scroll::scroll_id())
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(SEARCH_PANEL_SCROLLBAR_WIDTH)
                .scroller_width(SEARCH_PANEL_SCROLLBAR_WIDTH)
                .spacing(SEARCH_PANEL_SCROLLBAR_GUTTER - SEARCH_PANEL_SCROLLBAR_WIDTH),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view<'a>(app: ViewData<'a>) -> Element<'a, Message> {
    if app.search_text.trim().is_empty() {
        return container(Space::new().height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let mut content = column![].spacing(8);

    let files = app.files;

    if !files.is_empty() {
        content = content.push(text(app.labels[2]));

        for (index, path) in files.iter().enumerate() {
            content = content.push(result_button(
                text(path.clone()),
                Message::SelectFile(path.clone()),
                index,
                app.selected_result,
            ));
        }
    }

    let projects = app.projects;
    let session_start = files.len() + projects.len();

    if !projects.is_empty() {
        content = content.push(text(app.labels[3]));

        for (index, path) in projects.into_iter().enumerate() {
            content = content.push(result_button(
                text(path),
                Message::SelectProject(path.to_owned()),
                files.len() + index,
                app.selected_result,
            ));
        }
    }

    let sessions = app.sessions;

    if !sessions.is_empty() {
        content = content.push(text(app.labels[4]));

        for (index, session) in sessions.into_iter().enumerate() {
            let mut label = column![text(session.title.clone())].spacing(2);
            if let Some(preview) = session.preview.filter(|value| !value.trim().is_empty()) {
                label = label.push(text(preview).size(12));
            }
            if !session.directory.trim().is_empty() {
                label = label.push(text(session.directory).size(11));
            }

            content = content.push(result_button(
                label,
                Message::SelectSession(session.id),
                session_start + index,
                app.selected_result,
            ));
        }
    }

    scrollable(container(content).width(Length::Fill).padding(iced::Padding::default().right(4.0)))
        .id(result_scroll::scroll_id())
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(SEARCH_PANEL_SCROLLBAR_WIDTH)
                .scroller_width(SEARCH_PANEL_SCROLLBAR_WIDTH)
                .spacing(SEARCH_PANEL_SCROLLBAR_GUTTER - SEARCH_PANEL_SCROLLBAR_WIDTH),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_cached<'a>(app: CachedViewData<'a>) -> Element<'a, Message> {
    render_results_view(
        app.search_text,
        app.files,
        app.projects.iter().map(String::as_str),
        app.sessions.iter(),
        app.selected_result,
        app.labels,
    )
}
