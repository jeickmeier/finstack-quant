use super::fourier_prices::*;
use crate::types::{OptionContractParams, OptionType};
use crate::volatility::heston::HestonParams;
use finstack_quant_core::{Error, InputError};

fn contract(option_type: OptionType) -> OptionContractParams {
    OptionContractParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.03,
        dividend_yield: 0.01,
        time_to_expiry: 1.0,
        option_type,
    }
}

#[test]
fn independent_contour_prices_cutoffs_and_cumulative_counts() {
    // MODELS-ANALYTIC-09, independent inversion with rational tail bounds.
    for (v0, kappa, sigma, rho, call, put, cutoff, nodes) in [
        (
            0.04,
            2.0,
            0.5,
            -0.7,
            8.252848982578,
            6.292418962512,
            2048.0,
            55_104,
        ),
        (
            0.0,
            1.5,
            0.4,
            -0.5,
            6.122205138776,
            4.161775118710,
            2048.0,
            38_752,
        ),
        (
            0.04,
            0.25,
            0.8,
            0.75,
            6.120320340709,
            4.159890320643,
            8192.0,
            255_248,
        ),
    ] {
        let model = HestonParams::new(v0, kappa, 0.04, sigma, rho).unwrap();
        let input = contract(OptionType::Call);
        let (u, tail) = select_cutoff(&model, 1.0).unwrap();
        assert_eq!(u, cutoff);
        assert!(tail > 0.0 && tail <= f64::EPSILON);
        let n = initial_panels(&model, 1.0, 0.02, u).unwrap();
        assert_eq!(n * 16 * (1 + 2 + 4), nodes);
        assert!((heston_price(&input, &model).unwrap() - call).abs() < 1e-10);
        assert!((heston_price(&contract(OptionType::Put), &model).unwrap() - put).abs() < 1e-10);
    }
}

#[test]
fn direct_expiry_uses_the_original_legs_after_validation() {
    let mut input = OptionContractParams {
        spot: 2.0_f64.powi(54),
        strike: 1.0,
        time_to_expiry: 0.0,
        ..contract(OptionType::Put)
    };
    let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap();
    assert_eq!(heston_price(&input, &model).unwrap(), 0.0);
    input.time_to_expiry = -1.0;
    assert!(matches!(
        heston_price(&input, &model),
        Err(Error::Validation(_))
    ));
    input.time_to_expiry = 0.0;
    assert!(heston_price(&input, &HestonParams { rho: 1.0, ..model }).is_err());
}

#[test]
fn exact_deterministic_variance_keeps_the_requested_premium_in_range() {
    let tiny = f64::from_bits(1);
    let model = HestonParams::new(tiny, 1.0, tiny, 0.0, 0.0).unwrap();
    let input = OptionContractParams {
        spot: 1.0,
        strike: 1.0,
        rate: -800.0,
        dividend_yield: -800.0,
        ..contract(OptionType::Call)
    };
    let price = heston_price(&input, &model).unwrap();
    assert!((price / 2.4176193159e185 - 1.0).abs() < 1e-10);
    let huge = OptionContractParams {
        rate: -2000.0,
        dividend_yield: -2000.0,
        ..input
    };
    assert!(heston_price(&huge, &model).is_err());
    let lost = OptionContractParams {
        rate: 800.0,
        dividend_yield: 800.0,
        ..input
    };
    assert!(heston_price(&lost, &model).is_err());
}

#[test]
fn tiny_positive_vol_of_vol_resolves_the_origin_lobe() {
    let model = HestonParams::new(1.0, 1.0, 1.0, 2.0_f64.powi(-40), 0.0).unwrap();
    let input = OptionContractParams {
        spot: 1.0,
        strike: 1.0,
        rate: 0.0,
        dividend_yield: 0.0,
        ..contract(OptionType::Call)
    };
    assert!((heston_price(&input, &model).unwrap() - 0.382924922548).abs() < 1e-12);
    let (u, _) = select_cutoff(&model, 1.0).unwrap();
    assert_eq!(u, 16.0);
    assert_eq!(initial_panels(&model, 1.0, 0.0, u).unwrap(), 24);
}

#[test]
fn short_expiry_matches_wider_grid_reference() {
    let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap();
    for (time_to_expiry, expected) in [(0.001, 0.254803543342), (0.0001, 0.0800381498677)] {
        let input = OptionContractParams {
            rate: 0.05,
            dividend_yield: 0.0,
            time_to_expiry,
            ..contract(OptionType::Call)
        };
        assert!((heston_price(&input, &model).unwrap() - expected).abs() < 1e-9);
    }
}

#[test]
fn cumulative_work_admits_only_complete_grids() {
    assert_eq!(preflight(1_048_560, 1).unwrap(), 1_048_576);
    assert!(preflight(1_048_561, 1).is_none());
    assert!(preflight(0, usize::MAX).is_none());
}

#[test]
fn unresolved_wing_and_exhausted_cutoff_are_distinct() {
    let model = HestonParams::new(0.04, 2.0, 0.04, 0.05, 0.0).unwrap();
    for side in [OptionType::Call, OptionType::Put] {
        let input = OptionContractParams {
            strike: 5.0,
            rate: 0.0,
            dividend_yield: 0.0,
            ..contract(side)
        };
        let err = heston_price(&input, &model).unwrap_err();
        assert!(matches!(
            err,
            Error::Input(InputError::SolverConvergenceFailed { .. })
        ));
        assert!(err.to_string().contains("time value"), "{err}");
    }
    let input = OptionContractParams {
        time_to_expiry: 1e-100,
        ..contract(OptionType::Call)
    };
    assert!(
        heston_price(&input, &model)
            .unwrap_err()
            .to_string()
            .contains("cutoff")
    );
}

#[test]
fn monotone_calls_and_put_call_parity_across_strikes_and_horizons() {
    let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap();
    for t in [0.5, 1.0, 10.0, 30.0] {
        let mut previous = f64::INFINITY;
        for strike in [85.0, 95.0, 100.0, 105.0, 115.0] {
            let input = OptionContractParams {
                strike,
                time_to_expiry: t,
                ..contract(OptionType::Call)
            };
            let call = heston_price(&input, &model).unwrap();
            let put = heston_price(
                &OptionContractParams {
                    option_type: OptionType::Put,
                    ..input
                },
                &model,
            )
            .unwrap();
            let parity = 100.0 * (-0.01 * t).exp() - strike * (-0.03 * t).exp();
            assert!((call - put - parity).abs() < 1e-12);
            assert!(call < previous && put > 0.0);
            previous = call;
        }
    }
}
