//! Cashflow sensitivity sweep tests for structured credit instruments.
//!
//! These tests verify that changing CDR/CPR/Recovery/Recovery Lag parameters
//! produces correctly directional and correctly sized changes in pool cashflows
//! and tranche distributions.
//!
//! # Market Standard References
//!
//! - Higher CDR → more defaults → less interest, more losses → lower tranche cashflows
//! - Higher CPR → faster prepayment → shorter WAL, less total interest
//! - Higher Recovery → more recovered from defaults → more cash through waterfall
//! - Longer Recovery Lag → same total recovery but delayed → lower PV
//!
//! # INTEX Parity
//!
//! These sweeps replicate the standard scenario analysis performed by INTEX:
//! Run the deal under a grid of CDR/CPR/severity assumptions and verify
//! monotonic behavior of key outputs (WAL, total interest, total principal,
//! tranche cashflows, OC ratios).

use finstack_quant_cashflows::aggregation::cash_total;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CreditRating, InstrumentId};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, PoolAsset, SimulationRun, StructuredCredit, Tranche,
    TrancheStructure,
};
use time::Month;
use time::macros::date;

// Test Helpers

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::October, 5).unwrap()
}

fn closing() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn maturity() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn create_pool() -> AssetPool {
    let mut pool = AssetPool::new("SWEEP_POOL", DealType::Clo, Currency::USD);

    for i in 0..10 {
        pool.assets.push(PoolAsset {
            day_count: finstack_quant_core::dates::DayCount::Act360,
            id: InstrumentId::new(format!("LOAN_{}", i)),
            asset_type: AssetType::FirstLienLoan {},
            balance: Money::new(25_000_000.0, Currency::USD).expect("valid money fixture"),
            rate: 0.08,
            spread_bp: Some(400.0),
            forward_curve_id: Some("SOFR-3M".to_string()),
            index_floor_bp: None,
            reset_lag_days: Some(2),
            maturity: maturity(),
            rating: Some(CreditRating::BB),
            industry: Some(format!("Industry_{}", i % 5)),
            obligor_id: Some(format!("OBLIGOR_{}", i)),
            defaulted: false,
            recovery_amount: None,
            default_date: None,
            purchase_price: None,
            acquisition_date: Some(as_of()),
            origination_date: None,
            smm_override: None,
            mdr_override: None,
            recovery_rate: None,
            commitment: None,
            contractual_payment: None,
            amortization_term_months: None,
            io_months: None,
            market_price_pct: None,
            delinquency_buckets: None,
            arrears_interest: None,
            arrears_principal: None,
            advances: None,
            balloon: None,
            prepayment_penalty: None,
            special_servicing: None,
            noi: None,
            liquidation: None,
        });
    }

    pool
}

fn create_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "CLASS_A",
        30.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(175_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        maturity(),
    )
    .unwrap();

    let mezz = Tranche::new(
        "CLASS_B",
        10.0,
        30.0,
        TrancheSeniority::Mezzanine,
        Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        },
        maturity(),
    )
    .unwrap();

    let equity = Tranche::new(
        "EQUITY",
        0.0,
        10.0,
        TrancheSeniority::Equity,
        Money::new(25_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        },
        maturity(),
    )
    .unwrap();

    TrancheStructure::new(vec![senior, mezz, equity]).unwrap()
}

fn create_market() -> MarketContext {
    let discount = DiscountCurve::builder("USD_OIS")
        .base_date(as_of())
        .knots(vec![(0.0, 1.0), (0.25, 0.9875), (1.0, 0.95), (5.0, 0.78)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let forward = ForwardCurve::builder("SOFR-3M")
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (0.125, 0.993761726829577),
            (0.25, 0.987546939169827),
            (0.375, 0.98135568375037),
            (0.5, 0.97518800590862),
            (0.625, 0.969043949595689),
            (0.75, 0.962923557382358),
            (0.875, 0.956826870465128),
            (1.0, 0.950753928672327),
            (1.125, 0.944697389993104),
            (1.25, 0.938650099695679),
            (1.375, 0.932612375318451),
            (1.5, 0.926584531468335),
            (1.625, 0.920566879800429),
            (1.75, 0.914559728998251),
            (1.875, 0.90856338475459),
            (2.0, 0.902578149752926),
            (2.1875, 0.893642726250994),
            (2.375, 0.884775025292286),
            (2.5625, 0.875974788465878),
            (2.75, 0.867241755208159),
            (2.9375, 0.85857566284855),
            (3.125, 0.84997624665501),
            (3.3125, 0.841443239879327),
            (3.5, 0.832976373802199),
            (3.6875, 0.824575377778082),
            (3.875, 0.816239979279819),
            (4.0625, 0.807969903943038),
            (4.25, 0.799764875610314),
            (4.4375, 0.79162461637509),
            (4.625, 0.783548846625366),
            (4.8125, 0.775537285087136),
            (5.0, 0.767589648867573),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let first_period_fixing = ScalarTimeSeries::new(
        "FIXING:SOFR-3M",
        vec![
            (
                Date::from_calendar_date(2025, Month::September, 29).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2025, Month::October, 1).unwrap(),
                0.05,
            ),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert_series(first_period_fixing)
}

/// Build a CLO with specified behavioral parameters.
fn build_clo(cpr: f64, cdr: f64, recovery: f64, recovery_lag: u32) -> StructuredCredit {
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "SWEEP_CLO".into(),
            pool: create_pool(),
            tranches: create_tranches(),
            closing_date: closing(),
            maturity: maturity(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
    clo.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
    clo.credit_model.recovery_spec =
        RecoveryModelSpec::constant(recovery, recovery_lag).expect("valid model");
    clo
}

fn run_full(clo: &StructuredCredit, market: &MarketContext) -> SimulationRun {
    clo.run_simulation(market, as_of()).expect("CLO simulation")
}

// Offline QuantLib 1.43 quarterly calendar to December 31, 2030.
// USD 250m at the 3m log-linear forward plus 400 bp, ACT/360 with
// 29 September 2025 fixing. Later term SOFR quotes fix two SOFR days before
// the coupon and run three months from spot, two SOFR days on. Quarterly
// default survival precedes prepayment. Defaults accrue half a period.
// Cash includes all recoveries, even when settled beyond legal final.
// One cent allows for floating point summation across ten collateral rows.
fn check_cash(run: &SimulationRun, expected: f64) {
    assert_eq!(run.tranches.len(), 3);
    let rows: Vec<_> = run
        .tranches
        .values()
        .flat_map(|note| note.cashflows.iter().copied())
        .collect();
    let cash = cash_total(&rows, Currency::USD).expect("USD receipts");
    assert!(
        (cash.amount() - expected).abs() < 0.01,
        "USD cash {cash}, expected {expected}"
    );
}

#[test]
fn sweep_cdr_increases_reduce_total_tranche_cash() {
    let market = create_market();
    // Default amounts for the first 3-month exposure and full-life USD cash.
    for (cdr, first_default, total) in [
        (0.0, 0.0, 345_716_424.720_937),
        (0.02, 1_259_485.901_828, 329_410_701.753_798),
        (0.05, 3_185_363.774_642, 306_951_063.571_303),
        (0.10, 6_499_063.393_676, 274_350_691.751_144),
        (0.15, 9_953_852.648_953, 247_044_548.160_706),
    ] {
        let run = run_full(&build_clo(0.10, cdr, 0.40, 12), &market);
        let period = &run.diagnostics.periods[0];
        assert_eq!(period.payment_date, date!(2026 - 01 - 02));
        assert!((period.defaults.amount() - first_default).abs() < 0.01);
        check_cash(&run, total);
    }
}

#[test]
fn sweep_cdr_increases_reduce_equity_distributions() {
    let market = create_market();
    // ACT/360, Q4 2025. Pool coupon 9% before the default haircut.
    // A and B receive their full contractual coupons.
    for (cdr, first_equity) in [
        (0.0, 2_619_444.444_444),
        (0.02, 2_604_960.356_573),
        (0.05, 2_582_812.761_036),
        (0.10, 2_544_705.215_417),
    ] {
        let run = run_full(&build_clo(0.10, cdr, 0.40, 12), &market);
        let first = run.tranches["EQUITY"].interest_flows[0];
        assert_eq!(first.0, date!(2026 - 01 - 02));
        assert!(
            (first.1.amount() - first_equity).abs() < 0.01,
            "equity {:?}",
            first
        );
    }
}

#[test]
fn sweep_cpr_increases_reduce_total_interest() {
    let market = create_market();
    let mut senior = Vec::new();
    for (cpr, total) in [
        (0.0, 351_849_558.976_869),
        (0.05, 339_944_510.013_512),
        (0.10, 329_410_701.753_798),
        (0.20, 311_916_866.207_306),
        (0.30, 298_382_211.517_439),
    ] {
        let run = run_full(&build_clo(cpr, 0.02, 0.40, 12), &market);
        check_cash(&run, total);
        let a = &run.tranches["CLASS_A"];
        senior.push(a.total_interest.amount());
        assert!(a.final_balance.amount().abs() < 0.01);
    }
    assert!(senior.windows(2).all(|pair| pair[0] > pair[1]));
}

#[test]
fn sweep_higher_recovery_increases_total_cash() {
    let market = create_market();
    for (recovery, total) in [(0.0, 288_357_950.607_073), (0.80, 325_544_176.535_532)] {
        let run = run_full(&build_clo(0.10, 0.05, recovery, 6), &market);
        check_cash(&run, total);
    }
}

#[test]
fn sweep_recovery_rate_affects_equity_more_than_senior() {
    let market = create_market();
    let low = run_full(&build_clo(0.10, 0.05, 0.20, 6), &market);
    let high = run_full(&build_clo(0.10, 0.05, 0.60, 6), &market);
    check_cash(&low, 297_654_507.089_188);
    check_cash(&high, 316_247_620.053_417);
    // The senior class pays off in either case. Only the higher
    // recovery restores residual capital after the debt is paid.
    for run in [&low, &high] {
        assert!((run.tranches["CLASS_A"].total_principal.amount() - 175_000_000.0).abs() < 0.01);
    }
    assert!(low.tranches["EQUITY"].total_principal.amount().abs() < 0.01);
    assert!(high.tranches["EQUITY"].total_principal.amount() > 0.0);
}

#[test]
fn sweep_recovery_lag_affects_cash_timing() {
    let market = create_market();
    // The January 2 claim misses the July 1 distribution at a six-month
    // lag, so both Q4 and Q1 claims are paid on October 1.
    for (lag, day, amount) in [
        (0, date!(2026 - 01 - 02), 1_274_145.509_857),
        (6, date!(2026 - 10 - 01), 2_499_355.577_487),
        (12, date!(2027 - 01 - 04), 1_274_145.509_857),
        (24, date!(2028 - 01 - 03), 1_274_145.509_857),
    ] {
        let run = run_full(&build_clo(0.10, 0.05, 0.40, lag), &market);
        let first = run
            .diagnostics
            .periods
            .iter()
            .find(|p| p.recoveries.amount() > 0.0)
            .expect("first recovery");
        assert_eq!(first.payment_date, day, "lag {lag}");
        assert!(
            (first.recoveries.amount() - amount).abs() < 0.01,
            "lag {lag}, recovery {}",
            first.recoveries
        );
        check_cash(&run, 306_951_063.571_303);
    }
}

#[test]
fn stress_scenario_base_vs_stressed() {
    let market = create_market();
    let base = run_full(&build_clo(0.10, 0.02, 0.40, 12), &market);
    let stress = run_full(&build_clo(0.10, 0.15, 0.20, 18), &market);
    check_cash(&base, 329_410_701.753_798);
    check_cash(&stress, 223_847_714.592_711);
    assert!(base.tranches["EQUITY"].total_principal.amount() > 0.0);
    assert!(stress.tranches["EQUITY"].total_principal.amount().abs() < 0.01);
    assert!(
        base.tranches["EQUITY"].total_interest.amount()
            > stress.tranches["EQUITY"].total_interest.amount()
    );
    assert!(stress.tranches["CLASS_A"].total_principal.amount() > 0.0);
}

// Single-tranche accessor

#[test]
fn tranche_cashflows_returns_one_class_and_reports_unknown_ids() {
    let market = create_market();
    let clo = build_clo(0.10, 0.02, 0.40, 12);
    let all = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let senior = clo
        .tranche_cashflows("CLASS_A", &market, as_of())
        .expect("senior class");
    let expected = all.get("CLASS_A").expect("senior class in the full run");
    assert_eq!(senior.total_interest, expected.total_interest);
    assert_eq!(senior.total_principal, expected.total_principal);

    let error = clo
        .tranche_cashflows("NOT_A_CLASS", &market, as_of())
        .expect_err("unknown tranche");
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::NotFound);
    assert!(error.to_string().contains("NOT_A_CLASS"), "{error}");
}

// PIK (Payment-in-Kind) Accretion Tests

#[test]
fn pik_accretion_increases_tranche_balance_on_shortfall() {
    let market = create_market();
    // Contractual PIK on an intentionally high-coupon mezzanine class.
    // At zero defaults and prepayment, first-quarter interest proceeds
    // are USD 5.75m and senior A takes USD 2,236,111.11. Mezzanine
    // accrues 35% on USD 50m over 92 ACT/360 days.
    let mut clo = build_clo(0.0, 0.0, 0.4, 12);
    let note = clo
        .tranches
        .tranches
        .iter_mut()
        .find(|t| t.id.as_str() == "CLASS_B")
        .expect("CLASS_B");
    note.coupon = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(35, 2),
    };
    note.pik_enabled = true;
    let run = run_full(&clo, &market);
    let mezz = &run.tranches["CLASS_B"];
    assert_eq!(mezz.pik_flows[0].0, date!(2026 - 01 - 02));
    assert!((mezz.pik_flows[0].1.amount() - 958_333.333_333_333).abs() < 0.01);
    assert!(
        (mezz.accrual_periods[1].opening_balance.amount() - 50_958_333.333_333_336).abs() < 0.01
    );
    assert_eq!(mezz.total_deferred.amount(), 0.0);
    assert!(mezz.total_pik.amount() > 958_333.33);
}

#[test]
fn full_simulation_total_distributed_consistent() {
    let market = create_market();
    let run = run_full(&build_clo(0.10, 0.02, 0.40, 12), &market);
    check_cash(&run, 329_410_701.753_798);
    // Q4 paid coupons, plus senior principal from 10% annual CPR on survivors.
    for (id, coupon) in [
        ("CLASS_A", 2_236_111.111_111),
        ("CLASS_B", 894_444.444_444),
        ("EQUITY", 2_604_960.356_573),
    ] {
        let note = &run.tranches[id];
        let (day, interest) = note.interest_flows[0];
        assert_eq!(day, date!(2026 - 01 - 02));
        assert!((interest.amount() - coupon).abs() < 0.01);
    }
    assert!(
        (run.tranches["CLASS_A"].principal_flows[0].1.amount() - 6_466_321.478_798).abs() < 0.01
    );
}

#[test]
fn full_simulation_non_negative_flows() {
    // All cashflow amounts should be non-negative
    let market = create_market();
    let clo = build_clo(0.10, 0.02, 0.40, 12);

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    for (tranche_id, tc) in &results {
        for (date, amount) in &tc.cashflows {
            assert!(
                amount.amount() >= 0.0,
                "Tranche {} at {:?}: negative cashflow {}",
                tranche_id,
                date,
                amount.amount()
            );
        }

        for (date, amount) in &tc.interest_flows {
            assert!(
                amount.amount() >= 0.0,
                "Tranche {} at {:?}: negative interest {}",
                tranche_id,
                date,
                amount.amount()
            );
        }

        for (date, amount) in &tc.principal_flows {
            assert!(
                amount.amount() >= 0.0,
                "Tranche {} at {:?}: negative principal {}",
                tranche_id,
                date,
                amount.amount()
            );
        }
    }
}

// Zero CDR/CPR Baseline Tests

#[test]
fn zero_cdr_zero_cpr_returns_all_principal_at_maturity() {
    // With no defaults and no prepayments, all principal should
    // be returned as balloon payments when assets mature
    let market = create_market();
    let clo = build_clo(0.0, 0.0, 0.40, 12);

    let results = run_full(&clo, &market);

    check_cash(&results, 373_308_337.753_277);
    for (id, amount) in [
        ("CLASS_A", 175_000_000.0),
        ("CLASS_B", 50_000_000.0),
        ("EQUITY", 25_000_000.0),
    ] {
        let note = &results.tranches[id];
        assert!((note.total_principal.amount() - amount).abs() < 0.01);
        assert!(note.final_balance.amount().abs() < 0.01);
    }
}
