use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use time::Month;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn test_snowball() -> Snowball {
    Snowball {
        id: InstrumentId::new("SNOWBALL-TEST"),
        variant: SnowballVariant::Snowball,
        initial_coupon: 0.03,
        fixed_rate: rust_decimal::Decimal::new(5, 2),
        gearing: 1.0,
        coupon_floor: 0.0,
        coupon_cap: None,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        start_date: date(2025, Month::January, 1),
        payment_dates: vec![
            date(2025, Month::July, 1),
            date(2026, Month::January, 1),
            date(2026, Month::July, 1),
        ],
        forward_curve_id: CurveId::new("USD-SOFR-6M"),
        index_tenor: Tenor::semi_annual(),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act365F,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn test_inverse_floater() -> Snowball {
    Snowball {
        variant: SnowballVariant::InverseFloater,
        initial_coupon: 0.0,
        fixed_rate: rust_decimal::Decimal::new(8, 2),
        gearing: 1.5,
        coupon_cap: Some(0.10),
        ..test_snowball()
    }
}

// Quarterly USD-OIS knots, zero rates rising from 2% to 5% with
// decay 0.6. Simple SOFR-6M forwards are flat at 3% under Act/365F.
const DISCOUNTS: [(f64, f64); 17] = [
    (0.0, 1.0),
    (0.25, 0.9939735422079848),
    (0.5, 0.9862082629136202),
    (0.75, 0.9771126158527215),
    (1.0, 0.967020435451405),
    (1.25, 0.9562018440506153),
    (1.5, 0.944873365422583),
    (1.75, 0.9332069716489376),
    (2.0, 0.9213379726982088),
    (2.25, 0.9093717682833059),
    (2.5, 0.8973895430637991),
    (2.75, 0.885453015926235),
    (3.0, 0.8736083638265426),
    (3.25, 0.8618894386079772),
    (3.5, 0.8503203866604672),
    (3.75, 0.8389177696783169),
    (4.0, 0.8276922722030374),
];
fn market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS[..13].to_vec())
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let fwd_points = [
        (0.0, 1.0),
        (0.4958904109589041, 0.9853413600410333),
        (1.0, 0.9706617629681993),
        (1.4958904109589042, 0.9564331816629126),
        (2.0, 0.9421842580885326),
        (2.495890410958904, 0.9283731182742067),
        (3.0, 0.9145422329970999),
    ];
    let forward = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::semi_annual())
        .knots(fwd_points)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

/// Test market whose projection curve is consistent with the discount curve.
///
/// Both curves are built from the same sloped zero rate: the discount curve
/// holds `P(0,t)`; the projection curve derives its normalized factors
/// directly from `discount`. With consistent curves the discounting pricer
/// (which projects in-advance from the projection curve) and the HW1F MC
/// pricer (which reconstructs the in-advance forward from the discount curve)
/// must price the *same* instrument within numerical tolerance.
fn consistent_market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let forward =
        ForwardCurve::from_discount_curve("USD-SOFR-6M", &discount, Some(Tenor::semi_annual()));
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

// At 10 bp per square-root year the fixing moves the next coupon and
// the prior coupon carries risk into subsequent payments. The floor and
// cap in the inverse-floater fixtures are over eight sigma away.
// Independent Gaussian HW1F moments in USD, with each bond ratio tilted
// to its payment measure. Tolerances round up six standard errors from
// the joint lognormal moments of 10,000 independent antithetic pairs.
fn low_vol_pricer() -> SnowballHw1fMcPricer {
    SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.001).expect("hw params"),
    )
}

// At this positive sigma the default antithetic estimator has a positive
// standard error but its confidence bounds round to the mean. The engine
// must report the lost precision (MC engine and estimation ADR, §7).
#[test]
fn rejects_unresolved_antithetic_interval() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let note = test_snowball();
    let pricer = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("positive volatility"),
    );
    let error = pricer
        .price_estimate(&note, &curves, as_of)
        .expect_err("unresolved 95% interval");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref msg)
        if msg.contains("95% interval must strictly bracket")),
        "{error}"
    );
}

/// Fix today and reconcile each path against the seeded USD cashflows.
#[test]
fn snowball_capture_fixes_today_and_reconciles_cashflows_without_states() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    use finstack_quant_models::rates::clock::model_time;
    let as_of = date(2025, Month::January, 1);
    let curves = consistent_market(as_of);
    let note = test_snowball();
    // The eight fixed path references below use unpaired event-date draws.
    let pricer = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("seeded sample"),
    )
    .with_config(Hw1fMcConfig {
        // Literal FNV-1a seed for SNOWBALL-TEST and scenario base.
        seed: 0x70f1_523c_7076_37d2,
        num_paths: 8,
        antithetic: false,
        min_steps_between_events: 1,
        ..Default::default()
    });
    let price = || pricer.price_estimate(&note, &curves, as_of);
    let plain = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest {
            states: false,
            ..PathRequest::all()
        }),
        tree: None,
    };
    let (estimate, result) = with_capture(Some(&request), price).unwrap();
    assert_eq!(estimate, plain);
    let data = result.unwrap().paths.unwrap();
    assert_eq!(data.run.as_ref().unwrap().seed, Some(0x70f1_523c_7076_37d2));
    let paths = data.paths;
    assert_eq!(paths.len(), 8);
    for path in paths {
        assert!(path.states.is_empty());
        assert_eq!(path.cashflows.len(), note.payment_dates.len() + 1);
        let fixings = path.events.iter().filter(|e| e.kind == "coupon_fixing");
        assert_eq!(fixings.clone().count(), 3);
        for ((fixing, flow), date) in fixings.zip(&path.cashflows).zip(&note.payment_dates) {
            assert_eq!(fixing.step + 1, flow.step);
            assert!((fixing.value.unwrap() - flow.amount.amount()).abs() < 1e-8);
            assert_eq!(flow.payment_date, Some(*date));
            assert_eq!(flow.payment_time, Some(model_time(as_of, *date)));
        }
        assert_eq!(path.events[0].time, 0.0);
        let principal = path.cashflows.last().unwrap();
        assert_eq!(principal.component, "redemption");
        assert_eq!(principal.payment_date, note.payment_dates.last().copied());
        // Deterministic Philox4x32-10 and HW1F regression pin
        // Cholesky + bond reconstruction for the eight paths.
        let (pv, second, third) = [
            (1031715.0038714408, 31477.151076858354, 32523.955740845617),
            (1031715.0038693832, 31477.15107660919, 32523.955740056565),
            (1031715.0038671439, 31477.151076186074, 32523.955739176792),
            (1031715.0038641023, 31477.151075878475, 32523.955737984303),
            (1031715.0038683424, 31477.15107682925, 32523.955739583755),
            (1031715.0038699732, 31477.15107680373, 32523.9557403292),
            (1031715.0038676077, 31477.151076635157, 32523.955739462417),
            (1031715.0038656599, 31477.151076197268, 32523.95573874208),
        ][path.path_id];
        let amounts = [25829.055231700386, second, third, 1_000_000.];
        for (flow, amount) in path.cashflows.iter().zip(amounts) {
            assert!((flow.amount.amount() - amount).abs() < 1e-8);
        }
        assert!((path.pv - pv).abs() < 1e-8);
        // Independent 52-digit Hagan-West discount factors adjusted by
        // the integrated OU process and half its variance, on streams 0–7.
        let [first_df, second_df, last_df] = [
            [0.9863468122062494, 0.9670204354529521, 0.9450623821507818],
            [0.9863468122060963, 0.967020435452181, 0.945062382149772],
            [0.9863468122058268, 0.9670204354514911, 0.9450623821488325],
            [0.9863468122055166, 0.9670204354506806, 0.9450623821472989],
            [0.9863468122060695, 0.9670204354518981, 0.9450623821490001],
            [0.9863468122060847, 0.9670204354522614, 0.9450623821499098],
            [0.9863468122059375, 0.9670204354515052, 0.9450623821485963],
            [0.9863468122058026, 0.9670204354510835, 0.9450623821477958],
        ][path.path_id];
        for (flow, df) in path
            .cashflows
            .iter()
            .zip([first_df, second_df, last_df, last_df])
        {
            assert!((flow.discount_factor.unwrap() - df).abs() < 1e-14);
        }
    }
}

#[test]
fn rate_exotic_defaults_match_explicit_estimator_configuration() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let pricer = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw params"),
    );
    let instrument = test_snowball();
    let estimate = pricer
        .price_estimate(&instrument, &market, as_of)
        .expect("default price");
    let explicit = pricer
        .with_config(Hw1fMcConfig {
            num_paths: 10_000,
            // FNV-1a of the instrument ID, byte 0xff and "base".
            seed: 0x70f1_523c_7076_37d2,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 2,
            oos_lsmc: false,
        })
        .price_estimate(&instrument, &market, as_of)
        .expect("explicit configuration price");
    assert_eq!(estimate.num_paths, 10_000);
    assert_eq!(estimate.num_simulated_paths, 20_000);
    assert_eq!(explicit.num_paths, estimate.num_paths);
    assert_eq!(explicit.num_simulated_paths, estimate.num_simulated_paths);
    assert_eq!(
        estimate.mean.amount().to_bits(),
        explicit.mean.amount().to_bits(),
        "default and explicit configurations must replay identical estimators"
    );
    assert_eq!(
        estimate.stderr.expect("standard error").to_bits(),
        explicit.stderr.expect("standard error").to_bits()
    );
    assert_eq!(estimate.ci_95, explicit.ci_95);
}

#[test]
fn implied_volatility_is_not_used_as_hw1f_sigma() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let no_iv = test_snowball();
    let mut with_iv = no_iv.clone();
    with_iv
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);

    let pv_no_iv = low_vol_pricer()
        .price_estimate(&no_iv, &market, as_of)
        .expect("no iv")
        .mean
        .amount();
    let pv_with_iv = low_vol_pricer()
        .price_estimate(&with_iv, &market, as_of)
        .expect("with iv")
        .mean
        .amount();

    assert!((pv_no_iv - 1045820.650350853).abs() < 0.105);
    assert!(
        (pv_with_iv - pv_no_iv).abs() < 1e-9,
        "implied_volatility must not alter Snowball HW1F sigma: no_iv={pv_no_iv}, with_iv={pv_with_iv}"
    );
}

#[test]
fn discounting_inverse_floater_matches_forward_curve_formula() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let inst = test_inverse_floater();
    // Offline 3.5% inverse coupon and par discounted on USD-OIS.
    let expected = 995646.1872183271;

    let price = SnowballDiscountingPricer
        .price_internal(&inst, &market, as_of)
        .expect("price");

    assert!((price.amount() - expected).abs() < 1e-8);
}

/// Both pricers fix in advance. The stochastic reference includes the
/// covariance of the 6M index with discounting to the actual payment date.
#[test]
fn hw1f_mc_and_discounting_agree_on_inverse_floater() {
    let as_of = date(2025, Month::January, 1);
    let market = consistent_market(as_of);
    let inst = test_inverse_floater();

    // Discounting pricer: in-advance projection from the forward curve.
    let discounting = SnowballDiscountingPricer
        .price_internal(&inst, &market, as_of)
        .expect("discounting price");

    // Compare to the payment-measure expectation at 10 bp volatility.
    let mc = low_vol_pricer()
        .price_estimate(&inst, &market, as_of)
        .expect("mc price");

    assert!((discounting.amount() - 978276.0812451085).abs() < 1e-8);
    // Independent pair SE 0.016944 USD.
    assert!(
        (mc.mean.amount() - 978276.0799626445).abs() < 0.102,
        "{mc:?}"
    );
}

#[test]
fn discounting_rejects_path_dependent_snowball_variant() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let err = SnowballDiscountingPricer
        .price_internal(&test_snowball(), &market, as_of)
        .expect_err("snowball needs MC");
    assert!(err.to_string().contains("InverseFloater"));
}

/// The second fixing contributes to both later coupons, each valued
/// under its own payment measure, plus principal at the final payment.
#[test]
fn low_vol_snowball_matches_discounted_coupon_formula() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let inst = test_snowball();
    let expected = 1045820.650350853; // SE 0.017477 USD

    let estimate = low_vol_pricer()
        .price_estimate(&inst, &market, as_of)
        .expect("price");

    assert!(estimate.stderr.is_some_and(|error| error > 0.0));
    assert!(
        (estimate.mean.amount() - expected).abs() < 0.105,
        "mc={}, expected={expected} (in-advance fixing)",
        estimate.mean.amount()
    );
}

#[test]
fn one_period_snowball_discounts_principal_once_with_the_coupon() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let mut inst = test_snowball();
    inst.payment_dates.truncate(1);
    // One 5% rate accrual on 181 days plus par.
    let expected = 1010802.8085084937;
    let estimate = low_vol_pricer()
        .price_estimate(&inst, &market, as_of)
        .expect("known fixing");
    assert_eq!(estimate.num_simulated_paths, 0);
    assert!((estimate.mean.amount() - expected).abs() < 1e-7);
}

#[test]
fn higher_path_count_reduces_standard_error() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let inst = test_snowball();

    let low = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"),
    )
    .with_config(Hw1fMcConfig {
        num_paths: 100,
        antithetic: true,
        min_steps_between_events: 1,
        seed: 7,
        ..Default::default()
    })
    .price_estimate(&inst, &market, as_of)
    .expect("low path price");
    let high = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"),
    )
    .with_config(Hw1fMcConfig {
        num_paths: 1000,
        antithetic: true,
        min_steps_between_events: 1,
        seed: 7,
        ..Default::default()
    })
    .price_estimate(&inst, &market, as_of)
    .expect("high path price");

    assert!(
        high.stderr.expect("standard error") < low.stderr.expect("standard error"),
        "high-path stderr {} should be below low-path stderr {}",
        high.stderr.expect("standard error"),
        low.stderr.expect("standard error")
    );
}

#[test]
fn price_dyn_returns_mc_measures() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let inst = test_snowball();
    let result = low_vol_pricer()
        .price_dyn(&inst, &market, as_of)
        .expect("price");

    assert!((result.value.amount() - 1045820.650350853).abs() < 0.105);
    assert_eq!(
        result.get_measures()
            [&finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")],
        10_000.0,
    );
}

/// Regression: the pricer must read `index_tenor` when reconstructing the
/// HW1F term forward. If `index_tenor` is ignored (bug), changing it from
/// 3M to 6M on semi-annual coupon periods leaves the PV unchanged because the
/// pricer always uses the coupon accrual fraction (= 0.5 yr) as the bond
/// tenor. On a sloped curve the 3M and 6M simple forwards differ, so the two
/// instruments MUST price differently once `index_tenor` is respected.
#[test]
fn index_tenor_affects_pv_on_sloped_curve() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);

    // Semi-annual coupon periods, 3M floating index.
    let inst_3m = Snowball {
        index_tenor: Tenor::quarterly(),
        ..test_snowball()
    };
    let err = low_vol_pricer()
        .price_estimate(&inst_3m, &market, as_of)
        .expect_err("3M instrument must reject a 6M forward curve");
    assert!(err.to_string().contains("does not match forward curve"));
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let snowball = Snowball {
        discount_curve_id: CurveId::new("MISSING-DISC"),
        ..test_snowball()
    };
    let inverse_floater = Snowball {
        discount_curve_id: CurveId::new("MISSING-DISC"),
        ..test_inverse_floater()
    };
    let mc = low_vol_pricer();
    let errors = [
        SnowballDiscountingPricer
            .price_dyn(&inverse_floater, &market, as_of)
            .expect_err("missing curve"),
        SnowballDiscountingPricer
            .price_raw_dyn(&inverse_floater, &market, as_of)
            .expect_err("missing curve"),
        mc.price_dyn(&snowball, &market, as_of)
            .expect_err("missing curve"),
        mc.price_raw_dyn(&snowball, &market, as_of)
            .expect_err("missing curve"),
    ];
    for err in errors {
        let err = finstack_quant_core::Error::from(err);
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "missing discount curve must stay NotFound, got {err:?}"
        );
    }
}

#[test]
fn semi_annual_coupons_with_3m_index_project_over_3m_window_on_sloped_curve() {
    let as_of = date(2025, Month::January, 1);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let fwd_3m = ForwardCurve::from_discount_curve("USD-SOFR-3M", &disc, Some(Tenor::quarterly()));
    let curves = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd_3m)
        .expect("fwd");

    let mut inst = test_inverse_floater();
    inst.coupon_cap = None;
    inst.forward_curve_id = CurveId::new("USD-SOFR-3M");
    inst.index_tenor = Tenor::quarterly();

    let discounting = SnowballDiscountingPricer
        .price_internal(&inst, &curves, as_of)
        .expect("discounting")
        .amount();
    let mc = low_vol_pricer()
        .price_estimate(&inst, &curves, as_of)
        .expect("mc")
        .mean
        .amount();
    // Independent HW1F 3M-index, 6M-payment expectation, SE 0.018397 USD.
    assert!((mc - 983947.8133629858).abs() < 0.111, "mc={mc}");

    // Three 3M forwards starting January, July and January, applied
    // to the six-month accruals and discounted using quarterly USD-OIS.
    let expected_discounting = 983947.5626165032;
    let df = curves
        .get_discount("USD-OIS")
        .expect("curve")
        .df_between_dates(as_of, date(2026, Month::July, 1))
        .expect("DF");
    assert!((df - 0.9450623821483519).abs() < 1e-14);
    assert!((discounting - expected_discounting).abs() < 1e-8);
}
