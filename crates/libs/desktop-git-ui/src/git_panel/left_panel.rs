//! Git 面板提交表单
//!
//! 本模块提供 Git 面板底部提交表单。
//! 支持约定式提交（Conventional Commits）规范，帮助团队保持一致的提交信息格式。
//!
//! # 主要功能
//!
//! - **提交类型选择**：支持下拉选择约定式提交类型（如 feat、fix、docs 等）
//! - **作用域输入**：可选的作用域字段，用于限定提交的影响范围
//! - **摘要编辑**：必填的简短提交摘要输入框
//! - **描述编辑器**：可选的详细提交描述，支持多行文本编辑
//! - **智能提交按钮**：根据选择状态和输入内容自动启用/禁用
//! - **帮助提示**：提供约定式提交规范的详细说明和示例
//!
//! # 约定式提交格式
//!
//! ```text
//! <类型>[可选作用域]: <摘要>
//!
//! [可选详细描述]
//! ```

use iced::advanced::widget::operation::{focusable, scope};
use iced::advanced::widget::{Id, operate};
use iced::widget::{Space, button, column, container, responsive, row, text, tooltip};
use iced::{Alignment, Element, Length};

use desktop_assets::assets::Icon;
use desktop_ui_controls::status_animation::spinner_frame;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_panel_style,
    settings_select, settings_text_editor, settings_text_input,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_i18n::I18n;
use super::types::ConventionalCommitType;
use super::messages::UiMessage as Message;

const COMMIT_FOCUS_SCOPE: &str = "git-commit-form";

pub fn traverse_commit_focus<Message: Send + 'static>(reverse: bool) -> iced::Task<Message> {
    let id = Id::from(COMMIT_FOCUS_SCOPE);
    if reverse {
        operate(scope(id, focusable::focus_previous::<()>())).discard()
    } else {
        operate(scope(id, focusable::focus_next::<()>())).discard()
    }
}

pub const COMMIT_HELP_TITLE: &str = "约定式提交";

pub const COMMIT_HELP_TEXT: &str = r#"约定式提交格式

<类型>[可选作用域]: <摘要>

[可选详细描述]

核心提交类型

feat: 新增功能（最小版本号增加）
例：feat(auth): 新增用户登录模块

fix: 修复 Bug（补丁版本号增加）
例：fix: 修复首页图片加载失败的 bug

docs: 仅文档更新
例：docs: 更新 API 接口文档

style: 代码风格调整（不影响逻辑）
例：style: 按 ESLint 规则格式化代码

refactor: 代码重构（非新增功能也非修复 bug）
例：refactor: 优化用户查询函数的结构

perf: 性能优化
例：perf: 使用缓存优化列表渲染速度

test: 增加或修改测试
例：test: 为登录模块添加单元测试

build: 构建系统或外部依赖变更
例：build: 升级 webpack 至 v5

ci: CI 配置或脚本变更
例：ci: 在 GitHub Actions 中增加 Node 版本矩阵

chore: 不修改源码或测试文件的杂项变更
例：chore: 更新 npm 依赖包版本

revert: 回退之前的提交
例：revert: 回滚提交 abc123

扩展与特殊类型

init: 项目初始化或脚手架
config: 配置文件修改
release: 发布版本
deploy: 部署相关
merge: 合并分支
wip: 进行中的工作（临时提交，慎用）
typo: 修复拼写错误
locale: 国际化/本地化相关"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitButtonState {
    InProgress,
    NoSelection,
    MissingSummary,
    MissingType,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitPanelState {
    pub hint: &'static str,
    pub button: CommitButtonState,
}

pub fn has_selected_changes(app: &Input<'_>) -> bool {
    app.any_selected
}

pub fn commit_panel_state(app: &Input<'_>) -> CommitPanelState {
    let any_selected = has_selected_changes(app);
    let summary = app.git_commit_message.trim();
    let type_valid = !app.show_git_diff_summary || app.git_commit_type.is_some();

    if app.git_commit_in_progress {
        CommitPanelState { hint: "正在提交已选变更", button: CommitButtonState::InProgress }
    } else if !any_selected {
        CommitPanelState {
            hint: "请选择至少一项变更后再提交",
            button: CommitButtonState::NoSelection,
        }
    } else if summary.is_empty() {
        CommitPanelState {
            hint: "填写摘要后即可提交", button: CommitButtonState::MissingSummary
        }
    } else if !type_valid {
        CommitPanelState {
            hint: "选择提交类型后即可提交", button: CommitButtonState::MissingType
        }
    } else {
        CommitPanelState {
            hint: "已满足提交条件，可直接提交", button: CommitButtonState::Ready
        }
    }
}

/// 构建 Git 面板底部的提交表单。
///
/// 根据应用状态动态调整界面布局：
/// - 当启用差异摘要模式时，显示完整的约定式提交表单（类型 + 作用域 + 摘要）
/// - 否则仅显示简化的摘要输入框
///
/// # 参数
///
/// * `app` - 应用状态引用，包含：
///   - `show_git_diff_summary`：是否显示完整的约定式提交表单
///   - `git_commit_type`：当前选中的提交类型
///   - `git_commit_scope`：当前的作用域文本
///   - `git_commit_message`：当前的提交摘要文本
///   - `git_commit_description_editor`：描述编辑器的内容
///   - `staged_files_selected` 等集合：已暂存的变更选择状态
///
/// # 返回值
///
/// 返回完整提交表单的 `Element`。
///
/// # 界面行为
///
/// - **提交按钮状态**：
///   - 未选择任何变更时禁用，提示"选择变更后可提交"
///   - 摘要字段为空时禁用，提示"填写摘要后可提交"
///   - 未选择类型时禁用（仅在约定式提交模式下），提示"请选择类型"
///   - 所有条件满足时启用，显示"提交所选"
///
/// # 示例
///
/// ```ignore
/// let left_panel = view(&app);
/// // 将 left_panel 嵌入到 Git 面板的主布局中
/// ```
pub fn view<'a, External: Clone + 'static>(
    app: &Input<'a>,
    header: Element<'a, Message<External>>,
) -> Element<'a, Message<External>> {
    let i18n = I18n::new(app.desktop_locale);
    let fields = commit_fields(app, i18n);
    let description = app.show_git_commit_description.then(|| {
        settings_text_editor(app.git_commit_description_editor)
            .placeholder(i18n.__("描述（可选）"))
            .on_action(Message::CommitDescriptionEditorAction)
            .height(88)
    });
    let (description_icon, description_action) = if app.show_git_commit_description {
        (Icon::ChevronUp, "收起详细描述")
    } else {
        (Icon::ChevronDown, "展开详细描述")
    };
    let description_toggle = tooltip(
        button(icon_svg(description_icon, 14.0).style(icon_btn_svg_style))
            .padding([5, 8])
            .style(|theme, status| {
                let mut style = rounded_action_btn_style(theme, status);
                style.border.width = 0.0;
                style
            })
            .on_press(Message::ToggleCommitDescription),
        text(i18n.__(description_action)).size(12),
        tooltip::Position::Top,
    )
    .gap(6)
    .style(tooltip_dark_style);

    let commit_state = commit_panel_state(app);
    let committing = commit_state.button == CommitButtonState::InProgress;
    let commit_btn = button(
        row![
            committing.then(|| text(spinner_frame(app.file_manager_refresh_frame)).size(12)),
            text(i18n.__("提交所选")).size(12),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(primary_action_btn_style)
    .on_press_maybe(
        (commit_state.button == CommitButtonState::Ready).then_some(Message::CommitSelected),
    );
    let commit_btn = tooltip(
        commit_btn,
        text(i18n.__(commit_state.hint)).size(12),
        tooltip::Position::Top,
    )
    .gap(6)
    .style(tooltip_dark_style);
    let col = column![
        header,
        fields,
        description,
        row![description_toggle, Space::new().width(Length::Fill), commit_btn]
            .spacing(6)
            .align_y(Alignment::Center)
    ]
    .spacing(7);

    // 包装为容器并应用最终样式，返回完整的面板元素
    container(col)
        .id(COMMIT_FOCUS_SCOPE)
        .width(Length::Fill)
        .padding([8, 12])
        .style(settings_panel_style)
        .into()
}

fn commit_fields<'a, External: Clone + 'static>(
    app: &Input<'a>,
    i18n: I18n,
) -> Element<'a, Message<External>> {
    const TYPE_WIDTH: f32 = 106.0;
    const SCOPE_WIDTH: f32 = 88.0;
    const FIELD_SPACING: f32 = 6.0;
    const MIN_SUMMARY_WIDTH: f32 = 90.0;
    const INLINE_WIDTH: f32 = TYPE_WIDTH + SCOPE_WIDTH + 2.0 * FIELD_SPACING + MIN_SUMMARY_WIDTH;

    let conventional = app.show_git_diff_summary;
    let selected_type = app.git_commit_type;
    let scope = app.git_commit_scope;
    let summary = app.git_commit_message;
    responsive(move |size| {
        let commit_type = conventional.then(|| {
            settings_select(
                ConventionalCommitType::all(),
                selected_type,
                Message::CommitTypeSelected,
            )
            .placeholder(i18n.__("类型"))
            .width(TYPE_WIDTH)
            .menu_min_width(120.0)
        });
        let scope_input = conventional.then(|| {
            settings_text_input(i18n.__("作用域"), scope)
                .on_input(Message::CommitScopeChanged)
                .width(SCOPE_WIDTH)
        });
        let summary_input = settings_text_input(i18n.__("摘要"), summary)
            .on_input(Message::CommitMessageChanged)
            .width(Length::Fill);
        let fields = row![commit_type, scope_input, summary_input]
            .width(Length::Fill)
            .spacing(FIELD_SPACING)
            .align_y(Alignment::Center);
        if conventional && size.width < INLINE_WIDTH {
            fields.wrap().into()
        } else {
            fields.into()
        }
    })
    .height(Length::Shrink)
    .into()
}

/// Borrowed inputs used by this view.
pub struct Input<'a> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub show_git_diff_summary: bool,
    pub git_commit_type: Option<ConventionalCommitType>,
    pub git_commit_scope: &'a str,
    pub git_commit_message: &'a str,
    pub git_commit_description_editor: &'a iced::widget::text_editor::Content,
    pub show_git_commit_description: bool,
    pub git_commit_in_progress: bool,
    pub file_manager_refresh_frame: usize,
    pub any_selected: bool,
}

pub fn mode_description(conventional: bool) -> &'static str {
    if conventional { "按约定式提交规范组织标题、作用域与描述。" } else { "快速填写摘要并提交当前已选变更。" }
}
