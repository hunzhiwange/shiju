//! Model configuration page layout; sibling page content is supplied by the host.
use crate::state::ModelConfigTab;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::help::settings_hover_help;
use desktop_ui_controls::system_settings_common::{
    settings_error_banner, settings_tab_button, settings_tab_row,
};
use iced::{
    Alignment, Element, Length,
    widget::{column, row},
};
#[derive(Clone, Copy)]
pub struct ModelTabDescriptor {
    pub tab: ModelConfigTab,
    pub label: &'static str,
    help: &'static str,
    pub keywords: &'static [&'static str],
}
impl ModelTabDescriptor {
    const fn new(
        tab: ModelConfigTab,
        label: &'static str,
        help: &'static str,
        keywords: &'static [&'static str],
    ) -> Self {
        Self { tab, label, help, keywords }
    }
}
pub const MODEL_TABS: &[ModelTabDescriptor] = &[
    ModelTabDescriptor::new(
        ModelConfigTab::Models,
        "模型",
        "浏览已连接 provider 的模型目录，搜索、筛选并切换模型可用状态。",
        &[
            "models",
            "搜尋模型",
            "搜索模型",
            "模型详情",
            "提供商",
            "模型 id",
            "上下文窗口",
            "最大输出",
            "温度",
        ],
    ),
    ModelTabDescriptor::new(
        ModelConfigTab::ModelRoutes,
        "模型路由",
        "将匹配模式映射到指定 provider/model，并与查询分类优先级保持一致。",
        &["model routes", "模型路由", "routing", "匹配模式", "pattern", "priority", "优先级"],
    ),
    ModelTabDescriptor::new(
        ModelConfigTab::QueryClassification,
        "模型分类",
        "将请求 pattern 映射到已配置的模型路由。",
        &["model classification", "模型分類", "classification", "rules", "查询分类", "规则"],
    ),
    ModelTabDescriptor::new(
        ModelConfigTab::Multimodal,
        "多模态",
        "设置图片输入限制、视觉理解和媒体任务默认模型。",
        &[
            "multimodal",
            "image",
            "vision",
            "图片模型",
            "OCR",
            "文字提取",
            "远程抓取",
            "remote fetch",
        ],
    ),
];

pub fn view<'a, M: Clone + 'static>(
    active: ModelConfigTab,
    locale: config_ui::DesktopLocale,
    content: Element<'a, M>,
    error: Option<String>,
    selected: fn(ModelConfigTab) -> M,
    render_help: impl FnOnce(&'static str, &'static str) -> Element<'a, M>,
) -> Element<'a, M> {
    let i18n = I18n::new(locale);
    let tabs = settings_tab_row(MODEL_TABS.iter().map(|descriptor| {
        settings_tab_button(
            i18n.__(descriptor.label),
            descriptor.tab == active,
            Some(selected(descriptor.tab)),
        )
        .into()
    }))
    .width(Length::Fill)
    .wrap();
    let mut header = row![tabs].spacing(8).align_y(Alignment::Center);
    if let Some(descriptor) = MODEL_TABS.iter().find(|descriptor| descriptor.tab == active) {
        header = header.push(settings_hover_help(render_help(
            i18n.__(descriptor.label),
            i18n.__(descriptor.help),
        )));
    }
    let mut sections = column![header].spacing(16).width(Length::Fill);
    if let Some(error) = error {
        sections = sections.push(settings_error_banner(error));
    }
    sections.push(content).into()
}
