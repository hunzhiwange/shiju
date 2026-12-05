//! 提供轻量 token 数估算。
//! 估算只用于预算和展示，不参与安全或计费级别的精确统计。

const CHARS_PER_TOKEN: f64 = 4.0;

/// 按 UTF-8 字节数除以 4 并四舍五入，粗估 token 数。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn estimate(input: &str) -> u64 {
    let len = input.len() as f64;
    let est = (len / CHARS_PER_TOKEN).round();
    if est.is_finite() && est > 0.0 { est as u64 } else { 0 }
}
