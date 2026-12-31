//! Behavioral curve shapes through the deterministic engine: the ABS speed
//! convention, cumulative net-loss curves and rating-agency default timing
//! must reach the pool flows with the semantics the cashflows crate defines.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, DelinquencyModel, PoolAsset, StructuredCredit, Tranche,
    TrancheCashflows, TrancheStructure, calculate_tranche_wal,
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

/// Monthly auto ABS: ten 1M five-year loans at 8%, A 90% / E 10%.
///
/// `level_pay` chooses amortizing auto loans; otherwise the loans are bullets.
fn auto_abs(level_pay: bool) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.original_balance = Some(usd(10_000_000.0));
    for i in 0..10 {
        let mut asset = PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(1_000_000.0),
            0.08,
            maturity(),
            DayCount::Thirty360,
        );
        if level_pay {
            asset.asset_type = AssetType::NewAutoLoan { ltv: None };
        }
        pool.assets.push(asset);
    }
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(9_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity(),
        )
        .expect("A"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(1_000_000.0),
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
            id: "ABS-CURVES".into(),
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
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.5, 0).expect("valid model");
    deal
}

fn simulate(deal: &StructuredCredit) -> FxHashMap<String, TrancheCashflows> {
    deal.run_simulation(&market(), close())
        .map(|run| run.tranches)
        .expect("simulation")
}

/// The ABS convention prepays a constant share of the *original* balance, so
/// its SMM rises with seasoning and the senior note amortizes faster than
/// under a constant 1.5% SMM (the annualized month-1 rate).
#[test]
fn abs_speed_shortens_the_senior_wal_versus_a_constant_smm() {
    let mut abs = auto_abs(false);
    abs.credit_model.prepayment_spec = PrepaymentModelSpec::abs(0.015).expect("valid model");
    let mut constant = auto_abs(false);
    constant.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.165_868_031_659_123).expect("valid model");

    let abs_wal = calculate_tranche_wal(&simulate(&abs)["A"], close())
        .expect("wal")
        .expect("positive repayments");
    let constant_wal = calculate_tranche_wal(&simulate(&constant)["A"], close())
        .expect("wal")
        .expect("positive repayments");

    // ACT/365F on NYSE payment dates. ABS remits USD 150k each month
    // for 60 months. With a constant SMM, the senior has a final balloon.
    assert!((abs_wal - 2.544_246_575_342_466).abs() < 1e-12);
    assert!((constant_wal - 3.128_993_228_519_199).abs() < 1e-12);
}

/// These cases pay the senior note in full and allocate all losses to equity.
fn assert_principal_and_loss(
    results: &FxHashMap<String, TrancheCashflows>,
    equity_principal: f64,
    equity_loss: f64,
    tolerance: f64,
) {
    let senior = results["A"].total_principal.amount();
    assert!(
        (senior - 9_000_000.0).abs() < 1.0,
        "the senior note is covered by the pool: {senior}"
    );
    assert_eq!(results["A"].total_writedown.amount(), 0.0);
    let equity = &results["E"];
    assert!((equity.total_principal.amount() - equity_principal).abs() < tolerance);
    assert!(
        (equity.total_writedown.amount() - equity_loss).abs() < tolerance,
        "equity write-down {}",
        equity.total_writedown.amount()
    );
}

// Explicit monthly cumulative percentage points on a 36-month straight-line ramp.
const LOSS_CURVE_PCT: [f64; 36] = [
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

/// A cumulative net-loss curve is stated against the original balance, so on
/// a level-pay pool at zero CPR the lifetime loss must still equal the curve's
/// terminal value: 3% net loss on 10M = 300k.
#[test]
fn cumulative_loss_curve_is_reproduced_on_a_level_pay_pool() {
    let mut deal = auto_abs(true);
    // 3% lifetime net loss ramping over 36 months at 50% severity (6% defaults).
    let curve = LOSS_CURVE_PCT.to_vec();
    deal.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss(curve, 0.5).expect("valid model");

    assert_principal_and_loss(&simulate(&deal), 700_000.0, 300_000.0, 1.0);
}

/// Default timing spreads a lifetime default rate by year: 4% of the 10M pool
/// defaults over 15/30/30/15/10, and at 50% severity the pool loses exactly
/// 2% = 200k on a level-pay pool.
#[test]
fn timing_curve_defaults_sum_to_the_lifetime_rate_on_a_level_pay_pool() {
    let mut deal = auto_abs(true);
    deal.credit_model.default_spec =
        DefaultModelSpec::timing(0.04, vec![15.0, 30.0, 30.0, 15.0, 10.0]).expect("valid model");

    assert_principal_and_loss(&simulate(&deal), 800_000.0, 200_000.0, 1.0);
}

/// Curves stated against the original balance and severities by month of
/// default are deterministic-only: the stochastic entry point refuses them
/// instead of silently approximating.
#[test]
fn stochastic_pricing_rejects_lifetime_curves_and_severity_vectors() {
    use finstack_quant_valuations_core::results::structured_credit::StructuredCreditPricingMode;

    let mode = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 8,
        antithetic: false,
    };
    let mut lifetime = auto_abs(false);
    lifetime.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss(vec![1.0, 2.0], 0.5).expect("valid model");
    assert!(
        lifetime
            .price_stochastic_with_mode(&market(), close(), mode.clone(), None)
            .is_err()
    );

    let mut severity = auto_abs(false);
    severity.credit_model.recovery_spec =
        RecoveryModelSpec::vector(vec![0.6], 0).expect("valid model");
    assert!(
        severity
            .price_stochastic_with_mode(&market(), close(), mode, None)
            .is_err()
    );
}

/// A charge-off curve through a delinquency model: the entries are sized
/// from the curve three months ahead grossed up by the roll probabilities
/// (`0.5³`), so the charge-offs still reproduce the 3% lifetime net loss
/// (300k on 10M) instead of the curve being read as an entry rate that
/// mostly cures.
#[test]
fn cumulative_loss_curve_is_reproduced_through_a_delinquency_model() {
    let mut deal = auto_abs(true);
    let curve = LOSS_CURVE_PCT.to_vec();
    deal.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss(curve, 0.5).expect("valid model");
    deal.credit_model.delinquency = Some(DelinquencyModel::new(
        vec![0.5, 0.5, 0.5],
        vec![0.5, 0.5, 0.5],
    ));

    // Retain the 1% allowance for timing through the three delinquency buckets.
    assert_principal_and_loss(&simulate(&deal), 700_000.0, 300_000.0, 3_000.0);

    // A quarter of every bucket stays a month: the stay only delays the
    // outcome, so an entry charges off with (0.5 / 0.75)³ = 8/27, and
    // the entries are grossed up by that, not the 0.5³ roll product
    // (which overstated lifetime losses by 27/8 · 1/8 = 2.37x).
    let mut staying = auto_abs(true);
    staying.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss(LOSS_CURVE_PCT.to_vec(), 0.5).expect("valid model");
    staying.credit_model.delinquency = Some(DelinquencyModel::new(
        vec![0.5, 0.5, 0.5],
        vec![0.25, 0.25, 0.25],
    ));
    assert_principal_and_loss(&simulate(&staying), 700_000.0, 300_000.0, 3_000.0);

    // A bucket that never rolls cannot be inverted.
    let mut stuck = auto_abs(true);
    stuck.credit_model.default_spec =
        DefaultModelSpec::timing(0.04, vec![15.0, 30.0, 30.0, 15.0, 10.0]).expect("valid model");
    stuck.credit_model.delinquency = Some(DelinquencyModel::new(vec![0.5, 0.0], vec![0.5, 0.5]));
    assert!(
        stuck
            .run_simulation(&market(), close())
            .map(|run| run.tranches)
            .is_err(),
        "a zero roll rate under a charge-off curve is rejected"
    );

    // Modifying every delinquent balance each month means nothing charges
    // off either.
    let mut modified = auto_abs(true);
    modified.credit_model.default_spec =
        DefaultModelSpec::timing(0.04, vec![15.0, 30.0, 30.0, 15.0, 10.0]).expect("valid model");
    modified.credit_model.delinquency = Some(DelinquencyModel {
        modification: Some(
            finstack_quant_valuations_structured_credit::structured_credit::ModificationSpec {
                rate_reduction_bp: 100.0,
                term_extension_months: 0,
                share_of_delinquent: 1.0,
            },
        ),
        ..DelinquencyModel::new(vec![0.5, 0.5], vec![0.25, 0.25])
    });
    assert!(
        modified.run_simulation(&market(), close()).is_err(),
        "a full modification share under a charge-off curve is rejected"
    );
}

/// Notebook auto ABS: four 25M level-pay auto loans at 6.5% (30/360) to
/// 2029-01-15, closing 2025-01-15, A 90M / B 10M, a 0.1%-a-month net-loss
/// ramp over 48 months at 55% severity and 45% recovery after six months.
fn notebook_auto_abs(abs_speed: f64) -> StructuredCredit {
    let close = d(2025, 1, 15);
    let maturity = d(2029, 1, 15);
    let mut pool = AssetPool::new("AUTO-POOL", DealType::Auto, Currency::USD);
    pool.original_balance = Some(usd(100_000_000.0));
    for i in 1..=4 {
        let mut asset = PoolAsset::fixed_rate_bond(
            format!("AUTO-{i}"),
            usd(25_000_000.0),
            0.065,
            maturity,
            DayCount::Thirty360,
        );
        asset.asset_type = AssetType::NewAutoLoan { ltv: None };
        pool.assets.push(asset);
    }
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(90_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(45, 3),
            },
            maturity,
        )
        .expect("A"),
        Tranche::new(
            "B",
            90.0,
            100.0,
            TrancheSeniority::Subordinated,
            usd(10_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("B"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "AUTO-ABS".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("weekends_only".into()),
        },
    )
    .expect("valid structured-credit dates");
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::abs(abs_speed).expect("valid model");
    deal.credit_model.default_spec =
        DefaultModelSpec::cumulative_loss((1..=48).map(|m| 0.1 * f64::from(m)).collect(), 0.55)
            .expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.45, 6).expect("valid model");
    deal
}

/// Near the end of a fast pool a loan amortizes to a binary residue of
/// about 1e-10 USD; at 1.49% ABS (and the 1.5% ± 1/12bp `prepayment01` legs)
/// that residue next to a USD 31k balance spans more than Decimal's 28 digits
/// and failed the projection with "Decimal conversion overflow". Every speed
/// must project, and the pool's par must leave it exactly once: principal
/// collected plus par charged off equals the USD 100M cut-off balance.
#[test]
fn notebook_auto_abs_projects_at_every_abs_speed() {
    let close = d(2025, 1, 15);
    let curve = DiscountCurve::flat("USD-OIS", close, 0.05, DayCount::Act365F).expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    for speed in [
        0.0149,
        0.015,
        0.015 + 0.0001 / 12.0,
        0.015 - 0.0001 / 12.0,
        0.0151,
    ] {
        let run = notebook_auto_abs(speed)
            .run_simulation(&market, close)
            .unwrap_or_else(|err| panic!("ABS {speed}: {err}"));
        let par_out: f64 = run
            .diagnostics
            .periods
            .iter()
            .map(|p| p.principal_collections.amount() + p.defaults.amount())
            .sum();
        assert!(
            (par_out - 100_000_000.0).abs() < 0.01,
            "ABS {speed}: par out {par_out}"
        );
    }
    // The notebook's symptom: both credit-model risks at 1.5% ABS.
    let deal = notebook_auto_abs(0.015);
    let result = deal
        .price_with_metrics(
            &market,
            close,
            &[MetricId::Prepayment01, MetricId::Default01],
            PricingOptions::default(),
        )
        .expect("prepayment01 and default01 at 1.5% ABS");
    for metric in ["prepayment01", "default01"] {
        let value = result.get_measures()[metric];
        assert!(value.is_finite() && value != 0.0, "{metric}: {value}");
    }
}

#[test]
fn targets_require_original_par_and_honor_post_replenishment_capacity() {
    let mut deal = auto_abs(false);
    deal.credit_model.default_spec = DefaultModelSpec::cumulative_loss(vec![10.0], 0.5).unwrap();
    deal.pool.original_balance = None;
    assert!(deal.run_simulation(&market(), close()).is_err());
    deal.pool.original_balance = Some(usd(5_000_000.0));
    let run = deal.run_simulation(&market(), close()).unwrap();
    assert!((run.diagnostics.periods[0].defaults.amount() - 1_000_000.0).abs() < 0.01);
    deal.credit_model.default_spec = DefaultModelSpec::cumulative_loss(vec![110.0], 0.5).unwrap();
    assert!(deal.run_simulation(&market(), close()).is_err());
}

#[test]
fn recovery_lag_overflow_fails_when_a_claim_is_booked() {
    let mut deal = auto_abs(false);
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.10).unwrap();
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, u32::MAX).unwrap();
    assert!(deal.run_simulation(&market(), close()).is_err());
}
