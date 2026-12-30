//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};

// Kahan Sum Tests

#[test]
fn test_kahan_sum_basic() {
    let values = vec![0.1, 0.2, 0.3];
    let result = kahan_sum(values).expect("finite");

    // Should be close to 0.6
    assert!((result - 0.6).abs() < 1e-15, "Basic sum should be accurate");
}

#[test]
fn test_kahan_sum_large_small_large() {
    // Binary64 spacing at 1e16 is two. Both the addition of one and
    // Kahan's compensation on the last operand round to the even endpoint.
    let values = vec![1e16, 1.0, -1e16];
    let result = kahan_sum(values).expect("finite");

    assert_eq!(result, 0.0);
}

#[test]
fn test_kahan_sum_empty() {
    let values: Vec<f64> = vec![];
    let result = kahan_sum(values).expect("empty sum");

    assert_eq!(result, 0.0, "Empty sum should be zero");
}

#[test]
fn test_kahan_sum_single_element() {
    let result = kahan_sum(vec![3.15]).expect("finite");
    assert_eq!(result, 3.15, "Single element should be preserved");
}

#[test]
fn test_kahan_sum_negative_values() {
    let values = vec![-0.1, -0.2, -0.3];
    let result = kahan_sum(values).expect("finite");

    assert!(
        (result - (-0.6)).abs() < 1e-15,
        "Should handle negative values"
    );
}

#[test]
fn test_kahan_sum_many_small_values() {
    // Sum many small values that would normally accumulate error
    let values: Vec<f64> = (0..1000).map(|i| (i as f64) * 0.001).collect();
    let result = kahan_sum(values.iter().copied()).expect("finite");

    // Sum of 0.0, 0.001, 0.002, ..., 0.999 = sum from i=0 to 999 of i*0.001
    // = 0.001 * (sum from i=0 to 999 of i) = 0.001 * (999*1000/2) = 499.5
    let expected = 499.5;
    assert!(
        (result - expected).abs() < 1e-10,
        "Should handle many small values accurately"
    );
}

#[test]
fn test_kahan_sum_mixed_sign() {
    // Alternating positive and negative values
    let values = vec![1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
    let result = kahan_sum(values).expect("finite");

    // 3 positive and 3 negative = 0.0
    assert!(
        (result - 0.0).abs() < 1e-10,
        "Should handle mixed signs, got {}",
        result
    );
}

// Neumaier Sum Tests

#[test]
fn test_neumaier_sum_basic() {
    let values = vec![0.1, 0.2, 0.3];
    let result = neumaier_sum(values).expect("finite");

    assert!((result - 0.6).abs() < 1e-15, "Basic sum should be accurate");
}

#[test]
fn test_neumaier_sum_large_small_opposite() {
    // Neumaier should handle mixed-sign values better than Kahan
    let values = vec![1e16, 1.0, -1e16];
    let result = neumaier_sum(values).expect("finite");

    assert!(
        (result - 1.0).abs() < 1e-15,
        "Neumaier should preserve small value"
    );
}

#[test]
fn test_neumaier_sum_empty() {
    let values: Vec<f64> = vec![];
    let result = neumaier_sum(values).expect("empty sum");

    assert_eq!(result, 0.0, "Empty sum should be zero");
}

#[test]
fn test_neumaier_sum_single_element() {
    let result = neumaier_sum(vec![2.71]).expect("finite");
    assert_eq!(result, 2.71, "Single element should be preserved");
}

#[test]
fn test_neumaier_sum_negative_values() {
    let values = vec![-0.5, -0.25, -0.125];
    let result = neumaier_sum(values).expect("finite");

    let expected = -0.875;
    assert!(
        (result - expected).abs() < 1e-15,
        "Should handle negative values"
    );
}

#[test]
fn test_neumaier_sum_financial_cashflows() {
    // Simulate mixed-sign financial cashflows
    let values = vec![
        -100.0, // initial investment
        10.0,   // year 1 return
        10.0,   // year 2 return
        10.0,   // year 3 return
        110.0,  // year 4 return + principal
    ];
    let result = neumaier_sum(values).expect("finite");

    let expected = 40.0;
    assert!(
        (result - expected).abs() < 1e-12,
        "Should handle cashflows accurately"
    );
}

#[test]
fn test_neumaier_sum_large_then_small_additions() {
    // Adding increasingly small numbers to a large base
    let mut values = vec![1e10];
    for i in 1..=100 {
        values.push((i as f64) * 1e-5);
    }
    let result = neumaier_sum(values).expect("finite");

    // The sum of 1e-5, 2e-5, ..., 100e-5 = 1e-5 * (1+2+...+100) = 1e-5 * 5050 = 0.05050
    let expected = 10_000_000_000.050_5;
    assert!(
        (result - expected).abs() < 1e-8,
        "Should preserve small additions to large base"
    );
}

// Neumaier Accumulator Tests

#[test]
fn test_neumaier_accumulator_basic() {
    let mut acc = NeumaierAccumulator::new();

    acc.add(0.1).expect("finite");
    acc.add(0.2).expect("finite");
    acc.add(0.3).expect("finite");

    let total = acc.get_total().expect("finite");
    assert!(
        (total - 0.6).abs() < 1e-15,
        "Accumulator should sum accurately"
    );
}

#[test]
fn test_neumaier_accumulator_default() {
    let acc = NeumaierAccumulator::default();
    assert_eq!(
        acc.get_total().expect("empty"),
        0.0,
        "Default accumulator should have zero total"
    );
}

#[test]
fn test_neumaier_accumulator_copy() {
    let mut acc = NeumaierAccumulator::new();
    acc.add(5.5).expect("finite");

    let acc_copy = acc;
    assert_eq!(
        acc_copy.get_total().expect("finite"),
        5.5,
        "Copy should preserve state"
    );
}

#[test]
fn test_neumaier_accumulator_large_and_small() {
    let mut acc = NeumaierAccumulator::new();

    acc.add(1e16).expect("finite");
    acc.add(1.0).expect("finite");
    acc.add(-1e16).expect("finite");

    let total = acc.get_total().expect("finite");
    assert!(
        (total - 1.0).abs() < 1e-12,
        "Accumulator should preserve small value"
    );
}

#[test]
fn test_neumaier_accumulator_negative() {
    let mut acc = NeumaierAccumulator::new();

    acc.add(-1.5).expect("finite");
    acc.add(-2.5).expect("finite");
    acc.add(-3.0).expect("finite");

    let total = acc.get_total().expect("finite");
    assert!(
        (total - (-7.0)).abs() < 1e-15,
        "Should handle negative accumulation"
    );
}

#[test]
fn test_neumaier_accumulator_incremental() {
    let mut acc = NeumaierAccumulator::new();

    for i in 1..=10 {
        acc.add(i as f64).expect("finite");
    }

    let total = acc.get_total().expect("finite");
    let expected = 55.0; // 1+2+3+...+10
    assert!(
        (total - expected).abs() < 1e-14,
        "Incremental addition should be accurate"
    );
}

#[test]
fn test_neumaier_accumulator_alternating() {
    let mut acc = NeumaierAccumulator::new();

    for _ in 0..5 {
        acc.add(1.0).expect("finite");
        acc.add(-0.5).expect("finite");
    }

    let total = acc.get_total().expect("finite");
    let expected = 2.5; // 5 * (1.0 - 0.5)
    assert!(
        (total - expected).abs() < 1e-14,
        "Should handle alternating signs"
    );
}

// Comparative Tests

#[test]
fn test_all_methods_agree_simple() {
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];

    let kahan_result = kahan_sum(values.iter().copied()).expect("finite");
    let neumaier_result = neumaier_sum(values.iter().copied()).expect("finite");

    // All should agree for simple cases
    let expected = 15.0;
    assert!((kahan_result - expected).abs() < 1e-14);
    assert!((neumaier_result - expected).abs() < 1e-14);
}

#[test]
fn test_neumaier_accumulator_matches_function() {
    let values = vec![0.1, 0.2, 0.3, 0.4, 0.5];

    let mut acc = NeumaierAccumulator::new();
    for v in &values {
        acc.add(*v).expect("finite");
    }

    let acc_total = acc.get_total().expect("finite");
    let func_total = neumaier_sum(values.iter().copied()).expect("finite");

    assert!((acc_total - 1.5).abs() < 1e-15);
    assert!((func_total - 1.5).abs() < 1e-15);
    assert!(
        (acc_total - func_total).abs() < 1e-15,
        "Accumulator should match function"
    );
}

#[test]
fn test_methods_with_large_cancellation() {
    // Large positive, then nearly-equal large negative
    let values = [1e15, -999_999_999_999_999.0];

    let kahan_result = kahan_sum(values.iter().copied()).expect("finite");
    let neumaier_result = neumaier_sum(values.iter().copied()).expect("finite");

    // Both operands and their difference are exactly representable.
    assert_eq!(kahan_result, 1.0);
    assert_eq!(neumaier_result, 1.0);
}

#[test]
fn test_summation_rejects_non_finite_inputs() {
    use finstack_quant_core::{Error, InputError};

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            kahan_sum([1.0, bad]),
            Err(Error::Input(InputError::NonFiniteValue { .. }))
        ));
        assert!(matches!(
            neumaier_sum([1.0, bad]),
            Err(Error::Input(InputError::NonFiniteValue { .. }))
        ));
        let mut acc = NeumaierAccumulator::new();
        assert!(matches!(
            acc.add(bad),
            Err(Error::Input(InputError::NonFiniteValue { .. }))
        ));
    }
}

#[test]
fn test_summation_rejects_intermediate_overflow() {
    use finstack_quant_core::Error;

    assert!(matches!(
        kahan_sum([f64::MAX, f64::MAX, -f64::MAX]),
        Err(Error::Internal(_))
    ));
    assert!(matches!(
        neumaier_sum([f64::MAX, f64::MAX, -f64::MAX]),
        Err(Error::Internal(_))
    ));
}

#[test]
fn test_neumaier_accumulator_add_is_atomic_on_error() {
    use finstack_quant_core::{Error, InputError};

    let mut acc = NeumaierAccumulator::new();
    acc.add(10.0).expect("finite");
    assert!(matches!(
        acc.add(f64::NAN),
        Err(Error::Input(InputError::NonFiniteValue { .. }))
    ));
    assert_eq!(acc.get_total().expect("unchanged state"), 10.0);
    acc.add(2.0).expect("usable after failed add");
    assert_eq!(acc.get_total().expect("updated state"), 12.0);

    let mut overflow_acc = NeumaierAccumulator::new();
    overflow_acc.add(f64::MAX).expect("finite");
    assert!(matches!(
        overflow_acc.add(f64::MAX),
        Err(Error::Internal(_))
    ));
    assert_eq!(overflow_acc.get_total().expect("unchanged max"), f64::MAX);
    overflow_acc
        .add(-f64::MAX)
        .expect("cancellable after failed add");
    let cancelled = overflow_acc.get_total().expect("cancelled to zero");
    assert_eq!(cancelled, 0.0);
    assert!(cancelled.is_sign_positive());
}

#[test]
fn test_summation_normalizes_negative_zero_and_empty() {
    let empty_kahan = kahan_sum([]).expect("empty");
    assert_eq!(empty_kahan, 0.0);
    assert!(empty_kahan.is_sign_positive());

    let empty_neumaier = neumaier_sum([]).expect("empty");
    assert_eq!(empty_neumaier, 0.0);
    assert!(empty_neumaier.is_sign_positive());

    let neg_zero_kahan = kahan_sum([-0.0, -0.0]).expect("negative zero");
    assert_eq!(neg_zero_kahan, 0.0);
    assert!(neg_zero_kahan.is_sign_positive());

    let neg_zero_neumaier = neumaier_sum([-0.0, -0.0]).expect("negative zero");
    assert_eq!(neg_zero_neumaier, 0.0);
    assert!(neg_zero_neumaier.is_sign_positive());

    let empty_acc = NeumaierAccumulator::new().get_total().expect("empty");
    assert_eq!(empty_acc, 0.0);
    assert!(empty_acc.is_sign_positive());
}

#[test]
fn scaled_affine_sum_cancels_before_rounding() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::math::summation::scaled_dot_pairs;
    // Equal opposite products exceed binary64. The only remaining term
    // is the intercept, even when it is the least positive subnormal.
    let tiny = f64::from_bits(1);
    let terms = [(f64::MAX, 2.), (tiny, 1.), (-f64::MAX, 2.)];
    assert_eq!(scaled_dot_pairs(terms.into_iter())?, tiny);
    // The product alone overflows. The negative offset brings it back in range.
    assert_eq!(
        scaled_dot_pairs([(f64::MAX, 2.), (-f64::MAX, 1.)].into_iter())?,
        f64::MAX
    );
    assert_eq!(scaled_dot_pairs(std::iter::empty())?.to_bits(), 0);
    assert!(scaled_dot_pairs([(f64::MAX, 2.)].into_iter()).is_err());
    assert!(scaled_dot_pairs([(tiny, 0.25)].into_iter()).is_err());
    assert!(scaled_dot_pairs([(0., f64::INFINITY)].into_iter()).is_err());
    assert!(scaled_dot_pairs([(f64::NAN, 0.)].into_iter()).is_err());
    Ok(())
}

#[test]
fn log_sums_preserve_tails_and_scale() {
    use finstack_quant_core::math::summation::{log_add_exp, log_sum_exp};
    // Natural-log reference values for ln(2), 1000 + ln(2), -1000 + ln(3)
    // and ln(1 + exp(-40)), rounded to binary64.
    assert_eq!(log_add_exp(0., 0.), std::f64::consts::LN_2);
    assert_eq!(log_add_exp(1000., 1000.), 1000.6931471805599);
    assert_eq!(log_sum_exp([-1000.; 3].into_iter()), -998.9013877113318);
    assert!((log_add_exp(-40., 0.) - 4.248354255291589e-18).abs() < 1e-33);
    assert!((log_sum_exp([0., -40.].into_iter()) - 4.248354255291589e-18).abs() < 1e-33);
    assert_eq!(log_add_exp(f64::MAX, -f64::MAX), f64::MAX);
}

#[test]
fn log_sums_distinguish_missing_mass_from_invalid_logarithms() {
    use finstack_quant_core::math::summation::{log_add_exp, log_sum_exp};
    assert_eq!(log_sum_exp(std::iter::empty()), f64::NEG_INFINITY);
    assert_eq!(
        log_sum_exp([f64::NEG_INFINITY; 3].into_iter()),
        f64::NEG_INFINITY
    );
    assert_eq!(
        log_add_exp(f64::NEG_INFINITY, f64::NEG_INFINITY),
        f64::NEG_INFINITY
    );
    assert_eq!(log_add_exp(f64::INFINITY, f64::INFINITY), f64::INFINITY);
    assert_eq!(log_add_exp(f64::NEG_INFINITY, -12.), -12.);
    assert_eq!(
        log_sum_exp([f64::NEG_INFINITY, -12., f64::NEG_INFINITY].into_iter()),
        -12.
    );
    assert_eq!(
        log_sum_exp([f64::INFINITY, 42., f64::NEG_INFINITY].into_iter()),
        f64::INFINITY
    );
    assert!(log_add_exp(f64::INFINITY, f64::NAN).is_nan());
    assert!(log_add_exp(f64::NAN, f64::NEG_INFINITY).is_nan());
    assert!(log_sum_exp([f64::INFINITY, f64::NAN].into_iter()).is_nan());
}
