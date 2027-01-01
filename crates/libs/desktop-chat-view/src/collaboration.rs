//! Chat and Workbench own expansion and resolve actions against the live projection.
mod layout;
#[cfg(test)]
#[path = "collaboration/layout_tests.rs"]
mod layout_tests;
#[cfg(test)]
#[path = "collaboration/view_tests.rs"]
mod view_tests;

use desktop_i18n::{I18n, chat};
use iced::advanced::text::{Paragraph, Renderer as _};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout as geometry, mouse, renderer, text,
    widget,
};
use iced::{
    Border, Element, Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard,
};
use session_ui_types::CollaborationView;
use vw_api_session::{
    CollaborationAction as Action, CollaborationAttempt as Attempt, CollaborationPhase as Phase,
    CollaborationStatus as Status,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeId {
    pub step: String,
    pub attempt: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Details(NodeId),
    Evidence(NodeId),
    Summary,
    Stop,
    Expand(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphAction {
    pub run_id: String,
    pub target: Target,
}

/// Only explicit reports. Execution success alone does not imply readiness.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Report {
    AwaitingApproval,
    Unverified,
    Verified,
    Accepted,
    ReadyToTry,
}

impl Report {
    fn label(self, i: I18n) -> &'static str {
        match self {
            Self::AwaitingApproval => i.__("待审批"),
            Self::Unverified => chat::collaboration_status(i, "unverified"),
            Self::Verified => chat::collaboration_status(i, "verified"),
            Self::Accepted => chat::collaboration_status(i, "delivery_accepted"),
            Self::ReadyToTry => chat::collaboration_status(i, "ready_to_try"),
        }
    }
}

#[derive(Default)]
pub struct Facts {
    /// Host can expand the already public node summary locally.
    pub public_report: bool,
    pub display_name: Option<String>,
    pub report: Option<Report>,
}

fn failed(status: Status) -> bool {
    matches!(status, Status::Failed | Status::Blocked | Status::Interrupted)
}

fn badge(i: I18n, s: Status) -> String {
    let (symbol, code) = match s {
        Status::Accepted => ("◇", "accepted"),
        Status::Queued => return format!("○ {}", i.__("待执行")),
        Status::Running => ("▶", "running"),
        Status::Returned => ("↩", "returned"),
        Status::Succeeded => ("●", "succeeded"),
        Status::Failed => ("×", "failed"),
        Status::Blocked => ("!", "blocked"),
        Status::Cancelled => ("■", "cancelled"),
        Status::Interrupted => ("Ⅱ", "interrupted"),
    };
    format!("{symbol} {}", chat::collaboration_status(i, code))
}

fn append_report(label: &mut String, i: I18n, report: Option<Report>) {
    if let Some(report) = report {
        label.push_str(" · ");
        label.push_str(report.label(i));
    }
}

fn append_error(label: &mut String, i: I18n, error: Option<vw_api_session::CollaborationError>) {
    if let Some(error) = error {
        label.push('\n');
        label.push_str(&desktop_i18n::input::collaboration_feedback(
            i,
            &session_ui_types::collaboration_error_code(error),
        ));
    }
}

fn phase_label(i: I18n, phase: Phase, attempt: u64) -> &'static str {
    match phase {
        Phase::Plan => i.__("主会话规划"),
        Phase::Delegate => i.__("委派"),
        Phase::Review if attempt > 1 => i.__("复审"),
        Phase::Review => i.__("审查"),
        Phase::Revise => i.__("修订"),
        Phase::Implement => i.__("实现"),
        Phase::Verify => i.__("验证"),
        Phase::Summarize => i.__("汇总"),
    }
}

pub fn plan_summary(i: I18n, n: &Attempt) -> Option<String> {
    if n.phase != Phase::Plan || n.plan.is_empty() {
        return None;
    }
    let mut summary = i.__("主会话规划").to_owned();
    for (index, step) in n.plan.iter().enumerate() {
        let phase = phase_label(i, step.phase, step.key.attempt);
        let agent = session_ui_types::collaboration_line(&step.agent_key);
        summary.push_str(&format!("\n{}. {phase} · {agent}", index + 1));
    }
    Some(summary)
}

fn node_label(i: I18n, n: &Attempt, facts: &Facts) -> String {
    let phase = phase_label(i, n.phase, n.attempt);
    let role = facts.display_name.as_deref().unwrap_or(&n.agent_key);
    let title = chat::collaboration_attempt(i, role, n.attempt, "");
    let mut label = format!("♙ {title}\n{phase} · {} · v{}", badge(i, n.status), n.version);
    if let Some(code) = session_ui_types::collaboration_step_label(n) {
        label.push_str(&format!(" · {}", chat::collaboration_status(i, code)));
    } else {
        append_report(
            &mut label,
            i,
            facts.report.filter(|r| match r {
                Report::AwaitingApproval | Report::ReadyToTry => false,
                Report::Accepted | Report::Verified => {
                    n.status == Status::Succeeded
                        && n.phase == Phase::Verify
                        && n.evidence_refs.iter().any(|r| !r.trim().is_empty())
                }
                Report::Unverified => true,
            }),
        );
    }
    append_error(&mut label, i, n.error);
    if !n.summary.trim().is_empty() {
        label.push_str(&format!("\n{}", session_ui_types::collaboration_line(&n.summary)));
    }
    let model = n.actual_model.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("—");
    label.push_str(&format!(
        "\n{} · {}",
        i.__("实际模型"),
        session_ui_types::collaboration_line(model)
    ));
    label
}

#[derive(Clone)]
pub struct Graph {
    run_id: String,
    size: Size,
    parts: Vec<layout::Part>,
    edges: Vec<Vec<Point>>,
}

fn paragraph(content: &str, width: f32) -> text::Text<&str> {
    text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: 13.0.into(),
        line_height: text::LineHeight::Relative(1.45),
        font: Font::DEFAULT,
        align_x: text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
    }
}

impl Graph {
    /// Pass the host content width. facts(None) describes the run,
    /// facts(Some(node)) describes that exact attempt.
    pub fn new(
        view: &CollaborationView,
        i: I18n,
        width: f32,
        expanded: bool,
        facts: impl Fn(Option<&Attempt>) -> Facts,
    ) -> Self {
        Self::build(view, i, width.max(0.), expanded, facts, |s, w| {
            <Renderer as text::Renderer>::Paragraph::with_text(paragraph(s, w)).min_height()
        })
    }
    pub fn height(&self) -> f32 {
        self.size.height
    }
    pub fn element(self) -> Element<'static, GraphAction> {
        Element::new(self)
    }
}

#[derive(Default)]
struct Focus(bool);
impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.0
    }
    fn focus(&mut self) {
        self.0 = true;
    }
    fn unfocus(&mut self) {
        self.0 = false;
    }
}

#[derive(Default)]
struct State {
    focused: Option<widget::Id>,
    pressed: Option<widget::Id>,
}

impl Graph {
    fn id(&self, target: &Target) -> widget::Id {
        let key = match target {
            Target::Expand(_) => "expand".into(),
            _ => format!("{target:?}"),
        };
        format!("collaboration/{:?}/{key}", self.run_id).into()
    }
    fn pointed(
        &self,
        cursor: mouse::Cursor,
        bounds: Rectangle,
        viewport: &Rectangle,
    ) -> Option<&Target> {
        cursor.position_over(*viewport)?;
        self.hit(cursor.position_in(bounds)?)
    }
}

impl Widget<GraphAction, Theme, Renderer> for Graph {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.width.into(), self.size.height.into())
    }
    fn layout(
        &mut self,
        _: &mut widget::Tree,
        _: &Renderer,
        limits: &geometry::Limits,
    ) -> geometry::Node {
        geometry::Node::new(limits.resolve(self.size.width, self.size.height, self.size))
    }
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        _: &Renderer,
        op: &mut dyn widget::Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let offset = layout.bounds().position() - Point::ORIGIN;
        let mut selected = None;
        for part in &self.parts {
            if let Some(action) = &part.action {
                let id = self.id(action);
                let mut focus = Focus(state.focused.as_ref() == Some(&id));
                op.focusable(Some(&id), part.bounds + offset, &mut focus);
                if focus.0 {
                    selected = Some(id);
                }
            }
        }
        state.focused = selected;
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, GraphAction>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let hit = self.pointed(cursor, layout.bounds(), viewport);
        let target = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = hit.map(|a| self.id(a));
                state.focused = state.pressed.clone();
                shell.request_redraw();
                if hit.is_some() {
                    shell.capture_event();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some(pressed) = state.pressed.take() else { return };
                hit.filter(|a| self.id(a) == pressed)
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space),
                repeat: false,
                ..
            }) => {
                let Some(id) = &state.focused else { return };
                self.parts.iter().filter_map(|p| p.action.as_ref()).find(|a| self.id(a) == *id)
            }
            _ => return,
        };
        if let Some(target) = target {
            shell.capture_event();
            shell.publish(GraphAction { run_id: self.run_id.clone(), target: target.clone() });
        }
    }
    fn mouse_interaction(
        &self,
        _: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.pointed(cursor, layout.bounds(), viewport).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        r: &mut Renderer,
        t: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let offset = bounds.position() - Point::ORIGIN;
        let state = tree.state.downcast_ref::<State>();
        let hover = self.pointed(cursor, bounds, viewport);
        let palette = t.palette();
        let line = palette.text.scale_alpha(0.5);
        r.with_layer(clip, |r| {
            for edge in &self.edges {
                for pair in edge.windows(2) {
                    let (a, b) = (pair[0] + offset, pair[1] + offset);
                    let bounds = Rectangle {
                        x: a.x.min(b.x),
                        y: a.y.min(b.y),
                        width: (b.x - a.x).abs().max(1.5),
                        height: (b.y - a.y).abs().max(1.5),
                    };
                    r.fill_quad(renderer::Quad { bounds, ..Default::default() }, line);
                }
                let end = edge[edge.len() - 1] + offset;
                let horizontal = edge.len() == 2;
                let upward = edge[edge.len() - 2].y > end.y;
                for k in 0..4 {
                    let d = k as f32;
                    let (x, y, w, h) = if horizontal {
                        (-d - 1., -d, 1., 2. * d + 1.)
                    } else if upward {
                        (-d, d, 2. * d + 1., 1.)
                    } else {
                        (-d, -d - 1., 2. * d + 1., 1.)
                    };
                    let bounds = Rectangle { x: end.x + x, y: end.y + y, width: w, height: h };
                    r.fill_quad(renderer::Quad { bounds, ..Default::default() }, palette.text);
                }
            }
            for part in &self.parts {
                let b = part.bounds + offset;
                let Some(visible) = b.intersection(&clip) else { continue };
                let active = part.action.as_ref().is_some_and(|a| {
                    Some(a) == hover || state.focused.as_ref() == Some(&self.id(a))
                });
                let accent = if part.danger { palette.danger } else { palette.primary };
                let border = Border {
                    color: if active { accent } else { accent.scale_alpha(0.36) },
                    width: if active { 2. } else { 1. },
                    radius: 8.into(),
                };
                r.fill_quad(
                    renderer::Quad { bounds: b, border, ..Default::default() },
                    accent.scale_alpha(if active { 0.14 } else { 0.05 }),
                );
                let pad = layout::PAD;
                let label = paragraph(&part.label, (b.width - 2. * pad).max(1.));
                r.fill_text(
                    label.with_content(part.label.clone()),
                    b.position() + Vector::new(pad, pad),
                    palette.text,
                    visible,
                );
            }
        });
    }
}
