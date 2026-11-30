//! 通道错误处理辅助模块
//!
//! 本模块提供与通道运行时相关的错误检测与判断辅助函数。
//! 主要用于识别特定类型的错误（如上下文窗口溢出、工具迭代限制等）。

/// 判断错误是否为上下文窗口溢出类型
///
/// 不同的大语言模型提供商对上下文长度超限的报错信息各不相同，
/// 该函数通过匹配常见的错误提示文本来识别此类错误。
///
/// # 参数
///
/// * `err` - 待检查的错误引用
///
/// # 返回值
///
/// 如果错误信息包含已知的上下文窗口溢出提示则返回 `true`，否则返回 `false`
///
/// # 匹配模式
///
/// 当前支持识别以下错误提示（不区分大小写）：
/// - "exceeds the context window"
/// - "context window of this model"
/// - "maximum context length"
/// - "context length exceeded"
/// - "too many tokens"
/// - "token limit exceeded"
/// - "prompt is too long"
/// - "input is too long"
pub fn is_context_window_overflow_error(err: &anyhow::Error) -> bool {
    // 将错误信息转换为小写以便进行不区分大小写的匹配
    let lower = err.to_string().to_lowercase();
    // 遍历已知的上下文溢出错误提示，检查是否存在匹配
    [
        "exceeds the context window",
        "context window of this model",
        "maximum context length",
        "context length exceeded",
        "too many tokens",
        "token limit exceeded",
        "prompt is too long",
        "input is too long",
    ]
    .iter()
    .any(|hint| lower.contains(hint))
}

/// 判断错误是否为工具迭代次数限制错误
///
/// 代理在执行任务时会调用各种工具，为防止无限循环，
/// 系统对单次任务中工具调用的迭代次数设置了上限。
/// 该函数委托给代理循环模块中的相应实现来完成判断。
///
/// # 参数
///
/// * `err` - 待检查的错误引用
///
/// # 返回值
///
/// 如果该错误为工具迭代限制错误则返回 `true`，否则返回 `false`
pub fn is_tool_iteration_limit_error(err: &anyhow::Error) -> bool {
    agent_loop::core::errors::is_tool_iteration_limit_error(err)
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod errors_tests;
