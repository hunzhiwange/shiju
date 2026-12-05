//! 向量相似度、小端字节编码与向量/BM25 混合检索合并。

/// 计算余弦相似度并限制到 [0.0, 1.0]，负相似度归零。
///
/// 长度不同、空向量、非有限计算结果或近零模长返回 0.0。
/// 使用 f64 累积以减小浮点误差。
///
/// # 示例
///
/// ```ignore
/// use memory_algorithms::vector::cosine_similarity;
///
/// let a = vec![1.0, 2.0, 3.0];
/// let b = vec![1.0, 2.0, 3.0];
/// assert!((cosine_similarity(&a, &b) - 1.0).abs() < 1e-6);
///
/// let c = vec![-1.0, -2.0, -3.0];
/// // 对于典型的正嵌入向量，负向量会被限制到 0.0
/// assert_eq!(cosine_similarity(&a, &c), 0.0);
/// ```
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }

    let mut dot = 0.0_f64;
    let mut norm_a = 0.0_f64;
    let mut norm_b = 0.0_f64;

    for (x, y) in a.iter().zip(b.iter()) {
        let x = f64::from(*x);
        let y = f64::from(*y);
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }

    let denom = norm_a.sqrt() * norm_b.sqrt();
    if !denom.is_finite() || denom < f64::EPSILON {
        return 0.0;
    }

    let raw = dot / denom;
    if !raw.is_finite() {
        return 0.0;
    }

    // 将结果限制在 [0, 1] 范围内——语义嵌入通常为正值
    // 对于方向相反的向量，相似度会被限制为 0.0
    #[allow(clippy::cast_possible_truncation)]
    let sim = raw.clamp(0.0, 1.0) as f32;
    sim
}

/// 将 f32 向量编码为小端字节，输出长度为 `v.len() * 4`。
///
/// # 示例
///
/// ```ignore
/// use memory_algorithms::vector::vec_to_bytes;
///
/// let v = vec![1.0_f32, 2.0, 3.0];
/// let bytes = vec_to_bytes(&v);
/// assert_eq!(bytes.len(), 12); // 3 个 f32 * 4 字节
/// ```
pub fn vec_to_bytes(v: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(v.len() * 4);
    for &f in v {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    bytes
}

/// 从小端字节恢复 f32 向量，忽略末尾不足 4 字节的部分。
/// 与 [`vec_to_bytes`] 配套使用。
///
/// # 示例
///
/// ```ignore
/// use memory_algorithms::vector::{vec_to_bytes, bytes_to_vec};
///
/// let original = vec![1.0_f32, 2.0, 3.0];
/// let bytes = vec_to_bytes(&original);
/// let restored = bytes_to_vec(&bytes);
/// assert_eq!(original, restored);
/// ```
pub fn bytes_to_vec(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().copied().map(f32::from_le_bytes).collect()
}

/// 按 ID 合并的检索结果，分别保留来源分数与最终加权分数。
#[derive(Debug, Clone)]
pub struct ScoredResult {
    /// 结果项的唯一标识符
    pub id: String,
    /// 向量检索分数（余弦相似度，0.0–1.0），若该结果未出现在向量检索中则为 None
    pub vector_score: Option<f32>,
    /// 关键词检索分数（BM25 归一化后，0.0–1.0），若该结果未出现在关键词检索中则为 None
    pub keyword_score: Option<f32>,
    /// 最终融合分数，由向量分数和关键词分数加权求和得出
    pub final_score: f32,
}

/// 按 ID 合并检索结果，以最大关键词分数归一化 BM25，再加权求和。
///
/// 输入项为 `(id, score)`；向量分数应已在 [0, 1] 内。缺失来源按零分处理，
/// 返回按最终分数降序排列的前 `limit` 项。权重由调用者指定，通常在 [0, 1] 内。
///
/// # 示例
///
/// ```ignore
/// use memory_algorithms::vector::hybrid_merge;
///
/// let vector_results = vec![
///     ("doc1".to_string(), 0.95),
///     ("doc2".to_string(), 0.80),
/// ];
/// let keyword_results = vec![
///     ("doc1".to_string(), 5.0),  // BM25 原始分数
///     ("doc3".to_string(), 4.0),
/// ];
///
/// let merged = hybrid_merge(&vector_results, &keyword_results, 0.6, 0.4, 10);
/// // merged[0].id == "doc1"（同时出现在两组中，综合分数最高）
/// ```
pub fn hybrid_merge(
    vector_results: &[(String, f32)],
    keyword_results: &[(String, f32)],
    vector_weight: f32,
    keyword_weight: f32,
    limit: usize,
) -> Vec<ScoredResult> {
    use std::collections::HashMap;

    let mut map: HashMap<String, ScoredResult> = HashMap::new();

    // 向量分数（余弦相似度）已经在 [0, 1] 范围内，无需归一化
    for (id, score) in vector_results {
        map.entry(id.clone())
            .and_modify(|r| r.vector_score = Some(*score))
            .or_insert_with(|| {
                ScoredResult {
                    id: id.clone(),
                    vector_score: Some(*score),
                    keyword_score: None,
                    final_score: 0.0,
                }
            });
    }

    // BM25 分数范围不确定，需要归一化到 [0, 1]
    let max_kw = keyword_results.iter().map(|(_, s)| *s).fold(0.0_f32, f32::max);
    let max_kw = if max_kw < f32::EPSILON { 1.0 } else { max_kw };

    for (id, score) in keyword_results {
        let normalized = score / max_kw;
        map.entry(id.clone())
            .and_modify(|r| r.keyword_score = Some(normalized))
            .or_insert_with(|| {
                ScoredResult {
                    id: id.clone(),
                    vector_score: None,
                    keyword_score: Some(normalized),
                    final_score: 0.0,
                }
            });
    }

    let mut results: Vec<ScoredResult> = map
        .into_values()
        .map(|mut r| {
            let vs = r.vector_score.unwrap_or(0.0);
            let ks = r.keyword_score.unwrap_or(0.0);
            r.final_score = vector_weight * vs + keyword_weight * ks;
            r
        })
        .collect();

    results.sort_by(|a, b| {
        b.final_score.partial_cmp(&a.final_score).unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(limit);
    results
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
