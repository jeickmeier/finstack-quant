//! Property-based tests for waterfall engine.
//!
//! These tests verify invariants that should hold for ANY valid waterfall execution,
//! regardless of the specific configuration or input values.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::WaterfallContext;
use finstack_quant_valuations_structured_credit::structured_credit::WaterfallDistribution;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AllocationMode, AssetPool, CoverageTestSpec, DealType, PaymentCalculation, PaymentType,
    PoolAsset, Recipient, RecipientType, Tranche, TrancheStructure, Waterfall, WaterfallTier,
};
use time::macros::date;

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// All cash here is interest collected for the October-to-January period.
/// Principal is deliberately zero, including in the OC diversion case.
fn run_waterfall(waterfall: &Waterfall, interest: i64) -> WaterfallDistribution {
    let currency = Currency::USD;
    let market = MarketContext::new();
    let mut pool = AssetPool::new("TEST", DealType::Clo, currency);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "LOAN",
        usd(100_000_000),
        0.06,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::DayCount::Act360,
    ));
    let tranche = Tranche::new(
        "TEST_TRANCHE",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(100_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        date!(2030 - 01 - 01),
    )
    .expect("tranche");
    let tranches = TrancheStructure::new(vec![tranche]).expect("tranches");
    let context = WaterfallContext {
        available_cash: usd(interest),
        interest_collections: usd(interest),
        principal_collections: usd(0),
        payment_date: date!(2024 - 01 - 01),
        accrual_end: date!(2024 - 01 - 01),
        period_start: date!(2023 - 10 - 01),
        valuation_date: date!(2023 - 10 - 01),
        pool_balance: usd(100_000_000),
        market: &market,
        tranche_balances: None,
        opening_tranche_balances: None,
        asset_balances: None,
        live_collateral: None,
        special_serviced: None,
        deferred_interest: None,
        reserve_balance: usd(0),
        restricted_cash: usd(0),
        defaulted_collateral_value: usd(0),
        recovery_proceeds: usd(0),
        floating_rate_shift: 0.0,
        equity_history: None,
        prior_breach_states: None,
    };
    finstack_quant_valuations_structured_credit::structured_credit::execute_waterfall(
        waterfall, &tranches, &pool, context,
    )
    .expect("waterfall execution")
}

fn fee(id: &str, amount: i64) -> Recipient {
    Recipient::new(
        id,
        RecipientType::ServiceProvider(id.into()),
        PaymentCalculation::FixedAmount {
            amount: usd(amount),
            rounding: None,
        },
    )
}

#[test]
fn property_cash_conservation() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("fee", 1, PaymentType::Fee).add_recipient(fee("trustee", 1_000)),
        )
        .add_tier(
            WaterfallTier::new("equity", 2, PaymentType::Residual).add_recipient(Recipient::new(
                "residual",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("waterfall");
    // Hand allocations after the fixed USD 1,000 trustee fee.
    for (available, equity) in [
        (1_000, 0),
        (10_000, 9_000),
        (100_000, 99_000),
        (1_000_000, 999_000),
        (10_000_000, 9_999_000),
    ] {
        let result = run_waterfall(&wf, available);
        assert_eq!(
            result.tier_allocations,
            vec![("fee".into(), usd(1_000)), ("equity".into(), usd(equity))]
        );
        assert_eq!(result.remaining_cash, usd(0));
    }
}

#[test]
fn property_non_negative_distributions() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("fee", 1, PaymentType::Fee).add_recipient(fee("trustee", 10_000)),
        )
        .validated()
        .expect("waterfall");
    let result = run_waterfall(&wf, 5_000);
    assert_eq!(result.tier_allocations, vec![("fee".into(), usd(5_000))]);
    let distributions = result.distributions().expect("distributions");
    assert_eq!(distributions.len(), 1);
    assert_eq!(
        distributions[&RecipientType::ServiceProvider("trustee".into())],
        usd(5_000)
    );
    assert_eq!(result.remaining_cash, usd(0));
}

#[test]
fn property_priority_ordering() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("senior", 1, PaymentType::Fee)
                .add_recipient(fee("trustee", 100_000)),
        )
        .add_tier(
            WaterfallTier::new("junior", 2, PaymentType::Fee).add_recipient(fee("manager", 50_000)),
        )
        .validated()
        .expect("waterfall");
    let result = run_waterfall(&wf, 75_000);
    assert_eq!(
        result.tier_allocations,
        vec![("senior".into(), usd(75_000)), ("junior".into(), usd(0))]
    );
}

#[test]
fn property_pro_rata_weight_distribution() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("services", 1, PaymentType::Fee)
                .allocation_mode(AllocationMode::ProRata)
                .add_recipient(Recipient {
                    weight: Some(0.60),
                    ..fee("Provider1", 100_000)
                })
                .add_recipient(Recipient {
                    weight: Some(0.40),
                    ..fee("Provider2", 100_000)
                }),
        )
        .validated()
        .expect("waterfall");
    let result = run_waterfall(&wf, 150_000);
    let distributions = result.distributions().expect("distributions");
    assert_eq!(
        distributions[&RecipientType::ServiceProvider("Provider1".into())],
        usd(90_000)
    );
    assert_eq!(
        distributions[&RecipientType::ServiceProvider("Provider2".into())],
        usd(60_000)
    );
}

#[test]
fn property_shortfall_computation() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("fee", 1, PaymentType::Fee).add_recipient(fee("trustee", 100_000)),
        )
        .validated()
        .expect("waterfall");
    for (available, paid, shortfall, remaining) in
        [(200_000, 100_000, 0, 100_000), (50_000, 50_000, 50_000, 0)]
    {
        let result = run_waterfall(&wf, available);
        assert_eq!(result.payment_records.len(), 1);
        let record = &result.payment_records[0];
        assert_eq!(record.requested_amount, usd(100_000));
        assert_eq!(record.paid_amount, usd(paid));
        assert_eq!(record.shortfall, usd(shortfall));
        assert_eq!(result.remaining_cash, usd(remaining));
    }
}

#[test]
fn property_tier_count_consistency() {
    let mut builder = Waterfall::new(Currency::USD);
    for i in 1..=5 {
        builder = builder.add_tier(
            WaterfallTier::new(format!("tier{i}"), i, PaymentType::Fee)
                .add_recipient(fee(&format!("provider{i}"), 10_000)),
        );
    }
    let wf = builder.validated().expect("waterfall");
    let result = run_waterfall(&wf, 15_000);
    assert_eq!(
        result.tier_allocations,
        vec![
            ("tier1".into(), usd(10_000)),
            ("tier2".into(), usd(5_000)),
            ("tier3".into(), usd(0)),
            ("tier4".into(), usd(0)),
            ("tier5".into(), usd(0))
        ]
    );
}

#[test]
fn property_diversion_tracking() {
    // Par collateral of USD 100m on USD 100m notes breaches 125% OC.
    let wf = Waterfall::new(Currency::USD)
        .add_tier(WaterfallTier::coverage_tests(
            "coverage",
            1,
            vec![CoverageTestSpec::oc("TEST_TRANCHE", 1.25)],
        ))
        .add_tier(
            WaterfallTier::new("paydown", 2, PaymentType::Principal).add_recipient(
                Recipient::tranche_principal("principal", "TEST_TRANCHE", None),
            ),
        )
        .validated()
        .expect("waterfall");
    let result = run_waterfall(&wf, 1_000_000);
    assert_eq!(
        result.coverage_tests,
        vec![("OC_TEST_TRANCHE".into(), Some(1.0), false)]
    );
    assert!(result.had_diversions);
    assert_eq!(result.diverted_cash, usd(1_000_000));
    assert_eq!(result.diverted_amounts.len(), 1);
    assert_eq!(result.diverted_amounts[0].target_tranche, "principal");
    assert_eq!(result.diverted_amounts[0].amount, usd(1_000_000));
    // Record 11 item 2: diverted tier pays 1M and regular empty principal tier
    // emits an explicit zero-paid row for the unfunded recipient.
    assert_eq!(result.payment_records.len(), 2);
    assert!(result.payment_records[0].diverted);
    assert_eq!(result.payment_records[1].paid_amount, usd(0));
    assert_eq!(result.remaining_cash, usd(0));
}

#[test]
fn property_monotonic_tier_allocation() {
    let wf = Waterfall::new(Currency::USD)
        .add_tier(WaterfallTier::new("first", 1, PaymentType::Fee).add_recipient(fee("a", 50_000)))
        .add_tier(WaterfallTier::new("second", 2, PaymentType::Fee).add_recipient(fee("b", 50_000)))
        .add_tier(WaterfallTier::new("third", 3, PaymentType::Fee).add_recipient(fee("c", 50_000)))
        .validated()
        .expect("waterfall");
    let result = run_waterfall(&wf, 100_000);
    assert_eq!(
        result.tier_allocations,
        vec![
            ("first".into(), usd(50_000)),
            ("second".into(), usd(50_000)),
            ("third".into(), usd(0))
        ]
    );
}
