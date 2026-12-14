use super::StreamRenderMode;
use super::code_fence::OpenCodeFence;
use super::raw_lines_from_source;
use tui_markdown::markdown::render_markdown_agent_with_links_and_cwd;
use tui_markdown::markdown::render_streaming_markdown_agent_with_links_and_cwd;
use tui_highlight::syntax_theme_revision;
use tui_render::terminal_hyperlinks::HyperlinkLine;
use tui_render::terminal_hyperlinks::plain_hyperlink_lines;
use ratatui::text::Line;
use std::path::Path;

fn contains_inline_visualization(markdown: &str) -> bool {
    markdown.contains("::codex-inline-vis{") || markdown.contains('\u{e200}')
}

pub(super) struct StreamingRender {
    pub(super) lines: Vec<HyperlinkLine>,
    stable_source_len: usize,
    stable_rendered_len: usize,
    has_reference_link_definition: bool,
    has_inline_visualization_directive: bool,
    open_code_fence: Option<OpenCodeFence>,
}

impl StreamingRender {
    pub(super) fn new() -> Self {
        Self {
            lines: Vec::with_capacity(64),
            stable_source_len: 0,
            stable_rendered_len: 0,
            has_reference_link_definition: false,
            has_inline_visualization_directive: false,
            open_code_fence: None,
        }
    }

    pub(super) fn clear(&mut self) {
        self.lines.clear();
        self.stable_source_len = 0;
        self.stable_rendered_len = 0;
        self.has_reference_link_definition = false;
        self.has_inline_visualization_directive = false;
        self.open_code_fence = None;
    }

    pub(super) fn recompute(
        &mut self,
        source: &str,
        width: Option<usize>,
        cwd: &Path,
        render_mode: StreamRenderMode,
    ) {
        self.open_code_fence = None;
        self.has_inline_visualization_directive = contains_inline_visualization(source);
        self.lines = match render_mode {
            StreamRenderMode::Rich if !self.has_inline_visualization_directive => {
                let rendered =
                    render_streaming_markdown_agent_with_links_and_cwd(source, width, Some(cwd));
                self.has_reference_link_definition = rendered.has_reference_link_definition;
                rendered.lines
            }
            _ => {
                self.has_reference_link_definition = false;
                render_source(source, width, cwd, render_mode)
            }
        };
        self.stable_source_len = 0;
        self.stable_rendered_len = 0;
    }

    pub(super) fn append(
        &mut self,
        raw_source: &str,
        committed_source: &str,
        width: Option<usize>,
        cwd: &Path,
        render_mode: StreamRenderMode,
    ) {
        if render_mode == StreamRenderMode::Raw {
            self.lines.extend(plain_hyperlink_lines(raw_lines_from_source(committed_source)));
            return;
        }

        self.has_inline_visualization_directive |= contains_inline_visualization(committed_source);
        if self.has_inline_visualization_directive {
            self.recompute(raw_source, width, cwd, render_mode);
            return;
        }

        if self.has_reference_link_definition {
            self.recompute(raw_source, width, cwd, render_mode);
            return;
        }

        if let Some(fence) = self.open_code_fence.take()
            && let Some((fence, lines)) = fence.append(raw_source, committed_source)
        {
            self.lines.extend(lines);
            self.open_code_fence = Some(fence);
            return;
        }

        let pending_source = &raw_source[self.stable_source_len..];
        let theme_revision = syntax_theme_revision();
        let pending =
            render_streaming_markdown_agent_with_links_and_cwd(pending_source, width, Some(cwd));
        if pending.has_reference_link_definition {
            self.has_reference_link_definition = true;
            self.recompute(raw_source, width, cwd, render_mode);
            return;
        }

        let final_block_start = pending.last_top_level_block_start.unwrap_or(0);
        self.open_code_fence = OpenCodeFence::detect(
            &pending_source[final_block_start..],
            raw_source.len(),
            theme_revision,
        );

        let mut newly_stable_rendered_len = None;
        if let Some(boundary) = pending.last_top_level_block_start {
            let newly_stable_source = &pending_source[..boundary];
            let newly_stable = render_source(newly_stable_source, width, cwd, render_mode);
            self.stable_source_len += boundary;
            newly_stable_rendered_len = Some(newly_stable.len());
        }

        self.lines.truncate(self.stable_rendered_len);
        if !self.lines.is_empty()
            && (!pending.lines.is_empty() || !pending_source.trim().is_empty())
            && !pending.first_top_level_block_is_html
        {
            self.lines.push(HyperlinkLine::new(Line::default()));
        }
        let pending_render_start = self.lines.len();
        self.lines.extend(pending.lines);
        if let Some(newly_stable_rendered_len) = newly_stable_rendered_len {
            self.stable_rendered_len = pending_render_start + newly_stable_rendered_len;
        }
    }
}

pub(super) fn render_source(
    source: &str,
    width: Option<usize>,
    cwd: &Path,
    render_mode: StreamRenderMode,
) -> Vec<HyperlinkLine> {
    match render_mode {
        StreamRenderMode::Rich => {
            render_markdown_agent_with_links_and_cwd(source, width, Some(cwd))
        }
        StreamRenderMode::Raw => plain_hyperlink_lines(raw_lines_from_source(source)),
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
