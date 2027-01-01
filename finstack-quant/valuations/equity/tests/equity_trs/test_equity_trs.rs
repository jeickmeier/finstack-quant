//! Comprehensive unit tests for Equity Total Return Swaps.
//!
//! Tests cover instrument creation, validation, pricing, NPV calculations,
//! leg decomposition, and sensitivity to market parameters.

use crate::support::trs::*;
use crate::support::trs_market::*;
use finstack_quant_cashflows::{CashflowProvider, builder::ScheduleParams};
use finstack_quant_core::currency::Currency::*;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, PriceId};
use finstack_quant_valuations_core::instruments::{
    FinancingLegSpec, Instrument, PayReceive, TrsScheduleSpec,
};
use finstack_quant_valuations_equity::EquityUnderlyingParams;
use rust_decimal::Decimal;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

// Construction and Validation Tests

#[test]
fn test_equity_trs_builder_defaults() {
    // Arrange & Act
    let trs = TestEquityTrsBuilder::new().build();

    // Assert
    assert_eq!(trs.id.as_str(), "TEST-EQ-TRS-001");
    assert_eq!(trs.notional.amount(), 10_000_000.0);
    assert_eq!(trs.notional.currency(), USD);
    assert_eq!(trs.side, PayReceive::Receive);
}

#[test]
fn test_equity_trs_builder_custom_params() {
    // Arrange & Act
    let trs = TestEquityTrsBuilder::new()
        .id("CUSTOM-TRS-001")
        .notional(Money::new(5_000_000.0, USD).expect("valid money fixture"))
        .spread_bp(50.0)
        .side(PayReceive::Pay)
        .initial_level(5100.0)
        .build();

    // Assert
    assert_eq!(trs.id.as_str(), "CUSTOM-TRS-001");
    assert_eq!(trs.notional.amount(), 5_000_000.0);
    assert_eq!(trs.financing_leg.spread_bp, Decimal::from(50));
    assert_eq!(trs.side, PayReceive::Pay);
    assert_eq!(trs.initial_level, Some(5100.0));
}

#[test]
fn test_equity_trs_with_no_dividend_yield() {
    // Arrange & Act
    let trs = TestEquityTrsBuilder::new().div_yield_id(None).build();

    // Assert
    assert!(trs.underlying.div_yield_id.is_none());
}

// NPV and Pricing Tests

#[test]
fn test_equity_trs_npv_pay_vs_receive_symmetry() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_receive = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(25.0)
        .build();

    let trs_pay = TestEquityTrsBuilder::new()
        .side(PayReceive::Pay)
        .spread_bp(25.0)
        .build();

    // Act
    let npv_receive = trs_receive.value(&market, as_of).unwrap();
    let npv_pay = trs_pay.value(&market, as_of).unwrap();

    assert_eq!(npv_receive.currency(), USD);
    assert_eq!(npv_pay.currency(), USD);
    assert!(
        npv_receive.amount().is_finite(),
        "Receive PV must be finite"
    );
    assert!(npv_pay.amount().is_finite(), "Pay PV must be finite");

    // Assert - NPVs should be opposite
    approx_eq(
        npv_receive.amount() + npv_pay.amount(),
        0.0,
        1.0, // $1 tolerance
        "Receive and pay TRS NPVs should sum to zero",
    );
}

#[test]
fn completed_period_remains_valued_until_lagged_payment_date() {
    let market = create_market_context();
    let as_of = as_of_date();
    let start = as_of - time::Duration::days(1);
    let end = as_of;
    let mut schedule_params = quarterly_act360();
    schedule_params
        .update(|input| input.payment_lag_days = 2)
        .expect("valid schedule update");
    let schedule = TrsScheduleSpec::from_params(start, end, schedule_params);
    let trs = finstack_quant_valuations_equity::equity_trs::EquityTotalReturnSwap::builder()
        .id("EQ-TRS-UNPAID".into())
        .notional(Money::new(1_000_000.0, USD).expect("valid money fixture"))
        .underlying(
            EquityUnderlyingParams::new("SPX", "SPX-SPOT", USD)
                .with_div_yield_id(PriceId::new("SPX-DIV-YIELD")),
        )
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::ZERO,
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(schedule)
        .side(PayReceive::Receive)
        .dividend_settlement(
            finstack_quant_valuations_equity::equity_trs::TrsDividendSettlement::OnDividendDate,
        )
        .initial_level(4_900.0)
        .build()
        .expect("completed TRS");

    let unpaid = trs.value(&market, as_of).expect("unpaid settlement PV");
    assert_ne!(unpaid.amount(), 0.0);

    let payment_date = trs.schedule.payment_date_for(end).expect("payment date");
    let settled = trs.value(&market, payment_date).expect("settled TRS");
    assert_eq!(settled.amount(), 0.0);
}

#[test]
fn test_equity_trs_pricing_with_different_spreads() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low_spread = TestEquityTrsBuilder::new().spread_bp(10.0).build();

    let trs_high_spread = TestEquityTrsBuilder::new().spread_bp(100.0).build();

    // Act
    let npv_low = trs_low_spread.value(&market, as_of).unwrap();
    let npv_high = trs_high_spread.value(&market, as_of).unwrap();

    // Assert - For receive TR, higher financing spread means lower NPV
    assert!(
        npv_low.amount() > npv_high.amount(),
        "Higher financing spread should reduce NPV for receive TR side"
    );
}

// Leg Decomposition Tests

#[test]
fn test_equity_trs_discrete_dividends_preserve_small_amounts_after_large_amounts() {
    // Arrange
    let as_of = as_of_date();
    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(1.5e16).expect("valid scalar"),
        );

    let mut trs = TestEquityTrsBuilder::new()
        .notional(Money::new(1.0, USD).expect("valid money fixture"))
        .initial_level(1.5e16)
        .build();
    trs.financing_leg.discount_curve_id = CurveId::new("DISC");
    trs.underlying.div_yield_id = None;
    trs.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            d(2025, 1, 10),
            d(2025, 1, 10),
            finstack_quant_core::money::Money::new(
                1e16,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-1",
            d(2025, 1, 11),
            d(2025, 1, 11),
            finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-2",
            d(2025, 1, 12),
            d(2025, 1, 12),
            finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    // Act
    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();

    // Gross dividend pass-through offsets the corresponding ex-dividend price
    // drop; counting both as positive return would double count distributions.
    assert_eq!(tr_pv, Money::new(0.0, USD).expect("valid money fixture"));
}

#[test]
fn test_equity_trs_financing_leg_pv() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().spread_bp(50.0).build();

    // Act
    let fin_pv = trs.pv_financing_leg(&market, as_of).unwrap();

    // Assert
    assert_eq!(fin_pv.currency(), USD);
    assert!(fin_pv.amount().is_finite());
    // Financing leg should have positive PV (we pay)
    assert!(fin_pv.amount() > 0.0);
}

#[test]
fn test_equity_trs_cashflow_provider_emits_financing_flows() {
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().spread_bp(50.0).build();

    let schedule = trs
        .cashflow_schedule(&market, as_of)
        .expect("financing schedule should build");

    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_amount().amount().abs() > 0.0),
        "TRS cashflow provider should emit non-zero financing cashflows"
    );
}

/// Independent USD cashflows and PV for the USD 10m trade at 50 bp.
/// QuantLib 1.43 log-linear projection and discount factors, ACT/360
/// financing. The first term rate runs Jan 6 to Apr 7 on the short
/// front stub. Overnight accrual runs Jan 6 to Apr 2. The start is a Saturday,
/// so the first return period opens at Monday's level: its return is
/// `DF(Jan 6) / DF(Apr 2) - 1`.
#[test]
fn test_equity_trs_cashflow_schedule_and_pv() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding::{CompoundedInArrears, Simple};
    let market = create_market_context();
    let as_of = as_of_date();
    let dates = [d(2025, 4, 2), d(2025, 7, 2), d(2025, 10, 2), d(2026, 1, 2)];
    for (side, compounding, expected_pv, amounts) in [
        (
            PayReceive::Receive,
            Simple,
            -66291.1537424600,
            [
                -14521.6716798221,
                -15986.5402287822,
                -17690.3548186609,
                -18966.9496894658,
            ],
        ),
        // Record 06: overnight spread accrues on contractual A_i (2025-01-04 -> 2025-04-02 = 88/360)
        // rather than the ModifiedFollowing overnight observation window (2025-01-06 -> 2025-04-02 = 86/360).
        // The extra 2/360 of 50bp on $10M is $277.7777777778 undiscounted ($276.4078677715 discounted at DF=0.995068324).
        (
            PayReceive::Receive,
            CompoundedInArrears { lookback_days: 0 },
            -65081.5810139409,
            [
                -13306.1041661419,
                -15986.5402287822,
                -17690.3548186609,
                -18966.9496894658,
            ],
        ),
        (
            PayReceive::Pay,
            Simple,
            66291.1537424600,
            [
                14521.6716798221,
                15986.5402287822,
                17690.3548186609,
                18966.9496894658,
            ],
        ),
        (
            PayReceive::Pay,
            CompoundedInArrears { lookback_days: 0 },
            65081.5810139409,
            [
                13306.1041661419,
                15986.5402287822,
                17690.3548186609,
                18966.9496894658,
            ],
        ),
    ] {
        let mut trs = TestEquityTrsBuilder::new()
            .spread_bp(50.0)
            .side(side)
            .build();
        trs.financing_leg.compounding = compounding;
        let pv = trs.value(&market, as_of).expect("pv").amount();
        approx_eq(pv, expected_pv, 1e-6, "TRS PV");
        let schedule = trs.cashflow_schedule(&market, as_of).expect("schedule");
        let flows = schedule.get_flows();
        assert_eq!(flows.len(), dates.len());
        for ((cf, date), amount) in flows.iter().zip(dates).zip(amounts) {
            assert_eq!(cf.get_date(), date);
            assert_eq!(cf.get_amount().currency(), USD);
            approx_eq(cf.get_amount().amount(), amount, 1e-6, "net TRS payment");
        }
    }
}

#[test]
fn test_equity_trs_npv_equals_legs_difference() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(25.0)
        .build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();
    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();
    let fin_pv = trs.pv_financing_leg(&market, as_of).unwrap();

    assert_eq!(tr_pv.currency(), USD);
    assert!(
        tr_pv.amount().is_finite(),
        "Total return leg PV must be finite"
    );

    // Same independent log-linear curves and schedule, 25 bp spread.
    assert_eq!(npv.currency(), USD);
    assert_eq!(fin_pv.currency(), USD);
    approx_eq(
        tr_pv.amount(),
        197802.962776402,
        TOLERANCE_CENTS,
        "total return",
    );
    approx_eq(
        fin_pv.amount(),
        239202.027156975,
        TOLERANCE_CENTS,
        "financing",
    );
    approx_eq(npv.amount(), -41399.0643805721, TOLERANCE_CENTS, "net PV");
}

#[test]
fn test_equity_trs_financing_leg_increases_with_spread() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low = TestEquityTrsBuilder::new().spread_bp(10.0).build();

    let trs_high = TestEquityTrsBuilder::new().spread_bp(100.0).build();

    // Act
    let pv_low = trs_low.pv_financing_leg(&market, as_of).unwrap();
    let pv_high = trs_high.pv_financing_leg(&market, as_of).unwrap();

    // Assert
    assert!(
        pv_high.amount() > pv_low.amount(),
        "Higher spread should result in higher financing leg PV"
    );
}

// Market Sensitivity Tests

#[test]
fn test_equity_trs_sensitivity_to_spot_price() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    // Create TRS with explicit initial level to lock it in
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .initial_level(5000.0) // Lock initial level
        .build();

    let spot_bumped = 5050.0; // +1% bump

    // Act
    let npv_base = trs.value(&market, as_of).unwrap();

    let market_bumped = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(spot_bumped).expect("valid scalar"),
    );
    let npv_bumped = trs.value(&market_bumped, as_of).unwrap();

    // The first period is struck at 5000 and paid at its end, so its PV is
    // N * (S * exp(-q * t_start) / K - DF_end): linear in spot with slope
    // N * exp(-q * t_start) / K. Later periods are spot-neutral. A 50-point
    // move with N = USD 10m, K = 5000, q = 1.5% and t_start = 4/360
    // (Saturday Jan 4 resets on Monday Jan 6) is
    // 100,000 * exp(-0.015 * 4 / 360) = USD 99,983.33472214507.
    approx_eq(
        npv_bumped.amount() - npv_base.amount(),
        99_983.334_722_145_07,
        TOLERANCE_CENTS,
        "struck forward start moves with spot",
    );
}

#[test]
fn test_equity_trs_sensitivity_to_dividend_yield() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();

    let div_higher = 0.025; // Higher dividend yield

    // Act
    let npv_base = trs.value(&market, as_of).unwrap();

    let market_bumped = market.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(div_higher).expect("valid scalar"),
    );
    let npv_bumped = trs.value(&market_bumped, as_of).unwrap();

    // At zero withholding the change in dividends offsets price carry.
    approx_eq(
        npv_base.amount(),
        -41399.0643805721,
        TOLERANCE_CENTS,
        "base PV",
    );
    approx_eq(
        npv_bumped.amount(),
        -41399.0643805721,
        TOLERANCE_CENTS,
        "higher yield",
    );
}

#[test]
fn test_equity_trs_sensitivity_to_interest_rates() {
    // Arrange
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();

    // Base market
    let market_base = create_market_context();

    // Shifted rates market (higher rates)
    let mut market_shifted = MarketContext::new();
    let disc_shifted =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.990), // Lower DFs = higher rates
                (0.5, 0.980),
                (1.0, 0.960),
                (2.0, 0.920),
                (5.0, 0.800),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    market_shifted = market_shifted
        .insert(disc_shifted)
        .expect("insert market curve");

    let fwd_shifted =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.996225889923667),
                (0.25, 0.992403996566088),
                (0.375, 0.988534980047098),
                (0.5, 0.984619506751733),
                (0.625, 0.980673572044391),
                (0.75, 0.976712928203149),
                (0.875, 0.972737881670257),
                (1.0, 0.96874873899307),
                (1.125, 0.964753343891434),
                (1.25, 0.96075941495148),
                (1.375, 0.956767070654488),
                (1.5, 0.952776428916194),
                (1.625, 0.948787607081793),
                (1.75, 0.944800721920996),
                (1.875, 0.940815889623161),
                (2.0, 0.936833225792477),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    market_shifted = market_shifted
        .insert(fwd_shifted)
        .expect("insert market curve");
    market_shifted = market_shifted.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(5000.0).expect("valid scalar"),
    );
    market_shifted = market_shifted.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(0.015).expect("valid scalar"),
    );

    // Act
    let npv_base = trs.value(&market_base, as_of).unwrap();
    let npv_shifted = trs.value(&market_shifted, as_of).unwrap();

    // Assert - Both legs are affected by rates; net effect depends on dominance
    assert!(npv_base.amount().is_finite());
    assert!(npv_shifted.amount().is_finite());
}

// Initial Level Tests

#[test]
fn test_equity_trs_with_custom_initial_level() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    // TRS starting at different level than current spot
    let trs = TestEquityTrsBuilder::new()
        .initial_level(4800.0) // Below current spot of 5000
        .build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
    assert_eq!(trs.initial_level, Some(4800.0));
}

#[test]
fn test_equity_trs_initial_level_vs_spot() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_default = TestEquityTrsBuilder::new().build(); // Unstruck
    let trs_custom = TestEquityTrsBuilder::new()
        .initial_level(5000.0) // Struck at today's spot
        .build();

    // Act
    let npv_default = trs_default.value(&market, as_of).unwrap();
    let npv_custom = trs_custom.value(&market, as_of).unwrap();

    // Assert - the trade starts on Saturday Jan 4 and first resets on
    // Monday Jan 6, four days after the valuation date. Unstruck, its first period
    // (paid at its end) is worth N * (DF_start - DF_end); struck at spot K it
    // is worth N * (exp(-q * t_start) - DF_end), so the two differ by
    // N * (exp(-q * t_start) - DF_start). With N = USD 10m, q = 1.5%,
    // t_start = 4/360 (schedule ACT/360) and DF_start = 0.995^((4/365)/0.25)
    // (log-linear curve on ACT/365F), that is USD 530.5094381036213.
    approx_eq(
        npv_custom.amount() - npv_default.amount(),
        530.509_438_103_621_3,
        1e-6,
        "struck forward start carries the dividend-adjusted spot from today",
    );
}

// Cashflow Schedule Tests

#[test]
fn test_equity_trs_cashflow_schedule_generation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().tenor_months(12).build();

    // Act
    let flows = trs.get_settlements(&market, as_of, as_of, true).unwrap();

    // Assert
    // Net of both legs: one flow per quarterly payment date
    assert_eq!(flows.len(), 4, "Should have 4 quarterly net cashflows");

    // All flows on or after as_of, in correct currency
    for (date, amount) in &flows {
        assert!(date >= &as_of);
        assert_eq!(amount.currency(), USD);
    }
}

#[test]
fn test_equity_trs_cashflow_schedule_dates_ordered() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let flows = trs.get_settlements(&market, as_of, as_of, true).unwrap();

    // Dates should be non-decreasing (multiple flows on the same date are
    // valid under the signed canonical schedule, e.g. coupon + notional).
    for i in 1..flows.len() {
        assert!(
            flows[i].0 >= flows[i - 1].0,
            "Cashflow dates should be non-decreasing"
        );
    }
}

// Tenor Variation Tests

#[test]
fn test_equity_trs_short_tenor_3_months() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().tenor_months(3).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

#[test]
fn test_equity_trs_medium_tenor_2_years() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().tenor_months(24).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

#[test]
fn test_equity_trs_long_tenor_5_years() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().tenor_months(60).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

// Notional Size Tests

#[test]
fn test_equity_trs_notional_scaling() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_1m = TestEquityTrsBuilder::new()
        .notional(Money::new(1_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_10m = TestEquityTrsBuilder::new()
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let npv_1m = trs_1m.value(&market, as_of).unwrap();
    let npv_10m = trs_10m.value(&market, as_of).unwrap();

    approx_eq(
        npv_1m.amount(),
        -4139.90643805721,
        TOLERANCE_CENTS,
        "USD 1m",
    );
    approx_eq(
        npv_10m.amount(),
        -41399.0643805721,
        TOLERANCE_CENTS,
        "USD 10m",
    );
}

/// Theta across the first financing reset holds the crossed fixings at their
/// as-of projection (exported with the cashflow schedule); the market carries
/// no fixing for the reset window.
#[test]
fn test_equity_trs_theta_across_a_financing_reset() {
    let market = create_market_context();
    let as_of = as_of_date();
    for compounding in [
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        },
    ] {
        let mut trs = TestEquityTrsBuilder::new().initial_level(5000.0).build();
        assert!(trs.schedule.start > as_of);
        trs.financing_leg.compounding = compounding;
        trs.metric_pricing_overrides.theta_period =
            Some(finstack_quant_core::dates::Tenor::parse("1W").expect("tenor"));
        let result = trs
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap_or_else(|err| panic!("{compounding:?} theta across the start reset: {err}"));
        assert!(
            result.get_measures()["theta"].is_finite(),
            "{compounding:?}"
        );
    }
}

/// A TRS starting today with no recorded start level prices its first period
/// as fully future, so its PV does not move with spot. Delta is the
/// derivative of that same PV and must therefore be zero; it must not
/// invent an initial level from spot that the PV never uses.
#[test]
fn delta_matches_pv_when_starting_today_without_an_initial_level() {
    let market = create_market_context();
    let as_of = as_of_date();
    let mut trs = TestEquityTrsBuilder::new().build();
    trs.schedule = TrsScheduleSpec::from_params(as_of, trs.schedule.end, quarterly_act360());
    assert_eq!(trs.initial_level, None);

    let pv_at = |level: f64| {
        let shocked = market.clone().insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(level).expect("valid scalar"),
        );
        trs.value(&shocked, as_of).expect("pv").amount()
    };
    // Identity on production outputs: the PV is the same at two spots.
    assert_eq!(pv_at(4_500.0), pv_at(5_500.0));

    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations_core::metrics::MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("delta");
    assert_eq!(result.get_measures()["delta"], 0.0);

    // An authored trade-date level fixes the strike, so PV and delta both move.
    let mut struck = trs.clone();
    struck.initial_level = Some(5_000.0);
    let struck_delta = struck
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations_core::metrics::MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("struck delta")
        .get_measures()["delta"];
    assert!(struck_delta > 0.0, "struck delta {struck_delta}");
}

/// Receive USD 100,000 of the return struck at 90, with resets scheduled on
/// the 15th and unadjusted financing accruals. Saturday 2025-02-15 is followed
/// by Presidents' Day, so NYSE next trades on Tuesday 2025-02-18. The final
/// boundary, Saturday 2025-11-15, resets on Monday 2025-11-17.
fn weekend_reset_trs() -> finstack_quant_valuations_equity::equity_trs::EquityTotalReturnSwap {
    let mut trs = TestEquityTrsBuilder::new()
        .notional(Money::new(100_000.0, USD).expect("notional"))
        .div_yield_id(None)
        .initial_level(90.0)
        .build();
    let mut params = quarterly_act360();
    params
        .update(|input| input.calendar_id = Some("nyse".into()))
        .expect("valid schedule update");
    trs.schedule = TrsScheduleSpec::from_params(d(2024, 11, 15), d(2025, 11, 15), params);
    trs
}

/// Zero discount rates, so a period is worth its notional times its return.
fn zero_rate_market(as_of: finstack_quant_core::dates::Date, spot: f64) -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("curve"))
        .expect("market")
        .insert_price("SPX-SPOT", MarketScalar::unitless(spot).expect("spot"))
}

#[test]
fn weekend_reset_reads_the_next_trading_day() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let mut trs = weekend_reset_trs();
    let leg =
        |trs: &finstack_quant_valuations_equity::equity_trs::EquityTotalReturnSwap, as_of, spot| {
            trs.pv_total_return_leg(&zero_rate_market(as_of, spot), as_of)
                .map(|pv| pv.amount())
        };

    // On Sunday 16 February the scheduled boundary has passed but the reset
    // has not: the first period is still live, 99 / 90 - 1 = 10%.
    approx_eq(
        leg(&trs, d(2025, 2, 16), 99.0).expect("open first period"),
        10_000.0,
        1e-6,
        "first period stays live to the moved reset",
    );

    // Afterwards the level is owed on the moved date, and the error names it.
    let missing = leg(&trs, d(2025, 3, 3), 102.0).expect_err("reset level is required");
    assert!(missing.to_string().contains("2025-02-18"), "{missing}");
    trs.past_fixings = vec![(d(2025, 2, 15), 100.0)];
    assert!(leg(&trs, d(2025, 3, 3), 102.0).is_err());
    // The second period runs from the 100 observed on the 18th: 102 / 100 - 1.
    trs.past_fixings = vec![(d(2025, 2, 18), 100.0)];
    approx_eq(
        leg(&trs, d(2025, 3, 3), 102.0).expect("second period"),
        2_000.0,
        1e-6,
        "second period opens at the moved reset level",
    );

    // Recorded levels may run to the moved final reset and no further.
    trs.past_fixings = vec![(d(2025, 11, 17), 110.0)];
    trs.validate().expect("final reset date");
    assert_eq!(trs.expiry(), Some(d(2025, 11, 17)));
    trs.past_fixings = vec![(d(2025, 11, 18), 110.0)];
    assert!(trs.validate().is_err());
}

/// With a two-day payment lag the period that reset on Tuesday the 18th pays
/// on Thursday the 20th at the level observed on the 18th.
#[test]
fn lagged_payment_counts_from_the_moved_reset() {
    let mut trs = weekend_reset_trs();
    trs.schedule
        .params
        .update(|input| input.payment_lag_days = 2)
        .expect("valid schedule update");
    trs.past_fixings = vec![(d(2025, 2, 18), 99.0)];
    let leg = |as_of| {
        trs.pv_total_return_leg(&zero_rate_market(as_of, 99.0), as_of)
            .expect("return leg")
            .amount()
    };
    // Fixed 99 / 90 - 1 = 10%, still unpaid; the second period opened at spot.
    approx_eq(leg(d(2025, 2, 19)), 10_000.0, 1e-6, "fixed but unpaid");
    approx_eq(leg(d(2025, 2, 20)), 0.0, 1e-9, "paid");
}

/// A daily schedule over a weekend maps Saturday, Sunday and Monday to one
/// reset. The return from Friday's 100 to Monday's 101 is paid once.
#[test]
fn boundaries_sharing_a_reset_date_pay_one_return() {
    let mut trs = weekend_reset_trs();
    trs.schedule.start = d(2025, 1, 10);
    trs.schedule.end = d(2025, 1, 13);
    trs.schedule
        .params
        .update(|input| input.frequency = finstack_quant_core::dates::Tenor::daily())
        .expect("valid schedule update");
    trs.schedule
        .params
        .update(|input| input.payment_lag_days = 1)
        .expect("valid schedule update");
    trs.initial_level = Some(100.0);
    trs.past_fixings = vec![(d(2025, 1, 13), 101.0)];
    let as_of = d(2025, 1, 13);
    let pv = trs
        .pv_total_return_leg(&zero_rate_market(as_of, 101.0), as_of)
        .expect("one return");
    approx_eq(pv.amount(), 1_000.0, 1e-6, "one weekend return");
}
