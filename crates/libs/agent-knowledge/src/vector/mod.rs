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

    #[allow(clippy::cast_possible_truncation)]
    let sim = raw.clamp(0.0, 1.0) as f32;
    sim
}

pub fn l2_normalize(v: &mut [f32]) -> bool {
    if v.is_empty() {
        return false;
    }

    let mut norm_sq = 0.0_f64;
    for &x in v.iter() {
        if !x.is_finite() {
            v.fill(0.0);
            return false;
        }
        let x = f64::from(x);
        norm_sq += x * x;
    }

    let norm = norm_sq.sqrt();
    if !norm.is_finite() || norm < f64::EPSILON {
        v.fill(0.0);
        return false;
    }

    let inv_norm = 1.0 / norm;
    for x in v.iter_mut() {
        #[allow(clippy::cast_possible_truncation)]
        let normalized = (f64::from(*x) * inv_norm) as f32;
        *x = normalized;
    }
    true
}

pub fn dot_product_normalized(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }

    let (a_chunks, a_rem) = a.as_chunks::<8>();
    let (b_chunks, b_rem) = b.as_chunks::<8>();

    let mut acc0 = 0.0_f32;
    let mut acc1 = 0.0_f32;
    let mut acc2 = 0.0_f32;
    let mut acc3 = 0.0_f32;
    let mut acc4 = 0.0_f32;
    let mut acc5 = 0.0_f32;
    let mut acc6 = 0.0_f32;
    let mut acc7 = 0.0_f32;

    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()) {
        acc0 += ac[0] * bc[0];
        acc1 += ac[1] * bc[1];
        acc2 += ac[2] * bc[2];
        acc3 += ac[3] * bc[3];
        acc4 += ac[4] * bc[4];
        acc5 += ac[5] * bc[5];
        acc6 += ac[6] * bc[6];
        acc7 += ac[7] * bc[7];
    }

    let mut tail = 0.0_f32;
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        tail += x * y;
    }

    let dot = ((acc0 + acc1) + (acc2 + acc3)) + ((acc4 + acc5) + (acc6 + acc7)) + tail;
    if !dot.is_finite() {
        return 0.0;
    }
    dot.clamp(0.0, 1.0)
}

#[allow(dead_code)]
pub fn dot_product_le_bytes(query_norm: &[f32], blob: &[u8]) -> f32 {
    if query_norm.is_empty() || blob.len() / 4 != query_norm.len() {
        return 0.0;
    }

    let (q_chunks, q_rem) = query_norm.as_chunks::<8>();
    let (b_chunks, b_rem) = blob.as_chunks::<32>();

    let mut acc0 = 0.0_f32;
    let mut acc1 = 0.0_f32;
    let mut acc2 = 0.0_f32;
    let mut acc3 = 0.0_f32;
    let mut acc4 = 0.0_f32;
    let mut acc5 = 0.0_f32;
    let mut acc6 = 0.0_f32;
    let mut acc7 = 0.0_f32;

    for (q, b) in q_chunks.iter().zip(b_chunks.iter()) {
        acc0 += q[0] * f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        acc1 += q[1] * f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        acc2 += q[2] * f32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        acc3 += q[3] * f32::from_le_bytes([b[12], b[13], b[14], b[15]]);
        acc4 += q[4] * f32::from_le_bytes([b[16], b[17], b[18], b[19]]);
        acc5 += q[5] * f32::from_le_bytes([b[20], b[21], b[22], b[23]]);
        acc6 += q[6] * f32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        acc7 += q[7] * f32::from_le_bytes([b[28], b[29], b[30], b[31]]);
    }

    let (tail_chunks, _) = b_rem.as_chunks::<4>();
    let mut tail = 0.0_f32;
    for (&q, &b) in q_rem.iter().zip(tail_chunks.iter()) {
        tail += q * f32::from_le_bytes(b);
    }

    let dot = ((acc0 + acc1) + (acc2 + acc3)) + ((acc4 + acc5) + (acc6 + acc7)) + tail;
    if !dot.is_finite() {
        return 0.0;
    }
    dot.clamp(0.0, 1.0)
}

pub fn cosine_with_unit_query_le_bytes(query_norm: &[f32], blob: &[u8]) -> f32 {
    if query_norm.is_empty() || blob.len() / 4 != query_norm.len() {
        return 0.0;
    }

    let (q_chunks, q_rem) = query_norm.as_chunks::<8>();
    let (b_chunks, b_rem) = blob.as_chunks::<32>();

    let mut dot0 = 0.0_f32;
    let mut dot1 = 0.0_f32;
    let mut dot2 = 0.0_f32;
    let mut dot3 = 0.0_f32;
    let mut dot4 = 0.0_f32;
    let mut dot5 = 0.0_f32;
    let mut dot6 = 0.0_f32;
    let mut dot7 = 0.0_f32;

    let mut nb0 = 0.0_f32;
    let mut nb1 = 0.0_f32;
    let mut nb2 = 0.0_f32;
    let mut nb3 = 0.0_f32;
    let mut nb4 = 0.0_f32;
    let mut nb5 = 0.0_f32;
    let mut nb6 = 0.0_f32;
    let mut nb7 = 0.0_f32;

    for (q, b) in q_chunks.iter().zip(b_chunks.iter()) {
        let b0 = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let b1 = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        let b2 = f32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        let b3 = f32::from_le_bytes([b[12], b[13], b[14], b[15]]);
        let b4 = f32::from_le_bytes([b[16], b[17], b[18], b[19]]);
        let b5 = f32::from_le_bytes([b[20], b[21], b[22], b[23]]);
        let b6 = f32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        let b7 = f32::from_le_bytes([b[28], b[29], b[30], b[31]]);

        dot0 += q[0] * b0;
        dot1 += q[1] * b1;
        dot2 += q[2] * b2;
        dot3 += q[3] * b3;
        dot4 += q[4] * b4;
        dot5 += q[5] * b5;
        dot6 += q[6] * b6;
        dot7 += q[7] * b7;

        nb0 += b0 * b0;
        nb1 += b1 * b1;
        nb2 += b2 * b2;
        nb3 += b3 * b3;
        nb4 += b4 * b4;
        nb5 += b5 * b5;
        nb6 += b6 * b6;
        nb7 += b7 * b7;
    }

    let (tail_chunks, _) = b_rem.as_chunks::<4>();
    let mut dot_tail = 0.0_f32;
    let mut nb_tail = 0.0_f32;
    for (&q, &b) in q_rem.iter().zip(tail_chunks.iter()) {
        let bv = f32::from_le_bytes(b);
        dot_tail += q * bv;
        nb_tail += bv * bv;
    }

    let dot = ((dot0 + dot1) + (dot2 + dot3)) + ((dot4 + dot5) + (dot6 + dot7)) + dot_tail;
    let norm_b_sq = ((nb0 + nb1) + (nb2 + nb3)) + ((nb4 + nb5) + (nb6 + nb7)) + nb_tail;

    if !norm_b_sq.is_finite() {
        return cosine_with_unit_query_le_bytes_f64(query_norm, blob);
    }
    if norm_b_sq < f32::EPSILON {
        return 0.0;
    }
    if (norm_b_sq - 1.0).abs() <= 1e-4 {
        return if dot.is_finite() { dot.clamp(0.0, 1.0) } else { 0.0 };
    }
    let raw = dot / norm_b_sq.sqrt();
    if !raw.is_finite() {
        return 0.0;
    }
    raw.clamp(0.0, 1.0)
}

fn cosine_with_unit_query_le_bytes_f64(query_norm: &[f32], blob: &[u8]) -> f32 {
    let (chunks, _) = blob.as_chunks::<4>();
    let mut dot = 0.0_f64;
    let mut norm_b_sq = 0.0_f64;
    for (&q, &b) in query_norm.iter().zip(chunks.iter()) {
        let q = f64::from(q);
        let b = f64::from(f32::from_le_bytes(b));
        dot += q * b;
        norm_b_sq += b * b;
    }
    let norm_b = norm_b_sq.sqrt();
    if !norm_b.is_finite() || norm_b < f64::EPSILON {
        return 0.0;
    }
    let raw = dot / norm_b;
    if !raw.is_finite() {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = raw.clamp(0.0, 1.0) as f32;
    sim
}

pub fn decode_le_bytes_normalized_into(blob: &[u8], out: &mut Vec<f32>) -> (usize, bool) {
    let (chunks, _) = blob.as_chunks::<4>();
    let start = out.len();
    out.reserve(chunks.len());
    for &chunk in chunks {
        out.push(f32::from_le_bytes(chunk));
    }
    let nonzero = l2_normalize(&mut out[start..]);
    (chunks.len(), nonzero)
}

pub fn normalize_le_bytes(blob: &[u8]) -> Vec<u8> {
    let mut vec = bytes_to_vec(blob);
    l2_normalize(&mut vec);
    vec_to_bytes(&vec)
}

pub fn vec_to_bytes(v: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(v.len() * 4);
    for &f in v {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    bytes
}

pub fn bytes_to_vec(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().copied().map(f32::from_le_bytes).collect()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
