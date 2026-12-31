//! `ConvertibleBond.credit_curve_id` names the issuer `HazardCurve`.
//!
//! Default pays recovery times outstanding principal. Surviving equity has
//! drift `r - q + lambda`; default extinguishes the equity and debt.

use super::fixtures::*;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::convertible::{
    ConvertibleBond, price_convertible_bond,
};
use time::macros::date;

const RF: f64 = 0.03;
const LAMBDA: f64 = 0.02;

/// Flat log-linear risk-free curve plus a flat zero-recovery issuer hazard
/// curve. Both curves use Act/365F, so `rf_df(t) × S(t) = exp(-(r + λ) t)`
/// equals the former log-linear risky discount curve on the same knots.
fn hazard_market(spot: f64) -> MarketContext {
    let rf = DiscountCurve::from_zero_rates(
        "USD-OIS",
        dates::base_date(),
        &[(1.0, RF), (3.0, RF), (5.0, RF), (10.0, RF)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    MarketContext::new()
        .insert(rf)
        .expect("insert market curve")
        .insert(
            HazardCurve::flat(
                "USD-CREDIT",
                dates::base_date(),
                LAMBDA,
                0.0,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(market_params::VOL_STANDARD).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(market_params::DIV_YIELD).expect("valid scalar"),
        )
}

fn credit_bond(recovery: f64) -> ConvertibleBond {
    let mut bond = create_convertible_with_credit();
    bond.recovery_rate = Some(recovery);
    bond
}

/// With conversion only at maturity and no coupons the independent solution
/// is a survival-discounted zero plus a Black call with rate r+lambda and
/// continuous recovery of face. This tests the equity compensator and cash
/// recovery together, without pinning a previous implementation's output.
#[test]
fn convertible_frp_matches_european_closed_form() {
    use finstack_quant_valuations_fixed_income::ConversionPolicy;
    // QuantLib 1.43 blackFormula plus the analytical zero and continuous
    // recovery leg, 1826 ACT/365F days, 5% risky rate, 2% dividend, 25% vol.
    // USD 0.15 accommodates discretization on the 2,000-step lattice.
    for (spot, prices) in [
        (
            50.0,
            [
                807.187_695_765_321_3,
                842.596_638_911_003_2,
                895.710_053_629_525_9,
            ],
        ),
        (
            100.0,
            [
                1_033.546_197_205_086_6,
                1_068.955_140_350_768_5,
                1_122.068_555_069_291,
            ],
        ),
        (
            150.0,
            [
                1_404.484_831_664_771_7,
                1_439.893_774_810_453_6,
                1_493.007_189_528_976_1,
            ],
        ),
    ] {
        for (recovery, expected) in [0.0, 0.4, 1.0].into_iter().zip(prices) {
            let mut bond = credit_bond(recovery);
            bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
                0.0,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid zero coupon");
            bond.conversion.policy = ConversionPolicy::Window {
                start: bond.maturity,
                end: bond.maturity,
            };
            bond.instrument_pricing_overrides.model_config.tree_steps = Some(2000);
            let market = hazard_market(spot);
            let actual = price_convertible_bond(&bond, &market, dates::base_date())
                .expect("FRP price")
                .amount();
            assert!(
                (actual - expected).abs() < 0.15,
                "spot={spot}, R={recovery}: {actual} vs {expected}"
            );
        }
    }
}

/// QuantLib 1.43 `usd_fixed_5y_hazard` (FixedRateBond, 5% semiannual 30/360,
/// zero recovery, flat 2% hazard, flat 30/360 log-linear OIS) NPV per 100.
const QUANTLIB_HAZARD_BOND_NPV: f64 = 95.35267772630202;

fn deep_otm_convertible(steps: usize) -> ConvertibleBond {
    let mut bond = create_standard_convertible();
    bond.id = "CB-DEEP-OTM".into();
    bond.notional = Money::new(100.0, Currency::USD).unwrap();
    bond.issue_date = date!(2026 - 04 - 30);
    bond.maturity = date!(2031 - 04 - 30);
    bond.settlement_days = Some(2);
    // One millionth of a share per bond at spot 1: the equity option is
    // worthless and the convertible is its bond floor.
    bond.conversion.ratio = Some(1e-6);
    bond.credit_curve_id = Some("USD-CREDIT".into());
    bond.recovery_rate = Some(0.0);
    bond.cashflow_spec =
        finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::new(5, 2),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: true,
            })
            .expect("valid schedule conventions"),
        });
    with_tree_steps(&bond, steps)
}

fn quantlib_hazard_market(as_of: Date) -> MarketContext {
    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Thirty360)
        .knots([(0.0, 1.0), (30.0, 0.30119421191220214)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let hazard = HazardCurve::builder("USD-CREDIT")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(30.0, 0.02)])
        .recovery_rate(0.0)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(1.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}

#[test]
fn deep_otm_zero_recovery_convertible_matches_hazard_bond() {
    let as_of = date!(2026 - 04 - 30);
    let market = quantlib_hazard_market(as_of);
    // Tolerances from measured tree convergence against QuantLib: first order
    // in the step count, with coupon dates snapped to the lattice. Measured
    // errors: 2.25e-3 (250 steps), 5.36e-4 (1000 steps) and 2.3e-12 (2000
    // steps, when every coupon date lands on a node).
    for (steps, tolerance) in [(250_usize, 5e-3), (1000, 1e-3), (2000, 1e-9)] {
        let pv = price_convertible_bond(&deep_otm_convertible(steps), &market, as_of)
            .unwrap()
            .amount();
        assert!(
            (pv - QUANTLIB_HAZARD_BOND_NPV).abs() <= tolerance,
            "steps={steps}: {pv} vs QuantLib {QUANTLIB_HAZARD_BOND_NPV}"
        );
    }
}

/// A default pays `R` of the outstanding face at once and sends the shares to
/// zero, so `jump_to_default = R × face − PV`. Same European zero-coupon case
/// as `convertible_frp_matches_european_closed_form` at spot 100: its
/// independent closed-form value at `R = 0.4` is 1,068.955140350768, so the
/// jump is 400 − 1,068.955140350768 = −668.955140350768, within the same
/// USD 0.15 lattice tolerance.
#[test]
fn convertible_jump_to_default_is_recovery_of_face_less_value() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fixed_income::ConversionPolicy;

    let mut bond = credit_bond(0.4);
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(2000);
    let result = bond
        .price_with_metrics(
            &hazard_market(100.0),
            dates::base_date(),
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("jump to default");
    let jump = result.get_measures()["jump_to_default"];
    assert!((jump + 668.955_140_350_768).abs() < 0.15, "{jump}");
    assert!(
        (jump + result.value.amount() - 400.0).abs() < 1e-9,
        "the jump is measured from the reported value: {jump}, {}",
        result.value.amount()
    );
}

/// Tsiveriotis-Fernandes has no default event and a convertible with no
/// hazard curve has no default risk: both are errors, never a zero.
#[test]
fn convertible_jump_to_default_needs_the_default_event() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let market = hazard_market(100.0);
    let request = |bond: &ConvertibleBond, model: ModelKey| {
        bond.price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::JumpToDefault],
            PricingOptions::default().with_model(model),
        )
    };
    let risky = with_tree_steps(&credit_bond(0.4), 50);
    let error = request(&risky, ModelKey::TsiveriotisFernandes)
        .expect_err("no default event")
        .to_string();
    assert!(error.contains("requires default pricing"), "{error}");

    let mut riskless = with_tree_steps(&create_standard_convertible(), 50);
    riskless.credit_curve_id = None;
    riskless.recovery_rate = None;
    let error = request(&riskless, ModelKey::Tree)
        .expect_err("no hazard curve")
        .to_string();
    assert!(error.contains("requires default pricing"), "{error}");
}
