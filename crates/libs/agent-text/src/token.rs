const CHARS_PER_TOKEN: f64 = 4.0;

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn estimate(input: &str) -> u64 {
    let len = input.len() as f64;
    let est = (len / CHARS_PER_TOKEN).round();
    if est.is_finite() && est > 0.0 { est as u64 } else { 0 }
}
