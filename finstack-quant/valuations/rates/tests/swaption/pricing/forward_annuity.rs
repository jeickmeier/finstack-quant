//! Forward swap rate and annuity calculation tests

use crate::swaption::common::*;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_rates::FixedLegSpec;
use finstack_quant_valuations_rates::swaption::CashSettlementMethod;
use rust_decimal::Decimal;

#[test]
fn test_annuity_increases_with_tenor() {
    let (as_of, expiry, swap_start, _) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let disc = market.get_discount("USD_OIS").unwrap();

    // 2Y swap
    let swap_end_2y = time::macros::date!(2027 - 01 - 01);
    let swaption_2y = create_standard_payer_swaption(expiry, swap_start, swap_end_2y, 0.05);
    let annuity_2y = swaption_2y.swap_annuity(disc.as_ref(), as_of).unwrap();

    // 5Y swap
    let swap_end_5y = time::macros::date!(2030 - 01 - 01);
    let swaption_5y = create_standard_payer_swaption(expiry, swap_start, swap_end_5y, 0.05);
    let annuity_5y = swaption_5y.swap_annuity(disc.as_ref(), as_of).unwrap();

    // 10Y swap
    let swap_end_10y = time::macros::date!(2035 - 01 - 01);
    let swaption_10y = create_standard_payer_swaption(expiry, swap_start, swap_end_10y, 0.05);
    let annuity_10y = swaption_10y.swap_annuity(disc.as_ref(), as_of).unwrap();

    assert!(annuity_2y < annuity_5y, "5Y annuity should exceed 2Y");
    assert!(annuity_5y < annuity_10y, "10Y annuity should exceed 5Y");
}

#[test]
fn test_year_fraction_act360() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.underlying_fixed_leg.day_count = DayCount::Act360;

    let yf = swaption
        .get_fixed_day_count()
        .year_fraction(as_of, expiry, DayCountContext::default())
        .unwrap();

    // 2024 has 366 calendar days.
    assert_approx_eq(yf, 1.016_666_666_666_666_6, 1e-12, "ACT/360 leap year");
}

#[test]
fn test_forward_rate_consistency() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);

    // Test with different curve levels
    for rate in [0.02, 0.05, 0.08] {
        let market = create_flat_market(as_of, rate, 0.30);

        let forward = swaption.forward_swap_rate(&market, as_of).unwrap();

        let expected = equivalent_vanilla_irs_par_rate(&swaption, &market, as_of);
        assert_approx_eq(forward, expected, 1e-8, &format!("Forward rate at {rate}"));
    }
}

#[test]
fn test_annuity_dispatch_matches_selected_settlement_method() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let disc = market.get_discount("USD_OIS").unwrap();
    let base = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let forward = base.forward_swap_rate(&market, as_of).unwrap();

    let physical = base.annuity(disc.as_ref(), as_of, forward).unwrap();
    let expected_physical = base.swap_annuity(disc.as_ref(), as_of).unwrap();
    assert_approx_eq(
        physical,
        expected_physical,
        1e-12,
        "physical settlement annuity",
    );

    let mut collateralized = base.clone();
    collateralized.settlement = SettlementType::Cash;
    collateralized.cash_settlement_method = CashSettlementMethod::CollateralizedCashPrice;
    let collateralized_annuity = collateralized
        .annuity(disc.as_ref(), as_of, forward)
        .unwrap();
    assert_approx_eq(
        collateralized_annuity,
        expected_physical,
        1e-12,
        "collateralized cash-price annuity",
    );

    let mut par_yield = base.clone();
    par_yield.settlement = SettlementType::Cash;
    par_yield.cash_settlement_method = CashSettlementMethod::ParYield;
    let par_yield_annuity = par_yield.annuity(disc.as_ref(), as_of, forward).unwrap();
    // Independent reference for ten semiannual payments at a 5.1364698036981%
    // par yield, discounted back 366 days at 5% continuous ACT/360.
    assert_approx_eq(
        par_yield_annuity,
        4.144_516_438_899_058,
        1e-12,
        "par-yield cash annuity",
    );

    let mut isda = base.clone();
    isda.settlement = SettlementType::Cash;
    isda.cash_settlement_method = CashSettlementMethod::IsdaParPar;
    let isda_annuity = isda.annuity(disc.as_ref(), as_of, forward).unwrap();
    assert_approx_eq(isda_annuity, expected_physical, 1e-12, "isda cash annuity");

    let mut zero_coupon = base;
    zero_coupon.settlement = SettlementType::Cash;
    zero_coupon.cash_settlement_method = CashSettlementMethod::ZeroCoupon;
    let zero_coupon_annuity = zero_coupon.annuity(disc.as_ref(), as_of, forward).unwrap();
    let expected_zero_coupon = zero_coupon
        .cash_annuity_zero_coupon(disc.as_ref(), as_of)
        .unwrap();
    assert_approx_eq(
        zero_coupon_annuity,
        expected_zero_coupon,
        1e-12,
        "zero-coupon cash annuity",
    );
}

#[test]
fn test_par_yield_annuity_discounted_from_expiry() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let disc = market.get_discount("USD_OIS").unwrap();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.settlement = SettlementType::Cash;
    swaption.cash_settlement_method = CashSettlementMethod::ParYield;
    let forward = swaption.forward_swap_rate(&market, as_of).unwrap();

    let annuity = swaption.annuity(disc.as_ref(), as_of, forward).unwrap();
    let undiscounted = swaption.cash_annuity_par_yield(forward).unwrap();

    // Positive rates => DF(as_of -> expiry) < 1, so the settled annuity must be
    // strictly below the undiscounted at-expiry cash annuity.
    assert!(
        annuity < undiscounted,
        "ParYield annuity ({annuity}) should be discounted below the at-expiry cash annuity ({undiscounted})"
    );

    // On a flat curve the par-yield approximation is close to the ISDA
    // par/par (true curve) annuity once both are discounted to as_of.
    let isda = swaption.swap_annuity(disc.as_ref(), as_of).unwrap();
    assert_approx_eq(annuity, isda, 0.02, "par yield versus ISDA annuity");
}

#[test]
fn test_zero_coupon_cash_annuity_matches_tenor_times_maturity_df() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let disc = market.get_discount("USD_OIS").unwrap();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.settlement = SettlementType::Cash;
    swaption.cash_settlement_method = CashSettlementMethod::ZeroCoupon;

    // Five fixed-leg years paid on 2030-01-01, discounted from that date
    // to 2024-01-01 at 5% continuous ACT/360.
    let actual = swaption
        .cash_annuity_zero_coupon(disc.as_ref(), as_of)
        .unwrap();
    assert_approx_eq(
        actual,
        3.687_665_005_760_382_4,
        1e-12,
        "zero coupon annuity",
    );
}

#[test]
fn test_forward_swap_rate_single_curve_matches_payment_date_cashflows() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    // The IRS needs the explicit forward curve. Both curves in this market
    // have the same continuous zero rate and ACT/360 clock.
    let expected = equivalent_vanilla_irs_par_rate(&swaption, &market, as_of);
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();

    let forward = swaption.forward_swap_rate(&market, as_of).unwrap();
    assert_approx_eq(forward, expected, 1e-12, "single-curve forward swap rate");
}

#[test]
fn single_curve_swaption_shortcuts_require_the_contractual_projection_index() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
    use finstack_quant_core::market_data::term_structures::OvernightProjection;

    let (as_of, expiry, start, end) = standard_dates();
    let mut swaption = create_standard_payer_swaption(expiry, start, end, 0.05);
    let source = swaption.get_discount_curve_id().clone();
    let mut state = MarketContextState::try_from(&create_flat_market(as_of, 0.05, 0.30)).unwrap();
    state.overnight_projections.insert(
        source.clone(),
        OvernightProjection {
            index_id: "USD-SOFR-OIS".into(),
            projection_curve_id: source.clone(),
        },
    );
    let market = MarketContext::try_from(state).unwrap();
    swaption.underlying_float_leg.forward_curve_id = source;

    // Match the fixing calendar to the weekend-only payment rolls. Otherwise
    // USD holidays move the overnight observations off the schedule boundaries.
    swaption.underlying_float_leg.fixing_calendar_id = Some("weekends_only".into());
    swaption.underlying_fixed_leg.frequency = swaption.underlying_float_leg.frequency;
    swaption.underlying_fixed_leg.day_count = swaption.underlying_float_leg.day_count;
    swaption.underlying_float_leg.compounding =
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swaption.underlying_float_leg.index_id = "USD-FEDFUNDS-OIS".into();
    let error = swaption.forward_swap_rate(&market, as_of).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("contract requires USD-FEDFUNDS-OIS"),
        "{error}"
    );

    swaption.underlying_float_leg.index_id = "USD-SOFR-OIS".into();
    assert_approx_eq(
        swaption.forward_swap_rate(&market, as_of).unwrap(),
        equivalent_vanilla_irs_par_rate(&swaption, &market, as_of),
        1e-12,
        "linked SOFR forward",
    );

    // A semiannual fixed leg against quarterly simple coupons selects the
    // float-schedule shortcut when the source exists only as a discount curve.
    swaption.underlying_fixed_leg.frequency = Tenor::semi_annual();
    swaption.underlying_float_leg.compounding = FloatingLegCompounding::Simple;
    swaption.underlying_float_leg.index_id = "USD-SOFR-3M".into();
    let error = swaption.forward_swap_rate(&market, as_of).unwrap_err();
    assert!(
        error.to_string().contains("contract requires USD-SOFR-3M"),
        "{error}"
    );
}

#[test]
fn test_single_curve_forward_honors_explicit_fixed_leg_payment_cashflows() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.underlying_fixed_leg = FixedLegSpec {
        discount_curve_id: swaption.get_discount_curve_id().clone(),
        rate: Decimal::ZERO,
        frequency: Tenor::annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::ShortFront,
        start: swap_start,
        end: swap_end,

        payment_lag_days: 2,
        end_of_month: false,
    };

    // Price the same delayed payments on the matching explicit forward curve
    // before exercising the discount-only shortcut.
    let expected = equivalent_vanilla_irs_par_rate(&swaption, &market, as_of);
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();

    let forward = swaption
        .forward_swap_rate(&market, as_of)
        .expect("forward swap rate");

    assert_approx_eq(
        forward,
        expected,
        1e-12,
        "single-curve forward should match explicit underlier par rate",
    );
}

/// Hand-computed par-yield annuity for an annual ACT/360 fixed leg.
///
/// The par-yield cash price is a level annuity of `1/m` per period discounted
/// at the swap rate over the leg's `n` payment periods. This leg has five
/// annual periods; its ACT/360 accruals sum to 5.07 years, and treating that
/// year fraction as the period count adds 1.3% of annuity.
#[test]
fn test_par_yield_cash_annuity_counts_schedule_periods() {
    let (_, expiry, swap_start, swap_end) = standard_dates();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.04);
    swaption.settlement = SettlementType::Cash;
    swaption.cash_settlement_method = CashSettlementMethod::ParYield;
    swaption.underlying_fixed_leg.frequency = Tenor::annual();
    swaption.underlying_fixed_leg.day_count = DayCount::Act360;
    let swap_rate = 0.04_f64;

    let actual = swaption.cash_annuity_par_yield(swap_rate).unwrap();
    assert_approx_eq(
        actual,
        4.451_822_331_016_206,
        1e-12,
        "par-yield annuity over five annual periods",
    );
}
