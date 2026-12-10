//! 预览面板视图组件。
//!
//! 本模块负责预览内容、菜单、面包屑、LSP 标识或浮层宿主的局部构建。

use super::ContentMessage as Message;
use super::markdown_content::MarkdownContent;
use desktop_assets::assets::Icon;
use desktop_ui_controls::icons::icon_svg;
/// 重新导出 use iced::widget::image::{Handle as ImageHandle, Image}，让上层模块通过稳定路径访问。
use iced::widget::image::{Handle as ImageHandle, Image};
/// 重新导出 use iced::widget::mouse_area，让上层模块通过稳定路径访问。
#[cfg(not(target_arch = "wasm32"))]
use iced::widget::mouse_area;
/// 重新导出 use iced::widget::svg::{Handle as SvgHandle, Svg}，让上层模块通过稳定路径访问。
use iced::widget::svg::{Handle as SvgHandle, Svg};
/// 重新导出 use iced::widget::{container, scrollable, text}，让上层模块通过稳定路径访问。
use iced::widget::{container, scrollable, text};
/// 重新导出 use iced::{Element, Length}，让上层模块通过稳定路径访问。
use iced::{Element, Length};

pub fn preview_unavailable<'a, M: 'a>(label: String) -> Element<'a, M> {
    container(
        iced::widget::column![
            icon_svg(Icon::File, 24.0),
            text(label)
                .size(15)
                .align_x(iced::alignment::Horizontal::Center)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .align_x(iced::Alignment::Center)
        .spacing(10),
    )
    .padding(16)
    .center(Length::Fill)
    .into()
}

/// 构建 content base 对应的 Iced 界面片段或中间数据。
pub fn build_content_base<'a, External: Clone + 'static>(
    tab: Option<ContentTab<'a, External>>,
    active_path: bool,
    i18n: desktop_i18n::I18n,
    empty: Element<'a, Message<External>>,
    #[cfg(not(target_arch = "wasm32"))] overlay: Element<'a, Message<External>>,
) -> Element<'a, Message<External>> {
    if active_path {
        if let Some(tab) = tab {
            let ext = std::path::Path::new(tab.path)
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            let is_raster = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp");
            let is_svg = ext.as_str() == "svg";
            if is_raster {
                let img = Image::new(ImageHandle::from_path(tab.path))
                    .width(Length::Fill)
                    .height(Length::Fill);
                scrollable(container(img).width(Length::Fill))
                    .height(Length::Fill)
                    .id(tab.scroll_id)
                    .into()
            } else if is_svg {
                let svg = Svg::new(SvgHandle::from_path(tab.path))
                    .width(Length::Fill)
                    .height(Length::Fill);
                scrollable(container(svg).width(Length::Fill))
                    .height(Length::Fill)
                    .id(tab.scroll_id)
                    .into()
            } else {
                if let Some(message) = tab.message {
                    return container(text(message))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into();
                }
                if let Some(preview) = tab.markdown_preview {
                    let preview = preview.map(Message::External);
                    let preview = if tab.truncated {
                        iced::widget::column![text(i18n.__("文件较大，预览已截断。")), preview]
                            .into()
                    } else {
                        preview
                    };
                    return MarkdownContent::previewing(preview);
                }

                let editor_view = tab.editor.content_view(Message::EditorEvent);

                let editor_view: Element<'_, Message<External>> = if tab.truncated {
                    iced::widget::column![
                        text(
                            i18n
                                .__("文件较大，预览已截断。")
                        ),
                        editor_view
                    ]
                    .into()
                } else {
                    editor_view
                };
                #[cfg(not(target_arch = "wasm32"))]
                let editor_view = {
                    let editor_stack = iced::widget::stack![editor_view, overlay];
                    mouse_area(editor_stack)
                        .on_enter(Message::MouseEntered)
                        .on_exit(Message::MouseExited)
                };
                let editor_view =
                    container(editor_view).width(Length::Fill).height(Length::Fill).into();
                if tab.editor.supports_markdown_preview() {
                    MarkdownContent::editing(editor_view)
                } else {
                    editor_view
                }
            }
        } else {
            container(text(i18n.__("未找到预览")))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    } else { empty }
}

pub struct ContentTab<'a, External> {
    pub path: &'a str,
    pub editor: &'a crate::components::editor::Editor,
    pub scroll_id: iced::widget::Id,
    pub truncated: bool,
    pub message: Option<String>,
    pub markdown_preview: Option<Element<'a, External>>,
}
