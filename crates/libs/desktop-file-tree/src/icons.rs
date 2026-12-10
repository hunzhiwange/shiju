//! 工作空间文件树中的文件和工具图标。

use desktop_assets::assets::Icon;
use desktop_ui_controls::icons::{file_icon_svg, icon_svg};
use iced::widget::svg::Svg;

pub use desktop_assets::assets::file_icon_for;

pub const ICON_SIZE: f32 = 14.0;

pub fn file_name_icon_svg(name: &str) -> Svg<'static> {
    file_icon_svg(file_icon_for(name), ICON_SIZE)
}

pub fn themed_icon_svg<'a>(icon: Icon) -> Svg<'a> {
    icon_svg(icon, ICON_SIZE)
}
