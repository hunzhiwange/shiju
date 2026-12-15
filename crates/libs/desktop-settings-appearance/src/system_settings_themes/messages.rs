use super::state::ThemeEditorTab;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePaletteField {
    Background,
    Text,
    Primary,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChromeField {
    InputBg,
    InputBorder,
    InputText,
    PanelBg,
    PanelBorder,
    ButtonBg,
    ButtonText,
    RadiusPx,
    PanelAlpha,
    ChatHeaderAlpha,
    ChatBodyAlpha,
    ChatInputAlpha,
    ChatHeaderImageFit,
    ChatBodyImageFit,
    ChatInputImageFit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeColorPickerTarget {
    Palette(ThemePaletteField),
    Chrome(ThemeChromeField),
}

#[derive(Debug, Clone)]
pub enum ThemesMessage {
    Refresh,
    GalleryPrevPage,
    GalleryNextPage,
    ImportPack,
    ImportPackPicked(Option<String>),
    ExportPack(String),
    ExportPackPicked {
        theme_id: String,
        path: Option<String>,
    },
    ApplyBuiltin(String),
    ApplyCustom(String),
    DeleteCustom(String),
    NewThemeRequested,
    Duplicate { id: String, source: super::gallery::ThemeGallerySource, name: String },
    EditCustom(String),
    EditBuiltin(String),
    RestoreBuiltinDefault(String),
    RestorePresetDefault(String),
    CancelEdit,
    EditorTabSelected(ThemeEditorTab),
    DraftNameChanged(String),
    DraftTaglineChanged(String),
    DraftPaletteChanged(ThemePaletteField, String),
    PickCover,
    CoverPicked(Option<String>),
    ClearCover,
    PickBackground,
    BackgroundPicked(Option<String>),
    ClearBackground,
    PickChatHeader,
    ChatHeaderPicked(Option<String>),
    ClearChatHeader,
    PickChatBody,
    ChatBodyPicked(Option<String>),
    ClearChatBody,
    PickChatInput,
    ChatInputPicked(Option<String>),
    ClearChatInput,
    DraftChromeChanged(ThemeChromeField, String),
    ColorPickerToggled(ThemeColorPickerTarget),
    ColorPickerClosed,
    ColorPickerColorChanged(String),
    ColorPickerFormatChanged(desktop_ui_controls::color_picker::ColorFormat),
    SaveDraft,
}
