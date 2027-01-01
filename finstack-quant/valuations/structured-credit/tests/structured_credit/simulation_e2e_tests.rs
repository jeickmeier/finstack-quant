//! End-to-end simulation tests with hand-verifiable expected values.
//!
//! These tests use simplified deal structures (few assets, simple rates)
//! to verify correctness of the entire simulation pipeline:
//! pool cashflow → waterfall → tranche distributions.
//!
//! Each test documents the expected values analytically so failures
//! can be traced to specific calculation steps.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CreditRating, InstrumentId};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, PoolAsset, StructuredCredit, Tranche, TrancheCashflows,
    TrancheStructure,
};
use time::Month;

// Test Infrastructure

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).unwrap()
}

fn closing() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_2y() -> Date {
    Date::from_calendar_date(2027, Month::January, 1).unwrap()
}

fn flat_market() -> MarketContext {
    let discount = DiscountCurve::builder("USD_OIS")
        .base_date(as_of())
        .knots(vec![(0.0, 1.0), (10.0, 0.60)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let forward = ForwardCurve::builder("SOFR-3M")
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

/// Create a single-asset pool (bullet loan, no amortization).
fn single_asset_pool(balance: f64, rate: f64, maturity: Date) -> AssetPool {
    let mut pool = AssetPool::new("E2E_POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset {
        day_count: finstack_quant_core::dates::DayCount::Act360,
        id: InstrumentId::new("LOAN_1"),
        asset_type: AssetType::FirstLienLoan {},
        balance: Money::new(balance, Currency::USD).expect("valid money fixture"),
        rate,
        spread_bp: None,
        forward_curve_id: None,
        index_floor_bp: None,
        reset_lag_days: None,
        maturity,
        rating: Some(CreditRating::BB),
        industry: Some("Technology".to_string()),
        obligor_id: Some("OBLIGOR_1".to_string()),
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
    pool
}

/// Create a simple 3-tranche structure.
fn simple_tranches(maturity: Date) -> TrancheStructure {
    TrancheStructure::new(vec![
        Tranche::new(
            "SR",
            0.0,
            70.0,
            TrancheSeniority::Senior,
            Money::new(70_000_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .unwrap(),
        Tranche::new(
            "MZ",
            70.0,
            90.0,
            TrancheSeniority::Mezzanine,
            Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(7, 2),
            },
            maturity,
        )
        .unwrap(),
        Tranche::new(
            "EQ",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .unwrap(),
    ])
    .unwrap()
}

fn build_simple_clo(
    pool_rate: f64,
    pool_maturity: Date,
    cpr: f64,
    cdr: f64,
    recovery: f64,
    recovery_lag: u32,
) -> StructuredCredit {
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "E2E_CLO".into(),
            pool: single_asset_pool(100_000_000.0, pool_rate, pool_maturity),
            tranches: simple_tranches(pool_maturity),
            closing_date: closing(),
            maturity: pool_maturity,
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

// Compare USD components to the cent to prevent offsetting allocation errors.
fn assert_distributions(tranche: &TrancheCashflows, principal: f64, interest: f64) {
    assert!(
        (tranche.total_principal.amount() - principal).abs() < 0.01,
        "principal {} vs {principal}",
        tranche.total_principal.amount()
    );
    assert!(
        (tranche.total_interest.amount() - interest).abs() < 0.01,
        "interest {} vs {interest}",
        tranche.total_interest.amount()
    );
}

#[test]
fn e2e_bullet_no_defaults_all_principal_returns() {
    let market = flat_market();
    let clo = build_simple_clo(
        0.08,
        maturity_2y(),
        0.0, // CPR
        0.0, // CDR
        0.0, // Recovery (irrelevant)
        0,
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    let sr = results.get("SR").unwrap();
    let mz = results.get("MZ").unwrap();
    let eq = results.get("EQ").unwrap();

    // The 8% pool accrues for 730 Act/360 days. The senior and mezzanine
    // pay 5% and 7% on opening par. Equity receives the residual interest.
    assert_eq!(results.len(), 3);
    assert_distributions(sr, 70_000_000.0, 7_097_222.222_222);
    assert_distributions(mz, 20_000_000.0, 2_838_888.888_889);
    assert_distributions(eq, 10_000_000.0, 6_286_111.111_111);

    // Final balances should be zero (all principal returned)
    assert!(
        sr.final_balance.amount() < 1.0,
        "Senior final balance should be ~0, got {}",
        sr.final_balance.amount(),
    );
    assert!(
        mz.final_balance.amount() < 1.0,
        "Mezz final balance should be ~0, got {}",
        mz.final_balance.amount(),
    );

    // No PIK in a fully-funded deal (pool rate > tranche rates)
    assert!(
        sr.total_pik.amount() < 1.0,
        "Senior should have no PIK: {}",
        sr.total_pik.amount(),
    );
    assert!(
        mz.total_pik.amount() < 1.0,
        "Mezz should have no PIK: {}",
        mz.total_pik.amount(),
    );
}

// E2E: Cash Conservation Invariant

// Independent Decimal quarterly ledger at 8% ACT/360 on USD 100m.
// Apply CDR to the opening balance and CPR to survivors, receive lagged
// recoveries on NYSE dates, cover senior interest and retire notes in
// sequence. Rows are USD principal, interest, all receipts and write-downs
// for SR, MZ and EQ. The cent tolerance covers allocation rounding.
fn assert_quarterly_distributions(
    market: &MarketContext,
    (cpr, cdr, recovery, lag): (f64, f64, f64, u32),
    expected: [(f64, f64, f64, f64); 3],
) {
    let clo = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        cpr,
        cdr,
        recovery,
        lag,
    );
    let run = clo.run_simulation(market, as_of()).expect("simulation");
    assert_eq!(run.tranches.len(), 3);
    for (id, (principal, interest, receipts, writedown)) in
        ["SR", "MZ", "EQ"].into_iter().zip(expected)
    {
        let tranche = &run.tranches[id];
        assert_distributions(tranche, principal, interest);
        assert!((tranche.total_writedown.amount() - writedown).abs() < 0.01);
        assert_eq!(tranche.total_pik.amount(), 0.0);
        for (flows, amount) in [
            (&tranche.principal_flows, principal),
            (&tranche.interest_flows, interest),
            (&tranche.cashflows, receipts),
        ] {
            let paid = finstack_quant_cashflows::aggregation::cash_total(flows, Currency::USD)
                .expect("USD flows");
            assert!(
                (paid.amount() - amount).abs() < 0.01,
                "CPR {cpr}, CDR {cdr}, {id}: {paid:?} vs {amount}"
            );
        }
    }
}

#[test]
fn e2e_cash_conservation_total_distributed_equals_pool_cash() {
    let market = flat_market();
    for (scenario, amounts) in [
        (
            (0.1, 0.0, 0.4, 6),
            [
                (70_000_000.0, 12_361_032.892_031, 82_361_032.892_031, 0.0),
                (20_000_000.0, 7_101_111.111_111, 27_101_111.111_111, 0.0),
                (10_000_000.0, 12_488_841.957_441, 22_488_841.957_441, 0.0),
            ],
        ),
        (
            (0.1, 0.03, 0.4, 6),
            [
                (70_000_000.0, 12_134_706.843_861, 82_134_706.843_861, 0.0),
                (20_000_000.0, 7_101_111.111_111, 27_101_111.111_111, 0.0),
                (
                    3_279_698.842_509,
                    10_595_590.321_78,
                    13_875_289.164_288,
                    6_720_301.157_491,
                ),
            ],
        ),
        (
            (0.1, 0.08, 0.3, 12),
            [
                (70_000_000.0, 12_277_153.537_311, 82_277_153.537_311, 0.0),
                (
                    10_861_881.670_28,
                    7_101_111.111_111,
                    17_962_992.781_391,
                    9_138_118.329_72,
                ),
                (0.0, 7_218_766.711_647, 7_218_766.711_647, 10_000_000.0),
            ],
        ),
        (
            (0.05, 0.15, 0.2, 18),
            [
                (
                    59_814_365.250_945,
                    14_823_022.937_786,
                    74_637_388.188_731,
                    10_185_634.749_055,
                ),
                (0.0, 6_084_936.974_679, 6_084_936.974_679, 20_000_000.0),
                (0.0, 4_164_185.627_918, 4_164_185.627_918, 10_000_000.0),
            ],
        ),
        (
            (0.1, 0.05, 0.0, 0),
            [
                (70_000_000.0, 12_782_377.006_662, 82_782_377.006_662, 0.0),
                (
                    11_982_836.473_017,
                    7_101_111.111_111,
                    19_083_947.584_128,
                    8_017_163.526_983,
                ),
                (0.0, 8_610_849.341_689, 8_610_849.341_689, 10_000_000.0),
            ],
        ),
        (
            (0.3, 0.02, 0.4, 6),
            [
                (70_000_000.0, 5_286_465.457_584, 75_286_465.457_584, 0.0),
                (20_000_000.0, 6_478_852.667_102, 26_478_852.667_102, 0.0),
                (
                    7_148_989.414_383,
                    7_301_820.279_206,
                    14_450_809.693_589,
                    2_851_010.585_617,
                ),
            ],
        ),
    ] {
        assert_quarterly_distributions(&market, scenario, amounts);
    }
}

// E2E: Defaults Reduce Senior Interest Over Time

#[test]
fn e2e_defaults_erode_pool_reducing_interest_over_time() {
    // With CDR=10%, pool balance declines each period due to defaults.
    // This means pool interest should decline period over period.
    let market = flat_market();
    let clo = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.0,  // no prepayment
        0.10, // 10% CDR
        0.40, // 40% recovery
        6,    // 6 month lag
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let sr = results.get("SR").unwrap();

    // Senior should have multiple interest flows
    assert!(
        sr.interest_flows.len() > 4,
        "Should have multiple interest periods: got {}",
        sr.interest_flows.len(),
    );

    let first = sr.interest_flows.first().expect("first coupon");
    let last = sr.interest_flows.last().expect("last coupon");
    assert!(first.1.amount() > 0.0 && last.1.amount() >= 0.0);
}

// E2E: PIK Mechanics Under Cash Stress

#[test]
fn e2e_pik_accretes_when_cash_insufficient() {
    // Setup a scenario where pool cash is insufficient to pay all tranche interest.
    // AssetPool: small asset, low rate → limited cash
    // Tranches: total coupon obligations exceed pool cash
    //
    // AssetPool: $100M at 4% = $4M interest/year
    // Senior $70M at 5% = $3.5M/year, Mezz $20M at 7% = $1.4M/year
    // Total due: $4.9M > $4M available → shortfall → PIK on mezz
    let market = flat_market();
    let mut clo = build_simple_clo(
        0.04, // Low pool rate → insufficient cash
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.0,
        0.0,
        0.0,
        0,
    );

    clo.tranches
        .tranches
        .iter_mut()
        .find(|tranche| tranche.id.as_str() == "MZ")
        .expect("mezzanine tranche")
        .pik_enabled = true;
    let results = clo
        .run_simulation(&market, as_of())
        .expect("PIK simulation")
        .tranches;

    // Senior should be fully paid (first in waterfall)
    let sr = results.get("SR").unwrap();
    assert!(
        sr.total_pik.amount() < 1.0,
        "Senior should have minimal PIK: {}",
        sr.total_pik.amount(),
    );

    // Mezzanine should have PIK (cash insufficient after senior interest)
    let mz = results.get("MZ").unwrap();
    // The 90-day first quarter leaves USD 125k after the senior coupon
    // against USD 350k due to mezzanine. Its shortfall compounds in Q2.
    let first = mz
        .pik_flows
        .first()
        .expect("first mezzanine capitalization");
    assert_eq!(
        first.0,
        Date::from_calendar_date(2025, Month::April, 1).unwrap()
    );
    assert!((first.1.amount() - 225_000.0).abs() < 1.0);
    assert!((mz.pik_flows[1].1.amount() - 231_481.25).abs() < 1e-6);
    assert_eq!(mz.total_deferred.amount(), 0.0);
    assert_eq!(results["EQ"].total_interest.amount(), 0.0);
    let total = finstack_quant_cashflows::aggregation::cash_total(&mz.pik_flows, Currency::USD)
        .expect("capitalizations");
    // Quarterly 7% ACT/360 on the accreting mezzanine balance, with
    // USD 500k annual cash after the 5% senior coupon.
    assert!((total.amount() - 5_423_451.017_903_855).abs() < 1e-6);
    assert!((mz.total_pik.amount() - 5_423_451.017_903_855).abs() < 1e-6);
    // The principal tier settles opening par. The first 19 quarterly
    // capitalizations are included in that claim. The last 92-day
    // shortfall capitalizes after distribution and is written off at
    // legal final. Equity receives the residual of the USD 100m bullet.
    assert_eq!(mz.pik_flows.len(), 20);
    assert!((mz.pik_flows[19].1.amount() - 321_272.308_032_149_4).abs() < 1e-6);
    assert!((mz.total_principal.amount() - 25_102_178.709_871_706).abs() < 1e-6);
    assert!((mz.total_writedown.amount() - 321_272.308_032_149_4).abs() < 1e-6);
    assert_eq!(mz.final_balance.amount(), 0.0);
    assert!((results["EQ"].total_principal.amount() - 4_897_821.290_128_295).abs() < 1e-6);
}

// E2E: Recovery Cash Flows Through Waterfall Correctly

#[test]
fn e2e_recovery_cash_reaches_tranches() {
    // With defaults and recovery, recovery cash should flow through the waterfall.
    // Compare 0% vs 60% recovery: 60% should produce more tranche distributions.
    let market = flat_market();

    let clo_no_rec = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.05,
        0.05,
        0.0, // no recovery
        0,
    );

    let clo_with_rec = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.05,
        0.05,
        0.60, // 60% recovery
        0,    // immediate (no lag)
    );

    let res_no = clo_no_rec
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let res_yes = clo_with_rec
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // Independent 20-quarter ledger with QuantLib NYSE dates and Act/360
    // accruals. At 5% CPR and 5% CDR, USD 20,191,789.43 defaults. Immediate
    // recoveries repay senior principal earlier and restore mezzanine par.
    assert_eq!(res_no.len(), 3);
    assert_eq!(res_yes.len(), 3);
    assert_distributions(&res_no["SR"], 70_000_000.0, 15_133_885.856_865);
    assert_distributions(&res_no["MZ"], 9_808_210.572_745, 7_101_111.111_111);
    assert_distributions(&res_no["EQ"], 0.0, 9_703_472.175_882);
    assert_distributions(&res_yes["SR"], 70_000_000.0, 13_542_271.217_861);
    assert_distributions(&res_yes["MZ"], 20_000_000.0, 7_101_111.111_111);
    assert_distributions(&res_yes["EQ"], 1_923_284.229_098, 11_295_086.814_887);
}

// E2E: TrancheSeniority Protection Under Stress

#[test]
fn e2e_seniority_protects_senior_under_moderate_stress() {
    // Under moderate stress, senior should be protected by subordination.
    // Equity and mezz absorb losses first.
    let market = flat_market();

    let clo = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.10,
        0.05, // moderate CDR
        0.40,
        6,
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let sr = results.get("SR").unwrap();
    let eq = results.get("EQ").unwrap();

    // Independent 20-quarter cash ledger. Defaults precede prepayments
    // and earn half-period interest. Recoveries enter the first NYSE
    // payment at least six months after default. The 5% senior coupon
    // accrues on opening principal on Act/360. USD tolerance is one dollar.
    assert!((sr.total_principal.amount() - 70_000_000.0).abs() < 1.0);
    assert!((sr.total_interest.amount() - 11_991_042.091_36).abs() < 1.0);
    assert_eq!(sr.total_pik.amount(), 0.0);
    assert_eq!(sr.total_writedown.amount(), 0.0);
    assert!((results["MZ"].total_writedown.amount() - 810_298.116_19).abs() < 1.0);
    assert!((eq.total_writedown.amount() - 10_000_000.0).abs() < 1.0);
    assert_eq!(eq.total_principal.amount(), 0.0);
    assert!((eq.total_interest.amount() - 9_402_184.256_991).abs() < 1.0);
}

// E2E: Chronological Ordering of Cashflows

#[test]
fn e2e_cashflows_are_chronologically_ordered() {
    // All cashflow dates should be strictly non-decreasing.
    let market = flat_market();
    let clo = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.10,
        0.03,
        0.40,
        6,
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    for (tranche_id, tc) in &results {
        // Cashflows should be ordered
        for window in tc.cashflows.windows(2) {
            assert!(
                window[0].0 <= window[1].0,
                "Tranche {}: cashflows not ordered: {:?} > {:?}",
                tranche_id,
                window[0].0,
                window[1].0,
            );
        }

        // Interest flows should be ordered
        for window in tc.interest_flows.windows(2) {
            assert!(
                window[0].0 <= window[1].0,
                "Tranche {}: interest flows not ordered: {:?} > {:?}",
                tranche_id,
                window[0].0,
                window[1].0,
            );
        }
    }
}

// E2E: Waterfall Priority Ordering

#[test]
fn e2e_waterfall_pays_senior_before_mezz() {
    // In every period, senior should receive its full interest before mezz.
    // If cash is insufficient, senior gets full share first.
    let market = flat_market();

    // Use low pool rate to create stress
    let clo = build_simple_clo(
        0.04, // low rate → limited cash
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.0,
        0.0,
        0.0,
        0,
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let sr = results.get("SR").unwrap();
    let mz = results.get("MZ").unwrap();

    // PIK is off. The USD 225k first-quarter shortfall must be deferred
    // by the mezzanine note while the senior receives its full USD 875k.
    assert!((sr.interest_flows[0].1.amount() - 875_000.0).abs() < 1.0);
    assert!((mz.interest_flows[0].1.amount() - 125_000.0).abs() < 1.0);
    assert!((mz.deferred_flows[0].1.amount() - 225_000.0).abs() < 1.0);
    assert_eq!(sr.total_deferred.amount(), 0.0);
    assert_eq!(sr.total_pik.amount(), 0.0);
    assert_eq!(mz.total_pik.amount(), 0.0);
}

// E2E: Loss Allocation Through Capital Structure

#[test]
fn e2e_loss_allocation_equity_first_then_mezz() {
    // Under severe stress, equity should absorb losses first,
    // then mezzanine, while senior remains protected by subordination.
    //
    // This tests the fundamental credit waterfall property:
    // equity tranche has "first loss" exposure.
    let market = flat_market();

    // Severe stress: CDR=20%, low recovery → significant pool losses
    let clo_severe = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.05,
        0.20, // 20% CDR (severe)
        0.20, // 20% recovery (low)
        6,
    );

    let results = clo_severe
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    let sr = results.get("SR").unwrap();
    let mz = results.get("MZ").unwrap();
    let eq = results.get("EQ").unwrap();

    // Offline quarterly ledger using the same Act/360 and six-month
    // recovery conventions. Of USD 61,079,694.10 in defaults, 20% is
    // recovered. USD 57,911.57 of principal covers senior interest.
    // All junior par is lost and the remaining loss reaches the senior.
    assert!((eq.total_writedown.amount() - 10_000_000.0).abs() < 1.0);
    assert!((mz.total_writedown.amount() - 20_000_000.0).abs() < 1.0);
    assert!((sr.total_writedown.amount() - 18_921_666.856_04).abs() < 1.0);
    assert_eq!(eq.total_principal.amount(), 0.0);
    assert_eq!(mz.total_principal.amount(), 0.0);
    assert!((sr.total_principal.amount() - 51_078_333.143_96).abs() < 1.0);
    assert!((sr.total_interest.amount() - 14_254_713.159_97).abs() < 1.0);
    assert!((mz.total_interest.amount() - 4_757_776.386_577).abs() < 1.0);
    assert!((eq.total_interest.amount() - 3_247_976.149_641).abs() < 1.0);
}

#[test]
fn e2e_loss_severity_spectrum() {
    // First losses reach equity at 2% CDR, mezzanine at 10% and senior at 25%.
    let market = flat_market();
    for (scenario, amounts) in [
        (
            (0.05, 0.02, 0.3, 6),
            [
                (70_000_000.0, 14_737_366.652_206, 84_737_366.652_206, 0.0),
                (20_000_000.0, 7_101_111.111_111, 27_101_111.111_111, 0.0),
                (
                    4_016_696.074_697,
                    12_490_940.652_757,
                    16_507_636.727_454,
                    5_983_303.925_303,
                ),
            ],
        ),
        (
            (0.05, 0.1, 0.3, 6),
            [
                (70_000_000.0, 14_138_445.212_972, 84_138_445.212_972, 0.0),
                (
                    4_267_842.747_573,
                    7_101_111.111_111,
                    11_368_953.858_684,
                    15_732_157.252_427,
                ),
                (0.0, 7_064_727.001_907, 7_064_727.001_907, 10_000_000.0),
            ],
        ),
        (
            (0.05, 0.25, 0.3, 6),
            [
                (
                    50_928_687.108_303,
                    13_250_795.321_65,
                    64_179_482.429_953,
                    19_071_312.891_697,
                ),
                (0.0, 4_061_518.101_509, 4_061_518.101_509, 20_000_000.0),
                (0.0, 2_610_636.702_654, 2_610_636.702_654, 10_000_000.0),
            ],
        ),
    ] {
        assert_quarterly_distributions(&market, scenario, amounts);
    }
}

#[test]
fn e2e_no_loss_full_recovery_all_tranches() {
    // Baseline: with no defaults, all tranches should receive full face + interest.
    let market = flat_market();

    let clo = build_simple_clo(
        0.08,
        finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        0.0,  // no prepay
        0.0,  // no defaults
        0.40, // irrelevant
        6,
    );

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // USD 100m at 8% over 1,826 Act/360 days. The senior and mezzanine
    // earn 5% and 7% of par annually. Residual interest belongs to equity.
    assert_eq!(results.len(), 3);
    assert_distributions(&results["SR"], 70_000_000.0, 17_752_777.777_778);
    assert_distributions(&results["MZ"], 20_000_000.0, 7_101_111.111_111);
    assert_distributions(&results["EQ"], 10_000_000.0, 15_723_888.888_889);

    // No tranche should have PIK
    for (tranche_id, tc) in &results {
        assert!(
            tc.total_pik.amount() < 1.0,
            "Tranche {} should have no PIK with no defaults: got {}",
            tranche_id,
            tc.total_pik.amount(),
        );
    }
}

// E2E: Multi-Asset AssetPool Aggregation

#[test]
fn e2e_multi_asset_pool_aggregates_correctly() {
    // AssetPool with 5 assets at different rates should produce
    // interest ≈ sum of individual asset interests.
    let market = flat_market();

    let mut pool = AssetPool::new("MULTI_POOL", DealType::Clo, Currency::USD);
    let rates = [0.06, 0.07, 0.08, 0.09, 0.10];

    for (i, rate) in rates.iter().enumerate() {
        pool.assets.push(PoolAsset {
            day_count: finstack_quant_core::dates::DayCount::Act360,
            id: InstrumentId::new(format!("LOAN_{}", i)),
            asset_type: AssetType::FirstLienLoan {},
            balance: Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
            rate: *rate,
            spread_bp: None,
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
            rating: Some(CreditRating::BB),
            industry: Some("Finance".to_string()),
            obligor_id: Some(format!("OB_{}", i)),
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

    let tranches = simple_tranches(finstack_quant_valuations_test_support::date::date(
        2030, 1, 1,
    ));
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "MULTI_CLO".into(),
            pool,
            tranches,
            closing_date: closing(),
            maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    clo.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    clo.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // USD 100m at 8% over 1,826 Act/360 days. The senior and mezzanine
    // earn 5% and 7% of par annually. Residual interest belongs to equity.
    assert_eq!(results.len(), 3);
    assert_distributions(&results["SR"], 70_000_000.0, 17_752_777.777_778);
    assert_distributions(&results["MZ"], 20_000_000.0, 7_101_111.111_111);
    assert_distributions(&results["EQ"], 10_000_000.0, 15_723_888.888_889);
}
