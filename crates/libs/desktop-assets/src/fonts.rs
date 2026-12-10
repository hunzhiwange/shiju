//! 桌面端字体资源模块，集中暴露内置字体字节并按应用启动需求加载字体。

use std::borrow::Cow;

#[cfg(target_os = "macos")]
mod macos;

const BUNDLED_UI_FONT: &str = "Noto Sans CJK SC";

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub fn configure_ui_fonts() {
    #[cfg(target_os = "macos")]
    macos::configure_macos_ui_fonts();

    #[cfg(target_arch = "wasm32")]
    {
        // Explicit Font::DEFAULT styles also need a family bundled in the Web build.
        use iced::advanced::graphics::text::font_system;

        let mut fonts = font_system().write().expect("Write font system");
        fonts.raw().db_mut().set_sans_serif_family(BUNDLED_UI_FONT);
    }
}

pub fn ui_font_name() -> &'static str {
    #[cfg(target_os = "macos")]
    if let Some(name) = macos::system_ui_family() {
        return name;
    }

    BUNDLED_UI_FONT
}

/// JETBRAINS_MONO_REGULAR 提供跨模块复用的稳定常量。
pub const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// JETBRAINS_MONO_BOLD 提供标题、徽章等强调文本使用的内置粗体字面。
pub const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Bold.ttf");

/// NOTO_SANS_CJK_SC_REGULAR 提供跨模块复用的稳定常量。
pub const NOTO_SANS_CJK_SC_REGULAR: &[u8] =
    include_bytes!("../../../../assets/fonts/NotoSansCJKsc-Regular.otf");

/// NOTO_SANS_CJK_SC_BOLD 提供中文标题、徽章等强调文本使用的内置粗体字面。
pub const NOTO_SANS_CJK_SC_BOLD: &[u8] =
    include_bytes!("../../../../assets/fonts/NotoSansCJKsc-Bold.otf");

/// 加载 all 数据。
///
/// 读取失败时按调用方约定回退为空值或默认值，避免 UI 因局部数据缺失而中断。
pub fn load_all() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(JETBRAINS_MONO_REGULAR),
        Cow::Borrowed(JETBRAINS_MONO_BOLD),
        Cow::Borrowed(NOTO_SANS_CJK_SC_REGULAR),
        Cow::Borrowed(NOTO_SANS_CJK_SC_BOLD),
    ]
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod fonts_tests;
