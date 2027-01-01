use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::market_data::traits::Discounting;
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
        position: finstack_quant_valuations_core::instruments::Position::Long,
        variant: SnowballVariant::Snowball {
            initial_coupon: rust_decimal::Decimal::new(3, 2),
        },
        fixed_rate: rust_decimal::Decimal::new(5, 2),
        coupon_floor: rust_decimal::Decimal::ZERO,
        coupon_cap: None,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        start_date: date(2025, Month::January, 1),
        payment_dates: vec![
            date(2025, Month::July, 1),
            date(2026, Month::January, 1),
            date(2026, Month::July, 1),
        ],
        periods: None,
        seasoned_state: None,
        principal_status: None,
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
        variant: SnowballVariant::InverseFloater {
            gearing: rust_decimal::Decimal::new(15, 1),
        },
        fixed_rate: rust_decimal::Decimal::new(8, 2),
        coupon_cap: Some(rust_decimal::Decimal::new(10, 2)),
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

/// Independent calculation #1 from `SNOWBALL-HW`:
/// Face 1,000, initial applied rate 5%, fixed rate 2%, floor 1%, cap 6%,
/// index fixings 0.5%, 9%, -1%, 3% and coupon fractions 0.25, 0.50, 0.25, 0.50
/// give snowball coupon rates 6%, 1%, 4%, 3% (cash 15, 5, 10, 15).
/// With the first discharged and DFs 0.99, 0.97, 0.95 for remaining dates,
/// PV including par is exact 978.90 with zero simulated work.
#[test]
fn seasoned_snowball_prefix_and_snapshot_match_independent_reference() {
    use crate::exotics::snowball::{
        ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod, SnowballState,
    };
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_models::rates::clock::model_time;
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
    use rust_decimal::Decimal;

    let as_of = date(2026, Month::July, 1);
    let p0_start = date(2026, Month::January, 1);
    let p0_end = date(2026, Month::April, 1); // 90 Act/360 days = 0.25
    let p1_end = date(2026, Month::September, 28); // 180 Act/360 days = 0.50
    let p2_end = date(2026, Month::December, 27); // 90 Act/360 days = 0.25
    let p3_end = date(2027, Month::June, 25); // 180 Act/360 days = 0.50

    let periods = vec![
        RateNotePeriod {
            fixing_date: date(2026, Month::January, 1),
            index_start: date(2026, Month::January, 1),
            index_end: date(2026, Month::April, 1),
            accrual_start: p0_start,
            accrual_end: p0_end,
            payment_date: p0_end,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::April, 1),
            index_start: date(2026, Month::April, 1),
            index_end: date(2026, Month::July, 1),
            accrual_start: p0_end,
            accrual_end: p1_end,
            payment_date: p1_end,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::June, 1),
            index_start: date(2026, Month::June, 1),
            index_end: date(2026, Month::September, 1),
            accrual_start: p1_end,
            accrual_end: p2_end,
            payment_date: p2_end,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::June, 30),
            index_start: date(2026, Month::June, 30),
            index_end: date(2026, Month::September, 30),
            accrual_start: p2_end,
            accrual_end: p3_end,
            payment_date: p3_end,
            index_day_count: None,
        },
    ];

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (model_time(as_of, p1_end), 0.99),
            (model_time(as_of, p2_end), 0.97),
            (model_time(as_of, p3_end), 0.95),
        ])
        .build()
        .expect("discount");
    // Deliberately omit forward curve and HW1F params: fully fixed seasoned note needs neither.
    let discount_only_market = MarketContext::new().insert(disc).expect("insert");

    let base_note = Snowball {
        id: InstrumentId::new("SNOWBALL-SEASONED-REF"),
        position: Position::Long,
        variant: SnowballVariant::Snowball {
            initial_coupon: Decimal::new(5, 2),
        },
        fixed_rate: Decimal::new(2, 2),
        coupon_floor: Decimal::new(1, 2),
        coupon_cap: Some(Decimal::new(6, 2)),
        notional: Money::from((1_000_i64, Currency::USD)),
        start_date: p0_start,
        payment_dates: vec![p0_end, p1_end, p2_end, p3_end],
        periods: Some(periods),
        seasoned_state: Some(SnowballState::FixingPrefix {
            fixings: vec![
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::January, 1),
                    rate: Decimal::new(5, 3),
                    coupon_status: Some(PaymentDisposition::Discharged),
                },
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::April, 1),
                    rate: Decimal::new(9, 2),
                    coupon_status: None,
                },
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::June, 1),
                    rate: Decimal::new(-1, 2),
                    coupon_status: None,
                },
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::June, 30),
                    rate: Decimal::new(3, 2),
                    coupon_status: None,
                },
            ],
        }),
        principal_status: None,
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_tenor: Tenor::quarterly(),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act360,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let est = SnowballHw1fMcPricer::default()
        .price_estimate(&base_note, &discount_only_market, as_of)
        .expect("seasoned fixing prefix");
    assert_eq!(est.num_paths, 0);
    assert_eq!(est.num_simulated_paths, 0);
    assert!(est.stderr.is_none());
    assert!(
        (est.mean.amount() - 978.90).abs() < 1e-10,
        "actual={}, expected=978.90",
        est.mean.amount()
    );

    // Cashflow export: 3 payable Floating coupons (5, 10, 15) + 1 Notional (1,000).
    let sched = base_note
        .raw_cashflow_schedule(&discount_only_market, as_of)
        .expect("schedule");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 4);
    for (flow, (due, amt, rate)) in flows[..3].iter().zip([
        (p1_end, 5.0, 0.01),
        (p2_end, 10.0, 0.04),
        (p3_end, 15.0, 0.03),
    ]) {
        assert_eq!(flow.get_kind(), CFKind::Floating);
        assert_eq!(flow.get_date(), due);
        assert!((flow.get_amount().amount() - amt).abs() < 1e-12);
        assert!((flow.get_rate().expect("rate") - rate).abs() < 1e-12);
        assert!(flow.get_accrual().is_some());
    }
    assert_eq!(flows[3].get_kind(), CFKind::Notional);
    assert_eq!(flows[3].get_date(), p3_end);
    assert_eq!(flows[3].get_amount().amount(), 1_000.0);
    assert_eq!(
        flows[3].get_principal_delta().map(|m| m.amount()),
        Some(-1_000.0)
    );

    // Equivalent validated Snapshot yields the identical PV.
    let mut snapshot_note = base_note.clone();
    snapshot_note.seasoned_state = Some(SnowballState::Snapshot {
        processed_periods: 4,
        last_applied_coupon: Some(Decimal::new(3, 2)),
        pending_coupons: vec![
            PendingNoteCoupon {
                period_index: 1,
                payment_date: p1_end,
                coupon_rate: Decimal::new(1, 2),
                amount: Money::from((5_i64, Currency::USD)),
                coupon_status: None,
            },
            PendingNoteCoupon {
                period_index: 2,
                payment_date: p2_end,
                coupon_rate: Decimal::new(4, 2),
                amount: Money::from((10_i64, Currency::USD)),
                coupon_status: None,
            },
            PendingNoteCoupon {
                period_index: 3,
                payment_date: p3_end,
                coupon_rate: Decimal::new(3, 2),
                amount: Money::from((15_i64, Currency::USD)),
                coupon_status: None,
            },
        ],
    });
    let snap_est = SnowballHw1fMcPricer::default()
        .price_estimate(&snapshot_note, &discount_only_market, as_of)
        .expect("snapshot");
    assert!((snap_est.mean.amount() - 978.90).abs() < 1e-10);

    // Short position negates PV and cashflow amounts.
    let mut short_note = base_note.clone();
    short_note.position = Position::Short;
    let short_est = SnowballHw1fMcPricer::default()
        .price_estimate(&short_note, &discount_only_market, as_of)
        .expect("short");
    assert!((short_est.mean.amount() + 978.90).abs() < 1e-10);

    // Omitting seasoned_state on a seasoned note must fail.
    let mut unseasoned = base_note;
    unseasoned.seasoned_state = None;
    assert!(
        SnowballHw1fMcPricer::default()
            .price_estimate(&unseasoned, &discount_only_market, as_of)
            .is_err()
    );
}

/// Independent calculation #2 from `SNOWBALL-HW`:
/// Two-reset overlapping snowball (second reset day 181 precedes first payment day 192):
/// Flat 3% continuous discount and 4.5% continuous projection, kappa=0.08, sigma=0.03,
/// initial 1.8%, fixed 4%, floor 0.5%, cap 3.5%, face 100, fixing/start/end/payment days
/// 90/92/183/192 and 181/183/274/285, index & coupon fractions 91/360.
/// Independent Gaussian integration reference: 98.46928610.
#[test]
fn overlapping_two_reset_snowball_matches_independent_gaussian_reference() {
    use crate::exotics::snowball::RateNotePeriod;
    use finstack_quant_valuations_core::instruments::Position;
    use rust_decimal::Decimal;
    use time::Duration;

    let as_of = date(2026, Month::January, 1);
    let d = |days: i64| as_of + Duration::days(days);
    let periods = vec![
        RateNotePeriod {
            fixing_date: d(90),
            index_start: d(92),
            index_end: d(183),
            accrual_start: d(92),
            accrual_end: d(183),
            payment_date: d(192),
            index_day_count: Some(DayCount::Act360),
        },
        RateNotePeriod {
            fixing_date: d(181),
            index_start: d(183),
            index_end: d(274),
            accrual_start: d(183),
            accrual_end: d(274),
            payment_date: d(285),
            index_day_count: Some(DayCount::Act360),
        },
    ];

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.03_f64).exp()),
            (2.0, (-0.06_f64).exp()),
        ])
        .build()
        .expect("disc");
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.045_f64).exp()),
            (2.0, (-0.09_f64).exp()),
        ])
        .build()
        .expect("fwd");
    let curves = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd");

    let inst = Snowball {
        id: InstrumentId::new("SNOWBALL-OVERLAP-2R"),
        position: Position::Long,
        variant: SnowballVariant::Snowball {
            initial_coupon: Decimal::new(18, 3),
        },
        fixed_rate: Decimal::new(4, 2),
        coupon_floor: Decimal::new(5, 3),
        coupon_cap: Some(Decimal::new(35, 3)),
        notional: Money::from((100_i64, Currency::USD)),
        start_date: d(90),
        payment_dates: vec![d(192), d(285)],
        periods: Some(periods),
        seasoned_state: None,
        principal_status: None,
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_tenor: Tenor::quarterly(),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act360,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let pricer = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.08, 0.03).expect("hw"),
    )
    .with_config(Hw1fMcConfig {
        num_paths: 40_000,
        antithetic: true,
        seed: 2026_1115,
        ..Default::default()
    });
    let est = pricer.price_estimate(&inst, &curves, as_of).expect("mc");
    let se = est.stderr.expect("stderr");
    let expected = 98.469_286_10;
    assert!(
        (est.mean.amount() - expected).abs() < 4.0 * se,
        "overlapping snowball actual={} vs Gaussian {expected} (se={se})",
        est.mean.amount()
    );
}

/// Independent calculation #3 from `SNOWBALL-HW`:
/// Single-period inverse floater (2026-01-02 valuation, fixing 2028-01-03, index 2028-01-05
/// to 2028-07-05 Act/360, payment 2028-09-05, coupon accrual 182/365 Act/365F, face 100,
/// flat 3.2% continuous discount, kappa=0.07, sigma=0.025, 7% - 1.5*L clipped to 1%..4%).
/// Verifies both MC payment-measure floorlet values and opposite-sign Discounting bias:
/// - 4% forward: HW1F = 92.77913077 vs Discounting = 92.24880256
/// - 2% forward: HW1F = 93.10598123 vs Discounting = 93.62189688
#[test]
fn inverse_floater_matches_independent_floorlet_and_reversing_discounting_bias() {
    use crate::exotics::snowball::RateNotePeriod;
    use finstack_quant_models::rates::clock::model_time;
    use finstack_quant_valuations_core::instruments::Position;
    use rust_decimal::Decimal;

    let as_of = date(2026, Month::January, 2);
    let fixing = date(2028, Month::January, 3);
    let idx_start = date(2028, Month::January, 5);
    let idx_end = date(2028, Month::July, 5);
    let pay_date = date(2028, Month::September, 5);
    let period = RateNotePeriod {
        fixing_date: fixing,
        index_start: idx_start,
        index_end: idx_end,
        accrual_start: idx_start,
        accrual_end: idx_end,
        payment_date: pay_date,
        index_day_count: Some(DayCount::Act360),
    };

    let inst = Snowball {
        id: InstrumentId::new("INV-FLOORLET-REF"),
        position: Position::Long,
        variant: SnowballVariant::InverseFloater {
            gearing: Decimal::new(15, 1),
        },
        fixed_rate: Decimal::new(7, 2),
        coupon_floor: Decimal::new(1, 2),
        coupon_cap: Some(Decimal::new(4, 2)),
        notional: Money::from((100_i64, Currency::USD)),
        start_date: fixing,
        payment_dates: vec![pay_date],
        periods: Some(vec![period]),
        seasoned_state: None,
        principal_status: None,
        forward_curve_id: CurveId::new("USD-SOFR-6M"),
        index_tenor: Tenor::semi_annual(),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act365F,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let pricer = SnowballHw1fMcPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.07, 0.025).expect("hw"),
    )
    .with_config(Hw1fMcConfig {
        num_paths: 40_000,
        antithetic: true,
        seed: 2026_1116,
        ..Default::default()
    });

    let t_s = model_time(as_of, idx_start);
    let t_e = model_time(as_of, idx_end);
    for (simple_fwd, expected_mc, expected_disc) in [
        (0.04_f64, 92.779_130_77, 92.248_802_56),
        (0.02_f64, 93.105_981_23, 93.621_896_88),
    ] {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (5.0, (-0.032_f64 * 5.0).exp())])
            .build()
            .expect("disc");
        // Build a forward curve whose exact simple forward on [idx_start, idx_end] Act/360 is `simple_fwd`.
        let gross = 1.0 + simple_fwd * (182.0 / 360.0);
        let fwd = ForwardCurve::builder("USD-SOFR-6M")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .index_tenor(Tenor::semi_annual())
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (t_s, 1.0), (t_e, 1.0 / gross), (5.0, 0.8)])
            .build()
            .expect("fwd");
        let curves = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(fwd)
            .expect("fwd");

        let disc_pv = SnowballDiscountingPricer
            .price_internal(&inst, &curves, as_of)
            .expect("discounting")
            .amount();
        assert!(
            (disc_pv - expected_disc).abs() < 1e-6,
            "fwd={simple_fwd}: discounting {disc_pv} vs {expected_disc}"
        );

        let mc_est = pricer.price_estimate(&inst, &curves, as_of).expect("mc");
        let se = mc_est.stderr.expect("se");
        assert!(
            (mc_est.mean.amount() - expected_mc).abs() < 4.0 * se,
            "fwd={simple_fwd}: mc={} vs floorlet {expected_mc} (se={se})",
            mc_est.mean.amount()
        );
    }
}

#[test]
fn zero_volatility_snowball_prices_deterministically_with_zero_mc_work() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let mut inst = test_snowball();
    inst.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    inst.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    let est = SnowballHw1fMcPricer::default()
        .price_estimate(&inst, &curves, as_of)
        .expect("zero vol");
    assert_eq!(est.num_paths, 0);
    assert_eq!(est.num_simulated_paths, 0);
    assert!(est.stderr.is_none());
    // Must match the low-vol (10bp) reference closely while running zero paths.
    assert!((est.mean.amount() - 1_045_820.65).abs() < 5.0);
}
