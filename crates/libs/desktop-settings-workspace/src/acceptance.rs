//! Domain state for explicit native worktree rendering.
use crate::state::*;
use vw_api_worktree::WorktreeDeletionPreflight;
pub fn setup(state: &mut WorktreeSettingsState, case: usize) {
    *state = Default::default();
    state.active_tab = ProjectManagementTab::Worktrees;
    state.saved = Some(Default::default());
    state.default_root = "/项目/中文路径/工作树".into();
    state.managed.inventory = Some(ProjectWorktreeInventory {
            project: serde_json::from_value(serde_json::json!({
                "id":"fixture", "name":"中文项目与长标题", "directory":"/项目/中文路径",
                "display_path":"/项目/中文路径", "status":"ready", "created_at_ms":1,"updated_at_ms":2,
                "git":{"is_repo":true,"has_uncommitted_changes":false}
            })).unwrap(),
            items: vec![serde_json::from_value(serde_json::json!({
                "worktree":{"id":"checkout", "project_id":"fixture","name":"中文工作树", "branch":"feature",
                    "directory":"/工作树/很长的中文路径用于验证换行和字形整形/原目录", "status":"error", "created_at_ms":1,"updated_at_ms":2},
                "title":"中文聊天标题，用于检查很长的动态文本是否安全渲染", "sessions":[],"protection_reasons":[]
            })).unwrap()], git_items: vec![], error:None,
        });
    match case % 5 {
        2 => {
            state.managed.preflight_target = Some(("中文项目".into(), "长标题工作树".repeat(8)));
            state.managed.preflight = Some(WorktreeDeletionPreflight {
                fingerprint: "fixture".into(),
                expires_at_ms: u64::MAX,
                confirmation_required: true,
                has_changes: true,
                has_ignored_files: true,
                protection_reasons: vec![],
            });
        }
        1 | 3 => {
            state.active_tab = ProjectManagementTab::Configuration;
            state.draft = Some(config_worktree::WorktreeSettings::default().into());
        }
        4 => {
            if let Some(inventory) = &state.managed.inventory {
                state.cleanup.project = Some(WorktreeCleanupProject {
                    project: inventory.project.clone(),
                    proposal: vw_api_worktree::WorktreeCleanupProposal {
                        candidates: vec![vw_api_worktree::WorktreeCleanupCandidate {
                            id: "checkout".into(),
                            fingerprint: "fixture".into(),
                            title: "中文工作树".into(),
                            last_used_at_ms: 1,
                        }],
                        protected: vec![],
                        remaining_excess: 0,
                    },
                });
            }
        }
        _ => {}
    }
}

/// Render the real domain page and overlays with native acceptance scroll bounds.
pub fn view(
    state: &WorktreeSettingsState,
    i18n: desktop_i18n::I18n,
    local: bool,
    case: usize,
) -> iced::Element<'_, crate::messages::WorktreeSettingsMessage> {
    use crate::project_worktrees as worktrees;
    use iced::{Length, widget::container};
    let content = match state.active_tab {
        ProjectManagementTab::Projects | ProjectManagementTab::Worktrees => worktrees::inventory(state, i18n, local),
        ProjectManagementTab::Configuration => worktrees::configuration(state, i18n),
    };
    let content = iced::widget::column![worktrees::tabs(state, i18n), content].spacing(16);
    let page =
        iced::widget::scrollable(container(content).padding([0, 7]))
            .id("worktree-window-page")
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Fill);
    let base = container(page).padding(14).center_x(Length::Fill).center_y(Length::Fill).into();
    let base = worktrees::overlays(i18n, state, base, |event| event);
    iced::widget::keyed::Column::with_children([(case, base)])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
