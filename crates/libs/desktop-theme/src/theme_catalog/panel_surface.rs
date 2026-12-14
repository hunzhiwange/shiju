use std::path::Path;

use iced::widget::image::Handle as ImageHandle;
use iced::widget::{Image, Stack};
use iced::{ContentFit, Element, Length};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelImageFit {
    #[default]
    Cover,
    Contain,
    Fill,
    ScaleDown,
    None,
}

impl PanelImageFit {
    pub const ALL: [Self; 5] =
        [Self::Cover, Self::Contain, Self::Fill, Self::ScaleDown, Self::None];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Fill => "fill",
            Self::ScaleDown => "scale_down",
            Self::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cover => "覆盖裁剪",
            Self::Contain => "完整容纳",
            Self::Fill => "拉伸填满",
            Self::ScaleDown => "仅缩小",
            Self::None => "原始尺寸",
        }
    }

    pub fn to_content_fit(self) -> ContentFit {
        match self {
            Self::Cover => ContentFit::Cover,
            Self::Contain => ContentFit::Contain,
            Self::Fill => ContentFit::Fill,
            Self::ScaleDown => ContentFit::ScaleDown,
            Self::None => ContentFit::None,
        }
    }

    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        match theme_model::normalize_panel_image_fit(value)? {
            "cover" => Ok(Self::Cover),
            "contain" => Ok(Self::Contain),
            "fill" => Ok(Self::Fill),
            "scale_down" => Ok(Self::ScaleDown),
            "none" => Ok(Self::None),
            other => Err(format!("unsupported normalized panel image fit `{other}`")),
        }
    }
}

impl std::fmt::Display for PanelImageFit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

pub fn with_panel_background<'a, Message: 'a>(
    content: Element<'a, Message>,
    path: Option<&Path>,
    fit: PanelImageFit,
) -> Element<'a, Message> {
    let Some(path) = path.filter(|p| p.is_file()) else {
        return content;
    };

    let image: Element<'a, Message> = Image::new(ImageHandle::from_path(path.to_path_buf()))
        .content_fit(fit.to_content_fit())
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    Stack::new().push(content).push_under(image).width(Length::Fill).clip(true).into()
}

#[cfg(test)]
#[path = "panel_surface_tests.rs"]
mod panel_surface_tests;
