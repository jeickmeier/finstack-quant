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
fn independent_contour_prices_cutoffs_and_initial_panel_counts() {
    // MODELS-ANALYTIC-09, independent inversion with rational tail bounds.
    for (v0, kappa, sigma, rho, call, put, cutoff, panels) in [
        (
            0.04,
            2.0,
            0.5,
            -0.7,
            8.252848982578,
            6.292418962512,
            2048.0,
            492,
        ),
        (
            0.0,
            1.5,
            0.4,
            -0.5,
            6.122205138776,
            4.161775118710,
            2048.0,
            346,
        ),
        (
            0.04,
            0.25,
            0.8,
            0.75,
            6.120320340709,
            4.159890320643,
            8192.0,
            2_279,
        ),
    ] {
        let model = HestonParams::new(v0, kappa, 0.04, sigma, rho).unwrap();
        let input = contract(OptionType::Call);
        let (u, tail) = select_cutoff(&model, 1.0).unwrap();
        assert_eq!(u, cutoff);
        assert!(tail > 0.0 && tail <= f64::EPSILON);
        let n = initial_panels(&model, 1.0, 0.02, u).unwrap();
        assert_eq!(n, panels);
        assert!((heston_price(&input, &model).unwrap() - call).abs() < 1e-10);
        assert!((heston_price(&contract(OptionType::Put), &model).unwrap() - put).abs() < 1e-10);
    }
}

#[test]
fn direct_expiry_uses_the_original_legs_after_validation() {
    let mut input = OptionContractParams {
        spot: 18_014_398_509_481_984.0,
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
    let model = HestonParams::new(1.0, 1.0, 1.0, 9.094_947_017_729_282e-13, 0.0).unwrap();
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
fn call_and_put_controls_across_strikes_and_horizons() {
    let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap();
    // QuantLib AnalyticHestonEngine (adaptive integration tolerance
    // 1e-13), Actual/360 exact tenors, flat continuous 3%/1% curves.
    // Allow 1e-12 price units for independent integration and rounding.
    for (t, strike, call_ref, put_ref) in [
        (0.5, 85.0, 16.796989498282368, 1.030256445274464),
        (0.5, 95.0, 9.028494616792939, 3.1128809598156617),
        (0.5, 100.0, 5.95658140988358, 4.966527450921617),
        (0.5, 105.0, 3.571174154709484, 7.5066798937628345),
        (0.5, 115.0, 0.8856453444931243, 14.672270479577103),
        (1.0, 85.0, 18.70975155870749, 2.192638535413888),
        (1.0, 95.0, 11.55480420342058, 4.742146515612057),
        (1.0, 100.0, 8.599588101521698, 6.639158081455715),
        (1.0, 105.0, 6.1243292959965885, 9.016126943673148),
        (1.0, 115.0, 2.6578010196949484, 15.254054002856588),
        (10.0, 85.0, 35.865465885766675, 8.35127284011675),
        (10.0, 95.0, 31.458064393792633, 11.352053554959884),
        (10.0, 100.0, 29.428922696184223, 13.027002960760065),
        (10.0, 105.0, 27.511898069030007, 14.814069437014437),
        (10.0, 115.0, 23.999327685796906, 18.70968126059852),
        (30.0, 85.0, 46.9066203402034, 7.383219349982545),
        (30.0, 95.0, 44.64593617095094, 9.188231778136076),
        (30.0, 100.0, 43.5716934615412, 10.146837367429333),
        (30.0, 105.0, 42.532723279458374, 11.140715484049498),
        (30.0, 115.0, 40.55468374112912, 13.228372543126236),
    ] {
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
        assert!(
            (call - call_ref).abs() < 1e-12,
            "call at {t}/{strike}: {call} vs {call_ref}"
        );
        assert!(
            (put - put_ref).abs() < 1e-12,
            "put at {t}/{strike}: {put} vs {put_ref}"
        );
    }
}
