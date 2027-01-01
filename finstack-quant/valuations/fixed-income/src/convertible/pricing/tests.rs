use super::{
    ConvertibleBondValuator, DEFAULT_CONVERTIBLE_TREE_STEPS, calculate_accrued_interest,
    calculate_convertible_greeks, calculate_parity, compute_conversion_value, prepare_for_pricing,
    price_convertible_bond, settlement_date,
};
use crate::convertible::ConvertibleBond;
use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::GreekBumps;
use time::Month;

/// Clone `bond` with `instrument_pricing_overrides.model_config.tree_steps` set.
fn with_tree_steps(bond: &ConvertibleBond, steps: usize) -> ConvertibleBond {
    let mut bond = bond.clone();
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
    bond
}

fn create_test_bond() -> ConvertibleBond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let conversion_spec = ConversionSpec {
        ratio: Some(10.0),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::None,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    ConvertibleBond {
        id: "TEST_CONVERTIBLE".to_string().into(),
        notional: Money::from((1000_i64, Currency::USD)),
        issue_date: issue,
        maturity,
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: crate::bond::CashflowSpec::Fixed(fixed_coupon),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn create_test_market_context() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        // (5, 0.95) lies on the linear-DF segment, so the curve is unchanged;
        // three pillars let the market roll one day for theta.
        .knots([(0.0, 1.0), (5.0, 0.95), (10.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

#[test]
fn coupon_on_valuation_date_is_not_added_to_tree_step_zero() {
    let as_of = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
    let market = create_test_market_context();
    let bond = create_test_bond();
    let inputs = prepare_for_pricing(&bond, &market, as_of).expect("pricing inputs");
    let valuator = ConvertibleBondValuator::new(
        &bond,
        &inputs,
        50,
        as_of,
        &market,
        super::ConvertibleModel::DefaultableEquity,
    )
    .expect("valuator");

    assert!(
        !valuator.coupon_map.contains_key(&0),
        "coupon dated exactly on as_of must not be added at tree step 0"
    );
}

/// H1 pin test (drift-discount consistency on a non-flat curve).
///
/// A deep-in-the-money zero-coupon convertible (conversion value 50x the
/// bond floor), zero dividend yield, no calls/puts/credit, convertible
/// only at maturity, priced on a markedly upward-sloping curve (2% at 1y
/// rising to 4% at 5y) must price at `conversion_ratio * S0`: the
/// discounted risk-neutral expectation of `ratio * S_T` is a martingale,
/// so any deviation is a drift-discount mismatch. Conversion is windowed
/// to maturity so early exercise cannot mask the mismatch.
///
/// Before the per-step drift fix the tree used the single t=0 short rate
/// (~2%) for the drift while discounting at the full curve (~4% average),
/// undervaluing this bond by ~9.8% (measured: 45,100.59 vs 50,000).
#[test]
fn deep_itm_convertible_matches_parity_on_non_flat_curve() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut bond = create_test_bond();
    bond.cashflow_spec = crate::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon"); // zero-coupon: isolates the equity claim
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };

    // Upward-sloping zero curve: 2% at 1y -> 4% at 5y.
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([
            (0.0, 1.0),
            (1.0, 0.980_198_673_306_755_3),
            (5.0, 0.818_730_753_077_981_8),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");

    // Spot 5000 with ratio 10 => conversion value 50,000 >> 1,000 face,
    // so the redemption floor contributes only a ~1e-12 tail probability.
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::unitless(5000.0).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );

    let expected = 50_000.0;
    let price = price_convertible_bond(&bond, &market, issue)
        .expect("should price")
        .amount();
    let rel_err = (price - expected).abs() / expected;
    assert!(
        rel_err < 1e-7,
        "deep-ITM convertible must equal parity {expected} on a non-flat curve \
         (martingale property); got {price} (rel err {rel_err:.3e})"
    );
}

/// Dividend-protection pin test (martingale identity).
///
/// Same construction as `deep_itm_convertible_matches_parity_on_non_flat_curve`
/// (deep-ITM zero-coupon convertible, conversion windowed to maturity, no
/// calls/puts/credit, upward-sloping curve), but with a nonzero dividend
/// yield. With FULL protection the conversion ratio accretes at the
/// dividend yield, so the discounted conversion claim is
/// `E[e^{-∫r} · ratio₀·e^{qT} · S_T] = ratio₀ · S₀` exactly (the stock
/// drifts at `r − q`): the model price must equal `ratio₀ · S₀`
/// INDEPENDENT of `q`, for both `AdjustRatio` and `AdjustPrice` (they are
/// the same mechanism). Without protection, `q = 6%` must drag the price
/// materially below parity by `e^{-qT}` (≈ 26% over ~5y).
#[test]
fn dividend_protection_restores_parity_independent_of_yield() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut bond = create_test_bond();
    bond.cashflow_spec = crate::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon"); // zero-coupon: isolates the equity claim
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };

    // Upward-sloping zero curve: 2% at 1y -> 4% at 5y (non-flat is fine;
    // the identity only needs drift-discount consistency).
    let market_with_yield = |q: f64| {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .knots([
                (0.0, 1.0),
                (1.0, 0.980_198_673_306_755_3),
                (5.0, 0.818_730_753_077_981_8),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price(
                "AAPL",
                MarketScalar::unitless(5000.0).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-VOL",
                MarketScalar::unitless(0.25).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-DIVYIELD",
                MarketScalar::unitless(q).expect("valid scalar"),
            )
    };

    let expected = 50_000.0;

    // No protection baseline at q = 6%: value drops to dividend-dragged parity.
    bond.conversion.dividend_adjustment = DividendAdjustment::None;
    let unprotected = price_convertible_bond(&bond, &market_with_yield(0.06), issue)
        .expect("should price")
        .amount();
    // Rec 02 §6: dividend yield is equity carry; automatic yield-based ratio
    // accretion is removed. Under positive q = 6%, both variants match the
    // unprotected tree identically until an explicit dilution event is recorded.
    for adjustment in [
        DividendAdjustment::AdjustRatio,
        DividendAdjustment::AdjustPrice,
    ] {
        bond.conversion.dividend_adjustment = adjustment.clone();
        let zero_q = price_convertible_bond(&bond, &market_with_yield(0.0), issue)
            .expect("should price at q=0")
            .amount();
        assert!(
            (zero_q - expected).abs() / expected < 1e-7,
            "at q=0 deep-ITM convertible must equal parity {expected}; got {zero_q}"
        );
        let pos_q = price_convertible_bond(&bond, &market_with_yield(0.06), issue)
            .expect("should price at q=0.06")
            .amount();
        assert!(
            (pos_q - unprotected).abs() <= 1e-9 * unprotected.max(1.0),
            "Rec 02 §6 prohibits yield-based ratio accretion for {adjustment:?}: \
             got {pos_q}, unprotected {unprotected}"
        );
    }

    // Independent prepaid equity forward for 1,826 ACT/365F days.
    let dragged = 37_034.822_617_635_08;
    assert!(
        unprotected < 0.8 * expected,
        "unprotected convertible with q=6% must sit materially below parity \
         {expected}; got {unprotected}"
    );
    let rel_err = (unprotected - dragged).abs() / dragged;
    assert!(
        rel_err < 1e-3,
        "unprotected price should match the dividend-dragged parity {dragged}; \
         got {unprotected} (rel err {rel_err:.3e})"
    );
}

#[test]
fn test_convertible_bond_parity() {
    let bond = create_test_bond();
    let parity = calculate_parity(&bond, 150.0, bond.issue_date).expect("parity");
    assert!((parity - 1.5).abs() < 1e-9);
}

#[test]
fn test_convertible_bond_pricing() {
    let bond = create_test_bond();
    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let price = price_convertible_bond(&bond, &market_context, as_of);

    assert!(price.is_ok());
    let price = price.expect("should succeed");

    let conversion_value = 1_500.0;
    assert!(price.amount() >= conversion_value);
    assert!(price.amount() > 1000.0 && price.amount() < 2000.0);
}

#[test]
fn captured_convertible_lattices_retain_cash_and_exercise_values() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let bond = with_tree_steps(&create_test_bond(), 50);
    let market = create_test_market_context();
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 1825,
            levels: 2,
            ..Default::default()
        }),
    };
    for model in [
        ConvertibleModel::DefaultableEquity,
        ConvertibleModel::TsiveriotisFernandes,
    ] {
        let price = || price_convertible_bond_with_model(&bond, &market, bond.issue_date, model);
        let expected = price().expect("base price");
        let (actual, capture) = with_capture(Some(&request), price).expect("capture price");
        assert_eq!(actual, expected);
        let tree = capture.expect("capture").tree.expect("two retained levels");
        assert_eq!(tree.total_steps, 1826);
        assert_eq!(tree.nodes.len(), 3653);
        assert_eq!(tree.edges.len(), 3652);
        assert!(tree.truncated);
        assert!((tree.root_value.expect("root mark") - actual.amount()).abs() < 1e-9);
        assert!(tree.nodes.iter().all(|n| n.value.is_some()
            && n.raw_value.is_some()
            && n.cash_value.is_some()
            && n.spot.is_some()));
        assert!(tree.nodes.iter().any(|n| n.step == 1826
            && n.decision.as_deref() == Some("convert")
            && n.conversion_value.is_some()));
        assert!(
            tree.nodes
                .iter()
                .any(|n| n.step == 1826 && n.decision.as_deref() == Some("maturity"))
        );
    }
}

#[test]
fn capture_convertible_hold_reconciles_risky_cash_and_recovery() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let mut bond = with_tree_steps(&create_test_bond(), 50);
    let as_of = bond.issue_date;
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let market = create_test_market_context()
        .insert(HazardCurve::flat("CREDIT", as_of, 0.06, 0.4, DayCount::Act365F).unwrap())
        .unwrap();
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 1825,
            levels: 2,
            ..TreeWindow::default()
        }),
    };
    // Independent one-period CRR benchmarks from the lowest node at step
    // 1825. The last ACT/365F day carries USD 1,000 and a 184-day coupon.
    // TF discounts cash at a 3.6% spread. The defaultable model uses
    // 6% survival hazard and continuous 40% recovery of principal.
    for (model, risky_df, recovery, continuation, probabilities) in [
        (
            ConvertibleModel::DefaultableEquity,
            0.999_806_795_467_556_8,
            Some(0.065_747_072_523_143_8),
            1_025.073_152_179_262_2,
            [0.497_981_785_308_57, 0.502_018_214_691_43],
        ),
        (
            ConvertibleModel::TsiveriotisFernandes,
            0.999_872_538_349_740_8,
            None,
            1_025.074_805_069_789,
            [0.504_263_046_364_239, 0.495_736_953_635_761_05],
        ),
    ] {
        let price = || price_convertible_bond_with_model(&bond, &market, as_of, model);
        let (pv, capture) = with_capture(Some(&request), price).unwrap();
        assert_eq!(pv, price().unwrap());
        let tree = capture.unwrap().tree.unwrap();
        assert!((tree.root_value.unwrap() - pv.amount()).abs() < 1e-9);
        let hold = tree
            .nodes
            .iter()
            .find(|node| node.step == 1825 && node.index == 0)
            .expect("debt continuation");
        assert_eq!(hold.decision.as_deref(), Some("hold"));
        assert_eq!(hold.cashflow, Some(0.0));
        assert!((hold.discount_factor.unwrap() - 0.999_971_160_778_659).abs() < 1e-14);
        assert!((hold.survival_probability.unwrap() - 0.999_835_629_948_593_5).abs() < 1e-14);
        assert!((hold.cash_discount_factor.unwrap() - risky_df).abs() < 1e-14);
        if let Some(expected) = recovery {
            assert!((hold.recovery.unwrap() - expected).abs() < 1e-9);
        } else {
            assert!(hold.recovery.is_none());
        }
        assert!((hold.continuation.unwrap() - continuation).abs() < 1e-9);
        assert!((hold.cash_value.unwrap() - continuation).abs() < 1e-9);
        for (index, expected_probability) in probabilities.into_iter().enumerate() {
            let edge = tree
                .edges
                .iter()
                .find(|edge| edge.step == 1825 && edge.parent == 0 && edge.child == index)
                .expect("terminal transition");
            assert!((edge.probability - expected_probability).abs() < 1e-12);
            let child = tree
                .nodes
                .iter()
                .find(|node| node.step == 1826 && node.index == index)
                .expect("terminal state");
            assert!((child.value.unwrap() - 1_025.205_479_452_054_8).abs() < 1e-9);
            assert!((child.cash_value.unwrap() - 1_025.205_479_452_054_8).abs() < 1e-9);
        }
    }
}

#[test]
fn capture_convertible_base_excludes_greek_lattices() -> finstack_quant_core::Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let bond = with_tree_steps(&create_test_bond(), 50);
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    let (value, capture) = with_capture(Some(&request), || {
        let greeks = calculate_convertible_greeks(&bond, &market, GreekBumps::default(), as_of)?;
        let value = price_convertible_bond(&bond, &market, as_of)?;
        assert_eq!(greeks.price, value.amount());
        Ok::<_, finstack_quant_core::Error>(value)
    })?;
    let tree = capture.expect("capture").tree.expect("only base valuation");
    assert!((tree.root_value.expect("root") - value.amount()).abs() < 1e-9);
    Ok(())
}

#[test]
fn test_convertible_greeks_calculation() {
    let bond = create_test_bond();
    let market_context = create_test_market_context();

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let greeks = calculate_convertible_greeks(&bond, &market_context, GreekBumps::default(), as_of);

    assert!(greeks.is_ok());
    let greeks = greeks.expect("should succeed");

    assert!(greeks.delta > 0.0);
    assert!(greeks.gamma >= -1e-6);
    assert!(greeks.price > 1000.0);
}

/// Item 8 regression: theta must roll the discount curve to `t+1d`, not
/// reprice at `t+1d` against the curve still anchored at `t`.
///
/// The reported theta must equal an explicit reprice against the market
/// rolled to the next day. Comparing it with an unrolled reprice is not a
/// valid discriminator because date-relative discounting can make the two
/// values identical even on a steep curve.
#[test]
fn theta_rolls_the_discount_curve() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let as_of = issue;
    let bond = create_test_bond();

    // A steeply-sloped discount curve so curve roll-down is material.
    let steep_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([
            (0.0, 1.0),
            (0.5, 0.95),
            (1.0, 0.88),
            (5.0, 0.55),
            (10.0, 0.30),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("steep curve");
    let market = MarketContext::new()
        .insert(steep_curve)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    let mut bond = with_tree_steps(&bond, 80);
    // Without an explicit `theta_period`, direct Greeks do not run an implicit
    // 1-day roll (Rec 03 §7).
    let no_theta =
        calculate_convertible_greeks(&bond, &market, GreekBumps::default(), as_of).expect("greeks");
    assert_eq!(no_theta.theta, 0.0);

    bond.metric_pricing_overrides.theta_period = Some(Tenor::daily());
    let greeks =
        calculate_convertible_greeks(&bond, &market, GreekBumps::default(), as_of).expect("greeks");
    assert!(greeks.theta.is_finite(), "theta must be finite");

    // Independent NumPy CRR, daily nodes and Euler-Maclaurin correction,
    // 2% dividends and linear discount factors. Conditioning the curve
    // for a one-day roll gives 1,562.589186247201 and 1,562.699024269009.
    let expected_theta = 0.109_838_021_807_945_55;

    assert!(
        (greeks.theta - expected_theta).abs() < 1e-10,
        "theta {} should match the rolled reference {expected_theta}",
        greeks.theta
    );
}

#[test]
fn test_accrued_interest() {
    let bond = create_test_bond();
    // Mid-period: ~3 months into a 6-month coupon period
    let mid = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let accrued =
        calculate_accrued_interest(&bond, &MarketContext::new(), mid).expect("should compute");
    // The canonical schedule-driven linear engine gives N × r × elapsed year
    // fraction: 1000 × 5% × 90/365 from Jan 1 through Apr 1.
    let expected = 12.328_767_123_287_67;
    assert!(
        (accrued - expected).abs() < 1e-10,
        "accrued={accrued}, expected={expected}"
    );
}

#[test]
fn settlement_date_uses_coupon_holiday_calendar() {
    let mut bond = create_test_bond();
    bond.settlement_days = Some(1);
    let crate::bond::CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec else {
        panic!("test bond has fixed coupon");
    };
    coupon
        .schedule
        .update(|input| input.calendar_id = Some("usny".into()))
        .expect("valid schedule update");

    // Thursday July 3, 2025 + one USNY business day skips Independence Day
    // and the weekend, settling Monday July 7.
    let trade = Date::from_calendar_date(2025, Month::July, 3).expect("valid date");
    let expected = Date::from_calendar_date(2025, Month::July, 7).expect("valid date");
    assert_eq!(
        settlement_date(&bond, trade).expect("USNY settlement should resolve"),
        expected
    );
}

#[test]
fn test_mandatory_conversion_forced_at_loss() {
    // DECS/PERCS: mandatory conversion even when conversion_value < redemption.
    // Spot=50, ratio=10, notional=1000 → conversion_value=500 < 1000.
    // Mandatory bond at maturity should price at conversion value, not redemption.
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let mut bond = create_test_bond();
    bond.conversion.policy = ConversionPolicy::MandatoryOn(maturity);

    // Market with OTM spot: conversion_value = 50 * 10 = 500 < 1000 face
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(50.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    // The forced conversion at maturity itself is pinned one day before
    // maturity in `convertible_exact_maturity_matches_terminal_coupon_and_exercise_policy`.
    // Before maturity: should be below straight bond floor due to forced conversion risk
    let price_before = price_convertible_bond(&bond, &market, issue).expect("should price");

    assert!(
        price_before.amount() < 1000.0,
        "Mandatory OTM bond should price below par: got {}",
        price_before.amount()
    );
}

/// Item 2 regression: the call branch must not force a conversion at a
/// node where conversion is *not* permitted.
///
/// Construct a callable bond whose conversion is gated on
/// `ChangeOfControl` — an event the tree cannot model, so
/// `conversion_allowed` is `false` at every node. With a very high equity
/// spot the conversion *value* (ratio·spot) is enormous, but the holder
/// can never actually convert. The bond is economically a callable
/// straight bond: its value is capped by the call price and must stay far
/// below the conversion value.
///
/// The pre-fix code used `conversion_val` in the call branch's cash/equity
/// split unconditionally, so at a call node it set `(conversion_val, 0)` —
/// forcing a conversion that is not allowed and inflating the price to the
/// conversion value. The fix gates the conversion response on
/// `can_convert`, so the called bond correctly redeems in cash.
#[test]
fn call_branch_does_not_force_disallowed_conversion() {
    use crate::ConversionEvent;
    use crate::bond::{CallPut, CallPutSchedule};

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let as_of = issue;

    let mut bond = create_test_bond();
    // Conversion only on a change-of-control — never modellable in the
    // tree, so `conversion_allowed` is false at every node.
    bond.conversion.policy = ConversionPolicy::UponEvent(ConversionEvent::ChangeOfControl);
    // Callable for the whole life at 102% of par.
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: issue,
            end: maturity,
            price_pct_of_par: 102.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });

    // Very high spot: conversion value (ratio 10 × spot 5000 = 50,000) is
    // ~50× the 1,000 face. A callable non-convertible bond must ignore it.
    let base_date = issue;
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::unitless(5000.0).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    // Immediate cash call at 102% of USD 1,000, no accrued interest on issue.
    let price = price_convertible_bond(&bond, &market, as_of).expect("should price");
    assert!((price.amount() - 1_020.0).abs() < 1e-9, "{price}");
}

#[test]
fn test_thirty_360_day_count_corporate_convention() {
    // Verify that 30/360 day count (US corporate standard) works correctly.
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let conversion_spec = ConversionSpec {
        ratio: Some(10.0),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: crate::AntiDilutionPolicy::None,
        dividend_adjustment: crate::DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                // US corporate convention
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let bond = ConvertibleBond {
        id: "TEST_30360".to_string().into(),
        notional: Money::from((1000_i64, Currency::USD)),
        issue_date: issue,
        maturity,
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: crate::bond::CashflowSpec::Fixed(fixed_coupon),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let market = create_test_market_context();
    let as_of = issue;

    let price =
        price_convertible_bond(&bond, &market, as_of).expect("30/360 should price successfully");

    // Same economics as Act365F, should be in similar range
    let conversion_value = 1_500.0;
    assert!(price.amount() >= conversion_value);
    assert!(
        price.amount() > 1000.0 && price.amount() < 2000.0,
        "30/360 price out of range: {}",
        price.amount()
    );

    // Verify accrued interest works with 30/360
    let mid = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let accrued =
        calculate_accrued_interest(&bond, &MarketContext::new(), mid).expect("should compute");
    assert!(
        accrued > 5.0 && accrued < 20.0,
        "30/360 accrued should be reasonable: {}",
        accrued
    );
}

#[test]
fn mandatory_variable_inverted_bounds_rejected_at_pricing() {
    // Data-entry inversion: lower > upper. Without the new guard, the
    // three-regime payoff in compute_conversion_value would silently fall
    // into the wrong branch and produce non-monotone PV. Pricing must
    // reject up front with a Validation error naming both bounds.
    let mut bond = create_test_bond();
    let conversion_date = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    bond.conversion.policy = ConversionPolicy::MandatoryVariable {
        conversion_date,
        upper_conversion_price: 80.0,  // intentionally < lower
        lower_conversion_price: 120.0, // intentionally > upper
    };

    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let err = price_convertible_bond(&bond, &market, as_of)
        .expect_err("inverted bounds must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("inverted") && msg.contains("120") && msg.contains("80"),
        "error must name the inverted bounds, got: {msg}"
    );
}

#[test]
fn mandatory_variable_inverted_bounds_rejected_in_compute_conversion_value() {
    // Direct call site (used at-maturity early-exit and reachable from
    // greeks recomputation).
    let mut bond = create_test_bond();
    let conversion_date = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    bond.conversion.policy = ConversionPolicy::MandatoryVariable {
        conversion_date,
        upper_conversion_price: 50.0,
        lower_conversion_price: 200.0,
    };
    let err = compute_conversion_value(&bond, 100.0).expect_err("inverted bounds must be rejected");
    assert!(format!("{err}").contains("inverted"));
}

/// Regression test: recovery_rate must be validated explicitly, not
/// silently clamped to [0.0, 1.0]. Out-of-range or non-finite values
/// previously masked invalid inputs (e.g., a typo of 1.5 producing a
/// silently-changed 1.0 PV).
#[test]
fn convertible_recovery_rate_out_of_bounds_errors() {
    let mut bond = create_test_bond();
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::June, 1).expect("valid date");

    // Above 1.0 — previously clamped to 1.0, now rejected.
    bond.recovery_rate = Some(1.5);
    let err = price_convertible_bond(&bond, &market, as_of)
        .expect_err("recovery_rate=1.5 must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("recovery_rate") && msg.contains("TEST_CONVERTIBLE"),
        "error must mention recovery_rate and bond id; got: {msg}"
    );

    // Negative — previously clamped to 0.0, now rejected.
    bond.recovery_rate = Some(-0.1);
    let _ = price_convertible_bond(&bond, &market, as_of)
        .expect_err("negative recovery_rate must be rejected");

    // NaN — previously clamped to 0.0, now rejected.
    bond.recovery_rate = Some(f64::NAN);
    let _ = price_convertible_bond(&bond, &market, as_of)
        .expect_err("NaN recovery_rate must be rejected");

    // None is valid when no credit adjustment is requested.
    bond.recovery_rate = None;
    let _ = price_convertible_bond(&bond, &market, as_of)
        .expect("None recovery_rate is valid without a credit curve");

    bond.credit_curve_id = Some("USD-CREDIT".into());
    let err = price_convertible_bond(&bond, &market, as_of)
        .expect_err("a credit curve requires explicit recovery");
    assert!(format!("{err}").contains("explicit recovery_rate"));
}

/// Regression: a put exercisable exactly at maturity must be honored by the
/// terminal step of the tree. Previously the terminal payoff considered only
/// conversion vs. face redemption, so a maturity-dated put struck above par
/// (e.g. an accreting put at 105) was silently dropped and the bond priced
/// identically to the unputtable bond.
#[test]
fn put_at_maturity_floors_terminal_payoff() {
    use crate::bond::{CallPut, CallPutSchedule};

    let as_of = Date::from_calendar_date(2025, Month::June, 1).expect("valid date");
    let market = create_test_market_context();

    // Deep OTM equity so conversion never binds: conversion value = 5 * 10 = 50
    // against a 1000 face. The bond is a pure debt instrument here.
    let market = market.insert_price("AAPL", MarketScalar::unitless(5.0).expect("valid scalar"));

    let plain_bond = create_test_bond();
    let pv_plain = price_convertible_bond(&plain_bond, &market, as_of)
        .expect("plain bond prices")
        .amount();

    let mut puttable_bond = create_test_bond();
    let mut schedule = CallPutSchedule::default();
    schedule.puts.push(CallPut {
        start: puttable_bond.maturity,
        end: puttable_bond.maturity,
        price_pct_of_par: 105.0, // accreting put above par at maturity
        make_whole: None,
    });
    puttable_bond.call_put = Some(schedule);
    let pv_puttable = price_convertible_bond(&puttable_bond, &market, as_of)
        .expect("puttable bond prices")
        .amount();

    // Independent daily CRR integration at the quoted 25% volatility.
    // The payoff includes the 105% terminal floor only in the second case.
    assert!(
        (pv_plain - 1_198.180_444_115_665_8).abs() < 1e-9,
        "{pv_plain}"
    );
    assert!(
        (pv_puttable - 1_245.876_391_686_426_4).abs() < 1e-9,
        "{pv_puttable}"
    );
}

/// Theta must not silently reprice on an un-rolled market when the market
/// cannot condition one day forward. The sparse curve below has `ExtrapolationPolicy::Error`
/// and its last pillar at 0.002y (< 1 day), so `condition(t+1d)` fails; theta must surface it.
#[test]
fn theta_propagates_market_roll_failure() {
    let bond = create_test_bond();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let sparse = DiscountCurve::builder("SPARSE")
        .base_date(as_of)
        .knots([(0.0, 1.0), (0.002, 0.99999)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .build()
        .expect("sparse curve");
    let market = create_test_market_context()
        .insert(sparse)
        .expect("insert market curve");
    let next_day = as_of.next_day().expect("next day");
    assert!(
        market.condition(next_day).is_err(),
        "fixture must fail to condition"
    );

    // Rec 03 §7: without an explicit `theta_period`, unrelated Greeks must not
    // fail due to an implicit 1-day roll.
    let no_theta = calculate_convertible_greeks(&bond, &market, GreekBumps::default(), as_of)
        .expect("unrelated Greeks must succeed without theta_period");
    assert_eq!(no_theta.theta, 0.0);

    // With an explicit `theta_period`, theta must propagate the market roll failure.
    let mut with_theta = bond;
    with_theta.metric_pricing_overrides.theta_period = Some(Tenor::daily());
    let result = calculate_convertible_greeks(&with_theta, &market, GreekBumps::default(), as_of);
    assert!(result.is_err(), "theta hid a roll failure: {result:?}");
}

#[test]
fn daily_conversion_tree_preserves_deep_out_of_money_cash_risk() -> finstack_quant_core::Result<()>
{
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use time::macros::date;

    let origin = date!(2024 - 01 - 01);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat(
            "USD-IG",
            origin,
            0.04,
            DayCount::Act365F,
        )?)?
        .insert(HazardCurve::flat(
            "USD-CREDIT-BBB",
            origin,
            0.02,
            0.4,
            DayCount::Act365F,
        )?)?
        .insert_price(
            "TECH",
            MarketScalar::price(Money::from((45_i64, Currency::USD))),
        )
        .insert_price("TECH-VOL", MarketScalar::unitless(0.30)?);
    let mut example = ConvertibleBond::example()?;
    let default_greeks = example.greeks(&market, date!(2024 - 06 - 20))?;
    assert_eq!(default_greeks.theta, 0.0);
    example.metric_pricing_overrides.theta_period = Some(Tenor::daily());
    let greeks = example.greeks(&market, date!(2024 - 06 - 20))?;
    // Independent 54-digit Decimal discounting of ten USD 10,000 payments
    // on Following dates and USD 1m redemption. The contract recovers zero.
    // Even at 31% volatility, delivery of 25 shares at spot 45 needs an
    // extreme tail move to beat debt. Its effect is below one PV ulp.
    assert!((greeks.price - 847_254.678_100_719_3).abs() < 1e-9);
    assert_eq!(greeks.delta, 0.0);
    assert_eq!(greeks.gamma, 0.0);
    assert_eq!(greeks.vega, 0.0);
    assert!((greeks.theta - 139.286_189_471_905_54).abs() < 1e-9);
    assert!((greeks.rho - (-366.891_646_563_122_6)).abs() < 3.66e-10);
    Ok(())
}

/// The registry's Delta/Gamma/Vega/Rho come from one shared Greek run and
/// equal the direct `ConvertibleBond::greeks` values exactly.
#[test]
fn registry_greeks_match_single_greeks_run() {
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let bond = create_test_bond();
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let direct = bond.greeks(&market, as_of).expect("greeks");
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Delta,
                MetricId::Gamma,
                MetricId::Vega,
                MetricId::Rho,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metrics");
    for (key, expected) in [
        ("delta", direct.delta),
        ("gamma", direct.gamma),
        ("vega", direct.vega),
        ("rho", direct.rho),
    ] {
        assert_eq!(
            result.get_measures().get(key).copied(),
            Some(expected),
            "{key}"
        );
    }
}

/// `model_config.tree_steps` sets the minimum lattice size; unset it is 200.
#[test]
fn tree_steps_come_from_model_config() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let bond = create_test_bond();
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::June, 1).expect("valid date");

    let default_pv = price_convertible_bond(&bond, &market, as_of)
        .expect("default tree prices")
        .amount();
    let explicit_200 = price_convertible_bond(
        &with_tree_steps(&bond, DEFAULT_CONVERTIBLE_TREE_STEPS),
        &market,
        as_of,
    )
    .expect("200-step tree prices")
    .amount();
    assert_eq!(default_pv.to_bits(), explicit_200.to_bits());

    let refined = with_tree_steps(&bond, 2_000);
    let refined_pv = price_convertible_bond(&refined, &market, as_of)
        .expect("refined tree prices")
        .amount();
    assert_ne!(refined_pv.to_bits(), default_pv.to_bits());
    // The registry pricer (Instrument::value) reads the same override.
    let registry_pv = refined
        .value(&market, as_of)
        .expect("registry value")
        .amount();
    assert_eq!(registry_pv.to_bits(), refined_pv.to_bits());

    assert!(price_convertible_bond(&with_tree_steps(&bond, 0), &market, as_of,).is_err());
}

/// At-the-money convertible with a credit spread: ratio 10, face 1,000
/// (conversion price 100), 5y, risk-free 3% zero curve and a flat 3% hazard
/// curve at zero recovery (a 6% risky rate).
fn atm_credit_risky_case(spot: f64) -> (ConvertibleBond, MarketContext) {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut bond = create_test_bond();
    bond.credit_curve_id = Some("USD-RISKY".into());
    bond.recovery_rate = Some(0.0);
    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (10.0, 0.740_818_220_681_717_9)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let hazard =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("USD-RISKY")
            .base_date(issue)
            .knots([(10.0, 0.03)])
            .recovery_rate(0.0)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");
    let market = MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );
    (bond, market)
}

/// Regression: with an even step count and spot at the conversion price the
/// centre terminal node sits on the conversion boundary. The terminal
/// cash/equity split used to flip there (all-cash below, all-equity at or
/// above), so PV jumped as spot crossed the conversion price and the
/// central-difference delta exceeded the conversion ratio.
#[test]
fn pv_is_continuous_and_delta_bounded_at_conversion_price() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let price_at = |spot: f64| {
        let (bond, market) = atm_credit_risky_case(spot);
        price_convertible_bond(&bond, &market, as_of)
            .expect("price")
            .amount()
    };

    let below = price_at(99.9999);
    let at = price_at(100.0);
    // Local slope is ~7 per unit spot, so an honest step of 1e-4 moves PV by
    // ~1e-3; the boundary flip used to move it by several units.
    assert!(
        (at - below).abs() < 0.01,
        "PV must be continuous at the conversion price: {below} -> {at}"
    );

    let (bond, market) = atm_credit_risky_case(100.0);
    let greeks =
        calculate_convertible_greeks(&bond, &market, GreekBumps::default(), as_of).expect("greeks");
    assert!(
        greeks.delta > 0.0 && greeks.delta < 10.0,
        "delta must lie inside (0, conversion ratio 10); got {}",
        greeks.delta
    );

    // Even and odd step counts should now agree closely.
    let (bond, market) = atm_credit_risky_case(100.0);
    let odd = price_convertible_bond(&with_tree_steps(&bond, 201), &market, as_of)
        .expect("price")
        .amount();
    assert!(
        (at - odd).abs() / at < 5e-4,
        "200 vs 201 steps diverge: {at} vs {odd}"
    );
}

/// A live conversion window must be mapped after removing its historical part.
#[test]
fn convertible_seasoned_window_preserves_exercise_dates() {
    use time::macros::date;
    let mut bond = create_test_bond();
    bond.maturity = date!(2026 - 01 - 01);
    let opening = date!(2025 - 02 - 01);
    let closing = date!(2025 - 04 - 01);
    bond.conversion.policy = ConversionPolicy::Window {
        start: opening,
        end: closing,
    };
    let market = create_test_market_context();
    for as_of in [
        date!(2025 - 01 - 15),
        opening,
        date!(2025 - 03 - 01),
        closing,
        date!(2025 - 04 - 02),
    ] {
        let steps = (bond.maturity - as_of).whole_days() as usize;
        let inputs = prepare_for_pricing(&bond, &market, as_of).expect("window inputs");
        let valuator = ConvertibleBondValuator::new(
            &bond,
            &inputs,
            steps,
            as_of,
            &market,
            super::ConvertibleModel::DefaultableEquity,
        )
        .expect("seasoned window");
        for step in 0..=steps {
            let date = as_of + time::Duration::days(step as i64);
            assert_eq!(
                valuator.conversion_allowed(step, 150.0),
                opening <= date && date <= closing,
                "as_of={as_of}, date={date}"
            );
        }
        assert!(
            price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
                .expect("window price")
                .amount()
                .is_finite()
        );
    }
    // Same-day mandatory delivery has completed; it must never be replayed.
    bond.conversion.policy = ConversionPolicy::MandatoryOn(opening);
    assert_eq!(
        price_convertible_bond(&bond, &market, closing)
            .expect("completed conversion")
            .amount(),
        0.0
    );
}

fn lifecycle_bond() -> ConvertibleBond {
    use time::macros::date;
    let mut bond = create_test_bond();
    bond.maturity = date!(2026 - 01 - 01);
    if let crate::bond::CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec {
        coupon
            .schedule
            .update(|input| input.day_count = DayCount::Thirty360)
            .expect("valid schedule update");
        coupon
            .schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
            .expect("valid schedule update");
    }
    bond
}

fn lifecycle_market(as_of: Date, spot: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("flat curve"),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}

fn lagged_coupon_bond() -> ConvertibleBond {
    let mut bond = lifecycle_bond();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let crate::bond::CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec else {
        panic!("fixed coupon");
    };
    coupon
        .schedule
        .update(|input| input.payment_lag_days = 2)
        .expect("valid schedule update");
    bond
}

fn lagged_coupon_market(as_of: Date, spot: f64) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    lifecycle_market(as_of, spot)
        .insert(HazardCurve::flat("CREDIT", as_of, 0.05, 0.4, DayCount::Act365F).expect("hazard"))
        .expect("credit market")
}

#[test]
fn convertible_retains_the_completed_coupon_at_interior_and_terminal_conversion() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use time::macros::date;

    let event = date!(2025 - 07 - 01);
    let market = lagged_coupon_market(date!(2025 - 01 - 01), 150.0);
    // All states deliver ten shares. USD 25 pays after 183 ACT/365F days,
    // discounted at 3% under TF or 5% under tree. Only tree also pays
    // 40% of par on default in the first 181 days, before conversion.
    for (model, expected) in [
        (
            ConvertibleModel::TsiveriotisFernandes,
            1_524.626_786_409_565,
        ),
        (ConvertibleModel::DefaultableEquity, 1_534.176_942_300_392_3),
    ] {
        for (maturity, steps) in [(event, 181), (date!(2026 - 01 - 01), 365)] {
            let mut bond = with_tree_steps(&lagged_coupon_bond(), steps);
            bond.maturity = maturity;
            for policy in [
                ConversionPolicy::MandatoryOn(event),
                ConversionPolicy::Window {
                    start: event,
                    end: event,
                },
            ] {
                bond.conversion.policy = policy;
                let value =
                    price_convertible_bond_with_model(&bond, &market, bond.issue_date, model)
                        .expect("conversion")
                        .amount();
                assert!(
                    (value - expected).abs() < 1e-8,
                    "{model:?} {maturity}: {value}"
                );
            }
        }
    }
}

#[test]
fn convertible_exercise_cuts_off_future_coupons_and_principal() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use finstack_quant_cashflows::CashflowProvider;
    use time::macros::date;

    let before = date!(2025 - 06 - 30);
    let earned = date!(2025 - 07 - 01);
    let payment = date!(2025 - 07 - 03);
    let mut bond = lagged_coupon_bond();
    bond.conversion.policy = ConversionPolicy::MandatoryOn(before);
    let market = lagged_coupon_market(before, 150.0);
    // Ten shares delivered today, before the first coupon period completes.
    for model in [
        ConvertibleModel::DefaultableEquity,
        ConvertibleModel::TsiveriotisFernandes,
    ] {
        for maturity in [date!(2026 - 01 - 01), date!(2027 - 01 - 01)] {
            bond.maturity = maturity;
            let price = price_convertible_bond_with_model(&bond, &market, before, model)
                .expect("mandatory exercise");
            assert_eq!(price.amount(), 1_500.0);
        }
    }
    assert!(
        bond.get_settlements(&market, before, before, true)
            .expect("converted")
            .is_empty()
    );

    bond.conversion.policy = ConversionPolicy::MandatoryOn(earned);
    for as_of in [earned, date!(2025 - 07 - 02)] {
        assert_eq!(
            bond.get_settlements(&market, as_of, as_of, true)
                .expect("retained coupon"),
            [(payment, Money::from((25_i64, Currency::USD)))],
        );
    }
}

#[test]
fn tf_coarse_grid_keeps_the_coupon_after_an_earlier_put_and_with_conversion() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    // The two dates would share a node on the requested 73-step grid.
    let put = date!(2025 - 06 - 30);
    let mut bond = with_tree_steps(&lagged_coupon_bond(), 73);
    bond.maturity = date!(2027 - 01 - 01);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(date!(2025 - 07 - 01));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: put,
            end: put,
            price_pct_of_par: 105.0,
            make_whole: None,
        }],
    });
    // QuantLib 1.44.1 30/360 accrued on June 30 is USD 24.861111111111.
    // Low spot: put plus accrued discounted at 3% for 180 ACT/365F days.
    // High spot: ten shares plus the July 3 coupon discounted for 183 days.
    for (spot, expected) in [
        (50.0, 1_059.076_109_992_814_3),
        (150.0, 1_524.626_786_409_565),
    ] {
        let value = price_convertible_bond_with_model(
            &bond,
            &lagged_coupon_market(bond.issue_date, spot),
            bond.issue_date,
            ConvertibleModel::TsiveriotisFernandes,
        )
        .expect("ordered exercise")
        .amount();
        assert!((value - expected).abs() < 1e-8, "spot={spot}: {value}");
    }
}

#[test]
fn convertible_rejects_exact_event_grid_over_budget() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use time::macros::date;

    // The adjacent exercise and maturity require 181 steps and 16,653 nodes.
    let mut bond = with_tree_steps(&lagged_coupon_bond(), 1);
    bond.maturity = date!(2025 - 07 - 01);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(date!(2025 - 06 - 30));
    bond.instrument_pricing_overrides
        .model_config
        .tree_node_budget = Some(16_652);
    let market = lagged_coupon_market(bond.issue_date, 150.0);
    for model in [
        ConvertibleModel::DefaultableEquity,
        ConvertibleModel::TsiveriotisFernandes,
    ] {
        let error = price_convertible_bond_with_model(&bond, &market, bond.issue_date, model)
            .expect_err("the exact grid is over budget");
        assert!(error.to_string().contains("requires 181 steps"), "{error}");
    }
}

#[test]
fn convertible_exact_put_on_a_sloped_curve_matches_dated_pv_and_dv01() {
    use crate::bond::{CallPut, CallPutSchedule};
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    let mut bond = with_tree_steps(&lagged_coupon_bond(), 731);
    bond.credit_curve_id = None;
    bond.recovery_rate = None;
    bond.maturity = date!(2027 - 01 - 01);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(date!(2025 - 07 - 01));
    let put = date!(2025 - 06 - 30);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: put,
            end: put,
            price_pct_of_par: 105.0,
            make_whole: None,
        }],
    });
    bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_rate_bump_bp(1.0);
    let market = lifecycle_market(bond.issue_date, 50.0)
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(bond.issue_date)
                .day_count(DayCount::Act360)
                .knots([(0.0, 1.0), (0.5, 0.95), (1.0, 0.91), (3.0, 0.8)])
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("market");
    let result = bond
        .price_with_metrics(
            &market,
            bond.issue_date,
            &[MetricId::Dv01],
            Default::default(),
        )
        .expect("exact put on the half-day lattice");
    // The put dominates in every state. QuantLib 30/360 June 30 accrued is
    // USD 24.861111111111; discount USD 1,074.861111111111 by the 180/360
    // pillar. Reference DV01 uses symmetric +/-1 bp continuous zero shifts.
    assert!((result.value.amount() - 1_021.118_055_555_555_6).abs() < 1e-8);
    assert!((result.get_measures()["dv01"] + 0.051_055_902_799_051_07).abs() < 1e-8);
}

#[test]
fn convertible_rights_ending_just_before_maturity_price_on_the_default_grid() {
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    // Steps are nine days apart, so each expiry rounds to maturity. Rates and
    // dividends are zero: nine USD 25 coupons are earned, the tenth is not.
    let mut bond = lifecycle_bond();
    bond.maturity = date!(2030 - 01 - 01);
    let market = lifecycle_market(bond.issue_date, 150.0);
    for expiry in [
        date!(2029 - 12 - 29),
        date!(2029 - 12 - 30),
        date!(2029 - 12 - 31),
    ] {
        // USD 225 of coupons plus ten shares at USD 150.
        bond.conversion.policy = ConversionPolicy::MandatoryOn(expiry);
        let value = price_convertible_bond(&bond, &market, bond.issue_date)
            .expect("mandatory conversion before maturity")
            .amount();
        assert!((value - 1_725.0).abs() < 1e-8, "{expiry}: {value}");
    }

    // USD 225 of coupons, a 105% put and 179 days of 30/360 accrued at 5%.
    let expiry = date!(2029 - 12 - 30);
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: expiry,
            end: expiry,
            price_pct_of_par: 105.0,
            make_whole: None,
        }],
    });
    let value = price_convertible_bond(
        &bond,
        &lifecycle_market(bond.issue_date, 1.0),
        bond.issue_date,
    )
    .expect("put before maturity")
    .amount();
    assert!((value - 1_299.861_111_111_111).abs() < 1e-8, "{value}");
}

/// `lifecycle_bond` repaying `repaid` USD of principal on `date`.
fn amortizing_lifecycle_bond(date: Date, repaid: i64, lag_days: i32) -> ConvertibleBond {
    use crate::bond::CashflowSpec;
    use finstack_quant_cashflows::builder::AmortizationSpec;

    let mut bond = with_tree_steps(&lifecycle_bond(), 365);
    if let CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec {
        coupon
            .schedule
            .update(|input| input.payment_lag_days = lag_days)
            .expect("valid schedule update");
    }
    bond.cashflow_spec = CashflowSpec::amortizing(
        bond.cashflow_spec.clone(),
        AmortizationSpec::CustomPrincipal {
            items: vec![(date, Money::from((repaid, Currency::USD)))],
        },
    );
    bond
}

#[test]
fn convertible_split_coupon_is_earned_only_at_its_contractual_period_end() {
    use finstack_quant_cashflows::CashflowProvider;
    use time::macros::date;

    // Under CASHFLOWS-005 the April repayment contributes USD 12.50 and
    // USD 5.00 across the two quarters to one July cash settlement.
    let mut bond = amortizing_lifecycle_bond(date!(2025 - 04 - 01), 600, 2);
    let mid_period = date!(2025 - 05 - 01);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(mid_period);
    // USD 600 repaid, then the other 40% of ten shares at USD 150.
    let value = price_convertible_bond(
        &bond,
        &lifecycle_market(bond.issue_date, 150.0),
        bond.issue_date,
    )
    .expect("conversion inside the coupon period")
    .amount();
    assert!((value - 1_200.0).abs() < 1e-8, "{value}");
    assert!(
        bond.get_settlements(
            &lifecycle_market(mid_period, 150.0),
            mid_period,
            mid_period,
            true
        )
        .expect("converted")
        .is_empty()
    );
    let next_day = date!(2025 - 05 - 02);
    assert_eq!(
        price_convertible_bond(&bond, &lifecycle_market(next_day, 150.0), next_day)
            .expect("nothing pending")
            .amount(),
        0.0
    );

    let period_end = date!(2025 - 07 - 01);
    let payment = date!(2025 - 07 - 03);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(period_end);
    let retained: Vec<_> = bond
        .get_settlements(
            &lifecycle_market(period_end, 150.0),
            period_end,
            period_end,
            true,
        )
        .expect("earned coupon")
        .into_iter()
        .map(|(date, amount)| (date, amount.amount()))
        .collect();
    let schedule = bond
        .cashflow_schedule(&lifecycle_market(period_end, 150.), period_end)
        .unwrap();
    let parents = &schedule.get_meta().coupon_calculations;
    assert_eq!(parents.len(), 1);
    let parts = &parents[0].contributions;
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].end, date!(2025 - 04 - 01));
    assert_eq!(parts[0].balance, Money::from((1_000_i64, Currency::USD)));
    assert_eq!(parts[1].end, period_end);
    assert_eq!(parts[1].balance, Money::from((400_i64, Currency::USD)));
    // 30/360 quarters at 5% earn USD 12.50 and USD 5.00. One parent
    // pays their full USD 17.50 only after the second interval finishes.
    assert_eq!(retained, [(payment, 17.5)]);
}

#[test]
fn convertible_make_whole_keeps_principal_due_during_a_coupon_payment_lag() {
    use crate::bond::{CallPut, CallPutSchedule, MakeWholeSpec};
    use time::macros::date;

    let call = date!(2025 - 07 - 01);
    // Zero rates: USD 25 earned, USD 500 due July 2, USD 500 at maturity and
    // the second coupon, one 30/360 day on USD 1,000 and 179 on USD 500 at 5%.
    // A coupon payment lag changes none of these amounts.
    for lag_days in [0, 2] {
        let mut bond = amortizing_lifecycle_bond(date!(2025 - 07 - 02), 500, lag_days);
        bond.conversion.policy = ConversionPolicy::Window {
            start: bond.maturity,
            end: bond.maturity,
        };
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call,
                end: call,
                price_pct_of_par: 50.0,
                make_whole: Some(MakeWholeSpec {
                    reference_curve_id: "USD-OIS".into(),
                    spread_bp: 0.0,
                }),
            }],
            puts: vec![],
        });
        let value = price_convertible_bond(
            &bond,
            &lifecycle_market(bond.issue_date, 1.0),
            bond.issue_date,
        )
        .expect("make-whole call")
        .amount();
        assert!(
            (value - 1_037.569_444_444_444).abs() < 1e-8,
            "lag={lag_days}: {value}"
        );
    }
}

#[test]
fn convertible_call_just_before_maturity_is_not_lost_on_the_terminal_step() {
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    // A zero-coupon bond at zero rates, called at 90% the day before maturity.
    let call = date!(2025 - 12 - 31);
    for steps in [50, 365] {
        let mut bond = with_tree_steps(&lifecycle_bond(), steps);
        bond.cashflow_spec = crate::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .expect("valid zero coupon");
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call,
                end: call,
                price_pct_of_par: 90.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        let value = price_convertible_bond(
            &bond,
            &lifecycle_market(bond.issue_date, 1.0),
            bond.issue_date,
        )
        .expect("late call")
        .amount();
        assert!((value - 900.0).abs() < 1e-8, "steps={steps}: {value}");
    }
}

/// Bond to 2027 on `steps` steps that converts only at maturity.
fn two_year_bond(mut bond: ConvertibleBond, steps: usize) -> ConvertibleBond {
    bond = with_tree_steps(&bond, steps);
    bond.maturity = time::macros::date!(2027 - 01 - 01);
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };
    bond
}

#[test]
fn convertible_call_window_opening_before_a_coupon_forces_conversion_without_it() {
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    // Zero rates. The issuer calls on June 30, the day before a USD 25 coupon
    // vests. The holder converts into ten shares at USD 150, or without that
    // right takes par and 179 days of 30/360 accrued at 5%. On the ten-day
    // grid the whole window and the coupon round to one step.
    for steps in [73, 730] {
        let mut bond = two_year_bond(lifecycle_bond(), steps);
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2025 - 06 - 30),
                end: date!(2025 - 07 - 02),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        let market = lifecycle_market(bond.issue_date, 150.0);
        for (policy, expected) in [
            (ConversionPolicy::Voluntary, 1_500.0),
            (bond.conversion.policy.clone(), 1_024.861_111_111_111),
        ] {
            bond.conversion.policy = policy;
            let value = price_convertible_bond(&bond, &market, bond.issue_date)
                .expect("call window")
                .amount();
            assert!((value - expected).abs() < 1e-8, "steps={steps}: {value}");
        }
    }
}

#[test]
fn convertible_put_is_paid_on_principal_not_yet_repaid_or_capitalized() {
    use crate::bond::{CallPut, CallPutSchedule, CashflowSpec};
    use time::macros::date;

    let put = |bond: &mut ConvertibleBond| {
        bond.call_put = Some(CallPutSchedule {
            calls: vec![],
            puts: vec![CallPut {
                start: date!(2025 - 06 - 30),
                end: date!(2025 - 06 - 30),
                price_pct_of_par: 130.0,
                make_whole: None,
            }],
        });
    };
    // 130% of USD 1,000 and 179 days of 30/360 accrued at 5%. The July 3
    // repayment and the July 1 capitalization both follow the June 30 put,
    // though each can round to its step.
    for steps in [73, 104, 730] {
        let mut bond = two_year_bond(
            amortizing_lifecycle_bond(date!(2025 - 07 - 03), 500, 0),
            steps,
        );
        put(&mut bond);
        let market = lifecycle_market(bond.issue_date, 1.0);
        let value = price_convertible_bond(&bond, &market, bond.issue_date)
            .expect("put before repayment")
            .amount();
        assert!(
            (value - 1_324.861_111_111_111).abs() < 1e-8,
            "steps={steps}: {value}"
        );

        // PIK interest does not accrue into a cash exit.
        let mut bond = two_year_bond(lifecycle_bond(), steps);
        if let CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec {
            coupon.coupon_type = CouponType::Pik;
        }
        put(&mut bond);
        let value = price_convertible_bond(&bond, &market, bond.issue_date)
            .expect("put before capitalization")
            .amount();
        assert!((value - 1_300.0).abs() < 1e-8, "PIK steps={steps}: {value}");
    }
}

#[test]
fn convertible_reports_cash_paid_or_due_on_the_mandatory_date() {
    use crate::bond::CashflowSpec;
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use time::macros::date;

    let exercise = date!(2025 - 07 - 01);
    let reported = |bond: &ConvertibleBond, as_of: Date| -> Vec<(Date, f64)> {
        bond.get_settlements(&lifecycle_market(as_of, 150.0), as_of, as_of, true)
            .expect("reported cash")
            .into_iter()
            .map(|(date, amount)| (date, amount.amount()))
            .collect()
    };

    // A repayment dated on the conversion is paid before it.
    let mut bond = amortizing_lifecycle_bond(exercise, 500, 0);
    bond.conversion.policy = ConversionPolicy::MandatoryOn(exercise);
    assert_eq!(
        reported(&bond, exercise),
        [(exercise, 25.0), (exercise, 500.0)]
    );

    // Half the principal falls due with the coupon and is paid two days later.
    // It stays payable after conversion of the other half: USD 25, USD 500
    // and five shares at USD 150.
    let mut lagged = with_tree_steps(&lifecycle_bond(), 365);
    if let CashflowSpec::Fixed(coupon) = &mut lagged.cashflow_spec {
        coupon
            .schedule
            .update(|input| input.payment_lag_days = 2)
            .expect("valid schedule update");
    }
    lagged.cashflow_spec = CashflowSpec::amortizing(
        lagged.cashflow_spec.clone(),
        AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(5, 1),
        },
    );
    lagged.conversion.policy = ConversionPolicy::MandatoryOn(exercise);
    let payment = date!(2025 - 07 - 03);
    assert_eq!(
        reported(&lagged, exercise),
        [(payment, 25.0), (payment, 500.0)]
    );
    for (as_of, expected) in [
        (lagged.issue_date, 1_275.0),
        (exercise, 1_275.0),
        (date!(2025 - 07 - 02), 525.0),
        (payment, 0.0),
    ] {
        let value = price_convertible_bond(&lagged, &lifecycle_market(as_of, 150.0), as_of)
            .expect("lagged repayment")
            .amount();
        assert!((value - expected).abs() < 1e-8, "{as_of}: {value}");
    }

    // A payment rolled back from Sunday June 1 falls on a Friday conversion.
    let friday = date!(2025 - 05 - 30);
    let mut rolled = lifecycle_bond();
    rolled.issue_date = date!(2024 - 12 - 01);
    rolled.maturity = date!(2025 - 12 - 01);
    if let CashflowSpec::Fixed(coupon) = &mut rolled.cashflow_spec {
        coupon
            .schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Preceding)
            .expect("valid schedule update");
    }
    rolled.conversion.policy = ConversionPolicy::MandatoryOn(friday);
    assert_eq!(reported(&rolled, friday), [(friday, 25.0)]);
}

#[test]
fn convertible_tree_stays_finite_when_only_the_share_price_move_overflows() {
    // On the exact 730-step grid the top node moves by about exp(717),
    // beyond f64, but the USD 1e-5 spot and its conversion value stay finite.
    // Zero rates: the debt is worth USD 1,050, and ten shares can add at most
    // their USD 1e-4 price today.
    let bond = with_tree_steps(&lifecycle_bond(), 570);
    let market = lifecycle_market(bond.issue_date, 1e-5).insert_price(
        "AAPL-VOL",
        MarketScalar::unitless(26.55).expect("valid scalar"),
    );
    let value = price_convertible_bond(&bond, &market, bond.issue_date)
        .expect("finite tree")
        .amount();
    assert!((value - 1_050.0).abs() < 1.01e-4, "{value}");
}

#[test]
fn convertible_rejects_a_negative_share_price() {
    let bond = create_test_bond();
    let negative = Money::from((-150_i64, Currency::USD));
    for scalar in [
        MarketScalar::unitless(-150.0).expect("scalar"),
        MarketScalar::price(negative),
    ] {
        let market = create_test_market_context().insert_price("AAPL", scalar);
        let error =
            price_convertible_bond(&bond, &market, bond.issue_date).expect_err("negative spot");
        assert!(error.to_string().contains("nonnegative"), "{error}");
    }
}

#[test]
fn convertible_buyer_settling_at_or_after_maturity_receives_no_exercise_value() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    let mut bond = lifecycle_bond();
    bond.settlement_days = Some(2);
    // The seller holds ten shares at USD 150 and the final USD 25 coupon.
    for as_of in [date!(2025 - 12 - 30), date!(2025 - 12 - 31)] {
        let result = bond
            .price_with_metrics(
                &lifecycle_market(as_of, 150.0),
                as_of,
                &[MetricId::CleanPrice, MetricId::Accrued],
                PricingOptions::default(),
            )
            .expect("settlement price");
        assert!((result.value.amount() - 1_525.0).abs() < 1e-8, "{as_of}");
        assert_eq!(result.get_measures()["clean_price"], 0.0, "{as_of}");
        assert_eq!(result.get_measures()["accrued"], 0.0, "{as_of}");
    }
}

#[test]
fn convertible_jump_to_default_has_no_recovery_on_the_mandatory_date() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    let exercise = date!(2025 - 07 - 01);
    let mut bond = lagged_coupon_bond();
    bond.conversion.policy = ConversionPolicy::MandatoryOn(exercise);
    let result = bond
        .price_with_metrics(
            &lagged_coupon_market(exercise, 150.0),
            exercise,
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("jump to default");
    // Ten shares and a USD 25 coupon two days out at 5% hazard are lost.
    let jump = result.get_measures()["jump_to_default"];
    assert!((jump + 1_524.993_151_623_108).abs() < 1e-8, "{jump}");
}

#[test]
fn convertible_settlement_transfers_only_undelivered_claims() {
    use crate::convertible::ConvertibleSettlement;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::ModelKey;
    use time::macros::date;

    let exercise = date!(2025 - 07 - 01);
    let next_day = date!(2025 - 07 - 02);
    let payment = date!(2025 - 07 - 03);
    // Flat zero financing. The only surviving cash is one USD 25 coupon,
    // discounted for two days, then one, then settled. No principal accrues.
    for (model, two_days, one_day, with_shares, next_with_shares) in [
        (
            ModelKey::Tree,
            24.993_151_623_108,
            24.996_575_577_021,
            1_524.993_151_623_108,
            1_524.996_575_577_021,
        ),
        (
            ModelKey::TsiveriotisFernandes,
            24.995_890_748_715,
            24.997_945_289_921,
            1_524.995_890_748_715,
            1_524.997_945_289_921,
        ),
    ] {
        let check = |bond: &ConvertibleBond, as_of, holder: f64, buyer: f64| {
            let result = bond
                .price_with_metrics(
                    &lagged_coupon_market(as_of, 150.0),
                    as_of,
                    &[MetricId::CleanPrice, MetricId::Accrued],
                    PricingOptions::default().with_model(model),
                )
                .expect("settlement price");
            assert!(
                (result.value.amount() - holder).abs() < 1e-8,
                "{model:?} {as_of}"
            );
            assert!(
                (result.get_measures()["clean_price"] - buyer).abs() < 1e-8,
                "{model:?} {as_of}"
            );
            assert_eq!(result.get_measures()["accrued"], 0.0);
        };
        let mut bond = lagged_coupon_bond();
        bond.conversion.policy = ConversionPolicy::MandatoryOn(exercise);
        bond.settlement_days = Some(1);
        for maturity in [exercise, date!(2026 - 01 - 01)] {
            bond.maturity = maturity;
            check(&bond, exercise, with_shares, two_days);
            check(&bond, next_day, one_day, 0.0);
            check(&bond, payment, 0.0, 0.0);
        }
        bond.resolved_settlement = Some(ConvertibleSettlement {
            exercise_date: exercise,
            delivery_date: payment,
            shares: 10.0,
            cash: Money::from((25_i64, Currency::USD)),
            recovery_basis: Money::from((0_i64, Currency::USD)),
        });
        check(&bond, exercise, with_shares, with_shares);
        check(&bond, next_day, next_with_shares, 0.0);
        check(&bond, payment, 0.0, 0.0);
    }
}

#[test]
fn tf_call_response_keeps_cash_on_a_tie_and_the_earned_coupon_on_both_sides() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use crate::bond::{CallPut, CallPutSchedule};
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    use time::macros::date;

    let event = date!(2025 - 07 - 01);
    let mut bond = lagged_coupon_bond();
    bond.conversion.policy = ConversionPolicy::Window {
        start: event,
        end: event,
    };
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: event,
            end: event,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            levels: 1,
            ..Default::default()
        }),
    };
    // Ex-coupon continuation exceeds USD 1,000.10. Only a strictly better
    // conversion replaces the USD 1,000 call cash; the coupon pays July 3.
    for (spot, decision, total, cash) in [
        (99.99, "call", 1_024.995_890_748_715, 1_024.995_890_748_715),
        (100.0, "call", 1_024.995_890_748_715, 1_024.995_890_748_715),
        (
            100.01,
            "call_convert",
            1_025.095_890_748_715,
            24.995_890_748_715,
        ),
    ] {
        let market = lagged_coupon_market(event, spot);
        let (value, capture) = with_capture(Some(&request), || {
            price_convertible_bond_with_model(
                &bond,
                &market,
                event,
                ConvertibleModel::TsiveriotisFernandes,
            )
        })
        .expect("call price");
        let tree = capture.expect("capture").tree.expect("root");
        let node = &tree.nodes[0];
        assert_eq!(node.decision.as_deref(), Some(decision));
        assert!((node.cash_value.expect("cash") - cash).abs() < 1e-8);
        assert!((value.amount() - total).abs() < 1e-8);
    }
}

#[test]
fn tf_put_during_payment_lag_adds_only_the_new_period_accrual() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    let as_of = date!(2025 - 07 - 01);
    let put = date!(2025 - 07 - 02);
    let mut bond = with_tree_steps(&lagged_coupon_bond(), 184);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: put,
            end: put,
            price_pct_of_par: 105.0,
            make_whole: None,
        }],
    });
    // USD 1,050 plus one 30/360 day on July 2; USD 25 on July 3. Both
    // payments discount at 3% on ACT/365F, with no recovery cash flow.
    let value = price_convertible_bond_with_model(
        &bond,
        &lagged_coupon_market(as_of, 50.0),
        as_of,
        ConvertibleModel::TsiveriotisFernandes,
    )
    .expect("put price")
    .amount();
    assert!((value - 1_075.048_470_399_219_2).abs() < 1e-8, "{value}");
}

#[test]
fn convertible_forced_delivery_overrides_put_and_retains_risky_coupon() {
    use super::credit_tree::{CreditTreeEngine, CreditTreeMarketInputs};
    use crate::bond::{CallPut, CallPutSchedule};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let event = date!(2025 - 07 - 01);
    // The USD 25 coupon survives 181 ACT/365F days. The 10-share
    // conversion claim is worth USD 500 in both hazard scenarios.
    for (hazard, expected_cash, expected_total) in [
        (0.0, 25.0, 525.0),
        (0.1, 23.790_510_525_970_38, 523.790_510_525_970_4),
    ] {
        let market = lifecycle_market(as_of, 50.0)
            .insert(
                HazardCurve::flat("CREDIT", as_of, hazard, 0.0, DayCount::Act365F)
                    .expect("hazard curve"),
            )
            .expect("insert market curve");
        for policy in [
            ConversionPolicy::MandatoryOn(event),
            ConversionPolicy::MandatoryVariable {
                conversion_date: event,
                lower_conversion_price: 100.0,
                upper_conversion_price: 120.0,
            },
        ] {
            // Exercise the same forced event both inside a longer tree and at
            // its terminal node. Only the entitled event-date coupon survives.
            for maturity in [event, date!(2026 - 01 - 01)] {
                let mut bond = lifecycle_bond();
                bond.maturity = maturity;
                bond.conversion.policy = policy.clone();
                bond.credit_curve_id = Some("CREDIT".into());
                bond.recovery_rate = Some(0.0);
                bond.call_put = Some(CallPutSchedule {
                    calls: vec![],
                    puts: vec![CallPut {
                        start: event,
                        end: event,
                        price_pct_of_par: 100.0,
                        make_whole: None,
                    }],
                });
                let steps = (maturity - as_of).whole_days() as usize;
                let inputs = prepare_for_pricing(&bond, &market, as_of).expect("inputs");
                let valuator = ConvertibleBondValuator::new(
                    &bond,
                    &inputs,
                    steps,
                    as_of,
                    &market,
                    super::ConvertibleModel::DefaultableEquity,
                )
                .expect("valuator");
                let engine = CreditTreeEngine {
                    valuator: &valuator,
                    steps,
                    time_to_maturity: inputs.time_to_maturity,
                    model: super::ConvertibleModel::DefaultableEquity,
                };
                let (total, cash) = engine
                    .price(CreditTreeMarketInputs {
                        spot: 50.0,
                        volatility: 0.01,
                        dividend_yield: 0.0,
                    })
                    .expect("forced price");
                assert!((cash - expected_cash).abs() < 1e-8, "cash={cash}");
                assert!((total - expected_total).abs() < 1e-7, "total={total}");
            }
        }
    }
}

#[test]
fn convertible_exact_maturity_matches_terminal_coupon_and_exercise_policy() {
    use crate::bond::{CallPut, CallPutSchedule, CashflowSpec};
    use time::macros::date;
    let maturity = date!(2026 - 01 - 01);
    let cases = [
        (ConversionPolicy::Voluntary, 150.0, None, [1500.0, 1525.0]),
        (
            ConversionPolicy::Voluntary,
            50.0,
            Some(110.0),
            [1100.0, 1125.0],
        ),
        (
            ConversionPolicy::MandatoryOn(maturity),
            50.0,
            Some(110.0),
            [500.0, 525.0],
        ),
        (
            ConversionPolicy::MandatoryVariable {
                conversion_date: maturity,
                lower_conversion_price: 100.0,
                upper_conversion_price: 120.0,
            },
            50.0,
            Some(110.0),
            [500.0, 525.0],
        ),
        (
            ConversionPolicy::Window {
                start: date!(2025 - 02 - 01),
                end: date!(2025 - 03 - 01),
            },
            150.0,
            None,
            [1000.0, 1025.0],
        ),
    ];
    for (policy, spot, put_pct, payoffs) in cases {
        for (pays_coupon, payoff) in [false, true].into_iter().zip(payoffs) {
            let mut bond = lifecycle_bond();
            bond.conversion.policy = policy.clone();
            if !pays_coupon {
                bond.cashflow_spec = CashflowSpec::fixed(
                    0.0,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("valid zero coupon");
            }
            bond.call_put = put_pct.map(|price_pct_of_par| CallPutSchedule {
                calls: vec![],
                puts: vec![CallPut {
                    start: maturity,
                    end: maturity,
                    price_pct_of_par,
                    make_whole: None,
                }],
            });
            // One day before maturity the lattice prices the terminal payoff;
            // on maturity day it has settled (holder view), so the value is 0.
            for (as_of, expected) in [
                (maturity - time::Duration::days(1), payoff),
                (maturity, 0.0),
            ] {
                let price = price_convertible_bond(&bond, &lifecycle_market(as_of, spot), as_of)
                    .expect("terminal payoff")
                    .amount();
                assert!(
                    (price - expected).abs() < 1e-7,
                    "as_of={as_of}, policy={policy:?}: {price} vs {expected}"
                );
            }
        }
    }
}

/// Holder view at maturity: the redemption and final coupon paid on the
/// maturity date are settled cash, not PV, so the one-day theta into maturity
/// counts them once, as period cash.
///
/// `lifecycle_bond` pays 25 (5% semi-annual on 1000, 30/360) with the 1000
/// redemption on 2026-01-01, and conversion is worthless (spot 5, ratio
/// 10, 30% vol over one day). On a flat 5% continuous curve the PV one day before
/// maturity is 1025 * exp(-0.05 / 365) = 1024.859606; on maturity day it is
/// 0 and one day later still 0. Theta from 2025-12-31 is
/// PV(t1) - PV(t0) + cash in (t0, t1] = 0 - 1024.859606 + 1025 = 0.140394,
/// the one-day carry on the final payment.
#[test]
fn maturity_day_pv_excludes_the_flows_paid_that_day() {
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    let maturity = date!(2026 - 01 - 01);
    let market = |as_of: Date| {
        lifecycle_market(as_of, 5.0)
            .insert_price("AAPL-VOL", MarketScalar::unitless(0.3).expect("vol"))
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (10.0, 0.606_530_659_712_633_4)])
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("flat curve"),
            )
            .expect("insert curve")
    };
    let mut bond = lifecycle_bond();
    bond.metric_pricing_overrides = bond
        .metric_pricing_overrides
        .clone()
        .with_theta_period(Tenor::daily());

    let day_before = maturity - time::Duration::days(1);
    let opening = price_convertible_bond(&bond, &market(day_before), day_before)
        .expect("day-before PV")
        .amount();
    // Present value of USD 1,025 one day before payment at 5% ACT/365F.
    let expected_opening = 1_024.859_598_657_845_7;
    assert!(
        (opening - expected_opening).abs() < 1e-6,
        "{opening} vs {expected_opening}"
    );
    for as_of in [maturity, maturity + time::Duration::days(1)] {
        let pv = price_convertible_bond(&bond, &market(as_of), as_of)
            .expect("settled PV")
            .amount();
        assert_eq!(pv, 0.0, "as_of={as_of}");
    }

    let theta = bond
        .price_with_metrics(
            &market(day_before),
            day_before,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("theta")
        .get_measures()["theta"];
    let expected_theta = 0.140_401_342_154_286_57;
    assert!(
        (theta - expected_theta).abs() < 1e-6,
        "{theta} vs {expected_theta}"
    );
}

#[test]
fn convertible_amortization_and_pik_follow_the_live_debt_schedule() {
    use crate::bond::CashflowSpec;
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let mut bond = lifecycle_bond();
    bond.maturity = date!(2027 - 01 - 01);
    bond.notional = Money::from((100_i64, Currency::USD));
    bond.conversion.ratio = Some(1e-8);
    bond.conversion.policy = ConversionPolicy::Window {
        start: bond.maturity,
        end: bond.maturity,
    };
    let market = lifecycle_market(as_of, 1.0)
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 0.367_879_441_171_442_33)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");
    // Analytical USD values at 10% risk free and 7% hazard. Continuous
    // recovery applies to USD 100 in year one and the post-payment balance
    // (50 cash or 55 PIK) in year two. Columns are 0% and 40% recovery.
    for (pik, prices) in [
        (false, [77.771_756_967_949_67, 81.432_879_349_699_14]),
        (true, [89.463_669_439_939, 93.233_410_816_610_4]),
    ] {
        let CashflowSpec::Fixed(mut spec) = create_test_bond().cashflow_spec else {
            unreachable!("fixed fixture")
        };
        spec.schedule
            .update(|input| input.frequency = Tenor::annual())
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.day_count = DayCount::Act365F)
            .expect("valid schedule update");
        spec.rate = if pik {
            rust_decimal::Decimal::new(1, 1)
        } else {
            rust_decimal::Decimal::ZERO
        };
        spec.coupon_type = if pik {
            CouponType::Pik
        } else {
            CouponType::Cash
        };
        bond.cashflow_spec = CashflowSpec::amortizing(
            CashflowSpec::Fixed(spec),
            AmortizationSpec::PercentOfRemainingPerPeriod {
                fraction: rust_decimal::Decimal::new(5, 1),
            },
        );
        for (recovery, expected) in [0.0, 0.4].into_iter().zip(prices) {
            let hazard = 0.07;
            bond.credit_curve_id = Some("CREDIT".into());
            bond.recovery_rate = Some(recovery);
            let market = market
                .clone()
                .insert(
                    finstack_quant_core::market_data::term_structures::HazardCurve::flat(
                        "CREDIT",
                        as_of,
                        hazard,
                        recovery,
                        DayCount::Act365F,
                    )
                    .expect("hazard"),
                )
                .expect("insert market curve");
            let actual = price_convertible_bond(&bond, &market, as_of)
                .expect("amortizing price")
                .amount();
            assert!(
                (actual - expected).abs() < 1e-8,
                "PIK={pik}, R={recovery}: {actual} != {expected}"
            );
        }
    }
}

#[test]
fn convertible_completed_conversion_retains_only_delayed_delivery() {
    use crate::convertible::ConvertibleSettlement;
    use time::macros::date;
    let event = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 07 - 02);
    let mut bond = lifecycle_bond();
    bond.conversion.policy = ConversionPolicy::MandatoryOn(event);
    let market = lifecycle_market(as_of, 70.0);
    assert_eq!(
        price_convertible_bond(&bond, &market, as_of)
            .expect("settled")
            .amount(),
        0.0
    );
    bond.resolved_settlement = Some(ConvertibleSettlement {
        exercise_date: event,
        delivery_date: date!(2025 - 07 - 05),
        shares: 10.0,
        cash: Money::from((25_i64, Currency::USD)),
        recovery_basis: Money::from((0_i64, Currency::USD)),
    });
    let roundtrip: ConvertibleBond =
        serde_json::from_str(&serde_json::to_string(&bond).expect("serialize"))
            .expect("deserialize");
    let error = calculate_accrued_interest(&roundtrip, &market, date!(2025 - 06 - 30))
        .expect_err("an exercise record cannot be used before exercise");
    assert!(error.to_string().contains("before its exercise date"));
    assert_eq!(
        price_convertible_bond(&roundtrip, &market, as_of)
            .expect("pending")
            .amount(),
        725.0
    );
    assert_eq!(
        price_convertible_bond(&roundtrip, &market, date!(2025 - 07 - 05))
            .expect("delivered")
            .amount(),
        0.0
    );
}

#[test]
fn convertible_coupon_survives_maturity_until_its_payment() {
    use time::macros::date;
    let mut bond = lifecycle_bond();
    bond.maturity = date!(2026 - 01 - 01);
    if let crate::bond::CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| input.payment_lag_days = 4)
            .expect("valid schedule update");
    }
    let as_of = date!(2026 - 01 - 02);
    let market = lifecycle_market(as_of, 70.0);
    let pv = price_convertible_bond(&bond, &market, as_of)
        .expect("pending coupon")
        .amount();
    assert!(
        (pv - 1025.0).abs() < 1e-10,
        "pending final principal and coupon: {pv}"
    );
    assert_eq!(
        price_convertible_bond(&bond, &market, date!(2026 - 01 - 15))
            .expect("settled")
            .amount(),
        0.0
    );
}

#[test]
fn convertible_clean_price_excludes_cash_paid_before_settlement() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;
    let as_of = date!(2025 - 06 - 30);
    let mut bond = lifecycle_bond();
    bond.conversion.ratio = Some(1e-8);
    bond.settlement_days = Some(2);
    let market = lifecycle_market(as_of, 1.0)
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 0.606_530_659_712_633_4)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");
    let settle = settlement_date(&bond, as_of).expect("settlement");
    assert_eq!(settle, date!(2025 - 07 - 02));
    // USD 1,025 discounted 183 ACT/365F days from settlement at 5%,
    // less one day of 30/360 accrued interest.
    let expected_clean = 999.485_301_185_045_2;
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CleanPrice],
            PricingOptions::default(),
        )
        .expect("clean price");
    assert!(
        (result.get_measures()["clean_price"] - expected_clean).abs() < 1e-8,
        "{} != {expected_clean}",
        result.get_measures()["clean_price"]
    );
}

// Tsiveriotis-Fernandes lattice

/// Price `bond` at `spot` on the Tsiveriotis-Fernandes lattice with a flat
/// hazard curve attached (or none when `hazard` is `None`).
fn tf_price(bond: &ConvertibleBond, spot: f64, hazard: Option<(f64, f64)>) -> f64 {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut market = create_test_market_context()
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"));
    let mut bond = bond.clone();
    if let Some((rate, recovery)) = hazard {
        market = market
            .insert(
                HazardCurve::flat("CREDIT", as_of, rate, recovery, DayCount::Act365F)
                    .expect("hazard curve"),
            )
            .expect("insert market curve");
        bond.credit_curve_id = Some("CREDIT".into());
        bond.recovery_rate = Some(recovery);
    }
    price_convertible_bond_with_model(
        &bond,
        &market,
        as_of,
        ConvertibleModel::TsiveriotisFernandes,
    )
    .expect("Tsiveriotis-Fernandes price")
    .amount()
}

#[test]
fn tf_without_credit_reproduces_the_default_tree_bit_for_bit() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let bond = create_test_bond();
    for spot in [50.0, 100.0, 150.0, 400.0] {
        let market = create_test_market_context()
            .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"));
        let tree = price_convertible_bond(&bond, &market, as_of)
            .expect("tree price")
            .amount();
        assert_eq!(tf_price(&bond, spot, None).to_bits(), tree.to_bits());
    }
}

#[test]
fn tf_deep_out_of_the_money_price_is_the_spread_discounted_bond_floor() {
    use super::{ConvertibleModel, price_bond_floor};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut bond = create_test_bond();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.0);
    let floor_at = |hazard: f64| {
        let market = create_test_market_context()
            .insert(
                HazardCurve::flat("CREDIT", as_of, hazard, 0.0, DayCount::Act365F)
                    .expect("hazard curve"),
            )
            .expect("insert market curve");
        price_bond_floor(
            &bond,
            &market,
            as_of,
            ConvertibleModel::TsiveriotisFernandes,
        )
        .expect("bond floor")
    };
    // Conversion is worthless at a share price of 0.01, so the convertible is
    // the straight bond, every cash flow discounted at r + s.
    let price = tf_price(&create_test_bond(), 0.01, Some((0.03, 0.0)));
    let floor = floor_at(0.03);
    assert!(
        (price - floor).abs() < 1e-9 * floor,
        "price {price} vs bond floor {floor}"
    );
    // A flat 3% spread over five years takes roughly exp(-0.15) off the
    // redemption; the floor must sit well below the risk-free one.
    let risk_free_floor = floor_at(1e-12);
    assert!(floor < 0.90 * risk_free_floor && floor > 0.80 * risk_free_floor);
}

#[test]
fn tf_deep_in_the_money_price_ignores_the_credit_spread() {
    // At a share price of 10,000 the holder converts at once: the claim is all
    // equity, so no credit spread applies.
    let bond = create_test_bond();
    let conversion_value = 100_000.0;
    for hazard in [None, Some((0.03, 0.0)), Some((0.20, 0.4))] {
        let price = tf_price(&bond, 10_000.0, hazard);
        assert!(
            (price - conversion_value).abs() < 1e-9 * conversion_value,
            "hazard {hazard:?}: price {price} vs conversion value {conversion_value}"
        );
    }
}

#[test]
fn tf_price_falls_with_the_spread_and_recovery_scales_it() {
    let bond = create_test_bond();
    let at_the_money = 100.0;
    let prices: Vec<f64> = [1e-12, 0.01, 0.03, 0.08]
        .iter()
        .map(|&hazard| tf_price(&bond, at_the_money, Some((hazard, 0.0))))
        .collect();
    assert!(
        prices.windows(2).all(|pair| pair[1] < pair[0]),
        "prices must fall as the spread widens: {prices:?}"
    );
    // The spread is hazard * (1 - recovery): 5% hazard at 40% recovery is the
    // same spread as 3% hazard at zero recovery.
    let with_recovery = tf_price(&bond, at_the_money, Some((0.05, 0.4)));
    let equivalent = tf_price(&bond, at_the_money, Some((0.03, 0.0)));
    assert!(
        (with_recovery - equivalent).abs() < 1e-9 * equivalent,
        "{with_recovery} vs {equivalent}"
    );
    // Full recovery leaves no spread, so the credit-free price returns.
    let full_recovery = tf_price(&bond, at_the_money, Some((0.05, 1.0)));
    let credit_free = tf_price(&bond, at_the_money, None);
    assert!((full_recovery - credit_free).abs() < 1e-9 * credit_free);
}

#[test]
fn tf_price_lies_between_the_bond_floor_and_the_credit_free_price() {
    // A partly cash, partly equity claim is discounted at a rate between r and
    // r + s, so it is worth more than the same bond with every node treated as
    // cash and less than with no spread at all.
    let bond = create_test_bond();
    for (spot, conversion) in [(60.0, 600.0), (100.0, 1000.0), (140.0, 1400.0)] {
        let risky = tf_price(&bond, spot, Some((0.05, 0.0)));
        let credit_free = tf_price(&bond, spot, None);
        assert!(risky < credit_free, "spot {spot}: {risky} vs {credit_free}");
        assert!(
            risky > conversion,
            "spot {spot}: {risky} below conversion value"
        );
    }
}

/// The test bond with one contractual feature changed, per feature the
/// Tsiveriotis-Fernandes lattice shares with the default tree.
fn tf_feature_variants() -> Vec<(&'static str, ConvertibleBond)> {
    use crate::PriceTrigger;
    use crate::bond::{CallPut, CallPutSchedule};
    let base = create_test_bond();
    let whole_life_call = CallPutSchedule {
        calls: vec![CallPut {
            start: base.issue_date,
            end: base.maturity,
            price_pct_of_par: 102.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    };

    let mut mandatory = base.clone();
    mandatory.conversion.policy = ConversionPolicy::MandatoryOn(base.maturity);

    let mut hard_call = base.clone();
    hard_call.call_put = Some(whole_life_call.clone());

    let mut soft_call = base.clone();
    soft_call.call_put = Some(whole_life_call);
    soft_call.soft_call_trigger = Some(PriceTrigger {
        threshold_pct: 130.0,
        observation_days: 1,
        required_days_above: 1,
    });

    let mut dividend_protected = base.clone();
    dividend_protected.conversion.dividend_adjustment = DividendAdjustment::AdjustRatio;

    let mut zero_coupon = base.clone();
    zero_coupon.cashflow_spec = crate::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");

    vec![
        ("coupon", base),
        ("mandatory", mandatory),
        ("hard_call", hard_call),
        ("soft_call", soft_call),
        ("dividend_protected", dividend_protected),
        ("zero_coupon", zero_coupon),
    ]
}

#[test]
fn tf_without_credit_reproduces_the_default_tree_for_every_feature() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    for (name, bond) in tf_feature_variants() {
        for spot in [60.0, 100.0, 160.0] {
            let market = create_test_market_context()
                .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"));
            let tree = price_convertible_bond(&bond, &market, as_of)
                .expect("tree price")
                .amount();
            assert_eq!(
                tf_price(&bond, spot, None).to_bits(),
                tree.to_bits(),
                "{name} at spot {spot}"
            );
        }
    }
}

#[test]
fn tf_price_falls_with_the_spread_for_every_feature() {
    // Every variant here can end in a cash redemption the spread discounts.
    // The mandatory convertible cannot and is covered by the next two tests.
    for (name, bond) in tf_feature_variants()
        .into_iter()
        .filter(|(name, _)| *name != "mandatory")
    {
        let prices: Vec<f64> = [
            None,
            Some((0.01, 0.0)),
            Some((0.04, 0.0)),
            Some((0.10, 0.0)),
        ]
        .into_iter()
        .map(|hazard| tf_price(&bond, 100.0, hazard))
        .collect();
        // A bond the issuer calls at once is worth the call price until the
        // spread makes holding it cheaper, so a callable price may stay flat
        // before it falls.
        let callable = bond.call_put.is_some();
        assert!(
            prices
                .windows(2)
                .all(|pair| pair[1] < pair[0] || (callable && pair[1] == pair[0])),
            "{name}: prices must fall as the spread widens: {prices:?}"
        );
        assert!(prices[3] < prices[0], "{name}: {prices:?}");
    }
}

#[test]
fn tf_mandatory_zero_coupon_is_all_equity_and_ignores_the_spread() {
    // A zero-coupon bond that must convert at maturity delivers shares in
    // every state: no cash flow exists for the spread to discount.
    let mut bond = create_test_bond();
    bond.cashflow_spec = crate::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.conversion.policy = ConversionPolicy::MandatoryOn(bond.maturity);
    for spot in [60.0, 100.0, 160.0] {
        let credit_free = tf_price(&bond, spot, None);
        for hazard in [(0.03, 0.0), (0.20, 0.4)] {
            let risky = tf_price(&bond, spot, Some(hazard));
            assert!(
                (risky - credit_free).abs() < 1e-9 * credit_free,
                "spot {spot}, hazard {hazard:?}: {risky} vs {credit_free}"
            );
        }
    }
}

#[test]
fn tf_mandatory_coupons_are_discounted_with_the_spread() {
    // The lattice tracks the cash component separately, so the coupons of a
    // mandatory convertible are discounted at r + s although the principal is
    // always delivered in shares.
    let (_, bond) = tf_feature_variants()
        .into_iter()
        .find(|(name, _)| *name == "mandatory")
        .expect("variant exists");
    let prices: Vec<f64> = [None, Some(0.01), Some(0.04), Some(0.10)]
        .into_iter()
        .map(|hazard| tf_price(&bond, 100.0, hazard.map(|hazard| (hazard, 0.0))))
        .collect();
    assert!(
        prices.windows(2).all(|pair| pair[1] < pair[0]),
        "prices must fall as the spread widens: {prices:?}"
    );
}

#[test]
fn tf_call_caps_the_price_and_a_soft_call_caps_it_less() {
    let variants = tf_feature_variants();
    let price = |name: &str, spot: f64| {
        let (_, bond) = variants
            .iter()
            .find(|(variant, _)| *variant == name)
            .expect("variant exists");
        tf_price(bond, spot, Some((0.03, 0.4)))
    };
    // Below the 130% trigger the soft call cannot be exercised, so it takes
    // less from the holder than a hard call and no more than no call.
    for spot in [80.0, 100.0, 120.0] {
        let (plain, hard, soft) = (
            price("coupon", spot),
            price("hard_call", spot),
            price("soft_call", spot),
        );
        assert!(hard < plain, "spot {spot}: hard call {hard} vs {plain}");
        assert!(
            hard <= soft && soft <= plain * (1.0 + 1e-12),
            "spot {spot}: hard {hard}, soft {soft}, plain {plain}"
        );
    }
}

#[test]
fn tf_coupon_bearing_discounts_cash_at_risky_rate_and_equity_at_risk_free_rate() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let coupon_spec =
        crate::bond::CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F)
            .expect("coupon spec");

    let mut bond = create_test_bond();
    bond.cashflow_spec = coupon_spec;
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.0);

    let price_with = |hazard: f64, spot: f64| -> f64 {
        let mkt = create_test_market_context()
            .insert(
                HazardCurve::flat("CREDIT", as_of, hazard, 0.0, DayCount::Act365F).expect("hazard"),
            )
            .expect("market")
            .insert_price("AAPL", MarketScalar::unitless(spot).expect("spot"));
        crate::convertible::pricing::price_convertible_bond_with_model(
            &bond,
            &mkt,
            as_of,
            super::ConvertibleModel::TsiveriotisFernandes,
        )
        .expect("tf price")
        .amount()
    };

    // Deep OTM coupon bond must decline strictly when credit spread widens.
    let otm_low = price_with(0.01, 40.0);
    let otm_high = price_with(0.08, 40.0);
    assert!(
        otm_low > otm_high,
        "OTM coupon TF must fall with credit spread: {otm_low} vs {otm_high}"
    );

    // Deep ITM coupon bond retains coupons + conversion value without risky drag on equity.
    let itm_low = price_with(0.01, 1000.0);
    let itm_high = price_with(0.08, 1000.0);
    assert!(
        (itm_low - itm_high).abs() < 1e-6 * itm_low,
        "deep ITM TF claim is predominantly equity and invariant to moderate credit spread: {itm_low} vs {itm_high}"
    );
}

#[test]
fn h22_and_h1_bond_floor_maturity_and_serde_validation() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let mut bond = create_test_bond();
    let as_of = bond.maturity;
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let mkt = create_test_market_context()
        .insert(
            HazardCurve::flat("CREDIT", bond.issue_date, 0.05, 0.4, DayCount::Act365F)
                .expect("hazard"),
        )
        .expect("market");
    let floor = super::price_bond_floor(
        &bond,
        &mkt,
        as_of,
        super::ConvertibleModel::DefaultableEquity,
    )
    .expect("maturity floor");
    assert!(floor.is_finite() && floor >= 0.0);

    let mut invalid =
        serde_json::to_value(ConvertibleBond::example().expect("example")).expect("serialize");
    invalid["recovery_rate"] = serde_json::json!(1.5);
    assert!(serde_json::from_value::<ConvertibleBond>(invalid).is_err());
}

#[test]
fn rolling_count_soft_call_fails_admission_while_single_observation_is_bounded() {
    use crate::PriceTrigger;
    use crate::bond::{CallPut, CallPutSchedule};

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let market = create_test_market_context()
        .insert_price("AAPL", MarketScalar::unitless(100.0).expect("valid scalar"));
    let price_with = |trigger: Option<PriceTrigger>| {
        let mut bond = create_test_bond();
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: issue,
                end: maturity,
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.soft_call_trigger = trigger;
        price_convertible_bond(&bond, &market, issue)
    };

    // Rec 02 §5: unresolved rolling-count soft-call triggers fail model admission.
    for (required, obs) in [(20, 30), (10, 30), (1, 2)] {
        let err = price_with(Some(PriceTrigger {
            threshold_pct: 130.0,
            observation_days: obs,
            required_days_above: required,
        }))
        .expect_err("rolling-count soft-call must fail admission");
        assert!(err.to_string().contains("rolling-count"), "{err}");
    }

    // Single-observation (1-of-1) soft call is admitted deterministically and
    // sits between hard call and no call; a higher threshold caps less.
    let hard_call = price_with(None).expect("hard call").amount();
    let soft_130 = price_with(Some(PriceTrigger {
        threshold_pct: 130.0,
        observation_days: 1,
        required_days_above: 1,
    }))
    .expect("1-of-1 soft call 130%")
    .amount();
    let soft_160 = price_with(Some(PriceTrigger {
        threshold_pct: 160.0,
        observation_days: 1,
        required_days_above: 1,
    }))
    .expect("1-of-1 soft call 160%")
    .amount();
    let no_call = {
        let mut bond = create_test_bond();
        bond.call_put = None;
        price_convertible_bond(&bond, &market, issue)
            .expect("no call")
            .amount()
    };

    assert!(hard_call < soft_130, "{hard_call} vs {soft_130}");
    assert!(soft_130 < soft_160, "{soft_130} vs {soft_160}");
    assert!(soft_160 <= no_call + 1e-9, "{soft_160} vs {no_call}");
}

/// Rec 02 §3 vs Rec 17 §4: `ModelKey::Tree` removes diagnostic terminal
/// cash/equity split smoothing, whereas `ModelKey::TsiveriotisFernandes`
/// retains one-cell terminal split smoothing.
#[test]
fn tree_removes_terminal_split_smoothing_while_tf_retains_it() {
    use super::{ConvertibleModel, price_convertible_bond_with_model};
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let mut bond = with_tree_steps(&create_test_bond(), 10);
    bond.maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    bond.cashflow_spec = crate::bond::CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F)
        .expect("zero coupon");
    // Spot = 100 = conversion price => terminal center node sits right on the
    // conversion/redemption boundary (conversion_value == cash_level == 1000).
    let market = create_test_market_context()
        .insert_price("AAPL", MarketScalar::unitless(100.0).expect("spot"));
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 10,
            levels: 1,
            ..Default::default()
        }),
    };

    let (_, tree_cap) = with_capture(Some(&request), || {
        price_convertible_bond_with_model(
            &bond,
            &market,
            as_of,
            ConvertibleModel::DefaultableEquity,
        )
    })
    .expect("tree");
    let tree_center = tree_cap
        .expect("capture")
        .tree
        .expect("tree")
        .nodes
        .into_iter()
        .find(|n| n.step == 10 && n.index == 5)
        .expect("center node");
    // Exact unsmoothed split at tie (conversion_value == cash_level): all cash = 1000.0.
    assert_eq!(tree_center.cash_value, Some(1_000.0));

    let (_, tf_cap) = with_capture(Some(&request), || {
        price_convertible_bond_with_model(
            &bond,
            &market,
            as_of,
            ConvertibleModel::TsiveriotisFernandes,
        )
    })
    .expect("tf");
    let tf_center = tf_cap
        .expect("capture")
        .tree
        .expect("tree")
        .nodes
        .into_iter()
        .find(|n| n.step == 10 && n.index == 5)
        .expect("center node");
    // Smoothed split across one cell at tie (log_distance = 0): equity_weight = 0.5 => cash = 500.0.
    assert!(
        (tf_center.cash_value.expect("cash") - 500.0).abs() < 1e-12,
        "{:?}",
        tf_center.cash_value
    );
}

/// Rec 03 §§1–2: explicit ex-coupon accrued `C * [f(S) - 1_{X <= S}]`
/// (independent arithmetic: coupon 6, f(S) = 5/6 on first-ex date -> -1.0),
/// detached coupon payable after settlement in `settlement_dirty_price`, and
/// rejection of unmodeled intervening call/put windows across (as_of, settle].
#[test]
fn ex_coupon_accrued_and_settlement_dirty_price_follow_rec03() {
    use crate::bond::{CallPut, CallPutSchedule};
    use finstack_quant_core::dates::Date;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2025, Month::July, 1).expect("date"); // 181 days
    // 180-day 30/360 period with annual rate 12% on notional 100 => coupon C = 6.0.
    let mut bond = create_test_bond();
    bond.notional = Money::from((100_i64, Currency::USD));
    bond.conversion.ratio = Some(1.0);
    bond.issue_date = issue;
    bond.maturity = maturity;
    bond.cashflow_spec = crate::bond::CashflowSpec::Fixed(FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::new(12, 2),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("schedule"),
    });

    // 2025-06-01 is 150/180 = 5/6 through the 30/360 period [2025-01-01, 2025-07-01].
    // With first-ex date X = 2025-06-01, C * (5/6 - 1) = 6 * (-1/6) = -1.0 exact!
    let ex_date = Date::from_calendar_date(2025, Month::June, 1).expect("date");
    let accrued_ex = super::calculate_accrued_interest_with_ex_dates(
        &bond,
        &MarketContext::new(),
        ex_date,
        &[Some(ex_date)],
    )
    .expect("ex-coupon accrued");
    assert!(
        (accrued_ex - (-1.0)).abs() < 1e-12,
        "expected -1.0, got {accrued_ex}"
    );

    // Cum-coupon (before X): 6 * 5/6 = +5.0 exact!
    let accrued_cum = super::calculate_accrued_interest_with_ex_dates(
        &bond,
        &MarketContext::new(),
        ex_date,
        &[None],
    )
    .expect("cum accrued");
    assert!(
        (accrued_cum - 5.0).abs() < 1e-12,
        "expected +5.0, got {accrued_cum}"
    );

    // Settlement dirty price: detached coupon payable AFTER settlement is
    // subtracted from H before dividing by financing factor (Rec 03 §2).
    // Equal dates with a detached coupon worth 6 * DF(ex_date, maturity):
    let disc = DiscountCurve::flat("USD-OIS", ex_date, 0.0, DayCount::Act365F).expect("disc");
    let mkt = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert_price("AAPL", MarketScalar::unitless(100.0).expect("spot"))
        .insert_price("AAPL-VOL", MarketScalar::unitless(0.25).expect("vol"))
        .insert_price("AAPL-DIVYIELD", MarketScalar::unitless(0.0).expect("div"));
    let dirty_ex = super::engine::settlement_dirty_price_with_ex_dates(
        &bond,
        &mkt,
        ex_date,
        107.0,
        super::ConvertibleModel::DefaultableEquity,
        &[Some(ex_date)],
    )
    .expect("dirty ex");
    // Zero rate => coupon PV = 6.0, financing = 1.0 => buyer dirty = 107 - 6 = 101.0.
    assert!(
        (dirty_ex - 101.0).abs() < 1e-12,
        "expected 101.0, got {dirty_ex}"
    );

    // Intervening call window overlapping (as_of, settle] must be rejected (Rec 03 §2).
    let mut callable = bond;
    callable.settlement_days = Some(2);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: ex_date,
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let err = super::settlement_dirty_price(
        &callable,
        &mkt,
        ex_date,
        107.0,
        super::ConvertibleModel::DefaultableEquity,
    )
    .expect_err("intervening call across settlement window must fail");
    assert!(
        err.to_string().contains("call or put window is live"),
        "{err}"
    );
}

#[test]
fn convertible_valuator_rejects_non_positive_step_survival() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let mut bond = with_tree_steps(&create_test_bond(), 4);
    bond.cashflow_spec = crate::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.credit_curve_id = Some("HUGE-HZD".into());
    bond.recovery_rate = Some(0.4);
    let hazard = HazardCurve::builder("HUGE-HZD")
        .base_date(issue)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 365_000.0), (10.0, 365_000.0)])
        .recovery_rate(0.4)
        .build()
        .expect("hazard curve");
    let market = create_test_market_context()
        .insert(hazard)
        .expect("insert hazard");
    let err = match price_convertible_bond(&bond, &market, issue) {
        Ok(val) => panic!("expected survival <= 0 validation error, got {val:?}"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("survival=0"),
        "unexpected error: {err}"
    );
}
