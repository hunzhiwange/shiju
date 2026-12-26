use std::time::Duration;

use crate::app::components::system_settings_common::{primary_action_btn_style, settings_toggle};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::creation::{AiEvent, Event as CreationEvent, State};
use desktop_ui_controls::animated_switch::animated_switch;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer, widget::Tree};
use iced::keyboard::{self, Key, key::Named};
use iced::theme::palette;
use iced::time::Instant;
use iced::widget::{button, canvas, container, row, stack, text};
use iced::{
    Alignment, Border, Color, Element, Event, Font, Length, Point, Rectangle, Renderer, Shadow,
    Size, Theme, Vector, mouse, window,
};

pub(super) fn can_submit(app: &App) -> bool {
    let board = &app.task_board;
    let create = &board.create;
    if create.submitting
        || create.editing_handoff
        || create.project_path.is_none()
        || create.candidates_loading
        || create.candidates_error.is_some()
        || create.label_request.is_some()
        || create.module_request.is_some()
        || create.attachment_request.is_some()
    {
        return false;
    }
    let schedule_valid = create.schedule.as_ref().is_none_or(|schedule| {
        schedule.date.is_some()
            && chrono::NaiveTime::parse_from_str(schedule.time.trim(), "%H:%M").is_ok()
    });
    match &create.ai {
        Some(ai) => match &ai.preview {
            Some(preview) => {
                preview.can_confirm()
                    && schedule_valid
                    && (create.schedule.is_none() || preview.children.is_empty())
            }
            None => {
                ai.can_generate(&board.task_board_draft.description, &board.task_board_draft.prompt)
            }
        },
        None => !board.task_board_draft.description.trim().is_empty() && schedule_valid,
    }
}

pub(super) fn submit_message(create: &State) -> Message {
    let action = match &create.ai {
        None => TaskBoardMessage::CreateTaskSubmitted,
        Some(ai) => TaskBoardMessage::Creation(CreationEvent::Ai(if ai.preview.is_some() {
            AiEvent::Confirm
        } else {
            AiEvent::Generate
        })),
    };
    action.into()
}

pub(super) fn view(app: &App, i18n: I18n, can_submit: bool) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let enabled = !create.submitting;
    let continued = settings_toggle(!board.task_board_close_after_create)
        .label(i18n.__("继续创建"))
        .text_size(12)
        .width(Length::Shrink);
    let continued = if enabled {
        continued.on_toggle(|value| TaskBoardMessage::ToggleCloseAfterCreate(!value).into())
    } else {
        continued
    };
    let submit_label = i18n.__(if create.submitting {
        "保存中"
    } else if board.task_board_create_submit_success {
        "保存成功"
    } else if let Some(ai) = &create.ai {
        if ai.generation.is_some() {
            "正在生成草稿…"
        } else if ai.preview.is_some() {
            "确认创建"
        } else {
            "生成草稿"
        }
    } else if create.schedule.is_some() {
        "创建定时任务"
    } else if create.creating_subtask {
        "创建子任务"
    } else {
        "创建任务"
    });
    let submit = submit_button(submit_label, can_submit.then(|| submit_message(create)));
    let switch = creation_mode_button(i18n, create.ai.is_some(), enabled);
    let options = row![switch, continued].spacing(8).align_y(Alignment::Center).wrap();
    let actions =
        row![options, submit].spacing(8).align_y(Alignment::Center).wrap().align_x(Alignment::End);
    container(actions).align_right(Length::Fill).into()
}

fn creation_mode_button(i18n: I18n, agent: bool, enabled: bool) -> Element<'static, Message> {
    let label = i18n.__(if agent { "切换到手动" } else { "切换到智能体" });
    let icon = if agent { Icon::Pencil } else { Icon::Robot };
    animated_switch(
        label,
        icon,
        agent,
        enabled.then_some(
            TaskBoardMessage::Creation(CreationEvent::Ai(AiEvent::UseAgent(!agent))).into(),
        ),
    )
}

fn submit_button(label: &str, action: Option<Message>) -> Element<'_, Message> {
    let enabled = action.is_some();
    let shortcut = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    let keycap = container(
        row![text(shortcut).size(11), text("↵").size(12)].spacing(4).align_y(Alignment::Center),
    )
    .padding([2, 6])
    .style(move |theme: &Theme| {
        let ink = if enabled { Color::WHITE } else { theme.palette().text };
        container::Style {
            background: Some(ink.scale_alpha(if enabled { 0.14 } else { 0.045 }).into()),
            border: Border { radius: 5.0.into(), width: 1.0, color: ink.scale_alpha(0.20) },
            ..Default::default()
        }
    });
    let label =
        text(label).size(13).font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT });
    let submit = button(row![label, keycap].spacing(10).align_y(Alignment::Center))
        .padding([7, 10])
        .style(submit_style)
        .on_press_maybe(action);
    stack![submit, sweep(enabled)].into()
}

fn submit_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = primary_action_btn_style(theme, status);
    style.border = style.border.rounded(8);
    if let Some(iced::Background::Color(base)) = style.background
        && status != button::Status::Disabled
    {
        let bottom = palette::mix(base, Color::BLACK, 0.12);
        style.background = Some(iced::Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(0.0).add_stop(0.0, base).add_stop(1.0, bottom),
        )));
        style.border.width = 1.0;
        style.border.color = Color::WHITE.scale_alpha(0.18);
        if status != button::Status::Pressed {
            style.shadow = Shadow {
                color: bottom.scale_alpha(0.28),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 5.0,
            };
        }
    }
    style
}

pub(super) fn with_submit_shortcut<'a>(
    card: Element<'a, Message>,
    listen: bool,
    action: Option<Message>,
) -> Element<'a, Message> {
    stack![card, Element::new(SubmitShortcut { listen, action })].into()
}

struct SubmitShortcut {
    listen: bool,
    action: Option<Message>,
}

impl Widget<Message, Theme, Renderer> for SubmitShortcut {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if self.listen
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Enter),
                modifiers,
                repeat,
                ..
            }) = event
            && *modifiers == keyboard::Modifiers::COMMAND
        {
            shell.capture_event();
            if !repeat && let Some(action) = &self.action {
                shell.publish(action.clone());
            }
        }
    }
}

fn sweep(enabled: bool) -> Element<'static, Message> {
    canvas(Sweep { enabled }).width(Length::Fill).height(Length::Fill).into()
}

struct Sweep {
    enabled: bool,
}

#[derive(Default)]
struct SweepState {
    enabled: bool,
    hovered: bool,
    started: Option<Instant>,
    progress: f32,
}

impl canvas::Program<Message> for Sweep {
    type State = SweepState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return None };
        let hovered = cursor.is_over(bounds);
        if self.enabled && (!state.enabled || (hovered && !state.hovered)) {
            state.started = Some(*now);
        }
        state.enabled = self.enabled;
        state.hovered = hovered;
        if !self.enabled {
            state.started = None;
        }
        if let Some(started) = state.started {
            state.progress = (now.saturating_duration_since(started).as_secs_f32() / 0.58).min(1.0);
            if state.progress < 1.0 {
                return Some(canvas::Action::request_redraw_at(*now + Duration::from_millis(25)));
            }
            state.started = None;
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if !self.enabled || state.started.is_none() || bounds.width <= 16.0 {
            return Vec::new();
        }
        let span = bounds.width - 16.0;
        let tail = span * 0.48;
        let travel = 1.0 - (1.0 - state.progress).powi(2);
        let leading = 8.0 + (span + tail) * travel;
        let gradient = canvas::gradient::Linear::new(
            Point::new(leading - tail, 1.0),
            Point::new(leading, 1.0),
        )
        .add_stop(0.0, Color::TRANSPARENT)
        .add_stop(0.34, Color::WHITE.scale_alpha(0.16))
        .add_stop(0.68, Color::WHITE.scale_alpha(0.30))
        .add_stop(0.86, Color::WHITE.scale_alpha(0.65))
        .add_stop(1.0, Color::TRANSPARENT);
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::new(8.0, 1.0),
            Size::new(span, 1.2),
            canvas::Gradient::Linear(gradient),
        );
        vec![frame.into_geometry()]
    }
}
