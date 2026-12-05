//! 运行时环境变量与特性开关。静态标志首次访问后缓存，公共辅助函数每次读取环境变量。

use std::env;
use std::sync::LazyLock;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
mod tests;

/// 读取环境变量，非 Unicode 值使用有损转换；未设置时返回 `None`。
fn env_string(key: &str) -> Option<String> {
    env::var_os(key).map(|v| v.to_string_lossy().to_string())
}

/// 仅将 `true`（不区分大小写）和 `1` 视为真。
fn truthy(key: &str) -> bool {
    let Some(value) = env_string(key) else {
        return false;
    };
    let value = value.to_ascii_lowercase();
    value == "true" || value == "1"
}

/// 读取可解析为正 `i64` 的环境变量；零、负数和无效值返回 `None`。
fn number(key: &str) -> Option<u64> {
    let value = env_string(key)?;
    let parsed = value.parse::<i64>().ok()?;
    if parsed > 0 { Some(parsed as u64) } else { None }
}

// 基础功能开关

/// 自动分享功能开关
///
/// 控制是否启用自动分享功能。当设置为 `true` 或 `1` 时启用。
pub static VIBEWINDOW_AUTO_SHARE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_AUTO_SHARE"));

/// Git Bash 路径配置
///
/// 指定 Git Bash 的自定义安装路径，用于在 Windows 等系统上执行 Shell 命令。
pub static VIBEWINDOW_GIT_BASH_PATH: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_GIT_BASH_PATH"));

/// 自定义配置文件路径
///
/// 指定 VibeWindow 配置文件的完整路径，覆盖默认配置路径。
pub static VIBEWINDOW_CONFIG: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_CONFIG"));

/// 内联配置内容
///
/// 直接通过环境变量提供配置内容，而不是从文件读取。适用于容器化部署场景。
pub static VIBEWINDOW_CONFIG_CONTENT: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_CONFIG_CONTENT"));

/// 禁用自动更新
///
/// 控制是否禁用 VibeWindow 的自动更新功能。
pub static VIBEWINDOW_DISABLE_AUTOUPDATE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_AUTOUPDATE"));

/// 禁用自动清理
///
/// 控制是否禁用过期资源的自动清理（prune）功能。
pub static VIBEWINDOW_DISABLE_PRUNE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_PRUNE"));

/// 禁用终端标题修改
///
/// 控制是否允许 VibeWindow 修改终端窗口标题。
pub static VIBEWINDOW_DISABLE_TERMINAL_TITLE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_TERMINAL_TITLE"));

/// 权限配置
///
/// 指定自定义的权限策略配置，用于控制代理的操作权限范围。
pub static VIBEWINDOW_PERMISSION: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_PERMISSION"));

// 插件和扩展管理

/// 禁用默认插件
///
/// 控制是否在启动时禁用所有默认插件的加载。
pub static VIBEWINDOW_DISABLE_DEFAULT_PLUGINS: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_DEFAULT_PLUGINS"));

/// 禁用 LSP 下载
///
/// 控制是否禁用语言服务器协议（LSP）相关组件的自动下载。
pub static VIBEWINDOW_DISABLE_LSP_DOWNLOAD: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_LSP_DOWNLOAD"));

/// 启用实验性模型
///
/// 控制是否启用实验性的 AI 模型支持。
pub static VIBEWINDOW_ENABLE_EXPERIMENTAL_MODELS: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_ENABLE_EXPERIMENTAL_MODELS"));

/// 禁用自动压缩
///
/// 控制是否禁用对话历史的自动压缩功能。
pub static VIBEWINDOW_DISABLE_AUTOCOMPACT: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_AUTOCOMPACT"));

// Claude Code 集成控制

/// 禁用 Claude Code 集成（主开关）
///
/// 完全禁用 Claude Code 相关的所有功能，包括提示和技能。
pub static VIBEWINDOW_DISABLE_CLAUDE_CODE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE"));

/// 禁用 Claude Code 提示
///
/// 禁用 Claude Code 相关的提示功能。
/// 如果 `VIBEWINDOW_DISABLE_CLAUDE_CODE` 已启用，则此选项自动生效。
pub static VIBEWINDOW_DISABLE_CLAUDE_CODE_PROMPT: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE || truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE_PROMPT")
});

/// 禁用 Claude Code 技能
///
/// 禁用 Claude Code 相关的技能加载和执行。
/// 如果 `VIBEWINDOW_DISABLE_CLAUDE_CODE` 已启用，则此选项自动生效。
pub static VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE || truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS")
});

/// 禁用外部技能
///
/// 禁用所有外部技能的加载和执行。
/// 如果 `VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS` 已启用，则此选项自动生效。
pub static VIBEWINDOW_DISABLE_EXTERNAL_SKILLS: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS || truthy("VIBEWINDOW_DISABLE_EXTERNAL_SKILLS")
});

// 调试和测试工具

/// 模拟版本控制系统
///
/// 用于测试目的，模拟 VCS（如 Git）的行为而不需要真实的版本库。
pub static VIBEWINDOW_FAKE_VCS: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_FAKE_VCS"));

/// 服务器密码
///
/// 指定 VibeWindow 内置服务器的认证密码。
pub static VIBEWINDOW_SERVER_PASSWORD: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_SERVER_PASSWORD"));

/// 服务器用户名
///
/// 指定 VibeWindow 内置服务器的认证用户名。
pub static VIBEWINDOW_SERVER_USERNAME: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_SERVER_USERNAME"));

// 实验性功能（通用）

/// 实验性功能总开关
///
/// 启用所有实验性功能的基础开关。单独的实验性功能可能有各自独立的开关。
pub static VIBEWINDOW_EXPERIMENTAL: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL"));

/// 实验性文件监视器
///
/// 启用实验性的文件系统监视器实现。
pub static VIBEWINDOW_EXPERIMENTAL_FILEWATCHER: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_FILEWATCHER"));

/// 禁用实验性文件监视器
///
/// 显式禁用实验性文件监视器，即使总开关已启用。
pub static VIBEWINDOW_EXPERIMENTAL_DISABLE_FILEWATCHER: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_DISABLE_FILEWATCHER"));

/// 实验性图标发现
///
/// 启用实验性的应用程序图标发现功能。
/// 如果 `VIBEWINDOW_EXPERIMENTAL` 总开关已启用，则此功能自动启用。
pub static VIBEWINDOW_EXPERIMENTAL_ICON_DISCOVERY: LazyLock<bool> =
    LazyLock::new(|| *VIBEWINDOW_EXPERIMENTAL || truthy("VIBEWINDOW_EXPERIMENTAL_ICON_DISCOVERY"));

/// 禁用选择时自动复制
///
/// 控制是否禁用文本选择时自动复制到剪贴板的实验性功能。
pub static VIBEWINDOW_EXPERIMENTAL_DISABLE_COPY_ON_SELECT: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_DISABLE_COPY_ON_SELECT"));

/// 启用 EXA 搜索
///
/// 启用 EXA 搜索引擎集成。可通过以下任一方式启用：
/// - 直接设置 `VIBEWINDOW_ENABLE_EXA`
/// - 启用实验性总开关 `VIBEWINDOW_EXPERIMENTAL`
/// - 设置 `VIBEWINDOW_EXPERIMENTAL_EXA`
pub static VIBEWINDOW_ENABLE_EXA: LazyLock<bool> = LazyLock::new(|| {
    truthy("VIBEWINDOW_ENABLE_EXA")
        || *VIBEWINDOW_EXPERIMENTAL
        || truthy("VIBEWINDOW_EXPERIMENTAL_EXA")
});

// 性能调优参数

/// Bash 命令默认超时时间（毫秒）
///
/// 设置 Bash 命令执行的默认超时时间，单位为毫秒。
/// 必须设置为正整数才有效。
pub static VIBEWINDOW_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS: LazyLock<Option<u64>> =
    LazyLock::new(|| number("VIBEWINDOW_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS"));

/// 输出令牌最大数量
///
/// 限制单次 AI 响应的最大输出令牌数量，用于控制成本和响应长度。
pub static VIBEWINDOW_EXPERIMENTAL_OUTPUT_TOKEN_MAX: LazyLock<Option<u64>> =
    LazyLock::new(|| number("VIBEWINDOW_EXPERIMENTAL_OUTPUT_TOKEN_MAX"));

// 实验性功能（高级）

/// 实验性输出格式化
///
/// 启用实验性的输出格式化功能。
/// 如果 `VIBEWINDOW_EXPERIMENTAL` 总开关已启用，则此功能自动启用。
pub static VIBEWINDOW_EXPERIMENTAL_OXFMT: LazyLock<bool> =
    LazyLock::new(|| *VIBEWINDOW_EXPERIMENTAL || truthy("VIBEWINDOW_EXPERIMENTAL_OXFMT"));

/// 实验性 LSP TypeScript 支持
///
/// 启用实验性的 LSP TypeScript 类型检查集成。
pub static VIBEWINDOW_EXPERIMENTAL_LSP_TY: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_LSP_TY"));

/// 禁用文件时间检查
///
/// 控制是否禁用基于文件修改时间的缓存验证。
pub static VIBEWINDOW_DISABLE_FILETIME_CHECK: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_FILETIME_CHECK"));

/// 实验性 Markdown 渲染
///
/// 启用实验性的 Markdown 渲染引擎。
pub static VIBEWINDOW_EXPERIMENTAL_MARKDOWN: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_MARKDOWN"));

// 模型配置

/// 自定义模型列表路径
///
/// 指定本地模型列表文件的路径，用于离线或自定义模型配置。
pub static VIBEWINDOW_MODELS_PATH: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_MODELS_PATH"));

// 公共函数接口

/// 读取 `VIBEWINDOW_DISABLE_PROJECT_CONFIG`；启用后只使用全局配置。
pub fn vibewindow_disable_project_config() -> bool {
    truthy("VIBEWINDOW_DISABLE_PROJECT_CONFIG")
}

/// 读取 `VIBEWINDOW_CONFIG_DIR`；未设置时返回 `None`，由调用方选择系统默认目录。
pub fn vibewindow_config_dir() -> Option<String> {
    env_string("VIBEWINDOW_CONFIG_DIR")
}

/// 读取 `VIBEWINDOW_CLIENT` 客户端类型标识，默认为 `"cli"`。
pub fn vibewindow_client() -> String {
    env_string("VIBEWINDOW_CLIENT").unwrap_or_else(|| "cli".to_string())
}
