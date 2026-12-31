use super::*;

#[allow(
    clippy::float_cmp,
    clippy::approx_constant,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
mod cases {
    use super::*;

    #[test]
    fn cosine_identical_vectors() {
        let v = vec![1.0, 2.0, 3.0];
        let sim = cosine_similarity(&v, &v);
        assert!((sim - 1.0).abs() < 0.001);
    }

    #[test]
    fn cosine_orthogonal_vectors() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.abs() < 0.001);
    }

    #[test]
    fn cosine_similar_vectors() {
        let a = vec![1.0, 2.0, 3.0];
        let b = vec![1.1, 2.1, 3.1];
        let sim = cosine_similarity(&a, &b);
        assert!(sim > 0.99);
    }

    #[test]
    fn cosine_empty_returns_zero() {
        assert_eq!(cosine_similarity(&[], &[]), 0.0);
    }

    #[test]
    fn cosine_mismatched_lengths() {
        assert_eq!(cosine_similarity(&[1.0], &[1.0, 2.0]), 0.0);
    }

    #[test]
    fn cosine_zero_vector() {
        let a = vec![0.0, 0.0, 0.0];
        let b = vec![1.0, 2.0, 3.0];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn vec_bytes_roundtrip() {
        let original = vec![1.0_f32, -2.5, 3.14, 0.0, f32::MAX];
        let bytes = vec_to_bytes(&original);
        let restored = bytes_to_vec(&bytes);
        assert_eq!(original, restored);
    }

    #[test]
    fn vec_bytes_empty() {
        let bytes = vec_to_bytes(&[]);
        assert!(bytes.is_empty());
        let restored = bytes_to_vec(&bytes);
        assert!(restored.is_empty());
    }

    #[test]
    fn cosine_nan_returns_zero() {
        let a = vec![f32::NAN, 1.0, 2.0];
        let b = vec![1.0, 2.0, 3.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.is_finite(), "Expected finite, got {sim}");
    }

    #[test]
    fn cosine_infinity_returns_zero_or_finite() {
        let a = vec![f32::INFINITY, 1.0];
        let b = vec![1.0, 2.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.is_finite(), "Expected finite, got {sim}");
    }

    #[test]
    fn cosine_negative_values() {
        let a = vec![-1.0, -2.0, -3.0];
        let b = vec![-1.0, -2.0, -3.0];
        let sim = cosine_similarity(&a, &b);
        assert!((sim - 1.0).abs() < 0.001);
    }

    #[test]
    fn cosine_opposite_vectors_clamped() {
        let a = vec![1.0, 0.0];
        let b = vec![-1.0, 0.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.abs() < f32::EPSILON);
    }

    #[test]
    fn cosine_high_dimensional() {
        let a: Vec<f32> = (0..1536).map(|i| (f64::from(i) * 0.001) as f32).collect();
        let b: Vec<f32> = (0..1536).map(|i| (f64::from(i) * 0.001 + 0.0001) as f32).collect();
        let sim = cosine_similarity(&a, &b);
        assert!(sim > 0.99, "High-dim similar vectors should be close: {sim}");
    }

    #[test]
    fn cosine_single_element() {
        assert!((cosine_similarity(&[5.0], &[5.0]) - 1.0).abs() < 0.001);
        assert!(cosine_similarity(&[5.0], &[-5.0]).abs() < f32::EPSILON);
    }

    #[test]
    fn cosine_both_zero_vectors() {
        let a = vec![0.0, 0.0];
        let b = vec![0.0, 0.0];
        assert!(cosine_similarity(&a, &b).abs() < f32::EPSILON);
    }

    #[test]
    fn bytes_to_vec_non_aligned_truncates() {
        let bytes = vec![0u8, 0, 0, 0, 0xFF];
        let result = bytes_to_vec(&bytes);
        assert_eq!(result.len(), 1);
        assert!(result[0].abs() < f32::EPSILON);
    }

    #[test]
    fn bytes_to_vec_three_bytes_returns_empty() {
        let bytes = vec![1u8, 2, 3];
        let result = bytes_to_vec(&bytes);
        assert!(result.is_empty());
    }

    #[test]
    fn vec_bytes_roundtrip_special_values() {
        let special = vec![f32::MIN, f32::MAX, f32::EPSILON, -0.0, 0.0];
        let bytes = vec_to_bytes(&special);
        let restored = bytes_to_vec(&bytes);
        assert_eq!(special.len(), restored.len());
        for (a, b) in special.iter().zip(restored.iter()) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }

    #[test]
    fn vec_bytes_roundtrip_nan_preserves_bits() {
        let nan_vec = vec![f32::NAN];
        let bytes = vec_to_bytes(&nan_vec);
        let restored = bytes_to_vec(&bytes);
        assert!(restored[0].is_nan());
    }

    #[test]
    fn normalized_dot_products_match_cosine_similarity_within_tolerance() {
        for dims in [1usize, 3, 7, 8, 15, 16, 127, 1536] {
            let raw_a: Vec<f32> =
                (0..dims).map(|i| (((i * 17 + 3) % 29) as f32 - 14.0) * 0.37).collect();
            let raw_b: Vec<f32> =
                (0..dims).map(|i| (((i * 13 + 5) % 31) as f32 - 15.0) * 0.41 + 0.25).collect();

            let expected = cosine_similarity(&raw_a, &raw_b);

            let mut norm_a = raw_a.clone();
            let mut norm_b = raw_b.clone();
            assert!(l2_normalize(&mut norm_a));
            assert!(l2_normalize(&mut norm_b));

            let norm_b_bytes = vec_to_bytes(&norm_b);
            let legacy_b_bytes = vec_to_bytes(&raw_b);

            let sim_slice = dot_product_normalized(&norm_a, &norm_b);
            let sim_norm_bytes = dot_product_le_bytes(&norm_a, &norm_b_bytes);
            let sim_legacy_bytes = cosine_with_unit_query_le_bytes(&norm_a, &legacy_b_bytes);
            let sim_unit_bytes = cosine_with_unit_query_le_bytes(&norm_a, &norm_b_bytes);

            assert!(
                (sim_slice - expected).abs() < 1e-5,
                "dims={dims}: dot_product_normalized={sim_slice}, expected={expected}"
            );
            assert!(
                (sim_norm_bytes - expected).abs() < 1e-5,
                "dims={dims}: dot_product_le_bytes={sim_norm_bytes}, expected={expected}"
            );
            assert!(
                (sim_legacy_bytes - expected).abs() < 1e-5,
                "dims={dims}: cosine_with_unit_query_le_bytes(legacy)={sim_legacy_bytes}, expected={expected}"
            );
            assert!(
                (sim_unit_bytes - expected).abs() < 1e-5,
                "dims={dims}: cosine_with_unit_query_le_bytes(unit)={sim_unit_bytes}, expected={expected}"
            );
        }
    }

    #[test]
    fn l2_normalize_and_dot_products_handle_zero_empty_mismatch_and_non_finite() {
        let mut empty: Vec<f32> = Vec::new();
        assert!(!l2_normalize(&mut empty));

        let mut zeros = vec![0.0_f32; 12];
        assert!(!l2_normalize(&mut zeros));
        assert!(zeros.iter().all(|&x| x == 0.0));

        let mut with_nan = vec![1.0_f32, f32::NAN, 2.0];
        assert!(!l2_normalize(&mut with_nan));
        assert!(with_nan.iter().all(|&x| x == 0.0));

        let mut with_inf = vec![f32::INFINITY, 1.0, 2.0];
        assert!(!l2_normalize(&mut with_inf));
        assert!(with_inf.iter().all(|&x| x == 0.0));

        let mut query = vec![1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
        assert!(l2_normalize(&mut query));
        let zero_bytes = vec_to_bytes(&vec![0.0_f32; query.len()]);
        assert_eq!(dot_product_normalized(&query, &vec![0.0_f32; query.len()]), 0.0);
        assert_eq!(dot_product_le_bytes(&query, &zero_bytes), 0.0);
        assert_eq!(cosine_with_unit_query_le_bytes(&query, &zero_bytes), 0.0);

        // Length mismatch and empty
        assert_eq!(dot_product_normalized(&[], &[]), 0.0);
        assert_eq!(dot_product_normalized(&[1.0], &[1.0, 0.0]), 0.0);
        assert_eq!(dot_product_le_bytes(&query, &[0u8; 8]), 0.0);
        assert_eq!(cosine_with_unit_query_le_bytes(&query, &[0u8; 8]), 0.0);

        // Opposite vectors clamp to 0.0
        let neg_query: Vec<f32> = query.iter().map(|&x| -x).collect();
        let neg_bytes = vec_to_bytes(&neg_query);
        assert_eq!(dot_product_normalized(&query, &neg_query), 0.0);
        assert_eq!(dot_product_le_bytes(&query, &neg_bytes), 0.0);
        assert_eq!(cosine_with_unit_query_le_bytes(&query, &neg_bytes), 0.0);
    }

    #[test]
    fn decode_le_bytes_normalized_into_populates_flat_matrix() {
        let mut flat = Vec::new();
        let (dims1, ok1) =
            decode_le_bytes_normalized_into(&vec_to_bytes(&[3.0, 4.0, 0.0]), &mut flat);
        let (dims2, ok2) =
            decode_le_bytes_normalized_into(&vec_to_bytes(&[0.0, 0.0, 0.0]), &mut flat);

        assert_eq!(dims1, 3);
        assert!(ok1);
        assert_eq!(dims2, 3);
        assert!(!ok2);
        assert_eq!(flat.len(), 6);
        assert!((flat[0] - 0.6).abs() < 1e-6);
        assert!((flat[1] - 0.8).abs() < 1e-6);
        assert_eq!(flat[3..6], [0.0, 0.0, 0.0]);
    }
}
