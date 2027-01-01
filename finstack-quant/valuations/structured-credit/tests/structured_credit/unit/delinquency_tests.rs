//! Roll-rate delinquency, servicer advancing and the `MaxDelinquency`
//! step-down trigger through the deterministic engine, checked against
//! hand-computed bucket recursions.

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
    AdvancingPolicy, AssetPool, DealType, DelinquencyModel, PeriodDiagnostics, PoolAsset,
    StepDownSpec, StepDownTrigger, StructuredCredit, Tranche, TrancheCashflows, TrancheStructure,
    WaterfallRules,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2029, 1, 1)
}

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Monthly ABS: one 1M five-year 6% bullet (30/360) entering delinquency at
/// 1% of the performing balance a month, A 900k at 6% / E 100k, no fees, no
/// prepayments, zero recovery paid immediately.
fn abs(model: DelinquencyModel) -> StructuredCredit {
    // Twelve months of 99% survival expressed as annual CDR.
    abs_with_defaults(
        model,
        DefaultModelSpec::constant_cdr(0.113_615_128_283_870_72).expect("valid model"),
    )
}

fn abs_with_defaults(model: DelinquencyModel, defaults: DefaultModelSpec) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    let loan = PoolAsset::fixed_rate_bond(
        "L1",
        usd(1_000_000.0),
        0.06,
        maturity(),
        DayCount::Thirty360,
    );
    pool.assets.push(loan);
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(900_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
            maturity(),
        )
        .expect("A"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(100_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-DQ".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = defaults;
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal.credit_model.delinquency = Some(model);
    deal
}

fn simulate(deal: &StructuredCredit) -> FxHashMap<String, TrancheCashflows> {
    deal.run_simulation(&market(), close())
        .map(|run| run.tranches)
        .expect("simulation")
}

/// Check the first twelve production collection records in USD. The two
/// cents allow for rounding of both notes in the waterfall.
fn check_collections(periods: &[PeriodDiagnostics], expected: [f64; 12]) {
    for (period, amount) in periods[..12].iter().zip(expected) {
        let actual = period.interest_collections.amount();
        assert!(
            (actual - amount).abs() < 0.02,
            "{}: {actual} vs {amount}",
            period.payment_date
        );
    }
}

fn first_deferral(results: &FxHashMap<String, TrancheCashflows>) -> Option<Date> {
    results["A"].deferred_flows.first().map(|(date, _)| *date)
}

/// With every bucket rolling and nothing curing, a balance that turns
/// delinquent in month t charges off in month t + 3. The performing balance
/// is `0.99^t`, interest is earned on it (entries earn half a month), and
/// the 1M − 0.99^60 charged off by legal final is the senior note's
/// shortfall.
#[test]
fn roll_rates_reproduce_the_hand_computed_schedule() {
    let deal = abs(DelinquencyModel::new(
        vec![1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0],
    ));
    let run = deal.run_simulation(&market(), close()).expect("simulation");
    // Offline 30/360 schedule. New delinquencies accrue half a month.
    check_collections(
        &run.diagnostics.periods,
        [
            4975.0,
            4925.25,
            4875.9975,
            4827.237525,
            4778.96515,
            4731.175498,
            4683.863743,
            4637.025106,
            4590.654855,
            4544.748306,
            4499.300823,
            4454.307815,
        ],
    );
    let results = run.tranches;
    let survivor = 547_156.642_391;
    let principal = results["A"].total_principal.amount();
    let writedown = results["A"].total_writedown.amount();
    assert!(
        (principal - survivor).abs() < 1.0,
        "the surviving balance is the senior balloon: {principal} vs {survivor}"
    );
    assert!(
        (writedown - 352_843.357_609).abs() < 1.0,
        "charge-offs are the senior shortfall at legal final: {writedown}"
    );
    assert_eq!(results["E"].total_principal.amount(), 0.0);
}

/// Half of every bucket cures and half rolls each month: the cured balance
/// resumes paying and brings the loan current by repaying the interest it
/// missed while delinquent, so collections follow the recursion plus the
/// arrears the curing share repays.
#[test]
fn cures_return_balance_to_current_in_the_period_they_happen() {
    let deal = abs(DelinquencyModel::new(
        vec![0.5, 0.5, 0.5],
        vec![0.5, 0.5, 0.5],
    ));
    let run = deal.run_simulation(&market(), close()).expect("simulation");
    // Offline monthly ledger with equal roll/cure shares, arrears paid on
    // cure and the last bucket's rolled share charged off.
    check_collections(
        &run.diagnostics.periods,
        [
            4975.0,
            4937.812814,
            4934.565362,
            4942.794773,
            4945.997231,
            4945.764504,
            4943.393205,
            4939.67162,
            4935.090655,
            4929.965822,
            4924.497813,
            4918.814262,
        ],
    );
    // The same bucket ledger has USD 916,006.62 performing at maturity,
    // enough to retire the entire senior note.
    assert!((run.tranches["A"].total_principal.amount() - 900_000.0).abs() < 1e-6);
    assert_eq!(run.tranches["A"].total_writedown.amount(), 0.0);
}

/// Advancing the P&I delinquent balances miss keeps the senior coupon
/// current while collections fall; a zero recoverability cap advances
/// nothing and reproduces the no-advancing deal.
#[test]
fn servicer_advancing_keeps_senior_interest_current() {
    let no_advancing = abs(DelinquencyModel::new(
        vec![1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0],
    ));
    let advancing = abs(DelinquencyModel {
        advancing: AdvancingPolicy::PrincipalAndInterest {
            recoverability_cap_pct: 100.0,
            reimburse_from_collections: false,
        },
        ..DelinquencyModel::new(vec![1.0, 1.0, 1.0], vec![0.0, 0.0, 0.0])
    });
    let capped_out = abs(DelinquencyModel {
        advancing: AdvancingPolicy::PrincipalAndInterest {
            recoverability_cap_pct: 0.0,
            reimburse_from_collections: false,
        },
        ..DelinquencyModel::new(vec![1.0, 1.0, 1.0], vec![0.0, 0.0, 0.0])
    });

    let without = simulate(&no_advancing);
    let with = simulate(&advancing);
    let capped = simulate(&capped_out);

    // Offline 60-month ledger. The senior note accrues ACT/360. The
    // servicer covers missed 30/360 interest on the prior three cohorts
    // until legal final. The zero cap leaves collections unchanged.
    for (run, first_date, shortfall, total_interest) in [
        (
            &without,
            d(2024, 9, 3),
            12.974_894_162_725,
            223_364.401_033_707_55,
        ),
        (
            &capped,
            d(2024, 9, 3),
            12.974_894_162_725,
            223_364.401_033_707_55,
        ),
        (
            &with,
            d(2025, 1, 2),
            58.659_984_216_868,
            228_577.970_350_644_75,
        ),
    ] {
        assert_eq!(first_deferral(run), Some(first_date));
        let senior = &run["A"];
        assert!((senior.deferred_flows[0].1.amount() - shortfall).abs() < 1e-6);
        assert!(
            (senior.total_interest.amount() - total_interest).abs() < 1e-6,
            "{}",
            senior.total_interest
        );
    }
    assert_eq!(capped["A"].interest_flows, without["A"].interest_flows);
}

/// A `MaxDelinquency` step-down trigger blocks pro-rata principal while the
/// delinquent share is above the limit and releases it once cures bring the
/// share back down: the subordinate note receives more principal than under
/// a sequential deal and less than under an always-passing trigger.
#[test]
fn max_delinquency_step_down_trigger_fires_and_reverts() {
    fn deal(trigger: Option<StepDownTrigger>) -> StructuredCredit {
        let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "L1",
            usd(1_000_000.0),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                70.0,
                TrancheSeniority::Senior,
                usd(700_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .expect("SR"),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                usd(200_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .expect("SUB"),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                usd(100_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .expect("EQ"),
        ])
        .expect("structure");
        let mut deal = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-DQ-SD".into(),
                pool,
                tranches,
                closing_date: close(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        // Heavy entries for one year, then none: delinquency climbs past 5%
        // and decays back below it as balances cure or charge off.
        let mut curve = vec![0.50; 12];
        curve.push(0.0);
        deal.credit_model.default_spec = DefaultModelSpec::vector(curve).expect("valid model");
        deal.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        deal.credit_model.delinquency = Some(DelinquencyModel::new(
            vec![0.3, 0.3, 0.3],
            vec![0.5, 0.5, 0.5],
        ));
        if let Some(trigger) = trigger {
            deal.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: None,
                step_down: Some(StepDownSpec {
                    step_down_date: d(2024, 7, 1),
                    triggers: vec![trigger],
                }),
                shifting_interest: None,
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        deal
    }
    // Monthly bucket roll-forward at 30% roll and 50% cure: delinquency
    // falls from 9.92% in month 12 to 4.77% in month 13. First pro-rata
    // payments are in USD cents on the contractual USD 200k subordinate.
    for (trigger, date, principal) in [
        (None, d(2029, 1, 2), 200_000.0),
        (
            Some(StepDownTrigger::MaxDelinquency(1.0)),
            d(2024, 7, 1),
            3_961.75,
        ),
        (
            Some(StepDownTrigger::MaxDelinquency(0.05)),
            d(2025, 2, 3),
            4_190.56,
        ),
    ] {
        let results = simulate(&deal(trigger));
        let (first, paid) = results["SUB"].principal_flows.first().expect("sub payment");
        assert_eq!(*first, date);
        assert!((paid.amount() - principal).abs() < 1e-6);
    }
}

/// The `abs` deal with a one-off default in month 1 (12% CDR, then none)
/// instead of constant monthly entry, so the delinquency pipeline
/// empties and advances can return to zero.
fn abs_one_off(model: DelinquencyModel) -> StructuredCredit {
    abs_with_defaults(
        model,
        DefaultModelSpec::vector(vec![0.12, 0.0]).expect("valid model"),
    )
}

fn periods(deal: &StructuredCredit) -> Vec<PeriodDiagnostics> {
    deal.run_simulation(&market(), close())
        .expect("simulation")
        .diagnostics
        .periods
}

fn advancing(reimburse_from_collections: bool) -> AdvancingPolicy {
    AdvancingPolicy::PrincipalAndInterest {
        recoverability_cap_pct: 100.0,
        reimburse_from_collections,
    }
}

/// A balance that turns delinquent in month 1 rolls once and cures in
/// month 3. The servicer advances the interest it misses in month 2; the
/// cure repays the arrears, which reimburses that advance first, so the
/// advances outstanding return to zero and the trust collects the full
/// coupon in every month.
#[test]
fn cures_repay_arrears_and_reimburse_the_servicer_first() {
    let deal = abs_one_off(DelinquencyModel {
        advancing: advancing(false),
        ..DelinquencyModel::new(vec![1.0, 0.0], vec![0.0, 1.0])
    });
    let periods = periods(&deal);
    let entry = periods[0].delinquent_balance.amount();
    assert!(
        (entry - 10_596.241_035_319_002).abs() < 1e-6,
        "month-1 entry: {entry}"
    );
    let advanced = periods[1].servicer_advances_outstanding.amount();
    let missed = 52.981_205;
    assert!(
        (advanced - missed).abs() < 0.01,
        "month 2 advances the missed interest: {advanced} vs {missed}"
    );
    assert_eq!(
        periods[2].servicer_advances_outstanding.amount(),
        0.0,
        "the cure repays the advance"
    );
    assert_eq!(periods[2].delinquent_balance.amount(), 0.0);
    // Full coupon on the whole pool every month (the month-1 entry earns
    // half a month, as any entering balance does): advanced in month 2,
    // repaid by the borrower in month 3 (that month's missed interest goes
    // to the trust; the arrears of month 2 reimburse the servicer).
    // One month of 12% annual defaults puts USD 10,596.24 in arrears.
    for (period, expected) in periods[..4]
        .iter()
        .zip([4_973.509_397, 5000.0, 5000.0, 5000.0])
    {
        let actual = period.interest_collections.amount();
        assert!(
            (actual - expected).abs() < 0.02,
            "{}: {actual} vs {expected}",
            period.payment_date
        );
    }
}

/// The same balance rolls to charge-off in month 3 with no recovery: the
/// advance made on it is non-recoverable. By default the servicer absorbs
/// it; with `reimburse_from_collections` it comes off the top of month 3's
/// collections.
#[test]
fn non_recoverable_advances_come_off_the_top_of_collections_when_configured() {
    let absorbed = abs_one_off(DelinquencyModel {
        advancing: advancing(false),
        ..DelinquencyModel::new(vec![1.0, 1.0], vec![0.0, 0.0])
    });
    let reimbursed = abs_one_off(DelinquencyModel {
        advancing: advancing(true),
        ..DelinquencyModel::new(vec![1.0, 1.0], vec![0.0, 0.0])
    });
    let absorbed = periods(&absorbed);
    let reimbursed = periods(&reimbursed);
    // Offline 30/360 ledger in USD. One month at 12% CDR removes
    // USD 10,596.24 from the performing balance. The servicer advances
    // its missed February coupon. March receives the performing coupon
    // in full when the servicer absorbs the advance, or net of the
    // February reimbursement when collections cover it.
    for (run, march) in [
        (&absorbed, 4_947.018_794_823_405),
        (&reimbursed, 4_894.037_589_646_81),
    ] {
        assert!((run[0].delinquent_balance.amount() - 10_596.241_035_319_002).abs() < 1e-6);
        assert!((run[1].servicer_advances_outstanding.amount() - 52.981_205_176_595).abs() < 1e-6);
        assert!((run[1].interest_collections.amount() - 5_000.0).abs() < 1e-9);
        assert!((run[2].defaults.amount() - 10_596.241_035_319_002).abs() < 1e-6);
        assert_eq!(run[2].servicer_advances_outstanding.amount(), 0.0);
        assert!((run[2].interest_collections.amount() - march).abs() < 0.01);
    }
}

/// Record 04 item 3 (SC #15): Seasoned `PoolAsset` opening arrears and
/// servicer advances initialize `PoolState` cleanly, propagate through cure
/// reimbursement, and validate currency/non-negativity.
#[test]
fn seasoned_pool_asset_opening_arrears_and_advances_restore_and_validate() {
    use finstack_quant_valuations_structured_credit::structured_credit::PoolAsset;

    let mut base = abs_with_defaults(
        DelinquencyModel {
            advancing: advancing(false),
            ..DelinquencyModel::new(vec![0.0, 0.0], vec![1.0, 1.0])
        },
        DefaultModelSpec::constant_cdr(0.0).expect("valid model"),
    );
    base.pool.assets[0].delinquency_buckets = Some(vec![usd(100_000.0), usd(0.0)]);
    let mut with_opening = base.clone();
    with_opening.pool.assets[0].arrears_interest = Some(usd(5_000.0));
    with_opening.pool.assets[0].arrears_principal = Some(usd(2_000.0));
    with_opening.pool.assets[0].advances = Some(usd(3_000.0));

    let base_p = periods(&base);
    let opening_p = periods(&with_opening);
    // On 100% cure in month 1, missed month-1 interest on 100k @ 6% 30/360 is 500.
    // Base repays 500 interest -> +500 to trust interest.
    // Seasoned repays 5,500 interest + 2,000 principal = 7,500 total; 3,000
    // reimburses opening servicer advances leaving 4,500 to trust, split
    // proportionally: 4,500 * 5,500 / 7,500 = 3,300 interest (+2,800 vs base)
    // and 4,500 * 2,000 / 7,500 = 1,200 principal (+1,200 vs base).
    let int_diff =
        opening_p[0].interest_collections.amount() - base_p[0].interest_collections.amount();
    let prin_diff =
        opening_p[0].principal_collections.amount() - base_p[0].principal_collections.amount();
    assert!(
        (int_diff - 2_800.0).abs() < 1e-6,
        "opening arrears less advances must add +2,800 to month-1 interest: got {int_diff}"
    );
    assert!(
        (prin_diff - 1_200.0).abs() < 1e-6,
        "opening principal arrears net of proportional reimbursement must add +1,200 to month-1 principal: got {prin_diff}"
    );
    assert_eq!(opening_p[0].servicer_advances_outstanding.amount(), 0.0);

    // JSON round-trip preserves optional opening snapshot fields and defaults omitted fields to None.
    let json = serde_json::to_string(&with_opening.pool.assets[0]).expect("serialize asset");
    let decoded: PoolAsset = serde_json::from_str(&json).expect("deserialize asset");
    assert_eq!(decoded.arrears_interest, Some(usd(5_000.0)));
    assert_eq!(decoded.arrears_principal, Some(usd(2_000.0)));
    assert_eq!(decoded.advances, Some(usd(3_000.0)));

    // Validation rejects negative or wrong-currency opening arrears/advances.
    let mut neg = with_opening.clone();
    neg.pool.assets[0].advances = Some(usd(-1.0));
    assert!(neg.run_simulation(&market(), close()).is_err());

    let mut wrong_ccy = with_opening;
    wrong_ccy.pool.assets[0].arrears_interest =
        Some(Money::new(100.0, Currency::EUR).expect("EUR"));
    assert!(wrong_ccy.run_simulation(&market(), close()).is_err());
}
