//! Regression baseline for the 2026-09-17 structured-credit analyst audit
//! (plan `2026-09-17-structured-credit-analyst-remediation.md`, Task 0).
//!
//! Every test asserts the economically correct behaviour the audit expected.
//! Fixture conventions: flat 5% continuously
//! compounded USD-OIS curve, `with_calendar_id("nyse")`, fees `None`,
//! `constant_cpr(0)`, `constant_cdr(0)`, `RecoveryModelSpec::constant(0.40, 0).unwrap()`
//! unless a test says otherwise.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::{MetricId, ShockBasis};
use finstack_quant_valuations_core::results::structured_credit::{
    StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AllocationMode, AssetPool, AssetType, CallAssumption, CardPortfolioSpec,
    ControlledAccumulationSpec, CoverageRules, CoverageTestSpec, DealType, LiquidationSpec,
    PaymentCalculation, PaymentType, PoolAsset, Recipient, RecipientType, ReinvestmentCriteria,
    ReinvestmentPeriod, StepDownSpec, StepDownTrigger, StructuredCredit, StructuredCreditTranche,
    Tranche, TrancheStructure, Waterfall, WaterfallContext, WaterfallRules, WaterfallTier,
    execute_waterfall, tranche_metrics,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(base: Date) -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", base, 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn tranche(
    id: &str,
    attachment: f64,
    detachment: f64,
    seniority: TrancheSeniority,
    balance: f64,
    coupon: f64,
    maturity: Date,
) -> Tranche {
    Tranche::new(
        id,
        attachment,
        detachment,
        seniority,
        usd(balance),
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(coupon).expect("exact fixture rate"),
        },
        maturity,
    )
    .expect("tranche")
}

fn quiet(mut deal: StructuredCredit, cpr: f64) -> StructuredCredit {
    deal.fees = None;
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
    deal.with_calendar_id("nyse")
}

fn flows_on(flows: &[(Date, Money)], date: Date) -> f64 {
    let dated: Vec<_> = flows
        .iter()
        .copied()
        .filter(|(dt, _)| *dt == date)
        .collect();
    finstack_quant_cashflows::aggregation::cash_total(&dated, Currency::USD)
        .expect("USD distributions")
        .amount()
}

/// P1: a deal-scope call realises the collateral's stub interest for the
/// period ending on the call date.
#[test]
fn p1_deal_call_proceeds_include_final_stub_collateral_interest() {
    let close = d(2024, 1, 1);
    let legal = d(2034, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.08,
        legal,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            90_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "EQ",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "P1".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.call_assumption = Some(CallAssumption::new(d(2026, 1, 1), 100.0));
    deal.liquidation_price_pct = Some(100.0);

    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    let a = &results["A"];
    let eq = &results["EQ"];
    let call_date = d(2026, 1, 2);
    // The call is paid on January 2, but the contractual quarter ends January 1.
    // Offline USD distribution of a 92-day Act/360 stub. The 5% senior
    // coupon has priority over the residual on the 8% collateral.
    let paid_a = flows_on(&a.cashflows, call_date);
    let paid_eq = flows_on(&eq.cashflows, call_date);
    assert!((paid_a - 91_150_000.0).abs() < 1.0);
    assert!((paid_eq - 10_894_444.444_444_444).abs() < 1.0);
}

fn seasoned_abs(
    current_pool: f64,
    [senior, subordinate, equity]: [f64; 3],
    cum_prepay: f64,
    cum_defaults: f64,
    cum_recoveries: f64,
    cpr: f64,
) -> (StructuredCredit, Date) {
    let close = d(2024, 1, 1);
    let legal = d(2027, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(current_pool),
        0.06,
        legal,
        DayCount::Act360,
    ));
    pool.cumulative_prepayments = usd(cum_prepay);
    pool.cumulative_defaults = usd(cum_defaults);
    pool.cumulative_recoveries = usd(cum_recoveries);
    let tranches = TrancheStructure::new(vec![
        tranche(
            "SR",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            senior,
            0.05,
            legal,
        ),
        tranche(
            "SUB",
            4.0,
            20.0,
            TrancheSeniority::Subordinated,
            subordinate,
            0.07,
            legal,
        ),
        tranche("EQ", 0.0, 4.0, TrancheSeniority::Equity, equity, 0.0, legal),
    ])
    .expect("structure");
    let deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "P2".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        cpr,
    );
    (deal, close)
}

/// P2a: cumulative-loss triggers are a fraction of the ORIGINAL pool. A
/// seasoned 100M pool at factor 0.5 with 1.8% lifetime loss passes a 3%
/// step-down trigger.
#[test]
fn p2a_step_down_loss_trigger_uses_original_pool_balance() {
    let (mut deal, close) = seasoned_abs(
        50_000_000.0,
        [40_000_000.0, 8_000_000.0, 2_000_000.0],
        50_000_000.0,
        3_000_000.0,
        1_200_000.0,
        0.20,
    );
    deal.waterfall_rules = Some(WaterfallRules {
        step_down: Some(StepDownSpec {
            step_down_date: close,
            triggers: vec![StepDownTrigger::MaxCumulativeLoss(0.03)],
        }),
        ..Default::default()
    });
    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    let sub = &results["SUB"];
    let first_date = sub
        .cashflows
        .first()
        .map(|(dt, _)| *dt)
        .expect("first date");
    let sub_principal = flows_on(&sub.principal_flows, first_date);
    let sr_principal = flows_on(&results["SR"].principal_flows, first_date);
    assert!(
        sub_principal > 0.0,
        "step-down should pay SUB pro-rata on {first_date}; SUB {sub_principal:.0}, SR {sr_principal:.0}"
    );
}

/// P2b: the clean-up call factor is current over ORIGINAL balance; a pool at
/// factor 0.08 is cleaned up on the first payment date under a 10% threshold.
#[test]
fn p2b_cleanup_call_factor_uses_original_pool_balance() {
    let (mut deal, close) = seasoned_abs(
        8_000_000.0,
        [6_400_000.0, 1_280_000.0, 320_000.0],
        92_000_000.0,
        0.0,
        0.0,
        0.0,
    );
    deal.cleanup_call_decimal = Some(0.10);
    deal.liquidation_price_pct = Some(100.0);
    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    let sr = &results["SR"];
    let first_date = sr.cashflows.first().map(|(dt, _)| *dt).expect("first date");
    let sr_principal = flows_on(&sr.principal_flows, first_date);
    assert!(
        (sr_principal - 6_400_000.0).abs() < 1.0,
        "the deal should be cleaned up on {first_date}: SR principal {sr_principal:.0}, \
         payment dates {}",
        sr.cashflows.len()
    );
}

/// P3: a `CommercialMortgage` with a 30-year amortization term and a 10-year
/// maturity leaves a balloon; without the term it fully amortizes.
#[test]
fn p3_commercial_mortgage_amortization_term_produces_the_balloon() {
    let close = d(2024, 1, 1);
    let legal = d(2034, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Cmbs, Currency::USD);
    let mut loan =
        PoolAsset::fixed_rate_bond("L", usd(10_000_000.0), 0.06, legal, DayCount::Thirty360);
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.amortization_term_months = Some(360);
    pool.assets.push(loan);
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            9_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            1_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "P3".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    let run = deal.run_simulation(&market(close), close).expect("run");
    let last = run.diagnostics.periods.last().expect("periods");
    assert!(
        (last.principal_collections.amount() - 8_386_595.0).abs() < 1_000.0,
        "balloon on {}: {:.0}",
        last.payment_date,
        last.principal_collections.amount()
    );
}

/// P5: an OC cure paid from interest does not leave the numerator, so the
/// paydown that restores the ratio is `D − N/r`.
#[test]
fn p5_oc_cure_is_sized_for_an_interest_funded_paydown() {
    let legal = d(2031, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(118_000_000.0),
        0.08,
        legal,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::from_balances(vec![
        tranche(
            "A",
            23.08,
            100.0,
            TrancheSeniority::Senior,
            100_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "B",
            0.0,
            23.08,
            TrancheSeniority::Subordinated,
            30_000_000.0,
            0.08,
            legal,
        ),
    ])
    .expect("structure");
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("interest", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("a_int", "A"))
                .add_recipient(Recipient::tranche_interest("b_int", "B")),
        )
        .add_tier(WaterfallTier::coverage_tests(
            "coverage",
            2,
            vec![CoverageTestSpec::oc("A", 1.20)],
        ))
        .add_tier(
            WaterfallTier::new("principal", 3, PaymentType::Principal)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_principal("a_prin", "A", None))
                .add_recipient(Recipient::tranche_principal("b_prin", "B", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(Recipient::new(
                "eq",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("waterfall");
    let market = MarketContext::new();
    let result = execute_waterfall(
        &waterfall,
        &tranches,
        &pool,
        WaterfallContext {
            available_cash: usd(25_000_000.0),
            interest_collections: usd(25_000_000.0),
            principal_collections: usd(0.0),
            payment_date: d(2024, 4, 1),
            accrual_end: d(2024, 4, 1),
            period_start: d(2024, 1, 1),
            valuation_date: d(2024, 1, 1),
            pool_balance: usd(118_000_000.0),
            market: &market,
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
        },
    )
    .expect("waterfall execution");
    let correct = 1_666_666.666_666_666_7;
    let diverted = result.diverted_cash.amount();
    assert!(
        (diverted - correct).abs() < 1.0,
        "diverted {diverted:.0} vs the interest-funded cure {correct:.0}"
    );
}

/// P6: `CoverageRules::clo_standard()` carries performing collateral at par
/// whatever its rating.
#[test]
fn p6_clo_standard_rules_carry_performing_collateral_at_par() {
    let close = d(2024, 1, 1);
    let legal = d(2030, 1, 1);
    let ratio_for = |rating: CreditRating| {
        let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
        for i in 0..10 {
            pool.assets.push(
                PoolAsset::fixed_rate_bond(
                    format!("L{i}"),
                    usd(10_000_000.0),
                    0.08,
                    legal,
                    DayCount::Act360,
                )
                .with_rating(rating),
            );
        }
        let tranches = TrancheStructure::new(vec![
            tranche(
                "A",
                50.0,
                100.0,
                TrancheSeniority::Senior,
                50_000_000.0,
                0.05,
                legal,
            ),
            tranche(
                "EQ",
                0.0,
                50.0,
                TrancheSeniority::Equity,
                50_000_000.0,
                0.0,
                legal,
            ),
        ])
        .expect("structure");
        let mut deal = StructuredCredit {
            coverage_triggers: vec![CoverageTestSpec::oc("A", 1.10)],
            ..quiet(
                StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "P6".into(), pool, tranches, closing_date: close, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None })
                    .expect("valid structured-credit dates"),
                0.0,
            )
        };
        deal.coverage_rules = Some(CoverageRules::clo_standard());
        let run = deal.run_simulation(&market(close), close).expect("run");
        run.diagnostics.periods[0].coverage_tests[0]
            .ratio
            .expect("notes outstanding")
    };
    let b = ratio_for(CreditRating::B);
    let b_minus = ratio_for(CreditRating::BMinus);
    assert!(
        (b - 2.0).abs() < 1e-6 && (b_minus - 2.0).abs() < 1e-6,
        "par OC should be 2.00; clo_standard gives B => {b:.4}, B- => {b_minus:.4}"
    );
}

/// P7: tranche-level bump metrics are per tranche and sum to the deal;
/// Severity01 stays live under a recovery override.
#[test]
fn p7_tranche_bump_metrics_are_per_tranche_and_severity01_is_live() {
    let close = d(2024, 1, 1);
    let legal = d(2030, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.08,
        legal,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            90_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "P7".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    let mkt = market(close);
    let a =
        tranche_metrics(&deal, "A", &mkt, close, None, &[MetricId::Default01]).expect("A metrics");
    let eq = tranche_metrics(&deal, "EQ", &mkt, close, None, &[MetricId::Default01])
        .expect("EQ metrics");
    let whole = deal
        .price_with_metrics(
            &mkt,
            close,
            &[MetricId::Default01],
            PricingOptions::default(),
        )
        .expect("deal metrics");
    let a01 = a.metrics[&MetricId::Default01];
    let eq01 = eq.metrics[&MetricId::Default01];
    let deal01 = whole.metric(MetricId::Default01).expect("deal Default01");
    // Independent 24-quarter projection, ACT/360 on contractual dates,
    // NYSE Following payments discounted at 5% continuous ACT/365F. Uniform
    // quarterly defaults earn half a coupon and immediately recover 40%.
    // Values are USD per 1 bp central CDR move, rounded to cents.
    assert!((a01 - (-20_645.48)).abs() < 0.01);
    assert!((eq01 - (-7_829.72)).abs() < 0.01);
    assert!((deal01 - (-28_475.20)).abs() < 0.01);
    // At 1% CDR the lifetime loss stays inside the 10M equity, so the
    // senior's sensitivity is a small fraction of equity's.
    let mut mild = deal.clone();
    mild.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.01).expect("valid model");
    let a_mild = tranche_metrics(&mild, "A", &mkt, close, None, &[MetricId::Default01])
        .expect("A metrics")
        .metrics[&MetricId::Default01];
    let eq_mild = tranche_metrics(&mild, "EQ", &mkt, close, None, &[MetricId::Default01])
        .expect("EQ metrics")
        .metrics[&MetricId::Default01];
    assert!((a_mild - (-19.82)).abs() < 0.01);
    assert!((eq_mild - (-34_163.28)).abs() < 0.01);

    // The same ledger with immediate recoveries at 39% and 41%.
    let sev = deal
        .price_with_metrics(
            &mkt,
            close,
            &[MetricId::Severity01, MetricId::Recovery01],
            PricingOptions::default(),
        )
        .expect("severity metrics");
    let severity01 = sev.metric(MetricId::Severity01).expect("Severity01");
    let recovery01 = sev.metric(MetricId::Recovery01).expect("Recovery01");
    assert!((recovery01 - 229_150.31).abs() < 0.01);
    assert!((severity01 - (-229_150.31)).abs() < 0.01);

    // Requested alone, at tranche scope, Severity01 still resolves.
    let eq_sev = tranche_metrics(&deal, "EQ", &mkt, close, None, &[MetricId::Severity01])
        .expect("EQ severity");
    let eq_rec = tranche_metrics(&deal, "EQ", &mkt, close, None, &[MetricId::Recovery01])
        .expect("EQ recovery");
    assert!((eq_sev.metrics[&MetricId::Severity01] - (-33_219.63)).abs() < 0.01);
    assert!((eq_rec.metrics[&MetricId::Recovery01] - 33_219.63).abs() < 0.01);
}

/// P8: the stochastic deal price is quoted on the same face as the
/// deterministic one (the sum of current tranche balances).
#[test]
fn p8_stochastic_price_uses_the_same_face_as_deterministic() {
    let close = d(2024, 1, 1);
    let legal = d(2027, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.06,
        legal,
        DayCount::Act360,
    ));
    // Notes total 60M against a 100M pool: prices are quoted on the notes.
    let tranches = TrancheStructure::from_balances(vec![
        tranche(
            "EQ",
            0.0,
            33.33,
            TrancheSeniority::Equity,
            20_000_000.0,
            0.0,
            legal,
        ),
        tranche(
            "A",
            33.33,
            100.0,
            TrancheSeniority::Senior,
            40_000_000.0,
            0.05,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "P8".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.stochastic_seed = Some(42);
    deal.credit_model.factor_mean_reversion = Some(0.0);
    let mkt = market(close);
    let det = deal
        .price_with_metrics(
            &mkt,
            close,
            &[MetricId::DirtyPricePct],
            PricingOptions::default(),
        )
        .expect("deterministic");
    let det_dirty = det.metric(MetricId::DirtyPricePct).expect("DirtyPricePct");
    let sto = deal
        .price_stochastic_with_mode(
            &mkt,
            close,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic");
    // Independent monthly ACT/360 coupons and bullet, discounted at 5%
    // continuous ACT/365F on NYSE Following dates. USD 60m note face.
    assert!((det_dirty - 171.580_575_397_014).abs() < 1e-6);
    assert!(sto.clean_price.is_none());
    assert!((sto.dirty_price.expect("dirty price") - 171.580_575_397_014).abs() < 1e-6);
}

/// Card master trust: from the start of controlled accumulation the investor
/// receives a FIXED share of trust principal collections (payment rate on
/// receivables held level by the seller), so a 100M investor interest at a
/// 15% payment rate accumulates 15M a month: the six accumulation dates
/// after the revolving end (the end date itself still revolves) fund the
/// 90M Class A bullet exactly.
#[test]
fn card_accumulation_uses_a_fixed_investor_allocation() {
    let close = d(2024, 1, 1);
    let legal = d(2029, 1, 1);
    let revolving_end = d(2026, 1, 1);
    let bullet_date = d(2026, 7, 1);
    let mut pool = AssetPool::new("P", DealType::Card, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("R{i}"),
            usd(10_000_000.0),
            0.0,
            legal,
            DayCount::Thirty360,
        ));
    }
    pool.reinvestment_period = Some(ReinvestmentPeriod {
        end: revolving_end,
        is_active: true,
        criteria: ReinvestmentCriteria::default(),
        amortizing_tranches: Vec::new(),
        assumptions: Some(
            finstack_quant_valuations_structured_credit::structured_credit::ReinvestmentAssumptions {
                spread_bp: 0.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: finstack_quant_core::dates::DayCount::Act360,
            },
        ),
    });
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            90_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CARD".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal.credit_model.card = Some(CardPortfolioSpec::new(0.15, 0.18, 0.0));
    deal.waterfall_rules = Some(WaterfallRules {
        controlled_accumulation: Some(ControlledAccumulationSpec {
            start: revolving_end,
            bullet_date,
            max_deposit_per_period: None,
        }),
        ..Default::default()
    });
    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    let bullet = results["A"]
        .principal_flows
        .iter()
        .find(|(_, amount)| amount.amount() > 0.0)
        .map(|(date, amount)| (*date, amount.amount()))
        .expect("bullet");
    assert!(
        bullet.0 >= bullet_date && bullet.0 < d(2026, 8, 1),
        "bullet date {}",
        bullet.0
    );
    assert!(
        (bullet.1 - 90_000_000.0).abs() < 1.0,
        "six months of 15M fixed-allocation principal fund the 90M bullet; got {:.0}",
        bullet.1
    );
}

/// Task 1: a cumulative-loss curve is stated on the ORIGINAL balance. A pool
/// at factor 0.5 (10M current, 20M original, 24 months old) running a 3%
/// 36-month net-loss curve at 50% severity still owes months 25-36 of the
/// curve: `(3% − 2%) / 0.5 × 20M = 400,000` of defaults, not 200,000.
#[test]
fn cumulative_loss_curve_is_based_on_the_original_pool_balance() {
    let close = d(2024, 1, 1);
    let legal = d(2027, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    let mut loan =
        PoolAsset::fixed_rate_bond("L", usd(10_000_000.0), 0.06, legal, DayCount::Act360);
    loan.acquisition_date = Some(d(2022, 1, 1));
    pool.assets.push(loan);
    pool.cumulative_prepayments = usd(5_000_000.0);
    pool.cumulative_scheduled_amortization = usd(5_000_000.0);
    let tranches = TrancheStructure::new(vec![
        tranche(
            "SR",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            8_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "EQ",
            0.0,
            20.0,
            TrancheSeniority::Equity,
            2_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CNL".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.pool.original_balance = Some(usd(20_000_000.0));
    // Month-end cumulative net loss quotes in percent of original par.
    let curve = vec![
        0.08333333333333333,
        0.16666666666666666,
        0.25,
        0.3333333333333333,
        0.4166666666666667,
        0.5,
        0.5833333333333334,
        0.6666666666666666,
        0.75,
        0.8333333333333334,
        0.9166666666666666,
        1.0,
        1.0833333333333333,
        1.1666666666666667,
        1.25,
        1.3333333333333333,
        1.4166666666666667,
        1.5,
        1.5833333333333333,
        1.6666666666666667,
        1.75,
        1.8333333333333333,
        1.9166666666666667,
        2.0,
        2.0833333333333335,
        2.1666666666666665,
        2.25,
        2.3333333333333335,
        2.4166666666666665,
        2.5,
        2.5833333333333335,
        2.6666666666666665,
        2.75,
        2.8333333333333335,
        2.9166666666666665,
        3.0,
    ];
    deal.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss(curve, 0.5).expect("valid model");
    let run = deal.run_simulation(&market(close), close).expect("run");
    // Each remaining 1/12 percentage point of net losses on USD 20m
    // implies USD 33,333.33 of defaults at 50% severity. No loss remains
    // after the twelfth payment. Allow a microdollar for rounding.
    let periods = &run.diagnostics.periods;
    assert!(periods.len() >= 12);
    for period in &periods[..12] {
        assert!((period.defaults.amount() - 33_333.333_333_333_336).abs() < 1e-6);
    }
    for period in &periods[12..] {
        assert_eq!(period.defaults, usd(0.0));
    }
    assert!(
        (run.diagnostics.periods[0].pool_factor - 0.5).abs() < 0.01,
        "pool factor is quoted on the original balance: {}",
        run.diagnostics.periods[0].pool_factor
    );
}

/// Task 2: a deal called before an NPL row resolves realises that row at its
/// net liquidation proceeds, not at par.
#[test]
fn deal_call_values_unresolved_npl_rows_at_net_proceeds() {
    let close = d(2024, 1, 1);
    let legal = d(2030, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    let mut npl =
        PoolAsset::fixed_rate_bond("N", usd(100_000_000.0), 0.06, legal, DayCount::Thirty360);
    npl.liquidation = Some(LiquidationSpec {
        months_to_resolution: 36,
        resolution_date: None,
        anchor: Default::default(),
        proceeds_pct: 55.0,
        carry_cost_pct: 5.0,
        reperformance_prob: 0.0,
        modified_rate: None,
    });
    pool.assets.push(npl);
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            50.0,
            100.0,
            TrancheSeniority::Senior,
            50_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "E",
            0.0,
            50.0,
            TrancheSeniority::Equity,
            50_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "NPL-CALL".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.call_assumption = Some(CallAssumption::new(d(2026, 1, 1), 100.0));
    deal.liquidation_price_pct = Some(100.0);
    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    // Net proceeds equal 50% of USD 100m. A receives deferred
    // interest and the remaining principal, with nothing left for E.
    let a_total =
        finstack_quant_cashflows::aggregation::cash_total(&results["A"].cashflows, Currency::USD)
            .expect("A distributions");
    assert!((a_total.amount() - 50_000_000.0).abs() < 1.0);
    assert_eq!(results["E"].total_interest, usd(0.0));
    assert_eq!(results["E"].total_principal, usd(0.0));
    assert!(results["E"].cashflows.iter().all(|(_, m)| *m == usd(0.0)));
}

/// Task 2: clean-up feasibility counts the redemption period's collections.
/// An 8M pool at factor 0.08 collects ~162k of stub interest; after paying
/// A's coupon the leftover lets an 8.05M note be redeemed.
#[test]
fn cleanup_call_feasibility_counts_the_stub_collections() {
    let close = d(2024, 1, 1);
    let legal = d(2027, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(8_000_000.0),
        0.08,
        legal,
        DayCount::Act360,
    ));
    pool.cumulative_prepayments = usd(92_000_000.0);
    let tranches = TrancheStructure::from_balances(vec![
        tranche(
            "A",
            0.0,
            99.38,
            TrancheSeniority::Senior,
            8_050_000.0,
            0.05,
            legal,
        ),
        tranche(
            "E",
            99.38,
            100.0,
            TrancheSeniority::Equity,
            50_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    let mut deal = quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CLEANUP".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    );
    deal.cleanup_call_decimal = Some(0.10);
    deal.liquidation_price_pct = Some(100.0);
    let results = deal
        .run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("run");
    let a = &results["A"];
    let first_date = a.cashflows.first().map(|(dt, _)| *dt).expect("first date");
    let a_principal = flows_on(&a.principal_flows, first_date);
    assert!(
        (a_principal - 8_050_000.0).abs() < 1.0,
        "the clean-up call is feasible once the stub collections count: A principal on \
         {first_date} = {a_principal:.0} over {} payment dates",
        a.cashflows.len()
    );
}

/// Task 4: a user-supplied haircut map keys by rating bucket, so `B-` rows
/// read the `B` entry.
#[test]
fn rating_haircuts_key_by_rating_bucket() {
    let close = d(2024, 1, 1);
    let legal = d(2030, 1, 1);
    let ratio_for = |rating: CreditRating, map: Vec<(CreditRating, f64)>| {
        let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
        for i in 0..10 {
            pool.assets.push(
                PoolAsset::fixed_rate_bond(
                    format!("L{i}"),
                    usd(10_000_000.0),
                    0.08,
                    legal,
                    DayCount::Act360,
                )
                .with_rating(rating),
            );
        }
        let tranches = TrancheStructure::new(vec![
            tranche(
                "A",
                50.0,
                100.0,
                TrancheSeniority::Senior,
                50_000_000.0,
                0.05,
                legal,
            ),
            tranche(
                "EQ",
                0.0,
                50.0,
                TrancheSeniority::Equity,
                50_000_000.0,
                0.0,
                legal,
            ),
        ])
        .expect("structure");
        let mut deal = StructuredCredit {
            coverage_triggers: vec![CoverageTestSpec::oc("A", 1.10)],
            ..quiet(
                StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "HC".into(), pool, tranches, closing_date: close, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None })
                    .expect("valid structured-credit dates"),
                0.0,
            )
        };
        deal.coverage_rules = Some(CoverageRules {
            rating_haircuts: map.into_iter().collect(),
            ..CoverageRules::default()
        });
        let run = deal.run_simulation(&market(close), close).expect("run");
        run.diagnostics.periods[0].coverage_tests[0]
            .ratio
            .expect("notes outstanding")
    };
    let b_minus = ratio_for(CreditRating::BMinus, vec![(CreditRating::B, 0.10)]);
    let b_minus_nr_only = ratio_for(CreditRating::BMinus, vec![(CreditRating::NR, 0.15)]);
    assert!(
        (b_minus - 1.80).abs() < 1e-6,
        "B- rows read the B entry (10% haircut): expected 1.80, got {b_minus:.4}"
    );
    assert!(
        (b_minus_nr_only - 2.0).abs() < 1e-6,
        "a rated row never takes the NR entry: expected 2.00, got {b_minus_nr_only:.4}"
    );
}

fn two_tranche_clo() -> StructuredCredit {
    let close = d(2024, 1, 1);
    let legal = d(2030, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.08,
        legal,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![
        tranche(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            90_000_000.0,
            0.05,
            legal,
        ),
        tranche(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
            legal,
        ),
    ])
    .expect("structure");
    quiet(
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "DV01".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates"),
        0.0,
    )
}

/// Task 5: the registry's generic rate sensitivities reprice the NOTE too:
/// the senior and the equity carry different DV01s that sum to the deal's.
#[test]
fn tranche_dv01_is_per_tranche_and_sums_to_the_deal() {
    let deal = two_tranche_clo();
    let close = deal.closing_date;
    let mkt = market(close);
    let a = tranche_metrics(&deal, "A", &mkt, close, None, &[MetricId::Dv01])
        .expect("A metrics")
        .metrics[&MetricId::Dv01];
    let eq = tranche_metrics(&deal, "EQ", &mkt, close, None, &[MetricId::Dv01])
        .expect("EQ metrics")
        .metrics[&MetricId::Dv01];
    let whole = deal
        .price_with_metrics(&mkt, close, &[MetricId::Dv01], PricingOptions::default())
        .expect("deal metrics")
        .metric(MetricId::Dv01)
        .expect("deal Dv01");
    // Offline 24-quarter ACT/360 bullet ledger at 5% +/- 1 bp continuous
    // ACT/365F on NYSE Following dates. USD sensitivity rounded to cents.
    assert!((a - (-47_050.55)).abs() < 0.01);
    assert!((eq - (-9_899.85)).abs() < 0.01);
    assert!((whole - (-56_950.40)).abs() < 0.01);
}

#[test]
fn note_cs01_keys_carry_the_derived_note_id_unescaped() {
    let mut deal = two_tranche_clo();
    deal.zero_z_spread_cs01 = true;
    let close = deal.closing_date;
    let mkt = market(close);
    let note = StructuredCreditTranche::from_deal(deal, "A").expect("A");
    // The derived id joins deal "DV01" and note "A" without the metric-key
    // separator, so the AGENTS.md key `cs01::<instrument id>` reads literally.
    assert_eq!(note.id(), "DV01-A");
    let result = note
        .price_with_metrics(
            &mkt,
            close,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            PricingOptions::default(),
        )
        .expect("note CS01");
    let keys: Vec<&str> = result
        .get_measures()
        .keys()
        .map(|key| key.as_str())
        .collect();
    assert!(keys.contains(&"cs01::DV01-A"), "{keys:?}");
    assert!(keys.contains(&"bucketed_cs01::DV01-A::5y"), "{keys:?}");
    assert!(keys.iter().all(|key| !key.contains("_x")), "{keys:?}");
}

#[test]
fn unquoted_cs01_is_signed_and_reconciles_across_notes_and_tenors() {
    let mut deal = two_tranche_clo();
    deal.zero_z_spread_cs01 = true;
    let close = deal.closing_date;
    let mkt = market(close);
    // The same offline ledger with a +1 bp quarterly spread change,
    // assigned to covering upper-bound standard tenor cash bands (Rec 21).
    let check = |instrument: &dyn Instrument, expected: f64, reference: [f64; 11]| {
        let result = instrument
            .price_with_metrics(
                &mkt,
                close,
                &[MetricId::Cs01, MetricId::BucketedCs01],
                PricingOptions::default(),
            )
            .expect("unquoted model CS01");
        let value = result.get_measures()[&MetricId::Cs01];
        assert!((value - expected).abs() < 1e-6);
        assert_eq!(
            result.metric_series(&MetricId::Cs01),
            vec![(vec![instrument.id().to_owned()], value)]
        );
        let buckets = result.metric_series(&MetricId::BucketedCs01);
        let labels = [
            "3m", "6m", "1y", "2y", "3y", "5y", "7y", "10y", "15y", "20y", "30y",
        ];
        assert_eq!(buckets.len(), labels.len());
        for (label, amount) in labels.into_iter().zip(reference) {
            let (_, actual) = buckets
                .iter()
                .find(|(key, _)| key.len() == 2 && key[0] == instrument.id() && key[1] == label)
                .expect("instrument and tenor");
            assert!(
                (*actual - amount).abs() < 1e-6,
                "{label} {actual} vs {amount}"
            );
        }
        for key in result
            .get_measures()
            .keys()
            .filter(|key| key.as_str().contains("cs01"))
        {
            let basis = instrument
                .metric_basis(instrument.family().metrics(), key)
                .expect("CS01 basis");
            assert_eq!(basis.shock, ShockBasis::ZSpread);
        }
    };
    let senior = StructuredCreditTranche::from_deal(deal.clone(), "A").expect("A");
    let equity = StructuredCreditTranche::from_deal(deal.clone(), "EQ").expect("EQ");
    check(
        &senior,
        -46_452.411_927_35,
        [
            -27.659_653_58,
            -54.633_318_11,
            -82.111_593_85,
            -577.305_084_49,
            -949.212_353_15,
            -2_872.622_832_30,
            -41_888.867_091_87,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    );
    check(
        &equity,
        -9_774.393_085_00,
        [
            -21.513_063_90,
            -42.492_580_75,
            -63.864_572_99,
            -449.015_065_71,
            -738.276_274_67,
            -2_234.262_202_90,
            -6_224.969_324_06,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    );
    check(
        &deal,
        -56_226.805_012_35,
        [
            -49.172_717_48,
            -97.125_898_86,
            -145.976_166_84,
            -1_026.320_150_20,
            -1_687.488_627_82,
            -5_106.885_035_20,
            -48_113.836_415_93,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    );
}

#[test]
fn tranche_cs01_uses_the_explicit_note_quote_in_summary_and_registry() {
    let mut deal = two_tranche_clo();
    let close = deal.closing_date;
    let mkt = market(close);
    let metrics = [MetricId::Cs01, MetricId::BucketedCs01, MetricId::ZSpread];
    for dirty in [None, Some(89_000_000.0)] {
        deal.instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = dirty;
        let quoted = tranche_metrics(&deal, "A", &mkt, close, Some(96.0), &metrics)
            .expect("explicit senior quote");
        // Offline bisection against USD 86.4m settlement and revaluation
        // at the solved quarterly spread plus 1 bp.
        assert!((quoted.z_spread_bp - 83.025_877_445_162).abs() < 1e-7);
        assert!((quoted.metrics[&MetricId::ZSpread] - 0.008_302_587_744_516).abs() < 1e-11);
        assert!((quoted.cs01 - (-44_241.657_113_25)).abs() < 1e-6);
        for metric in [MetricId::Cs01, MetricId::BucketedCs01] {
            assert!((quoted.metrics[&metric] - (-44_241.657_113_25)).abs() < 1e-6);
        }
    }
}

#[test]
fn standalone_note_uses_collateral_for_pool_metrics_and_own_cashflows_for_risk() {
    let mut deal = two_tranche_clo();
    deal.zero_z_spread_cs01 = true;
    deal.pool.rating_factor_table = Some(crate::structured_credit::rating_factors());
    deal.pool.assets[0].rating = Some(CreditRating::B);
    deal.pool.assets[0].spread_bp = Some(325.0);
    let settlement = d(2024, 5, 15);
    deal.quote_settlement_date = Some(settlement);
    let close = deal.closing_date;
    let mkt = market(close);
    let note = StructuredCreditTranche::from_deal(deal.clone(), "A").expect("senior");
    let metrics = [
        MetricId::CloWarf,
        MetricId::CloWas,
        MetricId::DurationMac,
        MetricId::DurationMod,
        MetricId::Convexity,
        MetricId::Cs01,
    ];
    let result = note
        .price_with_metrics(&mkt, close, &metrics, PricingOptions::default())
        .expect("standalone note metrics");
    let parent = deal
        .price_with_metrics(
            &mkt,
            close,
            &[MetricId::CloWarf, MetricId::CloWas],
            PricingOptions::default(),
        )
        .expect("parent pool");
    // B factor from the explicitly selected synthetic snapshot.
    for priced in [&result, &parent] {
        assert_eq!(priced.get_measures()[&MetricId::CloWas], 325.0);
        assert_eq!(priced.get_measures()[&MetricId::CloWarf], 2_720.0);
    }

    // Independent USD 90M bullet ledger. Quarterly coupons accrue at
    // 5% Act/360 on contractual dates. QuantLib NYSE following payments
    // after May 15 settle against a flat 5% Act/365F continuous curve.
    // CS01 uses +1 bp on the quarterly spread; DurationMac, DurationMod, and
    // Convexity are exact frozen-strip nominal periodic yield moments at the
    // solved quarterly Act/360 YTM (Rec 21).
    for (metric, expected, tolerance) in [
        (MetricId::Cs01, -43_979.861_258_189_405, 1e-6),
        (MetricId::DurationMac, 4.979_292_868_183_609_6, 1e-9),
        (MetricId::DurationMod, 4.918_281_198_114_069, 1e-9),
        (MetricId::Convexity, 27.675_754_281_777_38, 1e-7),
    ] {
        let actual = result.get_measures()[&metric];
        assert!(
            (actual - expected).abs() < tolerance,
            "{metric:?} {actual} vs {expected}"
        );
    }
}
