//! Hedge swaps settled through the waterfall: a balance-guaranteed
//! pay-fixed/receive-float swap turns a fixed-rate pool's interest into
//! floating cash for floating-rate notes, and the swap's net payments rank as
//! fees, so they reduce interest coverage. The 2026-09-15 audit found hedges
//! valued only as an NPV overlay outside the waterfall and the IC test.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{
    DefaultModelSpec, FloatingRateSpec, PrepaymentModelSpec, RecoveryModelSpec,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestSpec, DealType, HedgeSwap, PaymentType, PoolAsset, Recipient,
    StructuredCredit, SwapNotional, SwapPriority, Tranche, TrancheCashflows, TrancheStructure,
    Waterfall, WaterfallContext, WaterfallTier, execute_waterfall,
};
use time::macros::date;

use crate::support::rates::usd_irs_swap;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

const CLOSE: Date = date!(2024 - 01 - 01);
const MATURITY: Date = date!(2032 - 01 - 01);
const INDEX: &str = "USD-SOFR-3M";

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

/// Flat 3% discounting with the SOFR forward curve and fixings at `forward`.
fn market(forward: f64) -> MarketContext {
    let fixings: Vec<(Date, f64)> = (0..25)
        .rev()
        .map(|days| (CLOSE - time::Duration::days(days), forward))
        .collect();
    MarketContext::new()
        .insert(flat_discount("USD-OIS", CLOSE, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(forward, CLOSE, INDEX))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                format!("FIXING:{INDEX}"),
                fixings,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        )
}

fn floating(spread_bp: f64) -> FloatingRateSpec {
    let dec = |value: f64| rust_decimal::Decimal::try_from(value).expect("decimal");
    FloatingRateSpec {
        index_id: INDEX.into(),
        forward_curve_id: Some(CurveId::new(INDEX)),
        spread_bp: dec(spread_bp),
        gearing: dec(1.0),
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    }
}

/// Auto ABS: ten 10M fixed-rate loans at 5%, an 80M floating senior note at
/// SOFR + 150 bp and 20M of equity; no prepayments or defaults.
fn abs(hedged: bool) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Auto, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.05,
            MATURITY,
            DayCount::Act360,
        ));
    }
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            80.0,
            TrancheSeniority::Senior,
            usd(80_000_000.0),
            RateSpec::Floating(floating(150.0)),
            MATURITY,
        )
        .expect("senior"),
        Tranche::new(
            "E",
            80.0,
            100.0,
            TrancheSeniority::Equity,
            usd(20_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            MATURITY,
        )
        .expect("equity"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-HEDGE".into(),
            pool,
            tranches,
            closing_date: CLOSE,
            maturity: MATURITY,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    if hedged {
        // Pay 4% fixed, receive SOFR, monthly on both legs (the ABS pays
        // monthly), on the senior par.
        let mut swap = usd_irs_swap(
            InstrumentId::new("HEDGE-A"),
            usd(80_000_000.0),
            0.04,
            CLOSE,
            MATURITY,
            PayReceive::Pay,
        )
        .expect("swap");
        swap.fixed_leg.frequency = Tenor::monthly();
        swap.float_leg.frequency = Tenor::monthly();
        deal.hedge_swaps.push(HedgeSwap {
            notional: SwapNotional::TranchePar("A".into()),
            ..HedgeSwap::new(swap)
        });
    }
    deal
}

fn simulate(deal: &StructuredCredit, forward: f64) -> FxHashMap<String, TrancheCashflows> {
    deal.run_simulation(&market(forward), CLOSE)
        .map(|run| run.tranches)
        .expect("simulation")
}

#[test]
fn balance_guaranteed_swap_keeps_the_floating_senior_note_current_under_a_rate_shock() {
    // Base curve: SOFR 4%, A owes 5.5% on 80M (4.4M/yr) against 5M/yr of pool
    // interest, so A is current with or without the swap.
    let base_unhedged = simulate(&abs(false), 0.04);
    let base_hedged = simulate(&abs(true), 0.04);
    for run in [&base_unhedged, &base_hedged] {
        assert!(
            run["A"].deferred_flows.is_empty(),
            "A is current on the base curve, got {:?}",
            run["A"].deferred_flows.first()
        );
    }

    // +200 bp: A owes 7.5% (6M/yr) against 5M/yr of fixed pool interest.
    let shocked_unhedged = simulate(&abs(false), 0.06);
    let shocked_hedged = simulate(&abs(true), 0.06);
    assert!(
        !shocked_unhedged["A"].deferred_flows.is_empty(),
        "without the swap the fixed-rate pool cannot cover the floating coupon"
    );
    assert!(
        shocked_hedged["A"].deferred_flows.is_empty(),
        "the swap's 2% receipt on the senior par tops up interest proceeds, got {:?}",
        shocked_hedged["A"].deferred_flows.first()
    );
    // The underlying SOFR tenor runs 91 ACT/360 days. The first note
    // coupon covers 31 days on USD 80m, including the 150 bp spread.
    let first = date!(2024 - 02 - 01);
    for (run, expected) in [
        (&base_unhedged, 378_904.147_318_462),
        (&base_hedged, 378_904.147_318_462),
        (&shocked_hedged, 516_700.942_061_411),
    ] {
        assert_eq!(run["A"].interest_flows[0].0, first);
        assert!((run["A"].interest_flows[0].1.amount() - expected).abs() < 1e-6);
    }
    // Monthly ACT/360 coupons through January 2032 with a two-day
    // settlement lag and three-month tenor on each SOFR projection.
    assert!((shocked_hedged["A"].total_interest.amount() - 48_705_023.366_703_96).abs() < 1e-6);
    assert!((base_hedged["A"].total_interest.amount() - 35_715_569.539_493_79).abs() < 1e-6);
}

fn ic_context(market: &MarketContext) -> WaterfallContext<'_> {
    WaterfallContext {
        available_cash: usd(1_500_000.0),
        interest_collections: usd(1_500_000.0),
        principal_collections: usd(0.0),
        payment_date: date!(2024 - 04 - 01),
        accrual_end: date!(2024 - 04 - 01),
        period_start: CLOSE,
        valuation_date: CLOSE,
        pool_balance: usd(100_000_000.0),
        market,
        tranche_balances: None,
        opening_tranche_balances: None,
        asset_balances: None,
        live_collateral: None,
        special_serviced: None,
        deferred_interest: None,
        reserve_balance: usd(0.0),
        restricted_cash: usd(0.0),
        defaulted_collateral_value: usd(0.0),
        recovery_proceeds: usd(0.0),
        floating_rate_shift: 0.0,
        equity_history: None,
        prior_breach_states: None,
    }
}

#[test]
fn swap_payments_rank_as_fees_and_tighten_the_ic_test() {
    let deal = abs(false);
    let market = market(0.04);
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("fees", 1, PaymentType::Fee)
                .add_recipient(Recipient::fixed_fee("trustee", "Trustee", usd(50_000.0))),
        )
        .add_tier(
            WaterfallTier::new("a_interest", 2, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("a_int", "A")),
        )
        .add_tier(WaterfallTier::coverage_tests(
            "a_coverage",
            3,
            vec![CoverageTestSpec::ic("A", 1.20)],
        ))
        .add_tier(
            WaterfallTier::new("principal", 4, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("a_prin", "A", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 5, PaymentType::Residual).add_recipient(Recipient::new(
                "equity_dist",
                finstack_quant_valuations_structured_credit::structured_credit::RecipientType::Equity,
                finstack_quant_valuations_structured_credit::structured_credit::PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("waterfall");
    let mut with_swap = waterfall.clone();
    with_swap.insert_hedge_payment(
        Recipient::fixed_fee("swap_1", "SwapCounterparty", usd(200_000.0)),
        SwapPriority::SeniorFee,
    );
    assert_eq!(
        with_swap.tiers[0].recipients.len(),
        2,
        "a senior swap payment joins the leading fee tier"
    );
    let mut junior = waterfall.clone();
    junior.insert_hedge_payment(
        Recipient::fixed_fee("swap_1", "SwapCounterparty", usd(200_000.0)),
        SwapPriority::JuniorFee,
    );
    let ids: Vec<&str> = junior.tiers.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "fees",
            "a_interest",
            "a_coverage",
            "junior_hedge_fees",
            "principal",
            "equity"
        ],
        "a junior swap payment opens a fee tier after the coupons, ahead of principal"
    );
    let priorities: Vec<_> = junior.tiers.iter().map(|t| t.priority).collect();
    assert_eq!(priorities, [1, 2, 3, 4, 5, 6]);
    let without = execute_waterfall(&waterfall, &deal.tranches, &deal.pool, ic_context(&market))
        .expect("without swap");
    let with = execute_waterfall(&with_swap, &deal.tranches, &deal.pool, ic_context(&market))
        .expect("with swap");
    let ic = |result: &finstack_quant_valuations_structured_credit::structured_credit::WaterfallDistribution| {
        result
            .coverage_tests
            .iter()
            .find(|(id, _, _)| id == "IC_A")
            .and_then(|(_, ratio, _)| *ratio)
            .expect("IC_A")
    };
    // USD 1.45m or USD 1.25m of collections on a USD 1,112,267.013096
    // coupon. Project the first 91-day SOFR rate from a 4% simple quarter.
    assert!((ic(&without) - 1.303_643_803_985_295).abs() < 1e-9);
    assert!((ic(&with) - 1.123_830_865_504_564).abs() < 1e-9);
}

#[test]
fn realized_excess_spread_includes_hedge_receipts_and_matches_pay_side() {
    // Period 2 (2024-02-01 to 2024-03-01, 29 leap-year days, no NYSE holidays)
    // isolates the realized excess spread without start-date holiday rolls.
    // The 80M balance-guaranteed swap pays 4% fixed (30/360 = 30/360) and
    // receives SOFR (ACT/360 = 29/360), canceling the floating index on the
    // 80M senior note (SOFR + 150 bp, ACT/360 = 29/360).
    //
    // Independent hand derivation on the 100M 5% ACT/360 pool:
    //   pool interest = 100,000,000 * 0.05  * 29 / 360 = 402,777.777778
    //   note spread   =  80,000,000 * 0.015 * 29 / 360 =  96,666.666667
    //   swap fixed    =  80,000,000 * 0.04  * 30 / 360 = 266,666.666667
    //   net excess    = 39,444.444444 -> * 12 / 100M   = 71 / 15000 = 0.004733333333...
    const EXPECTED_ANNUALIZED_EXCESS_SPREAD: f64 = 0.004_733_333_333_333_333;

    let deal = abs(true);
    let receive_run = deal
        .run_simulation(&market(0.06), CLOSE)
        .expect("SOFR 6% hedged simulation (net receipt)");
    let pay_run = deal
        .run_simulation(&market(0.02), CLOSE)
        .expect("SOFR 2% hedged simulation (net payment)");
    let pay_date = date!(2024 - 03 - 01);

    let receive_period = receive_run
        .diagnostics
        .periods
        .iter()
        .find(|p| p.payment_date == pay_date)
        .expect("2024-03-01 diagnostics (receive)");
    let pay_period = pay_run
        .diagnostics
        .periods
        .iter()
        .find(|p| p.payment_date == pay_date)
        .expect("2024-03-01 diagnostics (pay)");

    // Prior to M3-CR5, omitting hedge_flows.receipts turned the SOFR 6% case
    // negative (~ -0.0097) instead of matching the 47.3 bp synthetic spread.
    assert!(
        (receive_period.excess_spread - EXPECTED_ANNUALIZED_EXCESS_SPREAD).abs() < 1e-6,
        "receive-side excess_spread={}, expected={EXPECTED_ANNUALIZED_EXCESS_SPREAD}",
        receive_period.excess_spread
    );
    assert!(
        (pay_period.excess_spread - EXPECTED_ANNUALIZED_EXCESS_SPREAD).abs() < 1e-6,
        "pay-side excess_spread={}, expected={EXPECTED_ANNUALIZED_EXCESS_SPREAD}",
        pay_period.excess_spread
    );
}
