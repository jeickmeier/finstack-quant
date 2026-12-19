//! Academic and industry-standard golden tests for structured credit.
//!
//! The PSA rates and monthly mortality values below were prepared offline
//! from the published ramp and equivalent monthly survival rates. WARF tests
//! exercise the library's rating lookup and the pool report separately.
//!
//! # References
//!
//! - Fabozzi, F.J. (2006). "Fixed Income Mathematics", 4th ed., McGraw-Hill.
//! - PSA (Public Securities Association). "Standard Prepayment Model", 1985.
//! - Moody's Investors Service. "WARF®: Measuring Portfolio Credit Risk in CLOs."

use finstack_quant_cashflows::builder::{annual_to_monthly, monthly_to_annual, psa_cpr};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_models::credit::moodys_warf_factor;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, pool_report,
};
use time::Month;

// Market-Standard Tolerances

/// Tolerance for rate conversions (mathematically exact within f64)
const RATE_TOLERANCE: f64 = 1e-10;

/// Tolerance for calculated metrics (allow for accumulation error)
const METRIC_TOLERANCE: f64 = 1e-6;

/// Tolerance for WAL calculations (0.01 years = ~3.65 days)
const WAL_TOLERANCE: f64 = 0.01;

// PSA Model Golden Tests
// Reference: PSA Standard Prepayment Model (1985)

#[test]
fn test_psa_golden_100_percent() {
    // 100% PSA standard curve reference values
    // Source: PSA (Public Securities Association) standard, 1985

    // PSA ramp: 0.2% CPR per month for first 30 months
    // Terminal: 6% CPR from month 30 onwards

    // Month 1: 0.2% CPR
    assert!(
        (psa_cpr(1.0, 1).unwrap() - 0.002).abs() < RATE_TOLERANCE,
        "100% PSA month 1 should be exactly 0.2% CPR"
    );

    // Month 15: 3.0% CPR (halfway through ramp)
    assert!(
        (psa_cpr(1.0, 15).unwrap() - 0.03).abs() < RATE_TOLERANCE,
        "100% PSA month 15 should be exactly 3.0% CPR"
    );

    // Month 30: 6.0% CPR (terminal rate)
    assert!(
        (psa_cpr(1.0, 30).unwrap() - 0.06).abs() < RATE_TOLERANCE,
        "100% PSA month 30 should be exactly 6.0% CPR"
    );

    // Month 60: 6.0% CPR (flat after ramp)
    assert!(
        (psa_cpr(1.0, 60).unwrap() - 0.06).abs() < RATE_TOLERANCE,
        "100% PSA month 60 should remain at 6.0% CPR"
    );

    // Month 120: 6.0% CPR (flat after ramp)
    assert!(
        (psa_cpr(1.0, 120).unwrap() - 0.06).abs() < RATE_TOLERANCE,
        "100% PSA month 120 should remain at 6.0% CPR"
    );
}

#[test]
fn test_psa_golden_multiples() {
    // PSA speed multiples scale linearly
    // Reference: Industry convention

    let month = 30;
    for (speed, expected_cpr) in [
        (0.5, 0.03),
        (1.0, 0.06),
        (1.5, 0.09),
        (2.0, 0.12),
        (2.5, 0.15),
        (3.0, 0.18),
    ] {
        let actual_cpr = psa_cpr(speed, month).unwrap();

        assert!(
            (actual_cpr - expected_cpr).abs() < RATE_TOLERANCE,
            "PSA multiple {speed}, month {month}, expected CPR {expected_cpr}, got {actual_cpr}"
        );
    }
}

#[test]
fn test_psa_golden_smm_conversion() {
    // SMM conversion for 100% PSA at terminal rate
    // Reference: SMM = 1 - (1 - CPR)^(1/12)

    // 6% CPR → SMM = 1 - 0.94^(1/12) = 0.51430...%
    let cpr: f64 = 0.06;
    let expected_smm = 0.005_143_012_831_823;
    let actual_smm = annual_to_monthly(cpr).unwrap();

    assert!(
        (actual_smm - expected_smm).abs() < RATE_TOLERANCE,
        "6% CPR should convert to SMM = {}, got {}",
        expected_smm,
        actual_smm
    );
}

// CDR/MDR Conversion Golden Tests
// Reference: Industry standard formulas

#[test]
fn test_cdr_mdr_golden_conversion() {
    // MDR = 1 - (1 - CDR)^(1/12)
    // Reference: Fabozzi, Fixed Income Mathematics

    for (cdr, expected_mdr) in [
        (0.01, 0.000_837_177_359_121),
        (0.02, 0.001_682_142_552_740),
        (0.05, 0.004_265_318_777_561),
        (0.10, 0.008_741_610_954_697),
        (0.20, 0.018_423_470_126_248),
    ] {
        let actual_mdr = annual_to_monthly(cdr).unwrap();
        assert!(
            (actual_mdr - expected_mdr).abs() < RATE_TOLERANCE,
            "CDR {cdr}, expected MDR {expected_mdr}, got {actual_mdr}"
        );

        // Verify roundtrip
        let cdr_back = monthly_to_annual(actual_mdr).expect("valid MDR");
        assert!(
            (cdr_back - cdr).abs() < RATE_TOLERANCE,
            "roundtrip failed: {} -> {} -> {}",
            cdr,
            actual_mdr,
            cdr_back
        );
    }
}

// Moody's WARF Golden Tests
// Reference: Moody's "Approach to Rating Collateralized Loan Obligations"

#[test]
fn test_warf_golden_moody_standard() {
    // Moody's IDEALIZED DEFAULT RATES table
    // Source: Moody's CLO Methodology

    let test_cases = [
        (CreditRating::AAA, 1.0, "AAA / Aaa"),
        (CreditRating::AAPlus, 10.0, "AA+ / Aa1"),
        (CreditRating::AA, 20.0, "AA / Aa2"),
        (CreditRating::AAMinus, 40.0, "AA- / Aa3"),
        (CreditRating::APlus, 70.0, "A+ / A1"),
        (CreditRating::A, 120.0, "A / A2"),
        (CreditRating::AMinus, 180.0, "A- / A3"),
        (CreditRating::BBBPlus, 260.0, "BBB+ / Baa1"),
        (CreditRating::BBB, 360.0, "BBB / Baa2"),
        (CreditRating::BBBMinus, 610.0, "BBB- / Baa3"),
        (CreditRating::BBPlus, 940.0, "BB+ / Ba1"),
        (CreditRating::BB, 1350.0, "BB / Ba2"),
        (CreditRating::BBMinus, 1766.0, "BB- / Ba3"),
        (CreditRating::BPlus, 2220.0, "B+ / B1"),
        (CreditRating::B, 2720.0, "B / B2"),
        (CreditRating::BMinus, 3490.0, "B- / B3"),
        (CreditRating::CCCPlus, 4770.0, "CCC+ / Caa1"),
        (CreditRating::CCC, 6500.0, "CCC / Caa2"),
        (CreditRating::CCCMinus, 8070.0, "CCC- / Caa3"),
        // Moody's publishes Ca/C jointly at the 10,000 cap; the previous
        // 9550 CC entry was unpublished.
        (CreditRating::CC, 10000.0, "CC / Ca"),
        (CreditRating::C, 10000.0, "C"),
        (CreditRating::D, 10000.0, "D"),
    ];

    for (rating, expected_factor, label) in test_cases {
        let actual_factor = moodys_warf_factor(rating).unwrap();

        assert_eq!(
            actual_factor, expected_factor,
            "Moody's WARF factor for {} should be {}, got {}",
            label, expected_factor, actual_factor
        );
    }
}

#[test]
fn test_warf_golden_pool_calculation() {
    // WARF calculation for a sample CLO pool
    // Reference: Moody's WARF methodology
    //
    // AssetPool composition:
    // - 20% BB rated (factor 1350)
    // - 60% B rated (factor 2720)
    // - 20% CCC rated (factor 6500)
    //
    // Expected WARF = 0.20 × 1350 + 0.60 × 2720 + 0.20 × 6500
    //              = 270 + 1632 + 1300 = 3202

    let mut pool = AssetPool::new("RATED", DealType::Clo, Currency::USD);
    for (id, balance, rating) in [
        ("BB", 20_000_000.0, CreditRating::BB),
        ("B", 60_000_000.0, CreditRating::B),
        ("CCC", 20_000_000.0, CreditRating::CCC),
    ] {
        pool.assets.push(
            PoolAsset::fixed_rate_bond(
                id,
                Money::new(balance, Currency::USD).expect("balance"),
                0.06,
                time::macros::date!(2030 - 01 - 01),
                finstack_quant_core::dates::DayCount::Act360,
            )
            .with_rating(rating),
        );
    }
    let warf = pool_report(&pool, time::macros::date!(2025 - 01 - 01))
        .expect("pool report")
        .warf
        .expect("rated performing assets");
    assert!((warf - 3202.0).abs() < METRIC_TOLERANCE, "WARF {warf}");
}

// WAL Golden Tests
// Reference: Fabozzi "Fixed Income Mathematics", Chapter 6

#[test]
fn test_wal_golden_uniform_amortization() {
    // WAL for uniform amortization (equal principal payments)
    // Reference: Fabozzi Example 6.1
    //
    // For n equal principal payments at times t1, t2, ..., tn:
    // WAL = (t1 + t2 + ... + tn) / n = (n + 1) / 2 when ti = i
    //
    // For 4 annual payments (years 1, 2, 3, 4):
    // WAL = (1 + 2 + 3 + 4) / 4 = 2.5 years

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let cashflows = [
        (
            Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 1
        (
            Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 2
        (
            Date::from_calendar_date(2028, Month::January, 1).unwrap(),
            Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 3
        (
            Date::from_calendar_date(2029, Month::January, 1).unwrap(),
            Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 4
    ];

    let wal = finstack_quant_cashflows::aggregation::repayment_life(
        cashflows.iter().copied(),
        as_of,
        Currency::USD,
        false,
    )
    .expect("valid principal repayments")
    .expect("future repayments");

    // Expected WAL = (1 + 2 + 3 + 4) / 4 = 2.5 years
    let expected_wal = 2.5;

    assert!(
        (wal - expected_wal).abs() < WAL_TOLERANCE,
        "Uniform amortization WAL should be {} years, got {}",
        expected_wal,
        wal
    );
}

#[test]
fn test_wal_golden_front_loaded() {
    // WAL for front-loaded amortization
    // Reference: Fabozzi Example 6.2
    //
    // Principal: 70% year 1, 20% year 2, 10% year 3
    // WAL = 0.70 × 1 + 0.20 × 2 + 0.10 × 3 = 0.70 + 0.40 + 0.30 = 1.4 years

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let cashflows = [
        (
            Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            Money::new(70_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 1: 70%
        (
            Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            Money::new(20_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 2: 20%
        (
            Date::from_calendar_date(2028, Month::January, 1).unwrap(),
            Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 3: 10%
    ];

    let wal = finstack_quant_cashflows::aggregation::repayment_life(
        cashflows.iter().copied(),
        as_of,
        Currency::USD,
        false,
    )
    .expect("valid principal repayments")
    .expect("future repayments");

    // Expected WAL = 0.70 × 1 + 0.20 × 2 + 0.10 × 3 = 1.4 years
    let expected_wal = 1.4;

    assert!(
        (wal - expected_wal).abs() < WAL_TOLERANCE,
        "Front-loaded WAL should be {} years, got {}",
        expected_wal,
        wal
    );
}

#[test]
fn test_wal_golden_back_loaded() {
    // WAL for back-loaded amortization
    // Reference: Fabozzi Example 6.3
    //
    // Principal: 10% year 1, 20% year 2, 70% year 3
    // WAL = 0.10 × 1 + 0.20 × 2 + 0.70 × 3 = 0.10 + 0.40 + 2.10 = 2.6 years

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let cashflows = [
        (
            Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 1: 10%
        (
            Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            Money::new(20_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 2: 20%
        (
            Date::from_calendar_date(2028, Month::January, 1).unwrap(),
            Money::new(70_000.0, Currency::USD).expect("valid money fixture"),
        ), // Year 3: 70%
    ];

    let wal = finstack_quant_cashflows::aggregation::repayment_life(
        cashflows.iter().copied(),
        as_of,
        Currency::USD,
        false,
    )
    .expect("valid principal repayments")
    .expect("future repayments");

    // Expected WAL = 0.10 × 1 + 0.20 × 2 + 0.70 × 3 = 2.6 years
    let expected_wal = 2.6;

    assert!(
        (wal - expected_wal).abs() < WAL_TOLERANCE,
        "Back-loaded WAL should be {} years, got {}",
        expected_wal,
        wal
    );
}

// WAS (Weighted Average Spread) Golden Tests
// Reference: CLO Industry Standard

#[test]
fn test_was_golden_calculation() {
    // WAS calculation for a sample CLO pool
    // Reference: Industry standard weighted average
    //
    // AssetPool composition:
    // - $50M at SOFR + 400 bp
    // - $30M at SOFR + 450 bp
    // - $20M at SOFR + 500 bp
    //
    // Expected WAS = (50 × 400 + 30 × 450 + 20 × 500) / 100 = 43,500 / 100 = 435 bp

    let maturity = Date::from_calendar_date(2030, Month::December, 31).unwrap();

    let mut pool = AssetPool::new("WAS_TEST", DealType::Clo, Currency::USD);

    pool.assets.push(
        PoolAsset::floating_rate_loan(
            "LOAN1",
            Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity,
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
        .with_rating(CreditRating::BB),
    );

    pool.assets.push(
        PoolAsset::floating_rate_loan(
            "LOAN2",
            Money::new(30_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            450.0,
            maturity,
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
        .with_rating(CreditRating::B),
    );

    pool.assets.push(
        PoolAsset::floating_rate_loan(
            "LOAN3",
            Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            500.0,
            maturity,
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
        .with_rating(CreditRating::B),
    );

    let was = pool.weighted_avg_spread_bp().expect("spread balance");

    // Expected WAS = (50×400 + 30×450 + 20×500) / 100 = 435 bp
    assert!(
        (was - 435.0).abs() < METRIC_TOLERANCE,
        "WAS should be 435 bp"
    );
}

// Recovery Rate Golden Tests
// Reference: S&P and Moody's historical data

#[test]
fn test_recovery_rate_golden_industry_standards() {
    // Industry standard recovery rates by asset class, as applied by the
    // deal-type constructors from the embedded assumptions registry.
    // Reference: Moody's Default Study, S&P Recovery Studies
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        StructuredCredit, Tranche, TrancheStructure,
    };

    let closing = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::December, 31).unwrap();
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    let tranche = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.05 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let tranches = TrancheStructure::new(vec![tranche]).unwrap();
    let registry_recovery = |deal: finstack_quant_core::Result<StructuredCredit>| {
        deal.expect("valid structured-credit dates")
            .credit_model
            .recovery_spec
            .rate
    };

    // CLO (Senior Secured Loans): 60% recovery — the rating-agency and
    // desk base case for first-lien senior secured loans (Moody's ultimate
    // recovery data for senior secured loans averages 60-70%; the CLO
    // registry used 40% until 2026-09-17, the senior unsecured bond figure).
    assert_eq!(
        registry_recovery(StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "TEST-CLO".into(),
                pool: AssetPool {
                    deal_type: DealType::Clo,
                    ..pool.clone()
                },
                tranches: tranches.clone(),
                closing_date: closing,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None
            }
        )),
        0.60,
        "CLO standard recovery should be 60%"
    );

    // RMBS (Residential Mortgages): ~60% recovery
    // Source: S&P RMBS methodology
    assert_eq!(
        registry_recovery(StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "TEST-RMBS".into(),
                pool: AssetPool {
                    deal_type: DealType::Rmbs,
                    ..pool.clone()
                },
                tranches: tranches.clone(),
                closing_date: closing,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None
            }
        )),
        0.60,
        "RMBS standard recovery should be 60%"
    );

    // Auto ABS: ~45% recovery
    // Source: S&P Auto ABS methodology
    assert_eq!(
        registry_recovery(StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "TEST-ABS".into(),
                pool: pool.clone(),
                tranches: tranches.clone(),
                closing_date: closing,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None
            }
        )),
        0.45,
        "Auto ABS standard recovery should be 45%"
    );

    // CMBS (Commercial Mortgages): ~65% recovery
    // Source: Moody's CMBS methodology
    assert_eq!(
        registry_recovery(StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "TEST-CMBS".into(),
                pool: AssetPool {
                    deal_type: DealType::Cmbs,
                    ..pool.clone()
                },
                tranches,
                closing_date: closing,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None
            }
        )),
        0.65,
        "CMBS standard recovery should be 65%"
    );
}
