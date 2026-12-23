//! Amortization terms and interest-only periods on level-pay collateral: the
//! schedule runs over the term from origination (balloon at maturity), no
//! principal is scheduled inside the interest-only window, and a seasoned rep
//! line amortizes over the term less its seasoning.

use finstack_quant_cashflows::aggregation::repayment_life;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, NonWaterfallSource, PoolAsset, RepLine, SimulationRun,
    StructuredCredit, Tranche, TrancheStructure,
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

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Monthly mortgage pool with 90% senior debt, no fees, prepayments or defaults.
fn mortgage_deal(pool: AssetPool, maturity: Date, senior: f64, equity: f64) -> StructuredCredit {
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(senior),
            RateSpec::Fixed { rate: 0.05 },
            maturity,
        )
        .expect("A"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(equity),
            RateSpec::Fixed { rate: 0.0 },
            maturity,
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        pool.deal_type,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "MORTGAGE-TERM".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    deal.fees = None;
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.0, 0).expect("valid model");
    deal
}

fn simulate(deal: &StructuredCredit) -> SimulationRun {
    deal.run_simulation(&market(), close()).expect("simulation")
}

#[test]
fn mortgage_pool_psa_sda_360_month_ledger() {
    let maturity = d(2054, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    let mut line = RepLine::new(
        "MORTGAGES",
        usd(10_000_000.0),
        0.06,
        maturity,
        DayCount::Thirty360,
        AssetType::SingleFamilyMortgage { ltv: None },
    );
    line.amortization_term_months = Some(360);
    pool.rep_lines = Some(vec![line]);
    let mut deal = mortgage_deal(pool, maturity, 9_000_000.0, 1_000_000.0);
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::psa(1.5).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::sda(1.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.4, 12)
        .expect("valid model")
        .with_severity_vector(vec![0.45, 0.50, 0.55, 0.60])
        .expect("valid model");

    let run = simulate(&deal);
    let periods = &run.diagnostics.periods;
    let (ledger, settlements, expected_life) = include!("mortgage_pool.in");
    assert_eq!(ledger.len(), 360);
    assert_eq!(periods.len(), ledger.len());
    // A microdollar permits accumulated binary64 error over 360 periods on USD 10m.
    for (period, (date, interest, principal, defaults, recoveries, balance)) in
        periods.iter().zip(ledger)
    {
        assert_eq!(period.payment_date, date);
        for (field, actual, expected) in [
            ("interest", period.interest_collections, interest),
            ("principal", period.principal_collections, principal),
            ("defaults", period.defaults, defaults),
            ("recoveries", period.recoveries, recoveries),
            ("balance", period.pool_balance, balance),
        ] {
            assert_eq!(actual.currency(), Currency::USD);
            assert!(
                (actual.amount() - expected).abs() < 1e-6,
                "{date} {field} {actual:?} vs {expected}"
            );
        }
    }
    let last = periods.last().expect("final distribution");
    assert_eq!(last.pool_balance, usd(0.0));
    let releases: Vec<_> = last
        .non_waterfall_payments
        .iter()
        .filter(|p| p.source == NonWaterfallSource::RecoveryRelease)
        .collect();
    assert_eq!(releases.len(), settlements.len());
    for (payment, (date, amount)) in releases.into_iter().zip(settlements) {
        assert_eq!(payment.payment_date, date);
        assert_eq!(payment.principal.currency(), Currency::USD);
        assert!(
            (payment.principal.amount() - amount).abs() < 1e-6,
            "{date} terminal recovery {payment:?} vs {amount}"
        );
    }
    let life = repayment_life(
        periods
            .iter()
            .map(|p| (p.payment_date, p.principal_collections)),
        close(),
        Currency::USD,
        false,
    )
    .expect("valid principal ledger")
    .expect("positive repayments");
    // Allow sub-second differences from the Decimal reference's cash weights.
    assert!(
        (life - expected_life).abs() < 1e-10,
        "principal WAL {life} vs {expected_life}"
    );
}

/// A 10-year 6% commercial mortgage: interest-only for five years, then a
/// 30-year schedule on the full balance for the last five, leaving the
/// balance after 60 of 360 payments as the balloon.
#[test]
fn interest_only_then_thirty_year_schedule_reproduces_the_balance_path() {
    let maturity = d(2034, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Cmbs, Currency::USD);
    let mut loan =
        PoolAsset::fixed_rate_bond("L", usd(10_000_000.0), 0.06, maturity, DayCount::Thirty360);
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.amortization_term_months = Some(420);
    loan.io_months = Some(60);
    pool.assets.push(loan);
    let run = simulate(&mortgage_deal(pool, maturity, 9_000_000.0, 1_000_000.0));
    let periods = &run.diagnostics.periods;

    for period in &periods[..60] {
        assert!(
            period.principal_collections.amount() < 1e-6,
            "no scheduled principal inside the interest-only window: {} on {}",
            period.principal_collections.amount(),
            period.payment_date
        );
    }
    // Offline level-payment schedule in USD, 360 instalments at 6% nominal.
    let first_amortizing = periods[60].principal_collections.amount();
    assert!(
        (first_amortizing - 9_955.052_515).abs() < 1.0,
        "month 61 pays the first scheduled principal of the 30-year schedule: {first_amortizing}"
    );
    let balance_before_maturity = 9_318_796.751_042;
    let last = periods.last().expect("periods");
    assert!(
        (last.principal_collections.amount() - balance_before_maturity).abs() < 1.0,
        "the balloon is the balance after 59 of 360 payments: {} vs {balance_before_maturity}",
        last.principal_collections.amount()
    );
    assert_eq!(last.pool_balance.amount(), 0.0);
    assert!((run.tranches["A"].total_principal.amount() - 9_000_000.0).abs() < 1e-6);
    assert!((run.tranches["E"].total_principal.amount() - 1_000_000.0).abs() < 1e-6);
}

/// A rep line with a 360-month term at factor 0.5 (180 months seasoned)
/// amortizes its current balance over the 180 months left on the schedule.
#[test]
fn a_seasoned_rep_line_amortizes_over_the_remaining_term() {
    let maturity = d(2039, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    let mut line = RepLine::new(
        "LINE",
        usd(5_000_000.0),
        0.06,
        maturity,
        DayCount::Thirty360,
        AssetType::SingleFamilyMortgage { ltv: None },
    );
    line.seasoning_months = 180;
    line.amortization_term_months = Some(360);
    pool.rep_lines = Some(vec![line]);
    let run = simulate(&mortgage_deal(pool, maturity, 4_500_000.0, 500_000.0));
    // Offline level-payment schedule in USD, 180 instalments at 6% nominal.
    let first = run.diagnostics.periods[0].principal_collections.amount();
    assert!(
        (first - 17_192.841_402).abs() < 1.0,
        "first scheduled principal on a 180-month remaining schedule: {first}"
    );
    assert_eq!(
        run.diagnostics
            .periods
            .last()
            .expect("maturity")
            .pool_balance
            .amount(),
        0.0
    );
    assert!((run.tranches["A"].total_principal.amount() - 4_500_000.0).abs() < 1e-6);
    assert!((run.tranches["E"].total_principal.amount() - 500_000.0).abs() < 1e-6);

    // A term shorter than the loan's life is rejected.
    let mut short = AssetPool::new("P", DealType::Cmbs, Currency::USD);
    let mut loan =
        PoolAsset::fixed_rate_bond("L", usd(1_000_000.0), 0.06, maturity, DayCount::Thirty360);
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    short.assets.push(loan);
    let mut short = mortgage_deal(short, maturity, 900_000.0, 100_000.0);
    short.pool.assets[0].amortization_term_months = Some(60);
    assert!(
        short.run_simulation(&market(), close()).is_err(),
        "an amortization term inside the loan's life is rejected"
    );
}

fn zero_rate_deal(explicit_payment: bool, io_months: Option<u32>) -> StructuredCredit {
    let maturity = d(2025, 1, 1);
    let mut pool = AssetPool::new("ZERO", DealType::Cmbs, Currency::USD);
    let mut loan = PoolAsset::fixed_rate_bond(
        "ZERO",
        usd(12_000_000.0),
        0.0,
        maturity,
        DayCount::Thirty360,
    );
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.amortization_term_months = Some(12);
    loan.io_months = io_months;
    loan.contractual_payment = explicit_payment.then(|| usd(1_000_000.0));
    pool.assets.push(loan);
    mortgage_deal(pool, maturity, 10_800_000.0, 1_200_000.0)
}

#[test]
fn zero_rate_explicit_and_inferred_payments_amortize_and_converge() {
    for explicit in [false, true] {
        let deal = zero_rate_deal(explicit, None);
        let zero = simulate(&deal);
        assert_eq!(zero.diagnostics.periods.len(), 12);
        let balances = [
            11_000_000.0,
            10_000_000.0,
            9_000_000.0,
            8_000_000.0,
            7_000_000.0,
            6_000_000.0,
            5_000_000.0,
            4_000_000.0,
            3_000_000.0,
            2_000_000.0,
            1_000_000.0,
            0.0,
        ];
        for (i, period) in zero.diagnostics.periods.iter().enumerate() {
            let principal = period.principal_collections.amount();
            assert!(
                (principal - 1_000_000.0).abs() < 1e-6,
                "month {i}: {principal}"
            );
            assert!((period.pool_balance.amount() - balances[i]).abs() < 1e-6);
        }
        assert!((zero.tranches["A"].total_principal.amount() - 10_800_000.0).abs() < 1e-6);
        assert!((zero.tranches["E"].total_principal.amount() - 1_200_000.0).abs() < 1e-6);
        // The same dates/discount factors and nearly identical principal
        // imply continuity of principal PV and weighted average life.
        let mut small_rate_deal = deal;
        small_rate_deal.pool.assets[0].rate = 1e-10;
        let small = simulate(&small_rate_deal);
        assert_eq!(small.diagnostics.periods.len(), balances.len());
        for (period, balance) in small.diagnostics.periods.iter().zip(balances) {
            assert!((period.principal_collections.amount() - 1_000_000.0).abs() < 0.01);
            assert!((period.pool_balance.amount() - balance).abs() < 0.01);
        }
    }
}

#[test]
fn zero_rate_interest_only_window_defers_amortization() {
    let run = simulate(&zero_rate_deal(false, Some(3)));
    // USD 12m, three interest-only months followed by nine level instalments.
    const PAYMENT: f64 = 1_333_333.333_333_333_3;
    let principal = [
        0.0, 0.0, 0.0, PAYMENT, PAYMENT, PAYMENT, PAYMENT, PAYMENT, PAYMENT, PAYMENT, PAYMENT,
        PAYMENT,
    ];
    assert_eq!(run.diagnostics.periods.len(), principal.len());
    for (i, (period, expected)) in run.diagnostics.periods.iter().zip(principal).enumerate() {
        assert!(
            (period.principal_collections.amount() - expected).abs() < 1e-6,
            "month {i}: {} vs {expected}",
            period.principal_collections.amount()
        );
    }
}

#[test]
fn zero_rate_payment_scales_with_default_and_prepayment_survival() {
    let mut deal = zero_rate_deal(true, None);
    // 1% monthly defaults and 2% monthly prepayments, annualized offline.
    deal.credit_model.default_spec =
        DefaultModelSpec::constant_cdr(0.113_615_128_283_870_77).expect("valid model");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.215_283_276_265_200_16).expect("valid model");
    let run = simulate(&deal);
    // Offline USD amortization ledger. Monthly default, principal collected
    // (scheduled plus prepayment) and performing balance before the balloon.
    let schedule = [
        (120_000.0, 1_207_800.0, 10_672_200.0),
        (106_722.0, 1_152_597.6, 9_412_880.4),
        (94_128.804, 1_099_612.688_328, 8_219_138.907_672),
        (
            82_191.389_076_72,
            1_048_762.124_618_95,
            7_088_185.393_976_33,
        ),
        (70_881.853_939_76, 999_965.754_455_21, 6_017_337.785_581_36),
        (60_173.377_855_81, 953_146.305_236_09, 5_004_018.102_489_46),
        (50_040.181_024_89, 908_229.285_601_84, 4_045_748.635_862_73),
        (40_457.486_358_63, 865_142.888_292_88, 3_140_148.261_211_21),
        (31_401.482_612_11, 823_817.896_328_76, 2_284_928.882_270_34),
        (22_849.288_822_7, 784_187.592_395_18, 1_477_892.001_052_46),
        (14_778.920_010_52, 746_187.671_331_38, 716_925.409_710_55),
    ];
    for (i, (default, principal, balance)) in schedule.into_iter().enumerate() {
        let period = &run.diagnostics.periods[i];
        assert!(
            (period.defaults.amount() - default).abs() < 1e-6,
            "default month {i}"
        );
        assert!(
            (period.principal_collections.amount() - principal).abs() < 1e-6,
            "principal month {i}"
        );
        assert!(
            (period.pool_balance.amount() - balance).abs() < 1e-6,
            "balance month {i}"
        );
    }
}
