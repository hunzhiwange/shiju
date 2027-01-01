use desktop_assets::assets::Icon;
use desktop_ui_controls::overlays::AboveOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_session::message::chat::input::popovers::ComposerScene;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_divider, settings_muted_text_style,
    settings_text_input_style,
};
#[cfg(not(target_arch = "wasm32"))]
use desktop_skill_hub::skill_hub::{
    InstalledSkill, LoadState, ShijuPackageRefreshState, ShijuPackageStatus, version_is_newer,
};
use desktop_workspace::{project_message::edit_meta::RecentProjectMeta, project_order::ProjectOrder};

use super::quick_message::Message;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, row, scrollable, stack, text, text_input};
#[cfg(not(target_arch = "wasm32"))]
use iced::widget::{Tooltip, tooltip::Position as TooltipPosition};
use iced::{Element, Length, Padding, Theme};
use config_ui::{QuickMessageConfig, QuickMessageGroup};

use super::quick_styles as styles;
use super::surface_styles::BOTTOM_BAR_ICON_BUTTON_SIZE;

pub(super) const DROPDOWN_ICON_BOX_SIZE: f32 = 14.0;
const SHORTCUT_SEARCH_HEIGHT: f32 = 26.0;
#[cfg(not(target_arch = "wasm32"))]
const SHORTCUT_SEARCH_WIDTH: f32 = 160.0;
const QUICK_MESSAGE_MENU_MAX_VISIBLE_ITEMS: usize = 8;
const QUICK_MESSAGE_MENU_MAX_HEIGHT: f32 = 280.0;
const QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH: f32 = 4.0;
const QUICK_MESSAGE_MENU_SCROLLBAR_GAP: f32 = 6.0;
const RECOMMENDATION_POPUP_WIDTH: f32 = 340.0;
const RECOMMENDATION_POPUP_MAX_HEIGHT: f32 = 190.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputStripControl {
    #[cfg(not(target_arch = "wasm32"))]
    Shiju,
    GeneralActions,
    #[cfg(not(target_arch = "wasm32"))]
    MediaShortcuts(bool),
    Categories(ComposerScene, Option<usize>),
    GitActions,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShijuMenuStatus<'a> {
    Loading,
    NeedsLogin,
    Empty,
    Error(&'a str),
    Loaded,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShijuMenuRow<'a> {
    skill_id: u64,
    name: &'a str,
    version: String,
    tooltip: String,
    selected: bool,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShijuRefreshAction {
    label: &'static str,
    enabled: bool,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShijuVersionHint {
    local_version: String,
    server_version: String,
    detail: String,
    upgrade_enabled: bool,
}

fn grouped_indices(items: &[QuickMessageConfig]) -> (Vec<usize>, Vec<usize>) {
    let mut general = Vec::new();
    let mut git = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match item.group {
            QuickMessageGroup::General => general.push(index),
            QuickMessageGroup::Git => git.push(index),
        }
    }
    (general, git)
}

fn select_message(index: usize) -> Message {
    Message::QuickMessageSelected(index)
}

fn group_state_message(group: Option<QuickMessageGroup>) -> Message {
    Message::QuickMessageGroupChanged(group)
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_select_message(skill_id: u64) -> Message {
    Message::SelectShijuSkill(skill_id)
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_refresh_message() -> Message {
    Message::RefreshInstalledSkills
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_upgrade_message() -> Message {
    Message::Batch(vec![
        Message::ToggleShijuSkillMenu,
        Message::OpenInstalledShijuSkills,
    ])
}

fn toggled_group(
    open_group: Option<QuickMessageGroup>,
    clicked_group: QuickMessageGroup,
) -> Option<QuickMessageGroup> {
    (open_group != Some(clicked_group)).then_some(clicked_group)
}

pub(super) fn shortcut_trigger<'a>(
    content: impl Into<Element<'a, Message>>,
    action: Message,
    active: bool,
) -> iced::widget::Button<'a, Message> {
    button(container(content).center_y(BOTTOM_BAR_ICON_BUTTON_SIZE))
        .padding([0, 10])
        .style(move |theme, status| styles::quick_message_group_button_style(theme, status, active))
        .on_press(action)
}

pub(super) fn shortcut_dropdown_trigger<'a>(
    label: impl Into<String>,
    action: Message,
    open: bool,
) -> iced::widget::Button<'a, Message> {
    let label = container(SingleLineLabel::new(label.into(), 12.0).shrink())
        .padding(Padding { right: DROPDOWN_ICON_BOX_SIZE + 5.0, ..Padding::ZERO });
    shortcut_trigger(
        stack![
            label,
            container(dropdown_icon()).align_right(Length::Fill).center_y(Length::Fill),
        ],
        action,
        open,
    )
}

pub(super) fn dropdown_icon<'a>() -> Element<'a, Message> {
    container(super::icons::icon_svg(Icon::ChevronDown, 10.0))
        .center(DROPDOWN_ICON_BOX_SIZE)
        .into()
}

pub(super) fn shortcut_group_title(title: &str) -> Element<'_, Message> {
    container(text(title).size(12).font(iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::with_name(desktop_assets::fonts::ui_font_name())
    }))
    .padding([5, 8])
    .into()
}

fn menu_requires_scrolling(item_count: usize) -> bool {
    item_count > QUICK_MESSAGE_MENU_MAX_VISIBLE_ITEMS
}

fn menu_height(item_count: usize) -> Length {
    if menu_requires_scrolling(item_count) {
        Length::Fixed(QUICK_MESSAGE_MENU_MAX_HEIGHT)
    } else {
        Length::Shrink
    }
}

pub(super) fn shortcut_menu_items<'a>(
    items: impl Into<Element<'a, Message>>,
    count: usize,
) -> iced::widget::Scrollable<'a, Message> {
    let scrollbar = Scrollbar::new()
        .width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH)
        .scroller_width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH);
    let scrollbar = if menu_requires_scrolling(count) {
        scrollbar.spacing(QUICK_MESSAGE_MENU_SCROLLBAR_GAP)
    } else {
        scrollbar
    };
    scrollable(items)
        .height(menu_height(count))
        .direction(Direction::Vertical(scrollbar))
}

pub(super) fn shortcut_menu<'a>(
    trigger: impl Into<Element<'a, Message>>,
    items: impl Into<Element<'a, Message>>,
    close: Message,
) -> Element<'a, Message> {
    shortcut_menu_with_width(trigger, items, close, 300.0)
}

pub(super) fn shortcut_menu_with_width<'a>(
    trigger: impl Into<Element<'a, Message>>,
    items: impl Into<Element<'a, Message>>,
    close: Message,
    width: f32,
) -> Element<'a, Message> {
    let popup = container(items)
        .padding(6)
        .width(width)
        .style(styles::quick_message_menu_style);
    AboveOverlay::new(trigger, popup)
        .show(true)
        .block_background_events(true)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(close)
        .into()
}

pub fn shortcut_search_id() -> iced::widget::Id {
    iced::widget::Id::new("composer-shortcut-search")
}

impl QuickInput<'_> {
    pub(super) fn search_query(self) -> String {
        self.shortcut_search.unwrap_or_default().trim().to_lowercase()
    }

    fn search_input(self) -> Element<'static, Message> {
        text_input(self.i18n.__("搜索"), self.shortcut_search.unwrap_or_default())
            .id(shortcut_search_id())
            .on_input(|value| Message::ShortcutSearchChanged(Some(value)))
            .padding([
                (SHORTCUT_SEARCH_HEIGHT - SETTINGS_CONTROL_TEXT_SIZE * 1.3) / 2.0,
                SETTINGS_CONTROL_PADDING[1],
            ])
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style)
            .width(Length::Fill)
            .into()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn search_header<'a>(
        self,
        title: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let expanded = self.shortcut_search.is_some();
        let icon = if expanded { Icon::X } else { Icon::Search };
        let toggle = button(super::icons::icon_svg(icon, 14.0).style(icon_btn_svg_style))
            .padding(6)
            .style(desktop_ui_controls::system_settings_common::icons::icon_btn_style)
            .on_press(Message::ShortcutSearchChanged((!expanded).then(String::new)));
        let mut header = row![].push(title).spacing(4).align_y(iced::Alignment::Center);
        if expanded {
            let input = container(self.search_input()).max_width(SHORTCUT_SEARCH_WIDTH);
            header = header.push(container(input).align_right(Length::Fill));
        } else {
            header = header.push(Space::new().width(Length::Fill));
        }
        header.push(toggle).width(Length::Fill).into()
    }

    pub(super) fn no_matches(self) -> Element<'static, Message> {
        container(text(self.i18n.__("没有匹配项")).size(12).style(settings_muted_text_style))
            .padding([9, 10])
            .into()
    }
}

// Keep the top of the upward-opening popup stationary as matches change.
fn search_results_height(total: usize) -> Length {
    let rows = total.clamp(1, QUICK_MESSAGE_MENU_MAX_VISIBLE_ITEMS);
    let row_height = QUICK_MESSAGE_MENU_MAX_HEIGHT / QUICK_MESSAGE_MENU_MAX_VISIBLE_ITEMS as f32;
    Length::Fixed(row_height * rows as f32)
}

fn menu_items<'a>(app: QuickInput<'a>, indices: &[usize], query: &str) -> Element<'a, Message> {
    let mut items = column![].spacing(3).width(Length::Fill);
    #[cfg(not(target_arch = "wasm32"))]
    let can_install = desktop_ui_controls::shiju_cloud_enabled()
        && app.package_status.local_version.is_none();
    #[cfg(target_arch = "wasm32")]
    let can_install = false;
    let show_install = can_install && app.i18n.__("安装识矩原生技能").to_lowercase().contains(query);
    #[cfg(not(target_arch = "wasm32"))]
    if show_install {
        items = items.push(
            button(text(app.i18n.__("安装识矩原生技能")).size(12))
                .on_press(Message::PrepareNativeShijuSkill)
                .padding([8, 10])
                .width(Length::Fill)
                .style(|theme: &Theme, status| {
                    styles::shiju_skill_button_style(theme, status, false)
                }),
        );
    }
    let mut count = usize::from(show_install);
    for &index in indices {
        let item = &app.quick_messages[index];
        if !query.is_empty() && !item.text.to_lowercase().contains(query) {
            continue;
        }
        count += 1;
        let action_badge = item.kind.action_badge();
        let is_action = action_badge.is_some();
        let action_label: Element<'_, Message> = if let Some(label) = action_badge {
            container(text(label).size(10))
                .padding([2, 6])
                .style(styles::quick_message_action_badge_style)
                .into()
        } else {
            iced::widget::Space::new().width(Length::Shrink).into()
        };
        items = items.push(
            button(
                row![text(&item.text).size(12).width(Length::Fill), action_label,]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
            )
            .on_press(select_message(index))
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |theme: &Theme, status| {
                styles::quick_message_button_style(theme, status, is_action)
            }),
        );
    }

    if count == 0 {
        items = items.push(if query.is_empty() {
            container(text(app.i18n.__("暂无配置")).size(12).style(settings_muted_text_style))
                .padding([9, 10])
                .into()
        } else {
            app.no_matches()
        });
    }
    if app.quick_message_group == Some(QuickMessageGroup::General) {
        let total = indices.len() + usize::from(can_install);
        shortcut_menu_items(items, total).height(search_results_height(total)).into()
    } else {
        shortcut_menu_items(items, count).into()
    }
}

fn group_menu<'a>(
    app: QuickInput<'a>,
    group: QuickMessageGroup,
    indices: &[usize],
) -> Element<'a, Message> {
    let active = app.quick_message_group == Some(group);
    let next_group = toggled_group(app.quick_message_group, group);
    let trigger = shortcut_trigger(
        row![
            text(app.i18n.__(group.label())).size(12),
            text(format!("({})", indices.len())).size(11).style(|theme: &Theme| {
                iced::widget::text::Style { color: Some(theme.palette().text.scale_alpha(0.58)) }
            }),
            dropdown_icon(),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center),
        group_state_message(next_group),
        active,
    );

    if active && group == QuickMessageGroup::General {
        let content =
            column![app.search_input(), menu_items(app, indices, &app.search_query())].spacing(6);
        shortcut_menu(trigger, content, group_state_message(None))
    } else if active {
        shortcut_menu(trigger, menu_items(app, indices, ""), group_state_message(None))
    } else {
        trigger.into()
    }
}

pub fn recommended_indices(app: QuickInput<'_>) -> Vec<usize> {
    app.recommended_prompts.unwrap_or_default().iter().enumerate()
        .filter_map(|(index, prompt)| (!prompt.trim().is_empty()).then_some(index)).collect()
}

fn recommendation_rows<'a>(
    app: QuickInput<'a>,
    indices: &[usize],
) -> iced::widget::Column<'a, Message> {
    let prompts = app.recommended_prompts.unwrap_or_default();
    column![].spacing(3).width(Length::Fill).extend(
        indices.iter().filter_map(|&index| {
            let prompt = prompts.get(index)?;
            Some(recommendation_row(prompt, Message::AgentRecommendedPromptSelected(index)).into())
        }),
    )
}

fn recommendation_row(label: &str, action: Message) -> iced::widget::Button<'_, Message> {
    button(
        row![
            SingleLineLabel::new(label.to_owned(), 12.0),
            super::icons::icon_svg(Icon::ArrowRight, 12.0),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    )
    .on_press(action)
    .padding([6, 10])
    .width(Length::Fill)
    .style(|theme, status| styles::quick_message_button_style(theme, status, false))
}

fn recommendation_popup(items: iced::widget::Column<'_, Message>) -> Element<'_, Message> {
    let scrollbar = Scrollbar::new()
        .width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH)
        .scroller_width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH)
        .spacing(QUICK_MESSAGE_MENU_SCROLLBAR_GAP);
    let content = scrollable(items).direction(Direction::Vertical(scrollbar));
    container(content)
        .max_height(RECOMMENDATION_POPUP_MAX_HEIGHT)
        .padding(6)
        .width(Length::Fixed(RECOMMENDATION_POPUP_WIDTH))
        .style(styles::quick_message_menu_style)
        .into()
}

fn recommendations_menu_view<'a>(app: QuickInput<'a>, indices: &[usize]) -> Element<'a, Message> {
    recommendation_popup(recommendation_rows(app, indices))
}

fn recommendation_trigger<'a>(
    app: QuickInput<'a>,
    count: usize,
) -> iced::widget::Button<'a, Message> {
    let active = app.recommended_prompt;
    let chevron = if active { Icon::ChevronUp } else { Icon::ChevronDown };
    let label = row![
        SingleLineLabel::new(app.i18n.__("推荐会话").to_owned(), 12.0).shrink(),
        text(format!("({count})")).size(11).style(|theme: &Theme| {
            text::Style { color: Some(theme.palette().text.scale_alpha(0.58)) }
        }),
        container(super::icons::icon_svg(chevron, 10.0)).center(DROPDOWN_ICON_BOX_SIZE),
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center);
    button(container(label).center_y(BOTTOM_BAR_ICON_BUTTON_SIZE))
        .padding([0, 9])
        .style(move |theme, status| super::styles::selector_pill_button_style(theme, status, active))
        .on_press(Message::RecommendedPromptMenuChanged(!active))
}

pub fn recommendations_menu<'a>(app: QuickInput<'a>, indices: &[usize]) -> Element<'a, Message> {
    with_recommendation_popup(app, indices.len(), recommendations_menu_view(app, indices))
}

pub fn starter_recommendations(
    app: QuickInput<'_>,
    scene: ComposerScene,
    category: Option<usize>,
) -> Element<'_, Message> {
    let indices = if category.is_none() { recommended_indices(app) } else { Vec::new() };
    let presets = super::starter::prompts(scene, category);
    let count = indices.len() + presets.len();
    let popup = if app.recommended_prompt {
        let presets = presets.iter().enumerate().map(|(index, prompt)| {
            recommendation_row(
                app.i18n.__(prompt.title),
                Message::ComposerPromptSelected(scene, category, index),
            )
            .into()
        });
        let items = column![].spacing(3).width(Length::Fill).extend(presets);
        let items = if indices.is_empty() {
            items
        } else {
            items.push(settings_divider()).push(recommendation_rows(app, &indices))
        };
        recommendation_popup(items)
    } else {
        Space::new().into()
    };
    with_recommendation_popup(app, count, popup)
}

fn with_recommendation_popup<'a>(
    app: QuickInput<'a>,
    count: usize,
    popup: Element<'a, Message>,
) -> Element<'a, Message> {
    AboveOverlay::new(recommendation_trigger(app, count), popup)
        .show(app.recommended_prompt)
        .block_background_events(true)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(Message::RecommendedPromptMenuChanged(false))
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_trigger_label(i18n: desktop_i18n::I18n, state: &LoadState<Vec<InstalledSkill>>) -> String {
    match state {
        LoadState::Loaded(skills) => i18n.format("识矩（%u）", &[skills.len().into()]).expect("valid skill count"),
        LoadState::Idle
        | LoadState::NeedsLogin
        | LoadState::Loading { .. }
        | LoadState::Error(_) => i18n.__("识矩（…）").to_string(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_update_available(status: &ShijuPackageStatus) -> bool {
    match (&status.local_version, &status.server_version) {
        (Some(local), Some(server)) => version_is_newer(local, server),
        _ => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_function_upgrade_count(installed: &LoadState<Vec<InstalledSkill>>) -> usize {
    match installed {
        LoadState::Loaded(skills) => skills.iter().filter(|skill| skill.upgrade_available).count(),
        _ => 0,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_upgrade_count(app: QuickInput<'_>) -> usize {
    usize::from(shiju_update_available(app.package_status))
        + shiju_function_upgrade_count(app.installed)
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_update_badge(label: String) -> Element<'static, Message> {
    let dot = container(Space::new().width(6).height(6)).style(|theme: &Theme| container::Style {
        background: Some(theme.extended_palette().danger.strong.color.into()),
        border: iced::Border { radius: 3.0.into(), ..Default::default() },
        ..Default::default()
    });
    row![
        dot,
        text(label).size(11).wrapping(iced::widget::text::Wrapping::None).style(|theme: &Theme| {
            iced::widget::text::Style { color: Some(theme.extended_palette().danger.strong.color) }
        }),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_version_hint(
    i18n: desktop_i18n::I18n,
    status: &ShijuPackageStatus,
) -> ShijuVersionHint {
    let local_version =
        status.local_version.clone().unwrap_or_else(|| i18n.__("未安装").to_string());
    let server_version = match (&status.server_version, status.refresh) {
        (Some(version), ShijuPackageRefreshState::Failed) => {
            desktop_i18n::__!(i18n, "%s（上次检测）", version.as_str()).expect("valid version template")
        }
        (Some(version), _) => version.clone(),
        (None, ShijuPackageRefreshState::Refreshing { .. }) => i18n.__("检测中").to_string(),
        (None, ShijuPackageRefreshState::Failed) => i18n.__("未知（刷新失败）").to_string(),
        (None, ShijuPackageRefreshState::Idle | ShijuPackageRefreshState::Fresh) => {
            i18n.__("未知").to_string()
        }
    };
    let upgrade_enabled = status.local_version.is_none()
        || matches!(
            (&status.local_version, &status.server_version),
            (Some(local), Some(server)) if local != server
        );
    let detail = match status.refresh {
        ShijuPackageRefreshState::Refreshing { .. } if status.server_version.is_none() => {
            "正在检测服务端版本…"
        }
        ShijuPackageRefreshState::Refreshing { .. } => "正在刷新服务端版本…",
        ShijuPackageRefreshState::Failed if upgrade_enabled => "刷新失败，建议按上次结果前往处理",
        ShijuPackageRefreshState::Failed => "刷新失败，服务端版本为上次检测结果",
        ShijuPackageRefreshState::Idle | ShijuPackageRefreshState::Fresh
            if status.local_version.is_none() =>
        {
            "本地未安装，建议前往安装"
        }
        ShijuPackageRefreshState::Idle | ShijuPackageRefreshState::Fresh
            if status.server_version.is_none() =>
        {
            "暂未获取服务端版本"
        }
        ShijuPackageRefreshState::Idle | ShijuPackageRefreshState::Fresh if !upgrade_enabled => {
            "当前版本已是最新"
        }
        ShijuPackageRefreshState::Idle | ShijuPackageRefreshState::Fresh => {
            "版本不一致，建议前往处理"
        }
    };

    ShijuVersionHint {
        local_version,
        server_version,
        detail: i18n.__(detail).to_string(),
        upgrade_enabled,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_trigger_tooltip(
    i18n: desktop_i18n::I18n,
    status: &ShijuPackageStatus,
) -> Element<'static, Message> {
    let hint = shiju_version_hint(i18n, status);
    container(
        column![
            text(i18n.__("识矩技能版本")).size(12),
            row![text(i18n.__("本地版本：")).size(12), text(hint.local_version).size(12),],
            row![text(i18n.__("服务端版本：")).size(12), text(hint.server_version).size(12),],
            text(hint.detail).size(12),
        ]
        .spacing(5),
    )
    .padding([9, 11])
    .style(desktop_ui_controls::tooltip::tooltip_dark_style)
    .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_menu_status(state: &LoadState<Vec<InstalledSkill>>) -> ShijuMenuStatus<'_> {
    match state {
        LoadState::Idle | LoadState::Loading { .. } => ShijuMenuStatus::Loading,
        LoadState::NeedsLogin => ShijuMenuStatus::NeedsLogin,
        LoadState::Loaded(skills) if skills.is_empty() => ShijuMenuStatus::Empty,
        LoadState::Loaded(_) => ShijuMenuStatus::Loaded,
        LoadState::Error(error) => ShijuMenuStatus::Error(error),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_menu_status_text(i18n: desktop_i18n::I18n, status: ShijuMenuStatus<'_>) -> String {
    match status {
        ShijuMenuStatus::Loading => i18n.__("正在加载识矩技能…").to_string(),
        ShijuMenuStatus::NeedsLogin => i18n.__("请先登录识矩账户").to_string(),
        ShijuMenuStatus::Empty => i18n.__("暂无已安装识矩技能").to_string(),
        ShijuMenuStatus::Error(error) => i18n.format("加载失败：%s", &[error.into()]).expect("valid skill error"),
        ShijuMenuStatus::Loaded => String::new(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_refresh_action(state: &LoadState<Vec<InstalledSkill>>) -> ShijuRefreshAction {
    if matches!(state, LoadState::Loading { .. }) {
        ShijuRefreshAction { label: "刷新中…", enabled: false }
    } else {
        ShijuRefreshAction { label: "刷新功能", enabled: true }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_menu_rows<'a>(app: QuickInput<'a>) -> Vec<ShijuMenuRow<'a>> {
    let selector = app.tool_selector;
    let LoadState::Loaded(skills) = app.installed else {
        return Vec::new();
    };

    let query = app.search_query();
    skills
        .iter()
        .filter(|skill| {
            query.is_empty()
                || skill.name.to_lowercase().contains(&query)
                || skill.slug.to_lowercase().contains(&query)
        })
        .map(|skill| ShijuMenuRow {
            skill_id: skill.skill_id,
            name: &skill.name,
            version: if skill.upgrade_available {
                format!("{} → {}", skill.installed_version, skill.current_version)
            } else {
                skill.installed_version.clone()
            },
            tooltip: desktop_i18n::__!(
                app.i18n,
                "%s\n标识：%s\n版本：%s\n\n%s",
                skill.name.as_str(),
                skill.slug.as_str(),
                skill.installed_version.as_str(),
                skill.description.as_str()
            )
            .expect("valid skill tooltip template"),
            selected: selector
                .is_some_and(|selector| selector.is_shiju_skill_selected(skill.skill_id)),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_tooltip(row: &ShijuMenuRow<'_>) -> Element<'static, Message> {
    container(
        text(row.tooltip.clone())
            .size(12)
            .width(Length::Fixed(276.0))
            .wrapping(iced::widget::text::Wrapping::Word),
    )
    .padding([9, 11])
    .style(desktop_ui_controls::tooltip::tooltip_dark_style)
    .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_menu_view(app: QuickInput<'_>) -> Element<'_, Message> {
    let i18n = app.i18n;
    let refresh_action = shiju_refresh_action(app.installed);
    let refresh_button = button(
        row![
            super::icons::icon_svg(Icon::ArrowRepeat, 13.0),
            text(i18n.__(refresh_action.label)).size(12),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    )
    .on_press_maybe(refresh_action.enabled.then(shiju_refresh_message))
    .padding([8, 10])
    .style(|theme: &Theme, status| styles::shiju_skill_button_style(theme, status, false));
    let main_upgrade = shiju_update_available(app.package_status);
    let function_upgrades = shiju_function_upgrade_count(app.installed);
    let upgrade_enabled = function_upgrades > 0
        || shiju_version_hint(i18n, app.package_status).upgrade_enabled;
    let mut upgrade_content = row![
        text(i18n.__("前往识矩技能升级")).size(12).wrapping(iced::widget::text::Wrapping::None)
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center);
    if main_upgrade {
        upgrade_content = upgrade_content.push(shiju_update_badge(i18n.__("主技能").to_string()));
    }
    if function_upgrades > 0 {
        upgrade_content = upgrade_content.push(shiju_update_badge(
            i18n.format("%s项功能", &[function_upgrades.to_string().into()])
                .expect("valid function upgrade count"),
        ));
    }
    let upgrade_button = button(upgrade_content)
        .on_press(shiju_upgrade_message())
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |theme: &Theme, status| {
            styles::shiju_upgrade_button_style(theme, status, upgrade_enabled)
        });
    let status = shiju_menu_status(app.installed);
    let rows = shiju_menu_rows(app);
    let item_count = match app.installed {
        LoadState::Loaded(skills) => skills.len().max(1),
        _ => 1,
    } + usize::from(app.package_status.local_version.is_none());
    let mut items = column![].spacing(3).width(Length::Fill);
    if app.package_status.local_version.is_none() {
        items = items.push(
            button(
                text(app.i18n.__("安装识矩原生技能"))
                    .size(12),
            )
            .on_press(Message::PrepareNativeShijuSkill)
            .padding([8, 10])
            .width(Length::Fill)
            .style(|theme: &Theme, status| styles::shiju_skill_button_style(theme, status, false)),
        );
    }

    if status == ShijuMenuStatus::Loaded && rows.is_empty() && !app.search_query().is_empty() {
        items = items.push(app.no_matches());
    } else if status != ShijuMenuStatus::Loaded {
        items = items.push(
            container(
                text(match status {
                    ShijuMenuStatus::Error(error) => desktop_i18n::__!(
                        app.i18n,
                        "加载失败：%s",
                        error
                    )
                    .expect("valid skill error template"),
                    _ => shiju_menu_status_text(app.i18n, status),
                })
                .size(12)
                .style(|theme: &Theme| iced::widget::text::Style {
                    color: Some(theme.palette().text.scale_alpha(0.66)),
                }),
            )
            .padding([9, 10]),
        );
    }

    for row in rows {
        let mut content =
            row![text(row.name).size(12).width(Length::Fill), text(row.version.clone()).size(12),]
                .spacing(8)
                .align_y(iced::Alignment::Center);
        if row.selected {
            content = content.push(super::icons::icon_svg(Icon::Check, 13.0));
        }
        let selected = row.selected;
        let skill_id = row.skill_id;
        let skill_button = button(content)
            .on_press(shiju_select_message(skill_id))
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |theme: &Theme, status| {
                styles::shiju_skill_button_style(theme, status, selected)
            });
        items = items.push(
            Tooltip::new(skill_button, shiju_tooltip(&row), TooltipPosition::Right)
                .gap(6.0)
                .snap_within_viewport(true),
        );
    }

    let items = shortcut_menu_items(items, item_count).height(search_results_height(item_count));

    let header = app.search_header(refresh_button);
    container(column![upgrade_button, header, items].spacing(3).width(Length::Fill))
        .padding(6)
        .width(Length::Fixed(300.0))
        .style(styles::quick_message_menu_style)
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn shiju_menu(app: QuickInput<'_>) -> Element<'_, Message> {
    let active = app.shiju_skill;
    let mut trigger_content = row![text(shiju_trigger_label(app.i18n, app.installed)).size(12)]
        .spacing(5)
        .align_y(iced::Alignment::Center);
    let upgrade_count = shiju_upgrade_count(app);
    if upgrade_count > 0 {
        let i18n = app.i18n;
        trigger_content = trigger_content.push(shiju_update_badge(
            i18n.format("%s 项待升级", &[upgrade_count.to_string().into()])
                .expect("valid upgrade count"),
        ));
    }
    let trigger_button = shortcut_trigger(
        trigger_content.push(dropdown_icon()),
        Message::ToggleShijuSkillMenu,
        active,
    );
    let trigger = Tooltip::new(
        trigger_button,
        shiju_trigger_tooltip(
            app.i18n,
            app.package_status,
        ),
        TooltipPosition::Bottom,
    )
    .gap(6.0)
    .snap_within_viewport(true);

    if !active {
        return trigger.into();
    }
    AboveOverlay::new(trigger, shiju_menu_view(app))
        .show(active)
        .block_background_events(true)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(Message::ToggleShijuSkillMenu)
        .into()
}

pub struct WorkspacePicker<'a, M> {
    pub i18n: desktop_i18n::I18n,
    pub projects: &'a [String],
    pub project_labels: &'a [String],
    pub project_style: Option<WorkspaceProjectStyle<'a, M>>,
    pub selected: Option<&'a str>,
    pub current: Option<&'a str>,
    pub query: &'a str,
    pub open: bool,
    pub within_window: bool,
}

#[derive(Clone)]
pub struct WorkspaceProjectStyle<'a, M> {
    pub order: Option<&'a ProjectOrder>,
    pub workbench_order: Vec<&'a str>,
    pub metadata: &'a [RecentProjectMeta],
    pub avatar: fn(&str, &str, Option<&str>, Option<&str>, f32) -> Element<'a, M>,
}

impl<'a, M: 'a> WorkspaceProjectStyle<'a, M> {
    fn project_meta(&self, path: &str) -> Option<&RecentProjectMeta> {
        self.metadata.iter().find(|meta| meta.path == path)
    }

    fn avatar(&self, label: &str, path: &str, size: f32) -> Element<'a, M> {
        let meta = self.project_meta(path);
        let icon = meta.and_then(|meta| meta.icon.as_deref());
        let color = meta.and_then(|meta| meta.icon_color.as_deref());
        (self.avatar)(label, path, icon, color, size)
    }

    fn is_pinned(&self, path: &str) -> bool {
        self.order.is_some_and(|order| order.is_pinned(path))
    }

    fn sort(&self, projects: &mut [&str]) {
        if !self.workbench_order.is_empty() {
            let positions: std::collections::HashMap<_, _> = self
                .workbench_order
                .iter()
                .copied()
                .enumerate()
                .map(|(index, path)| (path, index))
                .collect();
            projects.sort_by_cached_key(|path| positions.get(path).copied().unwrap_or(usize::MAX));
        }
        if let Some(order) = self.order {
            order.sort(projects, |path| path);
        }
    }
}

fn workspace_label<'a, M: 'a>(app: &WorkspacePicker<'a, M>, path: &str) -> String {
    app.projects
        .iter()
        .position(|candidate| candidate == path)
        .and_then(|index| app.project_labels.get(index))
        .map(String::as_str)
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .or_else(|| {
            let name = app.project_style.as_ref()?.project_meta(path)?.name.trim();
            (!name.is_empty()).then_some(name)
        })
        .map(str::to_string)
        .or_else(|| {
            std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| path.to_string())
}

fn workspace_select_message(path: String) -> Message {
    Message::Batch(vec![
        Message::WorkSpacePickerClosed,
        Message::SwitchWorkSpacePressed(path),
    ])
}

fn workspace_add_message() -> Message {
    Message::Batch(vec![
        Message::WorkSpacePickerClosed,
        Message::OpenFolderPressed,
    ])
}

fn workspace_menu_divider<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new().height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .style(|theme: &Theme| container::Style {
            background: Some(iced::Background::Color(
                theme.extended_palette().background.strong.color.scale_alpha(0.52),
            )),
            ..Default::default()
        })
        .into()
}

fn workspace_add_button<'a, M: Clone + 'a>(i18n: desktop_i18n::I18n, add: M) -> Element<'a, M> {
    button(
        row![
            super::icons::icon_svg(Icon::Plus, 13.0),
            text(i18n.__("新增项目")).size(12).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(add)
    .padding([8, 10])
    .width(Length::Fill)
    .style(|theme: &Theme, status| styles::shiju_skill_button_style(theme, status, false))
    .into()
}

pub fn workspace_search_id() -> iced::widget::Id {
    iced::widget::Id::new("composer-workspace-search")
}

pub fn workspace_results_id() -> iced::widget::Id {
    iced::widget::Id::new("composer-workspace-results")
}

pub fn workspace_menu_view<'a, M: Clone + 'a>(
    app: &WorkspacePicker<'a, M>,
    search_changed: impl Fn(String) -> M + 'a,
    select: impl Fn(String) -> M,
    clear: Option<M>,
    add: Option<M>,
) -> Element<'a, M> {
    let query = app.query.trim().to_lowercase();
    let extra = app.current.into_iter().chain(app.selected.filter(|path| Some(*path) != app.current));
    let mut projects: Vec<_> = app
        .projects
        .iter()
        .map(String::as_str)
        .chain(extra.filter(|path| !app.projects.iter().any(|item| item.as_str() == *path)))
        .filter(|path| !path.trim().is_empty())
        .collect();
    let project_style = app.project_style.as_ref();
    if let Some(style) = project_style {
        style.sort(&mut projects);
    }
    let default_label = app.i18n.__("默认工作区");
    let project_count = projects.len() + usize::from(clear.is_some());
    let matches: Vec<_> = projects
        .into_iter()
        .map(|path| (path, workspace_label(app, path)))
        .filter(|(path, label)| {
            query.is_empty()
                || label.to_lowercase().contains(&query)
                || path.to_lowercase().contains(&query)
        })
        .collect();
    let clear = clear.filter(|_| query.is_empty() || default_label.to_lowercase().contains(&query));
    let submit = match (matches.as_slice(), &clear) {
        ([(path, _)], None) => Some(select((*path).to_owned())),
        ([], Some(clear)) => Some(clear.clone()),
        _ => None,
    };
    let search = text_input(app.i18n.__("搜索项目"), app.query)
        .id(workspace_search_id())
        .on_input(search_changed)
        .on_submit_maybe(submit)
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style);
    let mut items = column![].spacing(3).width(Length::Fill);

    if matches.is_empty() && clear.is_none() {
        let label = if query.is_empty() { "暂无空间" } else { "没有匹配的项目" };
        items = items.push(
            container(text(app.i18n.__(label)).size(12).style(settings_muted_text_style))
                .padding([9, 10]),
        );
    }
    for (path, label) in matches {
        let selected = app.selected == Some(path);
        let mut content = if let Some(style) = project_style {
            let mut project = row![
                style.avatar(&label, path, 20.0),
                SingleLineLabel::new(label.clone(), 13.0),
            ];
            if style.is_pinned(path) {
                project = project
                    .push(super::icons::icon_svg(Icon::StarFill, 11.0).style(icon_btn_svg_style));
            }
            project
        } else {
            row![
                super::icons::icon_svg(Icon::FolderOpen, 13.0),
                text(label.clone())
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
        }
        .spacing(8)
        .align_y(iced::Alignment::Center);
        if selected {
            content = content.push(super::icons::icon_svg(Icon::Check, 13.0));
        }
        let option = button(content)
            .on_press(select(path.to_owned()))
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |theme, status| styles::shiju_skill_button_style(theme, status, selected));
        items = items.push(desktop_ui_controls::tooltip::project_tooltip(
            option,
            label,
            path,
            iced::widget::tooltip::Position::Right,
        ));
    }

    if let Some(clear) = clear {
        items = items.push(
            button(text(default_label).size(13))
                .on_press(clear)
                .padding([8, 10])
                .width(Length::Fill)
                .style(|theme, status| styles::shiju_skill_button_style(theme, status, false)),
        );
    }

    let items = scrollable(container(items).padding([0, 7]))
        .id(workspace_results_id())
        .height(Length::Fill)
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH)
                .scroller_width(QUICK_MESSAGE_MENU_SCROLLBAR_WIDTH)
                .spacing(QUICK_MESSAGE_MENU_SCROLLBAR_GAP),
        ));
    let row_height = if project_style.is_some() { 42.0 } else { 36.0 };
    let list_height = (project_count.max(1) as f32 * row_height).min(QUICK_MESSAGE_MENU_MAX_HEIGHT);
    let mut menu = column![search, items].spacing(6).width(Length::Fill);
    let header_footer_height = if let Some(add) = add {
        menu = menu.push(workspace_menu_divider()).push(workspace_add_button(app.i18n, add));
        97.0
    } else {
        56.0
    };
    container(menu)
        .padding(8)
        .height(Length::Fixed(header_footer_height + list_height))
        .width(Length::Fixed(300.0))
        .style(styles::quick_message_menu_style)
        .into()
}

pub fn workspace_menu<'a>(
    app: QuickInput<'a>,
    project_style: Option<WorkspaceProjectStyle<'a, Message>>,
) -> Element<'a, Message> {
    workspace_picker(
        WorkspacePicker {
            i18n: app.i18n,
            projects: app.recent_projects,
            project_labels: app.recent_projects_edits,
            project_style,
            selected: app.project_path,
            current: None,
            query: app.workspace_query,
            open: app.work_space_picker_open,
            within_window: false,
        },
        Message::WorkSpacePickerToggled,
        Message::WorkSpacePickerClosed,
        Message::WorkSpacePickerQueryChanged,
        workspace_select_message,
        None,
        Some(workspace_add_message()),
    )
}

pub fn workspace_picker<'a, M: Clone + 'a>(
    app: WorkspacePicker<'a, M>,
    toggle: M,
    close: M,
    search_changed: impl Fn(String) -> M + 'a,
    select: impl Fn(String) -> M,
    clear: Option<M>,
    add: Option<M>,
) -> Element<'a, M> {
    let active = app.open;
    let label = app
        .selected
        .map(|path| workspace_label(&app, path))
        .unwrap_or_else(|| app.i18n.__("选择空间").to_string());
    let project = app.selected.zip(app.project_style.as_ref());
    let workspace_icon = if let Some((path, style)) = project {
        style.avatar(&label, path, 20.0)
    } else {
        super::icons::icon_svg(Icon::FolderOpen, 14.0)
            .style(move |theme: &Theme, _| iced::widget::svg::Style {
                color: Some(super::styles::selector_text_color(theme, active).scale_alpha(0.88)),
            })
            .into()
    };
    let pinned = project.is_some_and(|(path, style)| style.is_pinned(path));
    let trigger = workspace_control(&label, workspace_icon, pinned, active, Some(toggle));
    let trigger = match app.selected.filter(|_| !active) {
        Some(path) => desktop_ui_controls::tooltip::project_tooltip(
            trigger,
            label,
            path,
            iced::widget::tooltip::Position::Top,
        ),
        None => trigger,
    };

    if !active {
        return trigger;
    }
    let menu = workspace_menu_view(&app, search_changed, select, clear, add);
    if app.within_window {
        return desktop_ui_controls::overlays::BelowOverlay::new(trigger, menu)
            .show(true)
            .within_window()
            .prefer_above()
            .gap(6.0)
            .dismiss_on_escape()
            .on_close(close)
            .into();
    }
    AboveOverlay::new(trigger, menu)
        .show(true)
        .block_background_events(true)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(close)
        .into()
}

pub fn fixed_workspace<'a, M: Clone + 'a>(
    label: &str,
    path: &'a str,
    avatar: Element<'a, M>,
    pinned: bool,
) -> Element<'a, M> {
    let control = workspace_control(label, avatar, pinned, false, None);
    desktop_ui_controls::tooltip::project_tooltip(
        control,
        label.to_owned(),
        path,
        iced::widget::tooltip::Position::Top,
    )
}

fn workspace_control<'a, M: Clone + 'a>(
    label: &str,
    avatar: Element<'a, M>,
    pinned: bool,
    active: bool,
    toggle: Option<M>,
) -> Element<'a, M> {
    let short_label = desktop_chat_tools::text_layout::truncate_chars(label, 25);
    let mut content = row![avatar, text(short_label).size(12)];
    if pinned {
        content = content.push(super::icons::icon_svg(Icon::StarFill, 11.0).style(icon_btn_svg_style));
    }
    if toggle.is_some() {
        let icon = if active { Icon::ChevronUp } else { Icon::ChevronDown };
        let chevron = super::icons::icon_svg(icon, 10.0).style(move |theme: &Theme, _| {
            iced::widget::svg::Style {
                color: Some(super::styles::selector_chevron_color(theme, active)),
            }
        });
        content = content.push(chevron);
    }
    let content = container(content.spacing(7).align_y(iced::Alignment::Center))
        .center_y(BOTTOM_BAR_ICON_BUTTON_SIZE);
    match toggle {
        Some(toggle) => button(content)
            .on_press(toggle)
            .padding([0, 9])
            .style(move |theme, status| {
                super::styles::selector_pill_button_style(theme, status, active)
            })
            .into(),
        None => content
            .padding([0, 9])
            .style(|theme| container::Style {
                text_color: Some(super::styles::selector_text_color(theme, false)),
                ..Default::default()
            })
            .into(),
    }
}

fn input_strip_control_order(
    app: QuickInput<'_>,
    starter: Option<(ComposerScene, Option<usize>)>,
) -> Vec<InputStripControl> {
    let mut controls = Vec::with_capacity(5);
    #[cfg(not(target_arch = "wasm32"))]
    if desktop_ui_controls::shiju_cloud_enabled() {
        controls.push(InputStripControl::Shiju);
    }
    if !app.quick_messages.is_empty() {
        controls.push(InputStripControl::GeneralActions);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(open) = app.media_shortcuts {
        controls.push(InputStripControl::MediaShortcuts(open));
    }
    if let Some((scene, category)) = starter {
        controls.push(InputStripControl::Categories(scene, category));
    }
    if !app.quick_messages.is_empty() && app.project_is_git_repo {
        controls.push(InputStripControl::GitActions);
    }
    controls
}

pub fn view(
    app: QuickInput<'_>,
    starter: Option<(ComposerScene, Option<usize>)>,
) -> Element<'_, Message> {
    let (general, git) = grouped_indices(app.quick_messages);
    let mut controls = row![].spacing(6).align_y(iced::Alignment::Center);
    for control in input_strip_control_order(app, starter) {
        controls = match control {
            #[cfg(not(target_arch = "wasm32"))]
            InputStripControl::Shiju => controls.push(shiju_menu(app)),
            InputStripControl::GeneralActions => {
                controls.push(group_menu(app, QuickMessageGroup::General, &general))
            }
            #[cfg(not(target_arch = "wasm32"))]
            InputStripControl::MediaShortcuts(open) => {
                controls.push(super::media_shortcuts::menu(app, open))
            }
            InputStripControl::Categories(scene, category) => {
                controls.push(super::starter::category_selector(
                    app.i18n,
                    scene,
                    category,
                    app.category_menu_open,
                ))
            }
            InputStripControl::GitActions => {
                controls.push(group_menu(app, QuickMessageGroup::Git, &git))
            }
        };
    }
    if desktop_ui_controls::shiju_cloud_enabled() && let Some(open) = app.employee_commands {
        controls = controls.push(super::employee_commands::menu(app.i18n, open));
    }
    container(controls.wrap().vertical_spacing(5))
        .width(Length::Fill)
        .into()
}


#[derive(Clone, Copy)]
pub struct QuickInput<'a> {
    pub i18n: desktop_i18n::I18n,
    pub quick_messages: &'a [QuickMessageConfig],
    pub shortcut_search: Option<&'a str>,
    pub quick_message_group: Option<QuickMessageGroup>,
    pub employee_commands: Option<bool>,
    pub category_menu_open: bool,
    pub recommended_prompt: bool,
    pub recommended_prompts: Option<&'a [String]>,
    pub project_is_git_repo: bool,
    pub recent_projects: &'a [String],
    pub recent_projects_edits: &'a [String],
    pub project_path: Option<&'a str>,
    pub work_space_picker_open: bool,
    pub workspace_query: &'a str,
    #[cfg(not(target_arch = "wasm32"))]
    pub shiju_skill: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub media_shortcuts: Option<bool>,
    #[cfg(not(target_arch = "wasm32"))]
    pub knowledge_open: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub workbench_task_scheduler: Option<super::workbench_task_shortcut::Scheduler<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub media_models: Option<super::media_shortcuts::MediaModelPicker<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub selected_media_model: Option<&'a str>,
    #[cfg(not(target_arch = "wasm32"))]
    pub installed: &'a LoadState<Vec<InstalledSkill>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub package_status: &'a ShijuPackageStatus,
    #[cfg(not(target_arch = "wasm32"))]
    pub tool_selector: Option<&'a desktop_chat_tools::state::SessionToolSelectorState>,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "quick_test_fixtures.rs"]
mod fixtures;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "quick_messages_tests.rs"]
mod quick_messages_tests;
