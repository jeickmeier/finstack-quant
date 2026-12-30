use super::*;
use crate::math::stats::mean_var;
use rand_pcg::rand_core::Rng;

// NumPy PCG64 with the raw starting state and odd stream increment, a
// reflected Box–Muller transform, and NumPy sample variance (ddof=1).
// The normal comparisons allow for binary64 transcendental rounding.

#[test]
fn test_box_muller() {
    let (z1, z2) = box_muller(0.5, 0.5).unwrap();
    assert!((z1 - (-1.177_410_022_515_474_7)).abs() < 1e-14);
    assert!(z2.abs() < 1e-14);

    // Test with many samples using Pcg64Rng
    let mut rng = Pcg64Rng::new(42, 0);
    let mut samples = Vec::new();
    for _ in 0..500 {
        let u1 = rng.uniform();
        let u2 = rng.uniform();
        let (z1, z2) = box_muller(u1, u2).unwrap();
        samples.push(z1);
        samples.push(z2);
    }

    let (mean, var) = mean_var(&samples).unwrap();
    assert!((mean.unwrap() - (-0.020_128_000_211_118_39)).abs() < 1e-13);
    assert!((var.unwrap() - 0.980_944_594_884_99).abs() < 1e-13);
}

#[test]
fn reflected_box_muller_obeys_the_half_open_domain() {
    assert_eq!(box_muller(0.0, 0.0).unwrap(), (0.0, 0.0));
    for bad in [-0.01, 1.0, f64::INFINITY, f64::NAN] {
        assert!(box_muller(bad, 0.0).is_err());
        assert!(box_muller(0.0, bad).is_err());
    }
    let (tail, _) = box_muller(1.0_f64.next_down(), 0.0).unwrap();
    assert!((tail - 8.571674348652905).abs() < 1e-12);
}

#[test]
fn normal_cache_and_parameter_failures_preserve_draw_order() {
    let mut rng = Pcg64Rng::new(42, 7);
    assert!((rng.normal(0.0, 1.0).unwrap() - (-0.718_195_312_204_006_9)).abs() < 1e-14);
    assert!(rng.normal(0.0, -1.0).is_err());
    assert!(rng.normal(f64::NAN, 0.0).is_err());
    assert_eq!(rng.normal(-3.0, 0.0).unwrap(), -3.0);
    assert_eq!(rng.uniform(), 0.415_461_403_923_681_6);
    assert!((rng.normal(1.0, 3.0).unwrap() - (-0.312_620_922_395_251_4)).abs() < 1e-14);

    // Stream zero with seed 4 naturally caches 1.262267055387558.
    // Fused scaling with a negative offset stays finite, without it the
    // same draw overflows and the spare must still be consumed.
    let mut finite = Pcg64Rng::new(4, 0);
    assert!((finite.normal(0.0, 1.0).unwrap() - (-0.869_099_452_822_495_6)).abs() < 1e-14);
    let mut overflow = finite.clone();
    let value = finite.normal(-f64::MAX, f64::MAX).unwrap();
    assert!((value - 4.714756849707679e307).abs() < 1e294);
    assert!(overflow.normal(0.0, f64::MAX).is_err());
    assert!(overflow.cached_normal.is_none());
}

#[test]
fn failed_first_normal_preserves_the_new_companion() {
    // NumPy PCG64, initial state and stream zero, reflected Box–Muller:
    // (1.5795595358044112, -1.035717797846622), then this third uniform.
    let mut rng = Pcg64Rng::new(0, 0);
    assert_eq!(
        rng.normal(0.0, f64::MAX).unwrap_err().kind(),
        crate::ErrorKind::Computation
    );
    assert!((rng.normal(0.0, 1.0).unwrap() - (-1.035717797846622)).abs() < 1e-14);
    assert_eq!(rng.uniform(), 0.2279596459107528);
}

// Pcg64Rng Tests

#[test]
fn test_pcg64_rng_uniform() {
    let mut rng = Pcg64Rng::new(42, 0);

    // Test that values are in [0, 1)
    for _ in 0..1000 {
        let val = rng.uniform();
        assert!(
            (0.0..1.0).contains(&val),
            "Uniform sample {} out of range",
            val
        );
    }
}

#[test]
fn test_pcg64_rng_deterministic() {
    let mut rng1 = Pcg64Rng::new(42, 0);
    let mut rng2 = Pcg64Rng::new(42, 0);

    // Same seed should produce same sequence
    for _ in 0..100 {
        assert_eq!(rng1.uniform(), rng2.uniform());
    }
}

#[test]
fn explicit_stream_matches_xsl_rr_known_answers() {
    // Exact uniforms corresponding to the first four XSL-RR 128/64 words.
    let mut rng = Pcg64Rng::new(42, 7);
    for expected in [
        0.297_860_385_421_230_83,
        0.587_085_243_957_493_3,
        0.415_461_403_923_681_6,
        0.782_900_267_740_520_1,
    ] {
        assert_eq!(rng.uniform(), expected);
    }
}

#[test]
fn test_pcg64_rng_different_seeds() {
    let mut rng1 = Pcg64Rng::new(42, 0);
    let mut rng2 = Pcg64Rng::new(123, 0);

    // Different seeds should (almost certainly) produce different sequences
    let v1: Vec<f64> = (0..10).map(|_| rng1.uniform()).collect();
    let v2: Vec<f64> = (0..10).map(|_| rng2.uniform()).collect();
    assert_ne!(v1, v2);
}

#[test]
fn pcg_streams_zero_and_one_have_distinct_sampled_prefixes() {
    let mut rng1 = Pcg64Rng::new(42, 0);
    let mut rng2 = Pcg64Rng::new(42, 1);

    // Different streams should produce different sequences
    let v1: Vec<f64> = (0..10).map(|_| rng1.uniform()).collect();
    let v2: Vec<f64> = (0..10).map(|_| rng2.uniform()).collect();
    assert_ne!(v1, v2);
}

#[test]
fn test_pcg64_rng_adjacent_streams_differ() {
    // Adjacent stream IDs (including even/odd pairs) use distinct PCG
    // increments. Distinct is not independent: their first draws are correlated.
    let pairs: &[(u64, u64)] = &[(0, 1), (2, 3), (100, 101), (0, 2), (1, 3)];
    for &(s1, s2) in pairs {
        let mut rng1 = Pcg64Rng::new(42, s1);
        let mut rng2 = Pcg64Rng::new(42, s2);

        let v1: Vec<f64> = (0..20).map(|_| rng1.uniform()).collect();
        let v2: Vec<f64> = (0..20).map(|_| rng2.uniform()).collect();
        assert_ne!(
            v1, v2,
            "Streams {s1} and {s2} must produce different sequences"
        );
    }
}

#[test]
fn path_streams_match_published_splitmix64_outputs() {
    // First two outputs for seed 1234567: the generator adds the golden-gamma
    // constant to its state once per output.
    // https://rosettacode.org/wiki/Pseudo-random_numbers/Splitmix64
    assert_eq!(path_stream(1_234_567), 6_457_827_717_110_365_317);
    assert_eq!(
        path_stream(1_234_567 + 0x9e37_79b9_7f4a_7c15),
        3_203_168_211_198_807_973
    );
}

#[test]
fn test_pcg64_rng_normal() {
    let mut rng = Pcg64Rng::new(42, 0);

    // Test basic properties
    let sample = rng.normal(0.0, 1.0).unwrap();
    assert!((sample - (-0.588_139_684_566_333)).abs() < 1e-14);

    // Test mean and std_dev parameters
    let sample_shifted = rng.normal(5.0, 2.0).unwrap();
    assert!((sample_shifted - 5.936_452_114_565_206).abs() < 1e-14);
}

#[test]
fn test_pcg64_rng_normal_statistics() {
    let mut rng = Pcg64Rng::new(12345, 0);
    let n = 10_000;

    let samples: Vec<f64> = (0..n).map(|_| rng.normal(0.0, 1.0).unwrap()).collect();

    let (mean, variance) = mean_var(&samples).unwrap();
    assert!((mean.unwrap() - 0.001_689_862_351_102_058_8).abs() < 1e-13);
    assert!((variance.unwrap() - 0.985_472_519_371_866_8).abs() < 1e-13);
}

#[test]
fn test_pcg64_rng_uniform_statistics() {
    let mut rng = Pcg64Rng::new(98765, 0);
    let n = 10_000;

    let samples: Vec<f64> = (0..n).map(|_| rng.uniform()).collect();

    let (mean, variance) = mean_var(&samples).unwrap();
    assert!((mean.unwrap() - 0.501_840_447_614_673_7).abs() < 1e-13);
    assert!((variance.unwrap() - 0.082_482_909_904_992_9).abs() < 1e-13);
}

#[test]
fn test_pcg64_rng_clone() {
    let mut rng1 = Pcg64Rng::new(42, 0);

    // Advance the RNG
    for _ in 0..50 {
        let _ = rng1.uniform();
    }

    // Clone
    let mut rng2 = rng1.clone();

    // Both should produce the same sequence from this point
    for _ in 0..100 {
        assert_eq!(rng1.uniform(), rng2.uniform());
    }
}

#[test]
fn uniform_order_statistics_straddle_each_decile() {
    // NumPy's exact boundary observations for the ten uniform bins. These
    // fix every bin count (offline chi-square 6.546 for nine degrees of
    // freedom) without reconstructing a histogram or statistic in the test.
    let mut rng = Pcg64Rng::new(54321, 0);
    let mut samples: Vec<_> = (0..10_000).map(|_| rng.uniform()).collect();
    samples.sort_by(f64::total_cmp);
    for (index, expected) in [
        (0, 0.000_155_784_374_141_321_18),
        (1014, 0.099_585_421_623_859_2),
        (1015, 0.100_039_350_499_375_62),
        (1969, 0.199_898_224_721_621_66),
        (1970, 0.200_364_174_099_287_97),
        (2983, 0.299_841_815_475_655_36),
        (2984, 0.300_034_473_496_588_07),
        (3960, 0.399_722_780_988_304_27),
        (3961, 0.400_102_435_643_461_26),
        (5004, 0.499_860_087_441_100_1),
        (5005, 0.500_077_456_124_198_1),
        (6002, 0.599_975_029_355_297_6),
        (6003, 0.600_060_583_980_870_5),
        (7019, 0.699_945_360_468_403_3),
        (7020, 0.700_204_044_188_159),
        (8025, 0.799_915_081_404_162_7),
        (8026, 0.800_239_920_885_937_5),
        (8990, 0.899_861_168_633_174_7),
        (8991, 0.900_271_818_610_249_6),
        (9999, 0.999_845_678_403_733_5),
    ] {
        assert_eq!(samples[index], expected, "sample index {index}");
    }
}

#[test]
fn pcg64_matches_rand_pcg_reference_stream() {
    for (seed, stream) in [
        (0, 0),
        (42, 0),
        (42, 7),
        (u64::MAX, u64::MAX),
        (12_345, 1 << 40),
    ] {
        let mut rng = Pcg64Rng::new(seed, stream);
        let mut reference = rand_pcg::Pcg64::new(u128::from(seed), u128::from(stream));
        for _ in 0..10_000 {
            assert_eq!(rng.inner.next_u64(), reference.next_u64());
        }
    }
}
