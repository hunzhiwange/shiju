use iced::widget::{MouseArea, container, row};
use iced::{Color, Element, Length};

use crate::DiffTheme;
use crate::git_panel::diff_view::{DiffViewState, DiffMessage as Message};

use super::super::super::utils::{Lang, render_line_content};
use super::super::markers::{LineMarkerKind, line_marker_cell_emphasis, line_number_cell};
use super::super::selection::{is_diff_hovered, is_diff_selected};
use super::super::wrap_diff_row_with_context_menu;
use super::super::{DiffRenderCtx, diff_highlight_enabled};
use super::diff_line_select_spacer;

pub fn render_equal_line(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    old_idx: usize,
    new_idx: usize,
    content: &str,
    lang: Lang,
    effective_theme: DiffTheme,
    bg_default: Color,
    _hover_tint: Color,
    _has_selection: bool,
) -> Element<'static, Message> {
    let hovered_or_selected = is_diff_selected(app, render_ctx, file, old_idx, true)
        || is_diff_selected(app, render_ctx, file, new_idx, false)
        || is_diff_hovered(app, file, old_idx, true)
        || is_diff_hovered(app, file, new_idx, false);
    let new_num = (new_idx + 1).to_string();
    let new_num_area: Element<'static, Message> = MouseArea::new(line_number_cell(new_num.clone()))
        .on_press(Message::DiffDragSelectStart(
            file.to_string(),
            new_idx,
            false,
            content.to_string(),
        ))
        .on_enter(Message::DiffDragSelectHover(
            file.to_string(),
            new_idx,
            false,
        ))
        .into();

    let content_row = render_line_content(
        content,
        lang,
        effective_theme,
        diff_highlight_enabled(app),
        &[],
        bg_default,
        bg_default,
    );
    let content_area: Element<'static, Message> =
        MouseArea::new(container(content_row).width(Length::Fill).padding([0, 2]))
            .on_press(Message::DiffDragSelectStart(
                file.to_string(),
                new_idx,
                false,
                content.to_string(),
            ))
            .on_enter(Message::DiffDragSelectHover(
                file.to_string(),
                new_idx,
                false,
            ))
            .into();
    let r = row![
        line_marker_cell_emphasis(LineMarkerKind::None, hovered_or_selected),
        diff_line_select_spacer(),
        new_num_area,
        content_area
    ];
    let r = container(r).width(Length::Fill);
    wrap_diff_row_with_context_menu(
        app,
        file,
        new_idx,
        false,
        content.to_string(),
        MouseArea::new(r)
            .on_enter(Message::DiffHoverEnter(
                file.to_string(),
                new_idx,
                false,
            ))
            .on_exit(Message::DiffHoverExit(
                file.to_string(),
                new_idx,
                false,
            ))
            .into(),
    )
}
