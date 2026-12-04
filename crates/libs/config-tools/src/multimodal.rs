use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_MULTIMODAL_IMAGES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaDefaultOperation {
    ImageGenerate,
    VideoGenerate,
    VideoUnderstand,
    SpeechSynthesize,
    AudioTranscribe,
}

impl MediaDefaultOperation {
    pub const fn config_key(self) -> &'static str {
        match self {
            Self::ImageGenerate => "image_generate",
            Self::VideoGenerate => "video_generate",
            Self::VideoUnderstand => "video_understand",
            Self::SpeechSynthesize => "speech_synthesize",
            Self::AudioTranscribe => "audio_transcribe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MediaModelRef {
    pub deployment_id: String,
    pub model_id: String,
}

pub type MediaModelDefaults = BTreeMap<MediaDefaultOperation, MediaModelRef>;

/// 多模态 OCR 图片模型配置（`[multimodal.ocr]` 配置段）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MultimodalOcrConfig {
    /// 是否启用视觉模型分析。默认开启。
    #[serde(default = "default_vision_analysis_enabled")]
    pub enabled: bool,
    /// 当前模型是否支持直接接收图片。默认开启；开启时优先由当前模型处理图片。
    #[serde(default = "default_model_supports_images")]
    pub model_supports_images: bool,
    /// OCR 图片模型的完整 `provider/model` 引用。
    #[serde(default)]
    pub model: Option<String>,
}

fn default_vision_analysis_enabled() -> bool {
    true
}

fn default_model_supports_images() -> bool {
    true
}

impl Default for MultimodalOcrConfig {
    fn default() -> Self {
        Self {
            enabled: default_vision_analysis_enabled(),
            model_supports_images: default_model_supports_images(),
            model: None,
        }
    }
}

/// 多模态图片处理配置（`[multimodal]` 配置段）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MultimodalConfig {
    /// 每次请求允许携带的图片附件数量上限。
    #[serde(default = "default_multimodal_max_images")]
    pub max_images: usize,
    /// 在 base64 编码前允许的单张图片大小上限，单位为 MiB。
    #[serde(default = "default_multimodal_max_image_size_mb")]
    pub max_image_size_mb: usize,
    /// 是否允许抓取远程图片 URL（http/https）。默认开启。
    #[serde(default = "default_allow_remote_fetch")]
    pub allow_remote_fetch: bool,
    /// 图片 OCR 降级配置。
    #[serde(default)]
    pub ocr: MultimodalOcrConfig,
    /// Default deployment and model for each media operation.
    #[serde(default)]
    pub media_models: MediaModelDefaults,
}

fn default_multimodal_max_images() -> usize {
    MAX_MULTIMODAL_IMAGES
}

fn default_multimodal_max_image_size_mb() -> usize {
    5
}

fn default_allow_remote_fetch() -> bool {
    true
}

impl MultimodalConfig {
    /// 将配置值裁剪到运行时允许的安全范围内。
    pub fn effective_limits(&self) -> (usize, usize) {
        let max_images = self.max_images.clamp(1, MAX_MULTIMODAL_IMAGES);
        let max_image_size_mb = self.max_image_size_mb.clamp(1, 20);
        (max_images, max_image_size_mb)
    }
}

impl Default for MultimodalConfig {
    fn default() -> Self {
        Self {
            max_images: default_multimodal_max_images(),
            max_image_size_mb: default_multimodal_max_image_size_mb(),
            allow_remote_fetch: default_allow_remote_fetch(),
            ocr: MultimodalOcrConfig::default(),
            media_models: BTreeMap::new(),
        }
    }
}
