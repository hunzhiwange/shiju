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

pub const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf");

pub const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Bold.ttf");

pub const NOTO_SANS_CJK_SC_REGULAR: &[u8] =
    include_bytes!("../../../../assets/fonts/NotoSansCJKsc-Regular.otf");

pub const NOTO_SANS_CJK_SC_BOLD: &[u8] =
    include_bytes!("../../../../assets/fonts/NotoSansCJKsc-Bold.otf");

pub fn load_all() -> Vec<Cow<'static, [u8]>> {
    #[cfg(target_os = "macos")]
    {
        vec![Cow::Borrowed(JETBRAINS_MONO_REGULAR), Cow::Borrowed(JETBRAINS_MONO_BOLD)]
    }

    #[cfg(not(target_os = "macos"))]
    {
        vec![
            Cow::Borrowed(JETBRAINS_MONO_REGULAR),
            Cow::Borrowed(JETBRAINS_MONO_BOLD),
            Cow::Borrowed(NOTO_SANS_CJK_SC_REGULAR),
            Cow::Borrowed(NOTO_SANS_CJK_SC_BOLD),
        ]
    }
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod fonts_tests;
