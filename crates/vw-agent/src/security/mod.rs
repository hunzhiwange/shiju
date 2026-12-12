//! 安全领域库的兼容入口。
//!
//! 安全约束：
//! 1. **默认拒绝**：所有访问边界采用默认拒绝策略
//! 2. **最小权限**：限制网络/文件系统/命令行范围
//! 3. **快速失败**：对不安全状态优先显式错误
//! 4. **可审计性**：所有安全相关操作可追踪

/// 安全审计模块：记录安全相关事件（如认证失败、策略违规等）
pub use security_audit as audit;

/// Docker 隔离模块：通过 Docker 容器提供进程和资源隔离
pub use process_sandbox::docker as docker;

/// Tenant-scoped gateway skey metadata store in the shared database.
pub use secret_store::gateway_skey_store as gateway_skey_store;

/// 泄漏检测模块：检测日志、输出中是否包含敏感信息（如密钥、令牌）
pub mod leak_detector;

/// 配对防护模块：管理设备配对流程，防止未授权设备连接
pub use gateway_pairing::pairing as pairing;

/// 安全策略模块：定义自主级别、Shell 重定向策略等安全配置
pub use agent_security::policy as policy;

/// 提示防护模块：提示注入防御器，检测和过滤恶意提示
pub use agent_security::prompt_guard as prompt_guard;

/// 密钥存储模块：安全存储和管理敏感配置（如 API 密钥）
pub use secret_store::secrets as secrets;

/// 系统调用异常检测模块：监控系统调用模式，检测异常行为
pub mod syscall_anomaly;

/// Trait 定义模块：定义沙箱和相关安全组件的核心接口
pub use process_sandbox::traits as traits;

#[allow(unused_imports)]
pub use audit::{AuditEvent, AuditEventType, AuditLogger};

#[allow(unused_imports)]
pub use pairing::PairingGuard;

pub use policy::{AutonomyLevel, SecurityPolicy, ShellRedirectPolicy};

#[allow(unused_imports)]
pub use secrets::SecretStore;

#[allow(unused_imports)]
pub use syscall_anomaly::{SyscallAnomalyAlert, SyscallAnomalyDetector, SyscallAnomalyKind};

/// 重导出沙箱 trait 和空操作实现（用于测试或无沙箱环境）
#[allow(unused_imports)]
pub use traits::{NoopSandbox, Sandbox};

#[allow(unused_imports)]
pub use leak_detector::{LeakDetector, LeakResult};

#[allow(unused_imports)]
pub use prompt_guard::{GuardAction, GuardResult, PromptGuard};

pub use agent_security::redact;
