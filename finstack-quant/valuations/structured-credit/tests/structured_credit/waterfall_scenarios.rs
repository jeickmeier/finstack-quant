//! Tests for the waterfall engine using representative CLO/CMBS
//! structures (synthetic deals with market-typical tiers: senior fees,
//! sequential interest, coverage-test diversion, principal, equity residual).
//!
//! Expected distributions are hand-computed from the tier definitions, so
//! these tests pin the engine's allocation arithmetic and cash conservation.
//! They are not benchmarked against an external deal prospectus.
//!
//! # Tolerance Standards
//!
//! Waterfall calculations are **deterministic** and should produce exact results
//! within floating-point precision. Tolerances used:
//!
//! - **Cash conservation**: `CASH_TOLERANCE` (0.01) - accounts only for f64 representation
//! - **Fee allocations**: Exact expected values with `CASH_TOLERANCE`
//! - **Interest calculations**: Exact expected values with `CASH_TOLERANCE`

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::CoverageTestSpec;
use finstack_quant_valuations_structured_credit::structured_credit::WaterfallContext;
use finstack_quant_valuations_structured_credit::structured_credit::WaterfallDistribution;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AllocationMode, AssetPool, AssetType, DealType, ManagementFeeType, PaymentCalculation,
    PaymentType, PoolAsset, Recipient, RecipientType, Tranche, TrancheStructure, Waterfall,
    WaterfallTier,
};
use time::macros::date;

// Market-Standard Tolerances for Waterfall Tests

/// Cash distribution tolerance: deterministic calculations should be exact
/// within f64 representation error (1 cent on any amount).
const CASH_TOLERANCE: f64 = 0.01;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("USD fixture")
}

fn create_test_pool(balance: f64, deal_type: DealType, asset_type: AssetType) -> AssetPool {
    let mut pool = AssetPool::new("TEST_POOL", deal_type, Currency::USD);
    pool.assets.push(PoolAsset {
        asset_type,
        ..PoolAsset::fixed_rate_bond(
            "COLLATERAL",
            usd(balance),
            0.08,
            date!(2030 - 01 - 01),
            DayCount::Act360,
        )
    });
    pool
}

/// Helper to create a simple tranche structure
fn create_test_tranches(currency: Currency) -> TrancheStructure {
    let class_a = Tranche::new(
        "CLASS_A",
        30.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(175_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        Date::from_calendar_date(2031, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let class_b = Tranche::new(
        "CLASS_B",
        15.0,
        30.0,
        TrancheSeniority::Mezzanine,
        Money::new(37_500_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(65, 3),
        },
        Date::from_calendar_date(2031, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let class_c = Tranche::new(
        "CLASS_C",
        5.0,
        15.0,
        TrancheSeniority::Subordinated,
        Money::new(25_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        },
        Date::from_calendar_date(2031, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let equity = Tranche::new(
        "EQUITY",
        0.0,
        5.0,
        TrancheSeniority::Equity,
        Money::new(12_500_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        },
        Date::from_calendar_date(2031, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    TrancheStructure::new(vec![class_a, class_b, class_c, equity]).unwrap()
}

/// Each row declares the opening collateral, total cash, interest and principal in USD.
fn run_waterfall(
    waterfall: &Waterfall,
    tranches: &TrancheStructure,
    pool: &AssetPool,
    payment_date: Date,
    [balance, available, interest, principal]: [f64; 4],
) -> WaterfallDistribution {
    let market = &MarketContext::new();
    let period_start = date!(2024 - 01 - 01);
    let pool_balance = usd(balance);
    let available_cash = usd(available);
    let interest_collections = usd(interest);
    let principal_collections = usd(principal);
    let context = WaterfallContext {
        available_cash,
        interest_collections,
        principal_collections,
        payment_date,
        accrual_end: payment_date,
        period_start,
        valuation_date: period_start,
        pool_balance,
        market,
        tranche_balances: None,
        opening_tranche_balances: None,
        asset_balances: None,
        live_collateral: None,
        special_serviced: None,
        deferred_interest: None,
        reserve_balance: Money::new(0.0, available_cash.currency()).expect("valid money fixture"),
        restricted_cash: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        defaulted_collateral_value: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        recovery_proceeds: Money::new(0.0, available_cash.currency()).expect("valid money fixture"),
        floating_rate_shift: 0.0,
        equity_history: None,
        prior_breach_states: None,
    };
    finstack_quant_valuations_structured_credit::structured_credit::execute_waterfall(
        waterfall, tranches, pool, context,
    )
    .expect("waterfall execution")
}

#[test]
fn test_clo_2_0_full_payment() {
    // Scenario: Standard CLO 2.0 with sufficient cash to pay all obligations
    // Based on typical CLO structure with $250M collateral

    let currency = Currency::USD;
    let pool = create_test_pool(
        250_000_000.0,
        DealType::Cmbs,
        AssetType::CommercialMortgage { ltv: Some(0.65) },
    );
    let tranches = create_test_tranches(currency);

    // Build waterfall matching CLO 2.0 template
    let waterfall = Waterfall::new(currency)
        // Tier 1: Fees
        .add_tier(
            WaterfallTier::new("fees", 1, PaymentType::Fee)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::new(
                    "trustee",
                    RecipientType::ServiceProvider("Trustee".into()),
                    PaymentCalculation::FixedAmount {
                        amount: Money::new(50_000.0, currency).expect("valid money fixture"),
                        rounding: None,
                    },
                ))
                .add_recipient(Recipient::new(
                    "senior_mgmt",
                    RecipientType::ManagerFee(ManagementFeeType::Senior),
                    PaymentCalculation::PercentageOfCollateral {
                        rate: 0.004, // 40 bp
                        annualized: true,
                        day_count: None,
                        rounding: None,
                    },
                )),
        )
        // Tier 2: Interest
        .add_tier(
            WaterfallTier::new("interest", 2, PaymentType::Interest)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B"))
                .add_recipient(Recipient::tranche_interest("class_c_int", "CLASS_C")),
        )
        // Tier 3: Class A coverage tests (after every note coupon)
        .add_tier(WaterfallTier::coverage_tests(
            "coverage",
            3,
            vec![
                CoverageTestSpec::oc("CLASS_A", 1.25),
                CoverageTestSpec::ic("CLASS_A", 1.20),
            ],
        ))
        // Tier 4: Principal
        .add_tier(
            WaterfallTier::new("principal", 4, PaymentType::Principal)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_principal(
                    "class_a_prin",
                    "CLASS_A",
                    None,
                ))
                .add_recipient(Recipient::tranche_principal(
                    "class_b_prin",
                    "CLASS_B",
                    None,
                ))
                .add_recipient(Recipient::tranche_principal(
                    "class_c_prin",
                    "CLASS_C",
                    None,
                )),
        )
        // Tier 5: Equity
        .add_tier(
            WaterfallTier::new("equity", 5, PaymentType::Residual)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::new(
                    "equity_dist",
                    RecipientType::Equity,
                    PaymentCalculation::ResidualCash,
                )),
        )
        .validated()
        .expect("build waterfall");

    // 91 actual days in the leap-year quarter. The contractual USD 5m of
    // interest covers all three coupons and leaves a residual for equity.
    let result = run_waterfall(
        &waterfall,
        &tranches,
        &pool,
        date!(2024 - 04 - 01),
        [250_000_000.0, 15_000_000.0, 5_000_000.0, 10_000_000.0],
    );
    // Independent ACT/360 amounts for 40 bp management, fixed trustee,
    // then the 5%, 6.5%, and 8% claims on 175m, 37.5m and 25m.
    assert_eq!(result.tier_allocations.len(), 5);
    for (tier, expected) in [
        ("fees", 302_777.777_777_778),
        ("interest", 3_333_506.944_444_445),
        ("coverage", 0.0),
        ("principal", 10_000_000.0),
        ("equity", 1_363_715.277_777_778),
    ] {
        let paid = result
            .tier_allocations
            .iter()
            .find(|(id, _)| id == tier)
            .expect("tier")
            .1;
        assert!(
            (paid.amount() - expected).abs() < CASH_TOLERANCE,
            "{tier} paid {paid}"
        );
    }
    for (id, expected) in [
        ("class_a_int", 2_211_805.555_555_556),
        ("class_b_int", 616_145.833_333_333_4),
        ("class_c_int", 505_555.555_555_555_56),
    ] {
        let record = result
            .payment_records
            .iter()
            .find(|r| r.recipient_id == id)
            .expect("note interest");
        assert!((record.paid_amount.amount() - expected).abs() < CASH_TOLERANCE);
        assert_eq!(record.shortfall, usd(0.0));
    }
    assert_eq!(result.coverage_tests.len(), 2);
    assert!(result.coverage_tests.iter().all(|(_, _, passed)| *passed));
    assert!(!result.had_diversions);
    assert_eq!(result.diverted_cash, usd(0.0));
    assert!(result.remaining_cash.amount().abs() < CASH_TOLERANCE);
}

#[test]
fn test_clo_oc_breach_diversion() {
    // Scenario: CLO with OC test breach causing principal diversion
    // Similar to 2008 crisis scenarios where subordinated cash diverts to senior

    let currency = Currency::USD;

    // Create impaired pool (lower collateral value)
    let mut pool = create_test_pool(200_000_000.0, DealType::Clo, AssetType::FirstLienLoan {}); // Down from $250M
    pool.cumulative_defaults = Money::new(30_000_000.0, currency).expect("valid money fixture");
    pool.cumulative_recoveries = Money::new(15_000_000.0, currency).expect("valid money fixture");

    let tranches = create_test_tranches(currency);

    let waterfall = Waterfall::new(currency)
        .add_tier(
            WaterfallTier::new("fees", 1, PaymentType::Fee)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::new(
                    "trustee",
                    RecipientType::ServiceProvider("Trustee".into()),
                    PaymentCalculation::FixedAmount {
                        amount: Money::new(50_000.0, currency).expect("valid money fixture"),
                        rounding: None,
                    },
                )),
        )
        .add_tier(
            WaterfallTier::new("interest", 2, PaymentType::Interest)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B")),
        )
        // Class A OC test (125% required) after the note coupons: on a breach
        // the interest still undistributed here pays down Class A.
        .add_tier(WaterfallTier::coverage_tests(
            "a_coverage",
            3,
            vec![CoverageTestSpec::oc("CLASS_A", 1.25)],
        ))
        .add_tier(
            // Senior principal: small scheduled paydown (target balance just
            // below par) so the regular pass leaves cash for the junior tier.
            WaterfallTier::new("senior_principal", 4, PaymentType::Principal)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_principal(
                    "class_a_prin",
                    "CLASS_A",
                    Some(Money::new(174_500_000.0, currency).expect("valid money fixture")),
                )),
        )
        .add_tier(
            WaterfallTier::new("junior_principal", 5, PaymentType::Principal)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_principal(
                    "class_b_prin",
                    "CLASS_B",
                    None,
                )),
        )
        .add_tier(
            WaterfallTier::new("equity", 6, PaymentType::Residual).add_recipient(Recipient::new(
                "equity",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("build waterfall");

    let result = run_waterfall(
        &waterfall,
        &tranches,
        &pool,
        date!(2024 - 04 - 01),
        [200_000_000.0, 6_500_000.0, 4_000_000.0, 2_500_000.0],
    );
    // USD 202.5m of collateral and principal cash secure USD 175m of notes.
    let [(id, Some(ratio), false)] = result.coverage_tests.as_slice() else {
        panic!("expected one failed OC test")
    };
    assert_eq!(id, "OC_CLASS_A");
    assert!((ratio - 1.157_142_857_142_857_3).abs() < 1e-12);
    assert!(result.had_diversions);
    // Hand allocation of interest after the trustee and 91-day A and B coupons.
    assert!((result.diverted_cash.amount() - 1_122_048.611_111_111).abs() < CASH_TOLERANCE);
    assert_eq!(result.diverted_amounts.len(), 1);
    let record = &result.diverted_amounts[0];
    assert_eq!(record.target_tranche, "class_a_prin");
    assert!((record.amount.amount() - 1_122_048.611_111_111).abs() < CASH_TOLERANCE);
    assert!(result.remaining_cash.amount().abs() < CASH_TOLERANCE);
}

#[test]
fn test_cmbs_sequential_pay() {
    // Scenario: CMBS with strict sequential principal paydown
    // No OC/IC tests, principal follows strict seniority

    let currency = Currency::USD;
    let pool = create_test_pool(
        500_000_000.0,
        DealType::Cmbs,
        AssetType::CommercialMortgage { ltv: Some(0.65) },
    );

    // CMBS typically has 5 classes
    let class_a = Tranche::new(
        "CLASS_A",
        30.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(350_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
        Date::from_calendar_date(2034, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let class_b = Tranche::new(
        "CLASS_B",
        15.0,
        30.0,
        TrancheSeniority::Mezzanine,
        Money::new(75_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(45, 3),
        },
        Date::from_calendar_date(2034, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let class_c = Tranche::new(
        "CLASS_C",
        0.0,
        15.0,
        TrancheSeniority::Subordinated,
        Money::new(75_000_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        Date::from_calendar_date(2034, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let tranches = TrancheStructure::new(vec![class_a, class_b, class_c]).unwrap();

    let waterfall = Waterfall::new(currency)
        .add_tier(
            WaterfallTier::new("servicing", 1, PaymentType::Fee).add_recipient(Recipient::new(
                "master_servicer",
                RecipientType::ServiceProvider("MasterServicer".into()),
                PaymentCalculation::PercentageOfCollateral {
                    rate: 0.0025, // 25 bp
                    annualized: true,
                    day_count: None,
                    rounding: None,
                },
            )),
        )
        .add_tier(
            WaterfallTier::new("interest", 2, PaymentType::Interest)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B"))
                .add_recipient(Recipient::tranche_interest("class_c_int", "CLASS_C")),
        )
        .add_tier(
            WaterfallTier::new("principal", 3, PaymentType::Principal)
                .allocation_mode(AllocationMode::Sequential)
                .add_recipient(Recipient::tranche_principal(
                    "class_a_prin",
                    "CLASS_A",
                    None,
                ))
                .add_recipient(Recipient::tranche_principal(
                    "class_b_prin",
                    "CLASS_B",
                    None,
                ))
                .add_recipient(Recipient::tranche_principal(
                    "class_c_prin",
                    "CLASS_C",
                    None,
                )),
        )
        .validated()
        .expect("build waterfall");

    let result = run_waterfall(
        &waterfall,
        &tranches,
        &pool,
        date!(2024 - 02 - 01),
        [500_000_000.0, 20_000_000.0, 5_000_000.0, 15_000_000.0],
    );
    assert!(result.coverage_tests.is_empty());
    assert!(!result.had_diversions);
    assert_eq!(result.diverted_cash, usd(0.0));
    let principal = result.principal_distributions().expect("principal");
    // Record 11 item 2: sequential principal tier emits explicit zero-paid rows
    // for unfunded junior tranches.
    assert_eq!(principal.len(), 3);
    assert_eq!(
        principal[&RecipientType::Tranche("CLASS_A".into())],
        usd(15_000_000.0)
    );
    assert_eq!(
        principal[&RecipientType::Tranche("CLASS_B".into())],
        usd(0.0)
    );
    assert_eq!(
        principal[&RecipientType::Tranche("CLASS_C".into())],
        usd(0.0)
    );
    // January ACT/360 servicing and all three note coupons.
    assert!((result.tier_allocations[0].1.amount() - 107_638.888_888_889).abs() < CASH_TOLERANCE);
    assert!((result.tier_allocations[1].1.amount() - 1_819_097.222_222_222).abs() < CASH_TOLERANCE);
}

#[test]
fn test_cre_pro_rata_distribution() {
    // Scenario: CRE operating company with pro-rata preferred return
    // 8% pref to LP/GP, then promote structure

    let currency = Currency::USD;
    let pool = create_test_pool(
        50_000_000.0,
        DealType::Cmbs,
        AssetType::CommercialMortgage { ltv: Some(0.65) },
    ); // Property value

    // LP/GP structure
    let lp = Tranche::new(
        "LP",
        0.0,
        95.0,
        TrancheSeniority::Equity,
        Money::new(47_500_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        },
        Date::from_calendar_date(2030, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let gp = Tranche::new(
        "GP",
        95.0,
        100.0,
        TrancheSeniority::Equity,
        Money::new(2_500_000.0, currency).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        },
        Date::from_calendar_date(2030, time::Month::January, 1).unwrap(),
    )
    .unwrap();

    let tranches = TrancheStructure::new(vec![lp, gp]).unwrap();

    let waterfall = Waterfall::new(currency)
        // Operating expenses
        .add_tier(
            WaterfallTier::new("opex", 1, PaymentType::Fee).add_recipient(Recipient::new(
                "operating",
                RecipientType::ServiceProvider("Operating".into()),
                PaymentCalculation::FixedAmount {
                    amount: Money::new(100_000.0, currency).expect("valid money fixture"),
                    rounding: None,
                },
            )),
        )
        // Preferred return (pro-rata by ownership)
        .add_tier(
            WaterfallTier::new("preferred_return", 2, PaymentType::Interest)
                .allocation_mode(AllocationMode::ProRata)
                .add_recipient(
                    Recipient {
                        weight: Some(0.95),
                        ..Recipient::new(
                            "lp_pref",
                            RecipientType::Tranche("LP".into()),
                            PaymentCalculation::TrancheInterest {
                                tranche_id: "LP".into(),
                                rounding: None,
                            },
                        )
                    }, // 95% ownership
                )
                .add_recipient(
                    Recipient {
                        weight: Some(0.05),
                        ..Recipient::new(
                            "gp_pref",
                            RecipientType::Tranche("GP".into()),
                            PaymentCalculation::TrancheInterest {
                                tranche_id: "GP".into(),
                                rounding: None,
                            },
                        )
                    }, // 5% ownership
                ),
        )
        // Residual split (80/20)
        .add_tier(
            WaterfallTier::new("residual", 3, PaymentType::Residual)
                .allocation_mode(AllocationMode::ProRata)
                .add_recipient(Recipient {
                    weight: Some(0.80),
                    ..Recipient::new(
                        "lp_residual",
                        RecipientType::Tranche("LP".into()),
                        PaymentCalculation::ResidualCash,
                    )
                })
                .add_recipient(Recipient {
                    weight: Some(0.20),
                    ..Recipient::new(
                        "gp_promote",
                        RecipientType::ManagerFee(ManagementFeeType::Incentive),
                        PaymentCalculation::ResidualCash,
                    )
                }),
        )
        .validated()
        .expect("build waterfall");

    let result = run_waterfall(
        &waterfall,
        &tranches,
        &pool,
        date!(2024 - 04 - 01),
        [50_000_000.0, 5_000_000.0, 5_000_000.0, 0.0],
    );
    // Verify pro-rata preferred return tier
    let (_, pref_amount) = result
        .tier_allocations
        .iter()
        .find(|(id, _)| id == "preferred_return")
        .expect("preferred-return tier");

    // 8% on USD 50m, ACT/360 over the 91 days of Q1 2024.
    let expected_pref = 1_011_111.111_111_111;
    assert!(
        (pref_amount.amount() - expected_pref).abs() < CASH_TOLERANCE,
        "Preferred return mismatch: expected {}, got {}",
        expected_pref,
        pref_amount.amount()
    );

    // Verify residual tier exists
    let (_, residual_amount) = result
        .tier_allocations
        .iter()
        .find(|(id, _)| id == "residual")
        .expect("residual tier");

    // Check that LP gets ~80% and GP gets ~20% of residual
    let lp_dist = result
        .distributions()
        .expect("distributions")
        .get(&RecipientType::Tranche("LP".into()))
        .copied()
        .expect("LP distribution");
    let gp_dist = result
        .distributions()
        .expect("distributions")
        .get(&RecipientType::ManagerFee(ManagementFeeType::Incentive))
        .copied()
        .expect("GP promote distribution");

    // Hand allocation in USD after 100k opex and the contractual preferred return.
    assert!((residual_amount.amount() - 3_888_888.888_888_889).abs() < CASH_TOLERANCE);
    let expected_gp = 777_777.777_777_778;
    let expected_lp = 4_071_666.666_666_667;
    assert!(
        (gp_dist.amount() - expected_gp).abs() < CASH_TOLERANCE,
        "GP promote mismatch: expected {expected_gp}, got {}",
        gp_dist.amount()
    );
    assert!(
        (lp_dist.amount() - expected_lp).abs() < CASH_TOLERANCE,
        "LP preferred return plus residual mismatch: expected {expected_lp}, got {}",
        lp_dist.amount()
    );
}

#[test]
fn test_cash_conservation() {
    // Property test: Total distributed + remaining = available cash
    // This should hold for ANY valid waterfall execution

    let currency = Currency::USD;
    let pool = create_test_pool(100_000_000.0, DealType::Clo, AssetType::FirstLienLoan {});
    let tranches = create_test_tranches(currency);

    let waterfall = Waterfall::new(currency)
        .add_tier(
            WaterfallTier::new("fees", 1, PaymentType::Fee).add_recipient(Recipient::new(
                "fee1",
                RecipientType::ServiceProvider("Provider".into()),
                PaymentCalculation::FixedAmount {
                    amount: Money::new(10_000.0, currency).expect("valid money fixture"),
                    rounding: None,
                },
            )),
        )
        .add_tier(
            WaterfallTier::new("interest", 2, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("int", "CLASS_A")),
        )
        .validated()
        .expect("build waterfall");

    let result = run_waterfall(
        &waterfall,
        &tranches,
        &pool,
        date!(2024 - 04 - 01),
        [100_000_000.0, 1_000_000.0, 1_000_000.0, 0.0],
    );
    assert_eq!(result.tier_allocations.len(), 2);
    assert_eq!(result.tier_allocations[0].1, usd(10_000.0));
    assert_eq!(result.tier_allocations[1].1, usd(990_000.0));
    assert_eq!(result.remaining_cash, usd(0.0));
}
