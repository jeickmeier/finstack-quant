//! Fixed controls for native and wasm32.
//! for the independent calculations, rounding policy and error limits.

use finstack_quant_core::math::elementary::{exp, expm1, hypot, log, log1p, log10, pow, powi};
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::special_functions::{
    log_norm_cdf, norm_cdf, standard_normal_inv_cdf, student_t_cdf, student_t_inv_cdf,
};
use std::hint::black_box;

#[track_caller]
fn within_steps(value: f64, expected: u64, steps: u64) {
    let target = f64::from_bits(expected);
    assert_eq!(value.classify(), target.classify());
    assert_eq!(value.is_sign_negative(), target.is_sign_negative());
    assert!(
        value.to_bits().abs_diff(expected) <= steps,
        "{:#018x} outside {steps} steps of {expected:#018x}",
        value.to_bits()
    );
}

fn logarithms_and_exponentials() {
    for bits in [
        0,
        0x8000_0000_0000_0000,
        1,
        0x8000_0000_0000_0001,
        0x0010_0000_0000_0000,
        0x8010_0000_0000_0000,
        0x3bc7_9ca1_0c92_4223,
        0xbbc7_9ca1_0c92_4223,
    ] {
        let x = f64::from_bits(black_box(bits));
        assert_eq!(log1p(x).to_bits(), bits);
        assert_eq!(expm1(x).to_bits(), bits);
        assert_eq!(exp(x).to_bits(), 0x3ff0_0000_0000_0000);
    }
    for op in [log1p, log, log10, exp, expm1] {
        assert!(op(f64::NAN).is_nan());
        assert_eq!(op(f64::INFINITY), f64::INFINITY);
    }
    for op in [log, log10] {
        assert_eq!(op(0.0), f64::NEG_INFINITY);
        assert_eq!(op(-0.0), f64::NEG_INFINITY);
        assert!(op(-1.0).is_nan());
        assert!(op(f64::NEG_INFINITY).is_nan());
        assert_eq!(op(1.0).to_bits(), 0);
    }
    assert!(log1p(f64::NEG_INFINITY).is_nan());
    assert!(log1p(f64::from_bits(0xbff0_0000_0000_0001)).is_nan());
    assert_eq!(log1p(-1.0), f64::NEG_INFINITY);
    assert_eq!(
        log1p(f64::from_bits(0xbfef_ffff_ffff_ffff)).to_bits(),
        0xc042_5e4f_7b27_37fa
    );
    assert_eq!(exp(f64::NEG_INFINITY).to_bits(), 0);
    assert_eq!(expm1(f64::NEG_INFINITY), -1.0);
    assert_eq!(log1p(black_box(-0.5)).to_bits(), 0xbfe6_2e42_fefa_39ef);
    assert_eq!(log(black_box(2.0)).to_bits(), 0x3fe6_2e42_fefa_39ef);
    assert_eq!(log10(black_box(10.0)).to_bits(), 0x3ff0_0000_0000_0000);
    assert_eq!(expm1(black_box(-0.5)).to_bits(), 0xbfd9_2e9a_0720_d3ec);
    within_steps(log1p(0.2), 0x3fc7_5650_11e4_9677, 1);
    within_steps(log1p(0.02), 0x3f94_4723_d272_a7f1, 1);
    within_steps(expm1(0.2), 0x3fcc_56ec_f2c5_6468, 1);
    within_steps(expm1(1.0), 0x3ffb_7e15_1628_aed3, 1);
    within_steps(exp(1.0), 0x4005_bf0a_8b14_5769, 1);
    within_steps(log(f64::from_bits(1)), 0xc087_4385_446d_71c3, 1);
    within_steps(log10(f64::from_bits(1)), 0xc074_34e6_420f_4374, 1);
    within_steps(
        log(f64::from_bits(0x3fef_ffff_ffff_ffff)),
        0xbca0_0000_0000_0000,
        1,
    );
    within_steps(
        log(f64::from_bits(0x3ff0_0000_0000_0001)),
        0x3caf_ffff_ffff_ffff,
        1,
    );
    within_steps(
        log(f64::from_bits(0x3fff_ffff_ffff_ffff)),
        0x3fe6_2e42_fefa_39ee,
        1,
    );
    within_steps(
        log(f64::from_bits(0x4000_0000_0000_0001)),
        0x3fe6_2e42_fefa_39f1,
        1,
    );
    within_steps(
        log10(f64::from_bits(0x4023_ffff_ffff_ffff)),
        0x3fef_ffff_ffff_ffff,
        1,
    );
    within_steps(
        log10(f64::from_bits(0x4024_0000_0000_0001)),
        0x3ff0_0000_0000_0000,
        1,
    );

    // Range reduction, half the minimum subnormal and rounding to −1.
    within_steps(
        exp(f64::from_bits(0x3fe6_2e42_fefa_39ee)),
        0x3fff_ffff_ffff_ffff,
        1,
    );
    assert_eq!(
        exp(f64::from_bits(black_box(0x3fe6_2e42_fefa_39ef))).to_bits(),
        0x4000_0000_0000_0000
    );
    within_steps(
        exp(f64::from_bits(0x3fe6_2e42_fefa_39f0)),
        0x4000_0000_0000_0000,
        1,
    );
    for (input, target) in [
        (0xc087_4910_d52d_3051, 1),
        (0xc087_4910_d52d_3052, 0),
        (0xc087_4910_d52d_3053, 0),
    ] {
        assert_eq!(exp(f64::from_bits(black_box(input))).to_bits(), target);
    }
    for (input, target) in [
        (0xc042_b708_8723_20e1, 0xbfef_ffff_ffff_ffff),
        (0xc042_b708_8723_20e2, 0xbff0_0000_0000_0000),
        (0xc042_b708_8723_20e3, 0xbff0_0000_0000_0000),
    ] {
        assert_eq!(expm1(f64::from_bits(black_box(input))).to_bits(), target);
    }
    for op in [exp, expm1] {
        within_steps(
            op(f64::from_bits(0x4086_2e42_fefa_39ee)),
            0x7fef_ffff_ffff_fb2a,
            1,
        );
        within_steps(
            op(f64::from_bits(0x4086_2e42_fefa_39ef)),
            0x7fef_ffff_ffff_ff2a,
            1,
        );
        assert_eq!(op(f64::from_bits(0x4086_2e42_fefa_39f0)), f64::INFINITY);
    }
}

fn powers_and_lengths() {
    for (base, exponent, target) in [
        (f64::NAN, 0, 0x3ff0_0000_0000_0000),
        (-1.0, i32::MIN, 0x3ff0_0000_0000_0000),
        (-1.0, i32::MAX, 0xbff0_0000_0000_0000),
        (-2.0, -3, 0xbfc0_0000_0000_0000),
        (-2.0, 4, 0x4030_0000_0000_0000),
        (-0.0, -3, 0xfff0_0000_0000_0000),
        (-0.0, -2, 0x7ff0_0000_0000_0000),
        (-0.0, 3, 0x8000_0000_0000_0000),
        (-0.0, 4, 0),
        (2.0, -1073, 2),
        (2.0, -1074, 1),
        (2.0, -1075, 0),
        (2.0, 1023, 0x7fe0_0000_0000_0000),
        (2.0, 1024, 0x7ff0_0000_0000_0000),
        (
            f64::from_bits(0x3fef_ffff_ffff_ffff),
            -252,
            0x3ff0_0000_0000_007e,
        ),
        (
            f64::from_bits(0x3ff0_0000_0000_0001),
            252,
            0x3ff0_0000_0000_00fc,
        ),
    ] {
        assert_eq!(powi(black_box(base), exponent).to_bits(), target);
        assert_eq!(pow(black_box(base), f64::from(exponent)).to_bits(), target);
    }
    assert!(pow(-1.5, 0.5).is_nan());
    assert!(pow(2.0, f64::NAN).is_nan());
    assert_eq!(pow(1.0, f64::NAN), 1.0);
    assert_eq!(pow(black_box(2.0), 0.5).to_bits(), 0x3ff6_a09e_667f_3bcd);
    within_steps(pow(2.5, -0.75), 0x3fe0_185b_9cde_883a, 1);
    assert_eq!(hypot(-0.0, -0.0).to_bits(), 0);
    assert_eq!(hypot(-3.0, black_box(4.0)), 5.0);
    assert_eq!(hypot(f64::MAX, 1.0), f64::MAX);
    assert_eq!(hypot(f64::MAX, f64::MAX), f64::INFINITY);
    assert_eq!(hypot(f64::NAN, f64::NEG_INFINITY), f64::INFINITY);
    assert_eq!(hypot(f64::INFINITY, f64::NAN), f64::INFINITY);
    assert!(hypot(1.0, f64::NAN).is_nan());
    assert_eq!(hypot(f64::from_bits(1), f64::from_bits(1)).to_bits(), 1);
    within_steps(hypot(1e308, 1e308), 0x7fe9_2c80_954c_51f5, 1);
    within_steps(hypot(1e-260, 1e-260), 0x09fb_d51a_96c9_88ef, 1);
    within_steps(hypot(2.0, 3.0), 0x400c_d82b_4461_59f3, 1);
}

fn exact_operations() {
    for (bits, expected) in [
        (0, 0),
        (0x8000_0000_0000_0000, 0x8000_0000_0000_0000),
        (1, 0x1e60_0000_0000_0000),
        (0x3fef_ffff_ffff_ffff, 0x3fef_ffff_ffff_ffff),
        (0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000),
        (0x3ff0_0000_0000_0001, 0x3ff0_0000_0000_0000),
        (0x400f_ffff_ffff_ffff, 0x3fff_ffff_ffff_ffff),
        (0x4010_0000_0000_0000, 0x4000_0000_0000_0000),
        (0x4010_0000_0000_0001, 0x4000_0000_0000_0000),
        (0x7fef_ffff_ffff_ffff, 0x5fef_ffff_ffff_ffff),
    ] {
        assert_eq!(f64::from_bits(black_box(bits)).sqrt().to_bits(), expected);
    }
    assert!(black_box(-1.0_f64).sqrt().is_nan());
    // (1+2^-52)(1−2^-52)−1 = −2^-104. Two roundings would return zero.
    let x = black_box(f64::from_bits(0x3ff0_0000_0000_0001));
    assert_eq!(
        x.mul_add(f64::from_bits(0x3fef_ffff_ffff_fffe), -1.0)
            .to_bits(),
        0xb970_0000_0000_0000
    );
    assert_eq!(black_box(f64::MAX).mul_add(2.0, -f64::MAX), f64::MAX);
    assert_eq!(
        black_box(f64::from_bits(1))
            .mul_add(0.5, f64::from_bits(1))
            .to_bits(),
        2
    );

    for (input, significand, exponent) in [
        (0, 0, 0),
        (0x8000_0000_0000_0000, 0x8000_0000_0000_0000, 0),
        (1, 0x3fe0_0000_0000_0000, -1073),
        (0x8000_0000_0000_0001, 0xbfe0_0000_0000_0000, -1073),
        (0x0010_0000_0000_0000, 0x3fe0_0000_0000_0000, -1021),
        (0x7fef_ffff_ffff_ffff, 0x3fef_ffff_ffff_ffff, 1024),
    ] {
        let scaled = ScaledFloat::new(f64::from_bits(black_box(input)));
        assert_eq!(scaled.significand().to_bits(), significand);
        assert_eq!(scaled.exponent(), exponent);
        assert_eq!(scaled.to_f64().expect("finite").to_bits(), input);
    }
    for (significand, exponent, expected) in [
        (0.5, -1074, 0),
        (-0.5, -1074, 0),
        (f64::from_bits(0x3fe0_0000_0000_0001), -1074, 1),
        (0.75, -1073, 2),
        (-0.75, -1073, 0x8000_0000_0000_0002),
        (
            f64::from_bits(0x3fef_ffff_ffff_ffff),
            -1022,
            0x0010_0000_0000_0000,
        ),
        (0.5, i32::MIN, 0),
    ] {
        assert_eq!(
            ScaledFloat::normalize(significand, exponent)
                .to_f64()
                .expect("finite")
                .to_bits(),
            expected
        );
    }
    assert!(ScaledFloat::normalize(0.5, i32::MAX).to_f64().is_err());
    assert!(ScaledFloat::normalize(0.5, -1074).checked_value().is_err());
}

fn gaussian_log_controls() {
    // Independently rounded Φ(x) and ln(round(Φ(x))) at the four reflected
    // arguments for the 100/100/90 contract. The first staged result differs
    // from round(ln(Φ(x))) by one step.
    for (x, probability, staged_log) in [
        (
            0xbfe9_b722_294c_d1b2,
            0x3fca_fbe7_9be7_1ef6,
            0xbff8_e898_8053_9c17,
        ),
        (
            0xbff0_0ec4_47d9_9c0c,
            0x3fc4_3248_2f64_9bff,
            0xbffd_8b5e_02a5_966e,
        ),
        (
            0xbfd1_b722_294c_d1b2,
            0x3fd9_0595_a19a_dcbb,
            0xbfee_0d64_f8d8_284a,
        ),
        (
            0xbfde_83ee_f619_9e7f,
            0x3fd4_45a7_7974_a45b,
            0xbff2_64eb_01c8_58fa,
        ),
    ] {
        let x = f64::from_bits(x);
        assert_eq!(norm_cdf(x).expect("finite").to_bits(), probability);
        assert_eq!(log_norm_cdf(x).expect("finite").to_bits(), staged_log);
    }
    // Compare directly to ln(Φ(x)) around the Mills-ratio, significand
    // centering and signed-zero boundaries.
    for (x, target) in [
        (0xc024_0000_0000_0001, 0xc04a_9d9a_c076_c034),
        (0xc024_0000_0000_0000, 0xc04a_9d9a_c076_c031),
        (0xc023_ffff_ffff_ffff, 0xc04a_9d9a_c076_c02f),
        (0xbfd8_0c33_0eb3_9e74, 0xbff0_a2b2_3f3b_ab74),
        (0xbfd8_0c33_0eb3_9e73, 0xbff0_a2b2_3f3b_ab73),
        (0xbfd8_0c33_0eb3_9e72, 0xbff0_a2b2_3f3b_ab73),
        (0xbfd8_0c33_0eb3_9e71, 0xbff0_a2b2_3f3b_ab73),
        (0xbfd8_0c33_0eb3_9e70, 0xbff0_a2b2_3f3b_ab73),
        (0x8000_0000_0000_0001, 0xbfe6_2e42_fefa_39ef),
        (0x8000_0000_0000_0000, 0xbfe6_2e42_fefa_39ef),
        (0, 0xbfe6_2e42_fefa_39ef),
        (1, 0xbfe6_2e42_fefa_39ef),
    ] {
        within_steps(log_norm_cdf(f64::from_bits(x)).expect("finite"), target, 2);
    }
}

fn distribution_controls() {
    for p in [f64::NEG_INFINITY, -0.1, 1.1, f64::INFINITY, f64::NAN] {
        assert!(standard_normal_inv_cdf(p).is_err());
        assert!(student_t_inv_cdf(p, 8.0).is_err());
    }
    for df in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert!(student_t_inv_cdf(0.5, df).is_err());
    }
    for (p, target) in [(0.0, f64::NEG_INFINITY), (0.5, 0.0), (1.0, f64::INFINITY)] {
        assert_eq!(
            standard_normal_inv_cdf(p).expect("valid").to_bits(),
            target.to_bits()
        );
        assert_eq!(
            student_t_inv_cdf(p, 8.0).expect("valid").to_bits(),
            target.to_bits()
        );
    }
    assert_eq!(norm_cdf(0.0).expect("central"), 0.5);
    within_steps(
        norm_cdf(-8.0).expect("lower tail"),
        0x3cc6_69d2_c90d_55ce,
        64,
    );
    within_steps(norm_cdf(8.0).expect("upper tail"), 0x3fef_ffff_ffff_fffa, 1);
    for (p, target) in [
        (1, 0xc043_3bd3_f27f_cd03),
        (0x03a8_f2b0_61ae_a071, 0xc042_3849_889c_2d66),
        (0x03a8_f2b0_61ae_a072, 0xc042_3849_889c_2d66),
        (0x03a8_f2b0_61ae_a073, 0xc042_3849_889c_2d66),
        (0x3d71_9799_812d_ea11, 0xc01c_234f_ba57_a32a),
        // Frozen 125-name Gaussian pool, issuer 048, and adjacent marginals.
        (0x3f89_d67d_0528_daff, 0xc001_e712_6422_4ad1),
        (0x3f89_d67d_0528_db00, 0xc001_e712_6422_4ad1),
        (0x3f89_d67d_0528_db01, 0xc001_e712_6422_4ad1),
        (0x3f98_d4fd_f3b6_45a1, 0xbfff_913f_9b7a_a943),
        (0x3f98_d4fd_f3b6_45a2, 0xbfff_913f_9b7a_a943),
        (0x3f98_d4fd_f3b6_45a3, 0xbfff_913f_9b7a_a942),
        (0x3f99_9999_9999_999a, 0xbfff_5c03_31ee_ff85),
        (0x3fcf_ffff_ffff_ffff, 0xbfe5_956b_8752_8a4a),
        (0x3fd0_0000_0000_0000, 0xbfe5_956b_8752_8a49),
        (0x3fd0_0000_0000_0001, 0xbfe5_956b_8752_8a48),
        (0x3fdf_ffff_faa1_9c46, 0xbe4a_ea2a_ddd3_59b7),
        (0x3fdf_ffff_faa1_9c47, 0xbe4a_ea2a_d8cf_f4ef),
        (0x3fdf_ffff_faa1_9c48, 0xbe4a_ea2a_d3cc_9027),
        (0x3fdf_ffff_ffff_ffff, 0xbca4_0d93_1ff6_2706),
        (0x3fe0_0000_0000_0001, 0x3cb4_0d93_1ff6_2706),
        (0x3fe0_0000_02af_31db, 0x3e4a_ea2a_c9c5_c697),
        (0x3fe0_0000_02af_31dc, 0x3e4a_ea2a_d3cc_9027),
        (0x3fe0_0000_02af_31dd, 0x3e4a_ea2a_ddd3_59b7),
        (0x3fe7_ffff_ffff_ffff, 0x3fe5_956b_8752_8a46),
        (0x3fe8_0000_0000_0000, 0x3fe5_956b_8752_8a49),
        (0x3fe8_0000_0000_0001, 0x3fe5_956b_8752_8a4c),
        (0x3fef_3333_3333_3333, 0x3fff_5c03_31ee_ff83),
        (0x3fef_ffff_ffff_ffff, 0x4020_6b48_528c_ea52),
    ] {
        within_steps(
            standard_normal_inv_cdf(f64::from_bits(p)).expect("interior"),
            target,
            2,
        );
    }
    for (p, df, target) in [
        (0.025, 8.0, 0xc002_72b2_4bc9_242a),
        (0.975, 8.0, 0x4002_72b2_4bc9_2429),
        (1e-12, 8.0, 0xc051_6c7b_96a1_fa6e),
        (
            0.975,
            f64::from_bits(0x4033_ffff_ffff_ffff),
            0x4000_b00d_9a95_4437,
        ),
        (0.975, 20.0, 0x4000_b00d_9a95_4437),
        (
            0.975,
            f64::from_bits(0x4034_0000_0000_0001),
            0x4000_b00d_9a95_4437,
        ),
        (
            0.75,
            f64::from_bits(0x408f_3fff_ffff_ffff),
            0x3fe5_976e_332e_5854,
        ),
        (0.75, 1_000.0, 0x3fe5_976e_332e_5854),
        (
            0.75,
            f64::from_bits(0x408f_4000_0000_0001),
            0x3fe5_976e_332e_5854,
        ),
        (0.975, 1_000.0, 0x3fff_65bd_a9fc_fe75),
        (
            0.975,
            f64::from_bits(0x40ae_02ea_ea8b_c7fb),
            0x3fff_5e8a_f017_35fc,
        ),
        (
            0.975,
            f64::from_bits(0x40ae_02ea_ea8b_c7fc),
            0x3fff_5e8a_f017_35fc,
        ),
        (
            0.975,
            f64::from_bits(0x40ae_02ea_ea8b_c7fd),
            0x3fff_5e8a_f017_35fc,
        ),
        (
            0.025,
            f64::from_bits(0x40c3_87ff_ffff_ffff),
            0xbfff_5cfb_f9ae_8ad1,
        ),
        (0.025, 10_000.0, 0xbfff_5cfb_f9ae_8ad1),
        (
            0.025,
            f64::from_bits(0x40c3_8800_0000_0001),
            0xbfff_5cfb_f9ae_8ad1,
        ),
        (
            0.975,
            f64::from_bits(0x40c3_87ff_ffff_ffff),
            0x3fff_5cfb_f9ae_8acf,
        ),
        (0.975, 10_000.0, 0x3fff_5cfb_f9ae_8acf),
        (
            0.975,
            f64::from_bits(0x40c3_8800_0000_0001),
            0x3fff_5cfb_f9ae_8acf,
        ),
    ] {
        within_steps(student_t_inv_cdf(p, df).expect("interior"), target, 256);
    }
    for (p, target) in [
        (0x3f8f_ffff_ffff_ffff, 0xc001_415c_d7cc_971e),
        (0x3f90_0000_0000_0000, 0xc001_415c_d7cc_971e),
        (0x3f90_0000_0000_0001, 0xc001_415c_d7cc_971e),
        (0x3fef_7fff_ffff_ffff, 0x4001_415c_d7cc_9717),
        (0x3fef_8000_0000_0000, 0x4001_415c_d7cc_971e),
        (0x3fef_8000_0000_0001, 0x4001_415c_d7cc_9724),
    ] {
        within_steps(
            student_t_inv_cdf(f64::from_bits(p), 1_000.0).expect("interior"),
            target,
            256,
        );
    }
    // Student-t with 1,000 degrees of freedom. Straddle the half-shape
    // reflection threshold and the initial continued-fraction denominator zero.
    for (x, target) in [
        (0xc001_dee5_050f_99ba, 0x3f8a_54dd_96db_7ad8),
        (0xc001_dee5_050f_99bb, 0x3f8a_54dd_96db_7ad0),
        (0xc001_dee5_050f_99bc, 0x3f8a_54dd_96db_7ac8),
        (0xbffb_bd95_d2c5_ffd0, 0x3fa5_50d0_311f_fbb1),
        (0xbffb_bd95_d2c5_ffd1, 0x3fa5_50d0_311f_fbae),
        (0xbffb_bd95_d2c5_ffd2, 0x3fa5_50d0_311f_fbab),
    ] {
        within_steps(
            student_t_cdf(f64::from_bits(x), 1_000.0).expect("finite"),
            target,
            8192,
        );
    }
}

/// Exercise the same Core entry points and fixed references on each target.
pub fn check_elementary_controls() {
    logarithms_and_exponentials();
    powers_and_lengths();
    exact_operations();
    gaussian_log_controls();
    distribution_controls();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn elementary_controls() {
    check_elementary_controls();
}
