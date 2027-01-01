//! Cross-account funding: a fee or interest tier may top up from principal
//! proceeds (`FundingSource::InterestThenPrincipal`), the CLO
//! principal-waterfall convention. The 2026-09-15 audit found the accounts
//! strictly separated by tier type, so a senior coupon shortfall deferred
//! even with ample principal in the deal.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestSpec, DealType, FundingSource, PaymentType, PoolAsset, Recipient,
    StructuredCredit, Tranche, TrancheCashflows, TrancheStructure, Waterfall, WaterfallContext,
    WaterfallTier, execute_waterfall,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Five-class capital structure: ten 10M bullet loans at `pool_rate`, A 60 / B 15 / C 10 /
/// D 5 / E 10 (equity), 20% CPR (ample principal), no defaults.
fn deal_for(
    deal_type: DealType,
    pool_rate: f64,
    a_coupon: f64,
    covers: Option<bool>,
) -> (StructuredCredit, Date) {
    let close = d(2024, 1, 1);
    let maturity = d(2032, 1, 1);
    let mut pool = AssetPool::new("P", deal_type, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            pool_rate,
            maturity,
            DayCount::Act360,
        ));
    }
    let tr = |id: &str, a: f64, b: f64, sen: TrancheSeniority, bal: f64, cpn: f64| {
        Tranche::new(
            id,
            a,
            b,
            sen,
            usd(bal),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(cpn)
                    .expect("exact fixture rate"),
            },
            maturity,
        )
        .expect("tranche")
    };
    let tranches = TrancheStructure::new(vec![
        tr(
            "A",
            0.0,
            60.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            a_coupon,
        ),
        tr(
            "B",
            60.0,
            75.0,
            TrancheSeniority::Mezzanine,
            15_000_000.0,
            0.07,
        ),
        tr(
            "C",
            75.0,
            85.0,
            TrancheSeniority::Mezzanine,
            10_000_000.0,
            0.09,
        ),
        tr(
            "D",
            85.0,
            90.0,
            TrancheSeniority::Subordinated,
            5_000_000.0,
            0.12,
        ),
        tr(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
        ),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        deal_type,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "FUNDING".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.principal_covers_senior_interest = covers;
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    (deal, close)
}

fn simulate(deal: &StructuredCredit, as_of: Date) -> FxHashMap<String, TrancheCashflows> {
    deal.run_simulation(&market(as_of), as_of)
        .map(|run| run.tranches)
        .expect("simulation")
}

fn context(market: &MarketContext) -> WaterfallContext<'_> {
    let interest = usd(606_666.666_666_666_6);
    let principal = usd(5_000_000.0);
    WaterfallContext {
        available_cash: interest.checked_add(principal).expect("valid sum"),
        interest_collections: interest,
        principal_collections: principal,
        payment_date: d(2024, 4, 1),
        accrual_end: d(2024, 4, 1),
        period_start: d(2024, 1, 1),
        valuation_date: d(2024, 1, 1),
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
fn template_funds_senior_coupons_from_principal_only_for_clo_deals() {
    let (clo_deal, _) = deal_for(DealType::Clo, 0.08, 0.05, None);
    let waterfall = clo_deal
        .with_standard_fees()
        .expect("starter fees")
        .create_waterfall()
        .expect("waterfall");
    let funding = |id: &str| {
        waterfall
            .tiers
            .iter()
            .find(|t| t.id == id)
            .unwrap_or_else(|| panic!("tier {id}"))
            .effective_funding()
    };
    assert_eq!(funding("fees"), FundingSource::InterestThenPrincipal);
    assert_eq!(funding("A_interest"), FundingSource::InterestThenPrincipal);
    for junior in ["B_interest", "C_interest", "D_interest"] {
        assert_eq!(
            funding(junior),
            FundingSource::Interest,
            "{junior} is not a senior coupon"
        );
    }
    assert_eq!(funding("principal"), FundingSource::Principal);
    assert_eq!(funding("equity"), FundingSource::Interest);

    let (abs_deal, _) = deal_for(DealType::Abs, 0.08, 0.05, None);
    let waterfall = abs_deal.create_waterfall().expect("waterfall");
    assert!(
        waterfall
            .tiers
            .iter()
            .all(|t| t.effective_funding() == FundingSource::default_for(t.payment_type)),
        "an ABS template keeps every tier on its default account"
    );
}

#[test]
fn interest_then_principal_tier_tops_up_the_senior_coupon_from_principal() {
    let (deal, _) = deal_for(DealType::Clo, 0.08, 0.05, None);
    let market = MarketContext::new();
    // Class A's quarterly coupon is 60M × 5% × 91/360 ≈ 758k; interest
    // collections are 20% short of it while principal is ample.
    let build = |source: Option<FundingSource>| {
        let mut tier = WaterfallTier::new("a_interest", 1, PaymentType::Interest)
            .add_recipient(Recipient::tranche_interest("a_int", "A"));
        if let Some(source) = source {
            tier = tier.funding(source);
        }
        Waterfall::new(Currency::USD)
            .add_tier(tier)
            .add_tier(WaterfallTier::coverage_tests(
                "a_coverage",
                2,
                vec![CoverageTestSpec::ic("A", 1.10)],
            ))
            .add_tier(
                WaterfallTier::new("principal", 3, PaymentType::Principal)
                    .add_recipient(Recipient::tranche_principal("a_prin", "A", None)),
            )
            .validated()
            .expect("waterfall")
    };

    let separate = execute_waterfall(&build(None), &deal.tranches, &deal.pool, context(&market))
        .expect("separate accounts");
    let funded = execute_waterfall(
        &build(Some(FundingSource::InterestThenPrincipal)),
        &deal.tranches,
        &deal.pool,
        context(&market),
    )
    .expect("cross funding");

    // Independently allocated 91-day coupons. A is the sole payee in
    // this waterfall, with USD 606,666.666667 of interest available.
    let recipient =
        finstack_quant_valuations_structured_credit::structured_credit::RecipientType::Tranche(
            "A".into(),
        );
    for (result, coupon, principal, top_up) in [
        (&separate, 606_666.666_667, 5_000_000.0, 0.0),
        (&funded, 758_333.333_333, 4_848_333.333_333, 151_666.666_667),
    ] {
        let record = result
            .payment_records
            .iter()
            .find(|r| r.recipient_id == "a_int")
            .expect("coupon");
        assert!((record.paid_amount.amount() - coupon).abs() < 1e-6);
        let capital = result.principal_distributions().expect("principal");
        assert!((capital[&recipient].amount() - principal).abs() < 1e-6);
        assert!((result.principal_used_for_interest.amount() - top_up).abs() < 1e-6);
        assert!(result.remaining_interest.amount().abs() < 1e-6);
        assert!(result.remaining_cash.amount().abs() < 1e-6);
        let paid = result.distributions().expect("distributions");
        assert!((paid[&recipient].amount() - 5_606_666.666_667).abs() < 1e-6);
    }
    for result in [&separate, &funded] {
        let (id, ratio, passes) = &result.coverage_tests[0];
        assert_eq!(id, "IC_A");
        assert!((ratio.expect("IC ratio") - 0.8).abs() < 1e-12);
        assert!(!passes);
    }
}

#[test]
fn clo_senior_coupon_shortfall_is_funded_from_principal_instead_of_deferring() {
    // Pool interest 100M × 4% is below A's 60M × 8% coupon every period;
    // 20% CPR supplies ample principal.
    let (funded_deal, as_of) = deal_for(DealType::Clo, 0.04, 0.08, None);
    let (separate_deal, _) = deal_for(DealType::Clo, 0.04, 0.08, Some(false));
    let funded = simulate(&funded_deal, as_of);
    let separate = simulate(&separate_deal, as_of);
    let first = d(2024, 4, 1);

    assert!(
        funded["A"].deferred_flows.is_empty(),
        "A's coupon is topped up from principal, got {:?}",
        funded["A"].deferred_flows.first()
    );
    // Offline quarterly schedule at 20% CPR and zero CDR. Interest
    // uses 91 ACT/360 days on USD 100m collateral and a USD 60m note.
    let due = &separate["A"].deferred_flows[0];
    assert_eq!(due.0, first);
    assert!((due.1.amount() - 202_222.222_222).abs() < 1e-6);
    for (flows, interest, principal) in [
        (&funded["A"], 1_213_333.333_333, 5_223_616.877_460),
        (&separate["A"], 1_011_111.111_111, 5_425_839.099_682),
    ] {
        assert_eq!(flows.interest_flows[0].0, first);
        assert_eq!(flows.principal_flows[0].0, first);
        assert!((flows.interest_flows[0].1.amount() - interest).abs() < 1e-6);
        assert!((flows.principal_flows[0].1.amount() - principal).abs() < 1e-6);
    }
    assert!(
        funded["A"].final_balance.amount() < 1.0 && separate["A"].final_balance.amount() < 1.0,
        "A is repaid in full either way"
    );
}
