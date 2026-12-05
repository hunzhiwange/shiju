//! 模型提供商、协议、推理能力与模型清单转换的历史公开路径兼容导出。

/// Historical raw model catalog module path.
pub use model_catalog_types as models;
/// Historical protocol module path.
pub use model_protocols as protocols;
/// Historical reasoning module path.
pub use model_reasoning as reasoning;
/// Historical model catalog conversion module path.
pub use model_state as state;
pub mod types;

pub use protocols::*;
/// provider 状态缓存结构。
pub use state::State;
/// 对外暴露的 provider 公共类型。
pub use types::*;

/// 默认适配器辅助函数。
pub use types::default_adapter;
