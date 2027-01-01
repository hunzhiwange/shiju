use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

const MAX_NAME_CHARS: usize = 80;
const MAX_TAGLINE_CHARS: usize = 160;

pub const MAX_BLUR_RADIUS_PX: u8 = 48;
pub const MAX_SPECULAR_INTENSITY: u8 = 100;
pub const MAX_HAIRLINE_ALPHA: u8 = 100;
pub const MAX_SIDEBAR_FADE_PX: u16 = 120;
pub const MAX_ICON_TOKEN_LEN: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassStyle {
    Solid,
    Frosted,
    #[default]
    Liquid,
    Obsidian,
}

impl GlassStyle {
    pub const ALL: &'static [Self] = &[Self::Solid, Self::Frosted, Self::Liquid, Self::Obsidian];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Frosted => "frosted",
            Self::Liquid => "liquid",
            Self::Obsidian => "obsidian",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "solid" => Some(Self::Solid),
            "frosted" => Some(Self::Frosted),
            "liquid" => Some(Self::Liquid),
            "obsidian" => Some(Self::Obsidian),
            _ => None,
        }
    }
}

impl fmt::Display for GlassStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for GlassStyle {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s).ok_or_else(|| {
            anyhow!("invalid glass_style `{s}`: expected solid|frosted|liquid|obsidian")
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientGlowStyle {
    #[default]
    None,
    Subtle,
    FrostStardust,
    Aurora,
}

impl AmbientGlowStyle {
    pub const ALL: &'static [Self] = &[Self::None, Self::Subtle, Self::FrostStardust, Self::Aurora];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Subtle => "subtle",
            Self::FrostStardust => "frost_stardust",
            Self::Aurora => "aurora",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "subtle" => Some(Self::Subtle),
            "frost_stardust" => Some(Self::FrostStardust),
            "aurora" => Some(Self::Aurora),
            _ => None,
        }
    }
}

impl fmt::Display for AmbientGlowStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AmbientGlowStyle {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s).ok_or_else(|| {
            anyhow!("invalid ambient_glow `{s}`: expected none|subtle|frost_stardust|aurora")
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowBackdropPreference {
    None,
    Vibrancy,
    Mica,
    Acrylic,
    #[default]
    LiquidGlass,
}

impl WindowBackdropPreference {
    pub const ALL: &'static [Self] =
        &[Self::None, Self::Vibrancy, Self::Mica, Self::Acrylic, Self::LiquidGlass];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Vibrancy => "vibrancy",
            Self::Mica => "mica",
            Self::Acrylic => "acrylic",
            Self::LiquidGlass => "liquid_glass",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "vibrancy" => Some(Self::Vibrancy),
            "mica" => Some(Self::Mica),
            "acrylic" => Some(Self::Acrylic),
            "liquid_glass" => Some(Self::LiquidGlass),
            _ => None,
        }
    }
}

impl fmt::Display for WindowBackdropPreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WindowBackdropPreference {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s).ok_or_else(|| {
            anyhow!(
                "invalid window_backdrop `{s}`: expected none|vibrancy|mica|acrylic|liquid_glass"
            )
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChromeDensity {
    Minimal,
    #[default]
    Balanced,
    Compact,
}

impl ChromeDensity {
    pub const ALL: &'static [Self] = &[Self::Minimal, Self::Balanced, Self::Compact];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Balanced => "balanced",
            Self::Compact => "compact",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "minimal" => Some(Self::Minimal),
            "balanced" => Some(Self::Balanced),
            "compact" => Some(Self::Compact),
            _ => None,
        }
    }
}

impl fmt::Display for ChromeDensity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ChromeDensity {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s).ok_or_else(|| {
            anyhow!("invalid chrome_density `{s}`: expected minimal|balanced|compact")
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStrokeStyle {
    Thin,
    #[default]
    Regular,
    Bold,
}

impl IconStrokeStyle {
    pub const ALL: &'static [Self] = &[Self::Thin, Self::Regular, Self::Bold];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Regular => "regular",
            Self::Bold => "bold",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "thin" => Some(Self::Thin),
            "regular" => Some(Self::Regular),
            "bold" => Some(Self::Bold),
            _ => None,
        }
    }
}

impl fmt::Display for IconStrokeStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IconStrokeStyle {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
            .ok_or_else(|| anyhow!("invalid icon stroke_style `{s}`: expected thin|regular|bold"))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconTintMode {
    #[default]
    Monochrome,
    Accent,
    AdaptiveGlass,
}

impl IconTintMode {
    pub const ALL: &'static [Self] = &[Self::Monochrome, Self::Accent, Self::AdaptiveGlass];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Monochrome => "monochrome",
            Self::Accent => "accent",
            Self::AdaptiveGlass => "adaptive_glass",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "monochrome" => Some(Self::Monochrome),
            "accent" => Some(Self::Accent),
            "adaptive_glass" => Some(Self::AdaptiveGlass),
            _ => None,
        }
    }
}

impl fmt::Display for IconTintMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IconTintMode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s).ok_or_else(|| {
            anyhow!("invalid icon tint_mode `{s}`: expected monochrome|accent|adaptive_glass")
        })
    }
}

/// Icon source for a theme icon slot override.
///
/// Serializes as a compact string for readable `theme.json` files:
/// - Built-in named icon: `"<family>:<name>"` (e.g. `"feather:arrow-up"`)
/// - Theme-local SVG asset: `"icons/<file>.svg"` (e.g. `"icons/composer.send.svg"`)
///
/// Deserializes from both the compact string form and structured object forms
/// (`{"family": "...", "name": "..."}` or `{"path": "..."}`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ThemeIconSource {
    Named { family: String, name: String },
    Asset { path: String },
}

impl ThemeIconSource {
    pub fn named(family: impl Into<String>, name: impl Into<String>) -> Self {
        Self::Named { family: family.into(), name: name.into() }
    }

    pub fn asset(path: impl Into<String>) -> Self {
        Self::Asset { path: path.into() }
    }

    pub fn as_named(&self) -> Option<(&str, &str)> {
        match self {
            Self::Named { family, name } => Some((family.as_str(), name.as_str())),
            Self::Asset { .. } => None,
        }
    }

    pub fn as_asset_path(&self) -> Option<&str> {
        match self {
            Self::Asset { path } => Some(path.as_str()),
            Self::Named { .. } => None,
        }
    }

    pub fn parse_spec(raw: &str) -> Self {
        match raw.split_once(':') {
            Some((family, name)) if !raw.contains('/') && !raw.contains('\\') => {
                Self::Named { family: family.to_string(), name: name.to_string() }
            }
            _ => Self::Asset { path: raw.to_string() },
        }
    }

    pub fn to_spec_string(&self) -> String {
        match self {
            Self::Named { family, name } => format!("{family}:{name}"),
            Self::Asset { path } => path.clone(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Named { family, name } => {
                validate_icon_token("icon family", family)?;
                validate_icon_token("icon name", name)?;
                Ok(())
            }
            Self::Asset { path } => validate_icon_asset_path("icon asset", path),
        }
    }
}

impl fmt::Display for ThemeIconSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named { family, name } => write!(f, "{family}:{name}"),
            Self::Asset { path } => f.write_str(path),
        }
    }
}

impl FromStr for ThemeIconSource {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let source = Self::parse_spec(s);
        source.validate()?;
        Ok(source)
    }
}

impl Serialize for ThemeIconSource {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Named { family, name } => serializer.serialize_str(&format!("{family}:{name}")),
            Self::Asset { path } => serializer.serialize_str(path),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ThemeIconSourceDe {
    Spec(String),
    Named { family: String, name: String },
    Asset { path: String },
}

impl<'de> Deserialize<'de> for ThemeIconSource {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match ThemeIconSourceDe::deserialize(deserializer)? {
            ThemeIconSourceDe::Spec(spec) => Ok(Self::parse_spec(&spec)),
            ThemeIconSourceDe::Named { family, name } => Ok(Self::Named { family, name }),
            ThemeIconSourceDe::Asset { path } => Ok(Self::Asset { path }),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeIcons {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_style: Option<IconStrokeStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint_mode: Option<IconTintMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, ThemeIconSource>,
}

impl ThemeIcons {
    pub fn is_empty(&self) -> bool {
        self.family.is_none()
            && self.stroke_style.is_none()
            && self.tint_mode.is_none()
            && self.overrides.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePaletteHex {
    pub background: String,
    pub text: String,
    pub primary: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeAssets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_input: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_rim_texture: Option<String>,
}

impl ThemeAssets {
    pub fn is_empty(&self) -> bool {
        self.cover.is_none()
            && self.background.is_none()
            && self.chat_header.is_none()
            && self.chat_body.is_none()
            && self.chat_input.is_none()
            && self.sidebar_bg.is_none()
            && self.composer_rim_texture.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ThemeChrome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_px: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_header_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_body_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_input_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_header_image_fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_body_image_fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_input_image_fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass_style: Option<GlassStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur_radius_px: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specular_intensity: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hairline_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient_glow: Option<AmbientGlowStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_backdrop: Option<WindowBackdropPreference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topbar_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modal_alpha: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_fade_px: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome_density: Option<ChromeDensity>,
}

#[derive(Debug, Default, Deserialize)]
struct ThemeChromeDe {
    #[serde(default)]
    input_bg: Option<String>,
    #[serde(default)]
    input_border: Option<String>,
    #[serde(default)]
    input_text: Option<String>,
    #[serde(default)]
    panel_bg: Option<String>,
    #[serde(default)]
    panel_border: Option<String>,
    #[serde(default)]
    button_bg: Option<String>,
    #[serde(default)]
    button_text: Option<String>,
    #[serde(default)]
    radius_px: Option<u32>,
    #[serde(default)]
    panel_alpha: Option<u8>,
    #[serde(default)]
    chat_header_alpha: Option<u8>,
    #[serde(default)]
    chat_body_alpha: Option<u8>,
    #[serde(default)]
    chat_input_alpha: Option<u8>,
    #[serde(default)]
    chat_header_image_fit: Option<String>,
    #[serde(default)]
    chat_body_image_fit: Option<String>,
    #[serde(default)]
    chat_input_image_fit: Option<String>,
    #[serde(default)]
    panel_image_fit: Option<String>,
    #[serde(default)]
    glass_style: Option<GlassStyle>,
    #[serde(default)]
    blur_radius_px: Option<u8>,
    #[serde(default)]
    specular_intensity: Option<u8>,
    #[serde(default)]
    hairline_alpha: Option<u8>,
    #[serde(default)]
    ambient_glow: Option<AmbientGlowStyle>,
    #[serde(default)]
    window_backdrop: Option<WindowBackdropPreference>,
    #[serde(default)]
    sidebar_alpha: Option<u8>,
    #[serde(default)]
    topbar_alpha: Option<u8>,
    #[serde(default)]
    modal_alpha: Option<u8>,
    #[serde(default)]
    sidebar_fade_px: Option<u16>,
    #[serde(default)]
    chrome_density: Option<ChromeDensity>,
}

impl From<ThemeChromeDe> for ThemeChrome {
    fn from(raw: ThemeChromeDe) -> Self {
        let mut chrome = Self {
            input_bg: raw.input_bg,
            input_border: raw.input_border,
            input_text: raw.input_text,
            panel_bg: raw.panel_bg,
            panel_border: raw.panel_border,
            button_bg: raw.button_bg,
            button_text: raw.button_text,
            radius_px: raw.radius_px,
            panel_alpha: raw.panel_alpha,
            chat_header_alpha: raw.chat_header_alpha,
            chat_body_alpha: raw.chat_body_alpha,
            chat_input_alpha: raw.chat_input_alpha,
            chat_header_image_fit: raw.chat_header_image_fit,
            chat_body_image_fit: raw.chat_body_image_fit,
            chat_input_image_fit: raw.chat_input_image_fit,
            glass_style: raw.glass_style,
            blur_radius_px: raw.blur_radius_px,
            specular_intensity: raw.specular_intensity,
            hairline_alpha: raw.hairline_alpha,
            ambient_glow: raw.ambient_glow,
            window_backdrop: raw.window_backdrop,
            sidebar_alpha: raw.sidebar_alpha,
            topbar_alpha: raw.topbar_alpha,
            modal_alpha: raw.modal_alpha,
            sidebar_fade_px: raw.sidebar_fade_px,
            chrome_density: raw.chrome_density,
        };
        if let Some(legacy) = raw.panel_image_fit {
            if chrome.chat_header_image_fit.is_none() {
                chrome.chat_header_image_fit = Some(legacy.clone());
            }
            if chrome.chat_body_image_fit.is_none() {
                chrome.chat_body_image_fit = Some(legacy.clone());
            }
            if chrome.chat_input_image_fit.is_none() {
                chrome.chat_input_image_fit = Some(legacy);
            }
        }
        chrome
    }
}

impl<'de> Deserialize<'de> for ThemeChrome {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        ThemeChromeDe::deserialize(deserializer).map(Self::from)
    }
}

impl ThemeChrome {
    pub fn is_empty(&self) -> bool {
        self.input_bg.is_none()
            && self.input_border.is_none()
            && self.input_text.is_none()
            && self.panel_bg.is_none()
            && self.panel_border.is_none()
            && self.button_bg.is_none()
            && self.button_text.is_none()
            && self.radius_px.is_none()
            && self.panel_alpha.is_none()
            && self.chat_header_alpha.is_none()
            && self.chat_body_alpha.is_none()
            && self.chat_input_alpha.is_none()
            && self.chat_header_image_fit.is_none()
            && self.chat_body_image_fit.is_none()
            && self.chat_input_image_fit.is_none()
            && self.glass_style.is_none()
            && self.blur_radius_px.is_none()
            && self.specular_intensity.is_none()
            && self.hairline_alpha.is_none()
            && self.ambient_glow.is_none()
            && self.window_backdrop.is_none()
            && self.sidebar_alpha.is_none()
            && self.topbar_alpha.is_none()
            && self.modal_alpha.is_none()
            && self.sidebar_fade_px.is_none()
            && self.chrome_density.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagline: Option<String>,
    pub palette: ThemePaletteHex,
    #[serde(default, skip_serializing_if = "ThemeAssets::is_empty")]
    pub assets: ThemeAssets,
    #[serde(default, rename = "appearance", skip_serializing_if = "ThemeChrome::is_empty")]
    pub chrome: ThemeChrome,
    #[serde(default, skip_serializing_if = "ThemeIcons::is_empty")]
    pub icons: ThemeIcons,
}

impl ThemeDefinition {
    pub fn normalize(&mut self) {
        self.name = truncate_chars(&self.name, MAX_NAME_CHARS);
        if let Some(tagline) = self.tagline.as_mut() {
            *tagline = truncate_chars(tagline, MAX_TAGLINE_CHARS);
            if tagline.is_empty() {
                self.tagline = None;
            }
        }
        if let Some(family) = self.icons.family.as_mut() {
            let normalized = family.trim().to_ascii_lowercase();
            if normalized.is_empty() {
                self.icons.family = None;
            } else {
                *family = normalized;
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        validate_theme_id(&self.id)?;
        validate_hex_color("background", &self.palette.background)?;
        validate_hex_color("text", &self.palette.text)?;
        validate_hex_color("primary", &self.palette.primary)?;
        validate_hex_color("success", &self.palette.success)?;
        validate_hex_color("warning", &self.palette.warning)?;
        validate_hex_color("danger", &self.palette.danger)?;
        validate_asset_name("cover", self.assets.cover.as_deref())?;
        validate_asset_name("background", self.assets.background.as_deref())?;
        validate_asset_name("chat_header", self.assets.chat_header.as_deref())?;
        validate_asset_name("chat_body", self.assets.chat_body.as_deref())?;
        validate_asset_name("chat_input", self.assets.chat_input.as_deref())?;
        validate_asset_name("sidebar_bg", self.assets.sidebar_bg.as_deref())?;
        validate_asset_name("composer_rim_texture", self.assets.composer_rim_texture.as_deref())?;
        validate_optional_hex("appearance.input_bg", self.chrome.input_bg.as_deref())?;
        validate_optional_hex("appearance.input_border", self.chrome.input_border.as_deref())?;
        validate_optional_hex("appearance.input_text", self.chrome.input_text.as_deref())?;
        validate_optional_hex("appearance.panel_bg", self.chrome.panel_bg.as_deref())?;
        validate_optional_hex("appearance.panel_border", self.chrome.panel_border.as_deref())?;
        validate_optional_hex("appearance.button_bg", self.chrome.button_bg.as_deref())?;
        validate_optional_hex("appearance.button_text", self.chrome.button_text.as_deref())?;
        validate_zone_image_fit(
            "appearance.chat_header_image_fit",
            self.chrome.chat_header_image_fit.as_deref(),
        )?;
        validate_zone_image_fit(
            "appearance.chat_body_image_fit",
            self.chrome.chat_body_image_fit.as_deref(),
        )?;
        validate_zone_image_fit(
            "appearance.chat_input_image_fit",
            self.chrome.chat_input_image_fit.as_deref(),
        )?;
        validate_optional_u8_max(
            "appearance.blur_radius_px",
            self.chrome.blur_radius_px,
            MAX_BLUR_RADIUS_PX,
        )?;
        validate_optional_u8_max(
            "appearance.specular_intensity",
            self.chrome.specular_intensity,
            MAX_SPECULAR_INTENSITY,
        )?;
        validate_optional_u8_max(
            "appearance.hairline_alpha",
            self.chrome.hairline_alpha,
            MAX_HAIRLINE_ALPHA,
        )?;
        validate_optional_u16_max(
            "appearance.sidebar_fade_px",
            self.chrome.sidebar_fade_px,
            MAX_SIDEBAR_FADE_PX,
        )?;
        if let Some(family) = self.icons.family.as_deref() {
            validate_icon_token("icons.family", family)?;
        }
        for (slot, source) in &self.icons.overrides {
            validate_icon_token("icons.overrides slot", slot)?;
            match source {
                ThemeIconSource::Named { family, name } => {
                    validate_icon_token(&format!("icons.overrides.{slot}.family"), family)?;
                    validate_icon_token(&format!("icons.overrides.{slot}.name"), name)?;
                }
                ThemeIconSource::Asset { path } => {
                    validate_icon_asset_path(&format!("icons.overrides.{slot}"), path)?;
                }
            }
        }
        Ok(())
    }
}

fn validate_optional_u8_max(field: &str, value: Option<u8>, max: u8) -> Result<()> {
    match value {
        Some(v) if v > max => bail!("invalid {field} `{v}`: expected 0..={max}"),
        _ => Ok(()),
    }
}

fn validate_optional_u16_max(field: &str, value: Option<u16>, max: u16) -> Result<()> {
    match value {
        Some(v) if v > max => bail!("invalid {field} `{v}`: expected 0..={max}"),
        _ => Ok(()),
    }
}

fn is_valid_icon_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_ICON_TOKEN_LEN
        && !token.contains("..")
        && token.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && token.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-'
        })
}

pub fn validate_icon_token(field: &str, token: &str) -> Result<()> {
    if !is_valid_icon_token(token) {
        bail!(
            "invalid {field} `{token}`: expected 1..={MAX_ICON_TOKEN_LEN} lowercase [a-z0-9._-] starting with [a-z0-9]"
        );
    }
    Ok(())
}

pub fn validate_icon_asset_path(field: &str, path: &str) -> Result<()> {
    if path.is_empty() {
        bail!("invalid {field}: expected relative icon asset path `icons/<name>.svg`");
    }
    if path.starts_with('/') || path.starts_with('\\') {
        bail!("invalid {field}: absolute paths are not allowed, got `{path}`");
    }
    if path.contains('\\') || path.contains("..") {
        bail!("invalid {field}: path traversal or backslashes are not allowed, got `{path}`");
    }
    let Some(filename) = path.strip_prefix("icons/") else {
        bail!("invalid {field}: expected `icons/<name>.svg`, got `{path}`");
    };
    if filename.contains('/') {
        bail!("invalid {field}: nested subdirectories are not allowed, got `{path}`");
    }
    let Some(stem) = filename.strip_suffix(".svg") else {
        bail!("invalid {field}: expected `.svg` extension, got `{path}`");
    };
    if !is_valid_icon_token(stem) {
        bail!(
            "invalid {field}: invalid svg filename `{filename}`, expected lowercase [a-z0-9._-].svg"
        );
    }
    Ok(())
}

fn validate_zone_image_fit(field: &str, value: Option<&str>) -> Result<()> {
    if let Err(err) = normalize_panel_image_fit(value) {
        bail!("invalid {field}: {err}");
    }
    Ok(())
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

fn validate_theme_id(id: &str) -> Result<()> {
    let valid = id.len() <= 64
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if !valid {
        bail!("invalid theme id `{id}`: expected [a-z0-9][a-z0-9_-]{{0,63}}");
    }
    Ok(())
}

fn validate_asset_name(field: &str, value: Option<&str>) -> Result<()> {
    let Some(name) = value else {
        return Ok(());
    };
    if name.is_empty() {
        bail!("invalid asset name for {field}: expected non-empty relative filename");
    }
    if name.starts_with('/') || name.starts_with('\\') {
        bail!("invalid asset name for {field}: absolute paths are not allowed, got `{name}`");
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        bail!("invalid asset name for {field}: expected a single relative filename, got `{name}`");
    }
    Ok(())
}

fn validate_optional_hex(field: &str, value: Option<&str>) -> Result<()> {
    if let Some(value) = value {
        validate_hex_color(field, value)?;
    }
    Ok(())
}

pub fn validate_hex_color(field: &str, value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if !matches!(bytes.len(), 7 | 9) || bytes[0] != b'#' {
        bail!("invalid hex color for {field}: expected #rrggbb or #rrggbbaa, got `{value}`");
    }
    if !bytes[1..].iter().all(|b| b.is_ascii_hexdigit()) {
        bail!("invalid hex color for {field}: expected #rrggbb or #rrggbbaa, got `{value}`");
    }
    Ok(())
}

pub fn normalize_panel_image_fit(value: Option<&str>) -> Result<&'static str, String> {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok("cover");
    };
    match raw.to_ascii_lowercase().as_str() {
        "cover" => Ok("cover"),
        "contain" => Ok("contain"),
        "fill" => Ok("fill"),
        "scale_down" | "scaledown" => Ok("scale_down"),
        "none" => Ok("none"),
        other => Err(format!(
            "invalid panel_image_fit `{other}`: expected cover|contain|fill|scale_down|none"
        )),
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod model_tests;
