#[cfg(test)]
pub(super) fn build_canvas_area<'a>(
    i18n: desktop_i18n::I18n,
    state: &'a WorkflowState,
    canvas_base: Element<'a, WorkflowMessage>,
) -> Element<'a, Message> {
    crate::view::canvas_shell::build_canvas_area(i18n, state, canvas_base)
        .map(Message::WorkflowTool)
}

#[cfg(test)]
use super::*;
