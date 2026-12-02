//! # Provider 模块
//!
//! 提供模型提供者（Provider）的核心抽象与实现，是 VibeWindow 与各类 LLM/推理服务交互的统一入口层。
//!
//! ## 模块结构
//!
//! - [`error`] — 错误类型定义：统一封装与提供者交互过程中可能发生的各类错误（网络、协议、配额、超时等）。
//! - [`models`] — 数据模型与协议结构：定义请求体、响应体、消息格式、工具调用、嵌入向量等公共类型。
//! - [`provider`] — Provider trait 与具体实现：定义标准能力契约，并内置 OpenAI、Anthropic 等主流提供者实现。
//! - [`transform`] — 请求/响应转换与适配层：在内部表示与不同提供者的外部协议之间进行双向映射。
//!
//! ## 设计原则
//!
//! - 契约驱动：所有提供者必须实现统一的 [`Provider`] trait（定义于 `provider` 子模块），支持能力协商、健康检查与优雅降级。
//! - 可扩展性：新增提供者只需实现 trait 并在工厂注册，无需侵入核心编排逻辑。
//! - 可观测性：错误与状态通过 [`error`] 标准化，便于日志、指标与告警集成。

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod connections;

#[cfg(all(not(target_arch = "wasm32"), feature = "model-connection-test-support"))]
#[doc(hidden)]
pub use connections::end_to_end_tests as model_connection_test_support;

pub mod error {
    pub use provider_errors::*;
}

pub mod models {
    pub use provider_model_cache::*;
}

pub(crate) mod model_catalog;
pub mod provider;

pub mod transform;

#[cfg(not(target_arch = "wasm32"))]
pub use agent_provider::voice;


#[cfg(all(test, not(target_arch = "wasm32")))]
mod model_catalog_tests;
