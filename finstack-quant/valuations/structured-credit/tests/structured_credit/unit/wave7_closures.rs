//! Wave 7F ADR-0039 Qualification Tests across Structured Credit Decision Records 01–22.
//!
//! Every numerical reference below is computed offline in 60-digit Python
//! Decimal from the contractual formulas (ADR 0039) with zero inline formula
//! calculations in test assertions.

use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_models::credit::pool::StochasticDefaultSpec;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::{
    TranchePricingResult, TrancheSeniority,
};
use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations_structured_credit::asset_backed_facility::{
    AmortizationEvent, AssetBackedFacility, TermOutSpec,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AdvanceRate, AssetPool, AssetType, BalloonSpec, BorrowingBaseRules, BreakevenCdrConfig,
    BreakevenCdrOutcome, CardPortfolioSpec, CccBucketRule, ControlledAccumulationSpec,
    CoverageRules, CoverageTestSpec, DealFees, DealType, DelinquencyModel, EligibilityRule,
    EquityHistory, LiquidationSpec, ModificationSpec, NplResolutionAnchor, OasConfig, PoolAsset,
    ReinvestmentAssumptions, ReinvestmentCriteria, ReinvestmentPeriod, ShiftingInterestSpec,
    ShiftingInterestStep, StandardDealParams, StepDownSpec, StepDownTrigger, StructuredCredit,
    Tranche, TrancheStructure, WaterfallRules, calculate_pool_stats,
    effective_rate_sensitivities_stencil, tranche_breakeven_cdr, tranche_oas,
};
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD money")
}

fn flat_market(base: Date, rate: f64) -> MarketContext {
    let curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        base,
        &[(0.0, rate), (1.0, rate), (5.0, rate), (15.0, rate)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    MarketContext::new().insert(curve).expect("market")
}

fn fixed_tranche(
    id: &str,
    attach: f64,
    detach: f64,
    seniority: TrancheSeniority,
    balance: f64,
    coupon: f64,
    maturity: Date,
) -> Tranche {
    Tranche::new(
        id,
        attach,
        detach,
        seniority,
        usd(balance),
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(coupon).expect("rate"),
        },
        maturity,
    )
    .expect("tranche")
}

/// Record 06 Independent Check #3 (Item #17):
/// A zero-coupon 10-year (120m) amortizing CMBS loan of USD 10M has non-zero
/// annual principal debt service of USD 1,000,000. At USD 1,250,000 NOI, DSCR
/// must be exactly 1.25 (not unavailable/infinite).
#[test]
fn rec06_zero_coupon_amortizing_cmbs_loan_computes_dscr_with_principal_service() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2034 - 01 - 01);
    let mut loan =
        PoolAsset::fixed_rate_bond("CMBS-Z", usd(10_000_000.0), 0.0, mat, DayCount::Act360);
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.amortization_term_months = Some(120);
    loan.noi = Some(usd(1_250_000.0));
    let mut pool = AssetPool::new("CMBS-POOL", DealType::Cmbs, Currency::USD);
    pool.assets.push(loan);

    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.04,
        mat,
    )])
    .expect("tranches");

    let deal = StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "CMBS-ZERO-COUPON".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");

    let res = deal
        .price_with_metrics(
            &flat_market(close, 0.04),
            close,
            &[MetricId::CmbsDscr],
            PricingOptions::default(),
        )
        .expect("CMBS DSCR should compute for zero-coupon amortizing loan");
    let dscr = res.get_measures()[&MetricId::CmbsDscr];
    assert!(
        (dscr - 1.25).abs() < 1e-12,
        "expected DSCR 1.25, got {dscr}"
    );
}

/// Record 06 item 7 (Item #17): Stochastic OAS must reject unresolved modeled
/// CMBS balloon splits (extension_prob > 0 or loss_prob > 0).
#[test]
fn rec06_stochastic_oas_rejects_unresolved_cmbs_balloon_splits() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2029 - 01 - 01);
    let mut loan =
        PoolAsset::fixed_rate_bond("CMBS-B", usd(10_000_000.0), 0.06, mat, DayCount::Act360);
    loan.balloon = Some(BalloonSpec {
        extension_prob: 0.30,
        extension_months: 12,
        extension_rate: None,
        loss_prob: 0.0,
        severity_pct: 0.0,
        workout_months: 0,
    });
    let mut pool = AssetPool::new("CMBS-POOL", DealType::Cmbs, Currency::USD);
    pool.assets.push(loan);
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.04,
        mat,
    )])
    .expect("tranches");
    let deal = StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "CMBS-BALLOON-OAS".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");

    let err = tranche_oas(
        &deal,
        "A",
        &flat_market(close, 0.04),
        close,
        100.0,
        &OasConfig {
            num_paths: 4,
            stochastic_rates: true,
            stochastic_credit: false,
            ..OasConfig::default()
        },
    )
    .expect_err("stochastic OAS must reject unresolved CMBS balloon split");
    assert!(err.to_string().contains("CMBS balloon"));
}

/// Record 02 (Item #14): `senior_balance` must error on an unknown tranche ID,
/// pari-passu co-ranked tranches share exact balance-derived bands, and
/// `PoolStats::identified_obligor_par_fraction` tracks identified par share.
#[test]
fn rec02_tranche_unknown_senior_balance_pari_passu_and_obligor_fraction() {
    let mat = date!(2030 - 01 - 01);
    let mut a1_t = fixed_tranche(
        "A1",
        20.0,
        100.0,
        TrancheSeniority::Senior,
        50_000_000.0,
        0.05,
        mat,
    );
    a1_t.payment_priority = 1;
    let mut a2_t = fixed_tranche(
        "A2",
        20.0,
        100.0,
        TrancheSeniority::Senior,
        30_000_000.0,
        0.05,
        mat,
    );
    a2_t.payment_priority = 1;
    let mut eq_t = fixed_tranche(
        "EQ",
        0.0,
        20.0,
        TrancheSeniority::Equity,
        20_000_000.0,
        0.0,
        mat,
    );
    eq_t.payment_priority = 2;
    let structure = TrancheStructure::new(vec![a1_t, a2_t, eq_t])
        .expect("pari-passu co-ranked senior tranches share [20%, 100%] band");

    let a1 = structure.require("A1").expect("A1");
    let a2 = structure.require("A2").expect("A2");
    assert!((a1.attach_pct.expect("attach") - 20.0).abs() < 1e-12);
    assert!((a1.detach_pct.expect("detach") - 100.0).abs() < 1e-12);
    assert!((a2.attach_pct.expect("attach") - 20.0).abs() < 1e-12);
    assert!((a2.detach_pct.expect("detach") - 100.0).abs() < 1e-12);
    assert_eq!(
        structure.senior_balance("A1").expect("A1 senior").amount(),
        0.0
    );
    assert_eq!(
        structure.senior_balance("A2").expect("A2 senior").amount(),
        0.0
    );
    assert_eq!(
        structure.senior_balance("EQ").expect("EQ senior").amount(),
        80_000_000.0
    );

    let err = structure
        .senior_balance("DOES-NOT-EXIST")
        .expect_err("unknown tranche ID must error");
    assert!(matches!(err, finstack_quant_core::Error::Input(_)));

    // Record 02 Independent Check #2: 60M identified across two equal obligors
    // plus 40M unidentified -> identified_obligor_par_fraction = 0.60,
    // diversity_score (effective obligor count) = 2.0 (over identified obligors).
    let mut pool = AssetPool::new("ID-POOL", DealType::Clo, Currency::USD);
    let mut l1 = PoolAsset::fixed_rate_bond("L1", usd(30_000_000.0), 0.06, mat, DayCount::Act360);
    l1.obligor_id = Some("OB1".into());
    let mut l2 = PoolAsset::fixed_rate_bond("L2", usd(30_000_000.0), 0.06, mat, DayCount::Act360);
    l2.obligor_id = Some("OB2".into());
    let l3 = PoolAsset::fixed_rate_bond("L3", usd(40_000_000.0), 0.06, mat, DayCount::Act360);
    pool.assets.extend([l1, l2, l3]);
    let stats = calculate_pool_stats(&pool, date!(2024 - 01 - 01)).expect("pool stats");
    assert!((stats.identified_obligor_par_fraction - 0.60).abs() < 1e-12);
    assert!((stats.diversity_score.expect("diversity") - 2.0).abs() < 1e-12);
}

/// Record 11 (Item #21): Direct ACT/365F `EquityHistory::hurdle_shortfall`
/// (100 invested -> 30 returned at 1y -> 91.84 hurdle shortfall at 2y at 12%)
/// and strict `DealFees::template_fees` validation rejecting negative/non-finite bp.
#[test]
fn rec11_direct_hurdle_shortfall_and_template_fees_validation() {
    let history = EquityHistory {
        invested_on: date!(2024 - 01 - 01),
        invested: usd(100.0),
        // 365 days in leap year 2024 -> 2024-12-31 is exactly 1.0 ACT/365F year
        distributions: vec![(date!(2024 - 12 - 31), usd(30.0))],
    };
    // Offline 60-digit Decimal check: 100 * 1.12 - 30 = 82; 82 * 1.12 = 91.84.
    let shortfall = history
        .hurdle_shortfall(date!(2025 - 12 - 31), usd(200.0), 0.12)
        .expect("hurdle shortfall");
    assert!(
        (shortfall.amount() - 91.84).abs() < 1e-12,
        "expected exact 91.84, got {}",
        shortfall.amount()
    );

    let close = date!(2024 - 01 - 01);
    let mat = date!(2027 - 01 - 01);
    let mut pool = AssetPool::new("FEE-P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(10_000_000.0),
        0.07,
        mat,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.05,
        mat,
    )])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-BAD-FEES".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    let mut bad_fees = DealFees::clo_standard(Currency::USD).expect("fees");
    bad_fees.senior_mgmt_fee_bp = -5.0;
    deal.fees = Some(bad_fees);
    assert!(
        deal.run_simulation(&flat_market(close, 0.04), close)
            .is_err()
    );
}

/// Record 12 (Item #22): Excess CCC haircut must fail loudly when a CCC asset
/// omits `market_price_pct` (never defaulting missing price to 100.0).
#[test]
fn rec12_excess_ccc_haircut_rejects_missing_market_price_pct() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2029 - 01 - 01);
    let mut pool = AssetPool::new("CCC-POOL", DealType::Clo, Currency::USD);
    let mut ccc =
        PoolAsset::fixed_rate_bond("L-CCC", usd(20_000_000.0), 0.08, mat, DayCount::Act360);
    ccc.rating = Some(CreditRating::CCC);
    // Intentionally omit ccc.market_price_pct!
    let good = PoolAsset::fixed_rate_bond("L-BB", usd(80_000_000.0), 0.06, mat, DayCount::Act360)
        .with_rating(CreditRating::BB);
    pool.assets.extend([ccc, good]);

    let tranches = TrancheStructure::new(vec![
        fixed_tranche(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            90_000_000.0,
            0.05,
            mat,
        ),
        fixed_tranche(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
            mat,
        ),
    ])
    .expect("tranches");

    let mut deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-CCC-MISSING-PRICE".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    deal.coverage_triggers = vec![CoverageTestSpec::oc("A", 1.10)];
    deal.coverage_rules = Some(CoverageRules {
        ccc_bucket: Some(CccBucketRule {
            threshold_pct: 7.5,
            carry_at_market_value: true,
        }),
        ..Default::default()
    });

    let err = deal
        .run_simulation(&flat_market(close, 0.04), close)
        .expect_err("excess CCC haircut without market_price_pct must error");
    assert!(
        err.to_string().to_lowercase().contains("market_price_pct")
            || err.to_string().to_lowercase().contains("market price"),
        "unexpected error: {err}"
    );
}

/// Record 13 (Item #3) & Record 14 (Item #6):
/// - Starter profile provenance is recorded on `new_standard` (Rec 01 item 3).
/// - Conflicting `step_down` + `shifting_interest` rules are rejected.
/// - `ControlledAccumulationSpec` rejects negative `max_deposit_per_period`.
/// - Cleanup call triggers inclusively at `<=` threshold (Rec 14 Check #2).
#[test]
fn rec13_rec14_conflicting_rules_accumulation_cap_and_inclusive_cleanup() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2029 - 01 - 01);
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(12_000_000.0),
        0.06,
        mat,
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![
        fixed_tranche(
            "A",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            9_600_000.0,
            0.04,
            mat,
        ),
        fixed_tranche(
            "EQ",
            0.0,
            20.0,
            TrancheSeniority::Equity,
            2_400_000.0,
            0.0,
            mat,
        ),
    ])
    .expect("tranches");

    let mut deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-CONFLICT".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    assert!(deal.starter_profile.is_some());

    deal.waterfall_rules = Some(WaterfallRules {
        step_down: Some(StepDownSpec {
            step_down_date: date!(2026 - 01 - 01),
            triggers: vec![StepDownTrigger::MinCreditEnhancement(0.20)],
        }),
        shifting_interest: Some(ShiftingInterestSpec::new(
            "A",
            vec![ShiftingInterestStep {
                months_from_closing: 0,
                senior_decimal: 1.0,
            }],
        )),
        ..Default::default()
    });
    assert!(
        deal.validate_for_pricing().is_err(),
        "conflicting step_down + shifting_interest must be rejected"
    );

    deal.waterfall_rules = Some(WaterfallRules {
        controlled_accumulation: Some(ControlledAccumulationSpec {
            start: date!(2027 - 01 - 01),
            bullet_date: mat,
            max_deposit_per_period: Some(usd(-1.0)),
        }),
        ..Default::default()
    });
    assert!(deal.validate_for_pricing().is_err());

    // Inclusive cleanup threshold (Rec 14 Check #2): on a 12M zero-coupon loan
    // amortizing evenly over 60 months (exact 200,000/month), period 4 opens at
    // exact pool factor 11.4M / 12M = 0.95. Threshold 0.95 triggers inclusively
    // on period 4, while 0.9499 does not trigger until period 5.
    deal.waterfall_rules = None;
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("cpr");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("cdr");
    deal.pool.assets[0].asset_type = AssetType::CommercialMortgage { ltv: None };
    deal.pool.assets[0].rate = 0.0;
    deal.pool.assets[0].amortization_term_months = Some(60);
    deal.cleanup_call_decimal = Some(0.95);
    deal.liquidation_price_pct = Some(100.0);
    let run_eq = deal
        .run_simulation(&flat_market(close, 0.04), close)
        .expect("inclusive cleanup call at exact factor 0.95");
    assert_eq!(
        run_eq.diagnostics.periods.len(),
        4,
        "cleanup_call_decimal == 0.95 must trigger inclusively at opening factor 0.95 (period 4)"
    );
    deal.cleanup_call_decimal = Some(0.9499);
    let run_below = deal
        .run_simulation(&flat_market(close, 0.04), close)
        .expect("cleanup call below 0.95");
    assert_eq!(
        run_below.diagnostics.periods.len(),
        5,
        "cleanup_call_decimal == 0.9499 must not trigger at opening factor 0.95"
    );
}

/// Record 05 (Item #16) & Record 07 (Item #18):
/// - NPL `LiquidationSpec` rejects `carry_cost_pct > proceeds_pct` (retiring 0 clamp).
/// - Card deals are rejected by stochastic OAS.
#[test]
fn rec05_rec07_npl_validation_and_stochastic_oas_guards() {
    let bad_npl = LiquidationSpec {
        months_to_resolution: 12,
        resolution_date: None,
        anchor: NplResolutionAnchor::Closing,
        proceeds_pct: 40.0,
        carry_cost_pct: 45.0,
        reperformance_prob: 0.0,
        modified_rate: None,
    };
    assert!(
        bad_npl.validate().is_err(),
        "carry_cost_pct > proceeds_pct must be rejected"
    );

    let close = date!(2024 - 01 - 01);
    let mat = date!(2028 - 01 - 01);
    let mut pool = AssetPool::new("CARD-P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "C1",
        usd(10_000_000.0),
        0.15,
        mat,
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.05,
        mat,
    )])
    .expect("tranches");
    let mut card_deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "CARD-OAS-GUARD".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    card_deal.credit_model.card = Some(CardPortfolioSpec::new(0.18, 0.15, 0.05));
    let err = tranche_oas(
        &card_deal,
        "A",
        &flat_market(close, 0.04),
        close,
        100.0,
        &OasConfig {
            num_paths: 4,
            stochastic_rates: true,
            stochastic_credit: false,
            ..OasConfig::default()
        },
    )
    .expect_err("stochastic OAS must reject active card master-trust deals");
    assert!(err.to_string().to_lowercase().contains("card"));
}

/// Record 15 & Record 22 (Items #13 & #25):
/// - `TranchePricingResult` no longer exposes `credit_duration` in serialized JSON.
/// - `equity_metrics` rejects non-equity tranches and reports native `nav` + `nav_pct`.
#[test]
fn rec15_rec22_retired_credit_duration_and_equity_metrics_contract() {
    let sample = TranchePricingResult {
        tranche_id: "A".into(),
        seniority: TrancheSeniority::Senior,
        npv: usd(1_000_000.0),
        price_pct: Some(100.0),
        expected_loss: usd(0.0),
        unexpected_loss: usd(0.0),
        expected_shortfall: usd(0.0),
        attach_pct: 0.0,
        detach_pct: 100.0,
        wal: Some(2.5),
        paths_with_principal: 4,
        principal_path_fraction: 1.0,
        draw_spread_attribution: None,
    };
    let json = serde_json::to_string(&sample).expect("serialize");
    assert!(
        !json.contains("credit_duration"),
        "retired credit_duration must not appear in TranchePricingResult JSON: {json}"
    );

    let close = date!(2024 - 01 - 01);
    let mat = date!(2027 - 01 - 01);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(10_000_000.0),
        0.07,
        mat,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![
        fixed_tranche(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            9_000_000.0,
            0.05,
            mat,
        ),
        fixed_tranche(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            1_000_000.0,
            0.0,
            mat,
        ),
    ])
    .expect("tranches");
    let deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-EQ".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    let market = flat_market(close, 0.04);

    assert!(deal.equity_metrics("A", &market, close, 100.0).is_err());
    let eq = deal
        .equity_metrics("EQ", &market, close, 100.0)
        .expect("explicit equity metrics");
    assert_eq!(eq.nav.currency(), Currency::USD);
    assert!(eq.nav.amount() > 0.0);
    assert!(eq.nav_pct.is_some());
}

/// Record 17 (Item #2) & Record 21 (Item #11):
/// - `OasConfig::validate` rejects negative `prepay_beta` and stochastic `num_paths == 1`.
/// - `effective_rate_sensitivities_stencil` handles unequal widths (Rec 21 Check #1:
///   base=100, up(+10bp)=99.7003, down(-20bp)=100.6012 -> DV01=-0.029985, Dur=3.0, Conv=6.0).
/// - `BreakevenCdrOutcome::LossRemoteAbove` reported when senior never breaches up to `max_cdr`.
#[test]
fn rec17_rec21_oas_guards_unequal_stencil_and_breakeven_cdr() {
    let bad_beta = OasConfig {
        prepay_beta: -0.5,
        ..OasConfig::default()
    };
    assert!(bad_beta.validate().is_err());

    let bad_paths = OasConfig {
        num_paths: 1,
        stochastic_rates: true,
        stochastic_credit: false,
        ..OasConfig::default()
    };
    assert!(bad_paths.validate().is_err());

    // Record 21 Independent Check #1 (offline 60-digit exact values:
    // Holder PV 100.150075, 100, and 99.7003 at -5, 0, and +10 bp):
    let (dv01, eff_dur, eff_conv) =
        effective_rate_sensitivities_stencil(100.150_075, 100.0, 99.7003, 5.0, 10.0)
            .expect("unequal stencil");
    assert!((dv01 - (-0.029_985)).abs() < 1e-12, "dv01={dv01}");
    assert!((eff_dur - 3.0).abs() < 1e-10, "eff_dur={eff_dur}");
    assert!((eff_conv - 6.0).abs() < 1e-8, "eff_conv={eff_conv}");
    assert!(effective_rate_sensitivities_stencil(100.0, 0.0, 99.0, 10.0, 10.0).is_err());

    let close = date!(2024 - 01 - 01);
    let mat = date!(2027 - 01 - 01);
    let mut pool = AssetPool::new("BE-P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(10_000_000.0),
        0.07,
        mat,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![
        fixed_tranche(
            "A",
            50.0,
            100.0,
            TrancheSeniority::Senior,
            5_000_000.0,
            0.04,
            mat,
        ),
        fixed_tranche(
            "EQ",
            0.0,
            50.0,
            TrancheSeniority::Equity,
            5_000_000.0,
            0.0,
            mat,
        ),
    ])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-BE".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.6, 0).expect("rec");
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("cpr");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("cdr");

    let outcome = tranche_breakeven_cdr(
        &deal,
        "A",
        &flat_market(close, 0.04),
        close,
        &BreakevenCdrConfig {
            loss_threshold: usd(1.0),
            min_cdr: 0.0,
            max_cdr: 0.90,
            tolerance: 1e-4,
            max_iterations: 40,
        },
    )
    .expect("breakeven outcome");
    assert!(matches!(
        outcome,
        BreakevenCdrOutcome::LossRemoteAbove { .. }
    ));
}

/// Record 19 (Item #9 ABF): Duplicate amortization trigger roles rejected,
/// and `term_out` liquidation requires explicit `liquidation_price_pct`.
#[test]
fn rec19_abf_rejects_duplicate_triggers_and_par_term_out_default() {
    let mut fac = AssetBackedFacility::example().expect("example ABF");
    fac.amortization_events = vec![
        AmortizationEvent::CumulativeLoss {
            max_cumulative_loss: 0.05,
        },
        AmortizationEvent::CumulativeLoss {
            max_cumulative_loss: 0.08,
        },
    ];
    assert!(
        fac.synthesized_deal().is_err(),
        "duplicate CumulativeLoss trigger role must be rejected"
    );

    let mut fac2 = AssetBackedFacility::example().expect("example ABF");
    fac2.term_out = Some(TermOutSpec { months: 12 });
    fac2.liquidation_price_pct = None;
    assert!(
        fac2.synthesized_deal().is_err(),
        "term_out without explicit liquidation_price_pct must error"
    );
}

/// Record 01 & Record 15 (Items #1 & #7): Stochastic pricing requires explicit
/// `factor_mean_reversion` and `stochastic_seed` (no silent 0.0 or FNV seed).
#[test]
fn rec01_rec15_stochastic_pricing_requires_explicit_seed_and_mean_reversion() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2027 - 01 - 01);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(10_000_000.0),
        0.07,
        mat,
        DayCount::Act360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.05,
        mat,
    )])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-STOCH-EXPLICIT".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    let market = flat_market(close, 0.04);
    deal.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::FactorCorrelated {
        base_spec: DefaultModelSpec::constant_cdr(0.02).expect("cdr"),
        log_loading: 0.30,
        monthly_cap: 0.50,
    });

    // Omitting num_paths or antithetic must fail (no 5,000 antithetic default).
    assert!(
        deal.price_stochastic(&market, close, None, Some(true), None)
            .is_err()
    );
    assert!(
        deal.price_stochastic(&market, close, Some(4), None, None)
            .is_err()
    );

    // Omitting explicit seed must fail (no implicit FNV derive_seed).
    deal.credit_model.factor_mean_reversion = Some(0.15);
    deal.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = None;
    assert!(
        deal.price_stochastic(&market, close, Some(4), Some(true), None)
            .is_err()
    );

    // Omitting factor_mean_reversion must fail (no silent 0.0 default).
    deal.credit_model.factor_mean_reversion = None;
    deal.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("qual-seed".into());
    assert!(
        deal.price_stochastic(&market, close, Some(4), Some(true), None)
            .is_err()
    );
}

/// Record 04 (Item #15): Loan modification carves a separate `{id}-MOD` cohort
/// instead of silently mutating surviving principal/rate in place.
#[test]
fn rec04_delinquency_modification_creates_separate_modified_cohort() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2027 - 01 - 01);
    let mut pool = AssetPool::new("MOD-P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(10_000_000.0),
        0.08,
        mat,
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.04,
        mat,
    )])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-MOD".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("cpr");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("cdr");
    let mut delinq = DelinquencyModel::new(vec![0.10], vec![0.20]);
    delinq.entry_rate = Some(0.10);
    delinq.modification = Some(ModificationSpec {
        rate_reduction_bp: 200.0,
        term_extension_months: 12,
        share_of_delinquent: 0.50,
    });
    deal.credit_model.delinquency = Some(delinq);

    let run_mod = deal
        .run_simulation(&flat_market(close, 0.04), close)
        .expect("modified cohort simulation");
    let mut deal_no_mod = deal;
    deal_no_mod.credit_model.delinquency = None;
    let run_base = deal_no_mod
        .run_simulation(&flat_market(close, 0.04), close)
        .expect("baseline simulation");
    let int_mod: f64 = run_mod
        .diagnostics
        .periods
        .iter()
        .map(|p| p.interest_collections.amount())
        .sum();
    let int_base: f64 = run_base
        .diagnostics
        .periods
        .iter()
        .map(|p| p.interest_collections.amount())
        .sum();
    assert!(
        int_mod < int_base,
        "modified cohort coupon reduction must reduce total interest: {int_mod} vs {int_base}"
    );
}

/// Record 17 items 2–3: On a non-flat steep discount curve, zero-volatility
/// stochastic-rate OAS (`stochastic_rates = true, hw1f_sigma = 0.0,
/// prepay_beta = 7.0`) must recover the deterministic OAS identically because
/// prepayment modulation compares against the matching dated deterministic
/// baseline rate (`r(t_m) - r_det(t_m) == 0`).
#[test]
fn rec17_zero_vol_stochastic_oas_recovers_deterministic_on_steep_curve() {
    let close = date!(2024 - 01 - 01);
    let mat = date!(2029 - 01 - 01);
    let mut pool = AssetPool::new("STEEP-P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(10_000_000.0),
        0.07,
        mat,
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        10_000_000.0,
        0.05,
        mat,
    )])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-STEEP-OAS".into(),
            pool,
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.15).expect("cpr");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("cdr");

    let steep_curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        close,
        &[(0.0, 0.02), (1.0, 0.04), (3.0, 0.06), (5.0, 0.075)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("steep curve");
    let market = MarketContext::new().insert(steep_curve).expect("market");

    let det = tranche_oas(
        &deal,
        "A",
        &market,
        close,
        100.0,
        &OasConfig {
            num_paths: 1,
            stochastic_rates: false,
            stochastic_credit: false,
            ..OasConfig::default()
        },
    )
    .expect("deterministic OAS");
    let zero_vol = tranche_oas(
        &deal,
        "A",
        &market,
        close,
        100.0,
        &OasConfig {
            num_paths: 4,
            stochastic_rates: true,
            stochastic_credit: false,
            hw1f_sigma: 0.0,
            prepay_beta: 7.0,
            ..OasConfig::default()
        },
    )
    .expect("zero-vol stochastic-rate OAS");

    // Offline 60-digit Python Decimal semiannual OAS reference on the steep
    // MonotoneConvex curve (par target 100.0, 5% Act/360 monthly ABS tranche,
    // 15% CPR, 0% CDR): -179.705040 bp (Wave 9 M4 independent non-zero pin).
    let expected_oas = -0.017_970_503_965_044_f64;
    assert!(
        (det.oas - expected_oas).abs() < 1e-6,
        "deterministic OAS ({}) must match independent offline reference ({expected_oas})",
        det.oas
    );
    assert!(
        (zero_vol.oas - det.oas).abs() < 1e-10,
        "zero-vol OAS ({}) must match deterministic OAS ({}) on steep curve",
        zero_vol.oas,
        det.oas
    );
}

/// Framework #17: All 4 structured-credit `base_value_raw_with_currency`
/// kernels compute true unrounded binary64 PV without intermediate currency
/// rounding while agreeing with `base_value` within 1 minor unit.
#[test]
fn framework17_structured_credit_raw_pv_kernels_preserve_sub_cent_precision() {
    use finstack_quant_valuations_structured_credit::cmo::AgencyCmo;
    use finstack_quant_valuations_structured_credit::structured_credit::StructuredCreditTranche;

    let close = date!(2024 - 01 - 01);
    let mat = date!(2026 - 01 - 01);
    let market = flat_market(close, 0.043_719_f64);

    // 1. StructuredCredit + 2. StructuredCreditTranche
    let mut pool = AssetPool::new("RAW-PV-P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(1_234_567.89),
        0.067_321,
        mat,
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![fixed_tranche(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        1_234_567.89,
        0.051_234,
        mat,
    )])
    .expect("tranches");
    let deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "RAW-PV-ABS".into(),
            pool: pool.clone(),
            tranches,
            closing_date: close,
            maturity: mat,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    let (deal_raw, deal_ccy) = deal
        .base_value_raw_with_currency(&market, close)
        .expect("deal raw pv");
    let deal_money = deal.base_value(&market, close).expect("deal money pv");
    assert_eq!(deal_ccy, Currency::USD);
    assert!((deal_raw - deal_money.amount()).abs() < 0.01);
    assert!(
        (deal_raw * 100.0 - (deal_raw * 100.0).round()).abs() > 1e-6,
        "deal raw PV ({deal_raw}) must retain sub-cent precision"
    );

    let tranche_view = StructuredCreditTranche::from_deal(deal, "A").expect("tranche view");
    let (tranche_raw, tranche_ccy) = tranche_view
        .base_value_raw_with_currency(&market, close)
        .expect("tranche raw pv");
    let tranche_money = tranche_view
        .base_value(&market, close)
        .expect("tranche money pv");
    assert_eq!(tranche_ccy, Currency::USD);
    assert!((tranche_raw - tranche_money.amount()).abs() < 0.01);
    assert!(
        (tranche_raw * 100.0 - (tranche_raw * 100.0).round()).abs() > 1e-6,
        "tranche raw PV ({tranche_raw}) must retain sub-cent precision"
    );

    // 3. AssetBackedFacility
    let facility = AssetBackedFacility::builder()
        .id(finstack_quant_core::types::InstrumentId::new("RAW-PV-ABF"))
        .collateral(pool)
        .borrowing_base_rules(BorrowingBaseRules {
            advance_rates: vec![AdvanceRate {
                asset_class: "*".into(),
                rate: 0.90,
                eligibility: EligibilityRule::default(),
            }],
            concentration_limits: Vec::new(),
        })
        .commitment(usd(1_500_000.0))
        .drawn(usd(900_000.0))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(575, 4),
        })
        .day_count(DayCount::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .prepayment_spec(PrepaymentModelSpec::constant_cpr(0.0).expect("cpr"))
        .default_spec(DefaultModelSpec::constant_cdr(0.0).expect("cdr"))
        .recovery_spec(RecoveryModelSpec::constant(0.4, 12).expect("rec"))
        .closing_date(close)
        .revolving_end(date!(2025 - 01 - 01))
        .maturity(mat)
        .discount_curve_id("USD-OIS".into())
        .calendar_id("nyse".into())
        .residual_capital(usd(334_567.89))
        .build()
        .expect("facility");
    let (abf_raw, abf_ccy) = facility
        .base_value_raw_with_currency(&market, close)
        .expect("abf raw pv");
    let abf_money = facility.base_value(&market, close).expect("abf money pv");
    assert_eq!(abf_ccy, Currency::USD);
    assert!((abf_raw - abf_money.amount()).abs() < 0.01);
    assert!(
        (abf_raw * 100.0 - (abf_raw * 100.0).round()).abs() > 1e-6,
        "ABF raw PV ({abf_raw}) must retain sub-cent precision"
    );

    // 4. AgencyCmo
    let cmo = AgencyCmo::example().expect("cmo");
    let cmo_as_of = date!(2024 - 01 - 15);
    let cmo_market = flat_market(cmo_as_of, 0.043_719_f64);
    let (cmo_raw, cmo_ccy) = cmo
        .base_value_raw_with_currency(&cmo_market, cmo_as_of)
        .expect("cmo raw pv");
    let cmo_money = cmo
        .base_value(&cmo_market, cmo_as_of)
        .expect("cmo money pv");
    assert_eq!(cmo_ccy, Currency::USD);
    assert!((cmo_raw - cmo_money.amount()).abs() < 0.01);
    assert!(
        (cmo_raw * 100.0 - (cmo_raw * 100.0).round()).abs() > 1e-6,
        "CMO raw PV ({cmo_raw}) must retain sub-cent precision"
    );
}

/// Record 13 item 5 (SC #3): Seasoned early-amortization state restoration
/// carries opening excess-spread history, opening breach date, and breach
/// reason cleanly into simulation and diagnostics.
#[test]
fn rec13_seasoned_early_amortization_restores_history_date_and_reason() {
    use finstack_quant_valuations_structured_credit::structured_credit::{
        EarlyAmortizationSpec, ExcessSpreadObservation,
    };

    let close = date!(2024 - 01 - 01);
    let mat = date!(2026 - 01 - 01);
    let rev_end = date!(2025 - 07 - 01);
    let market = flat_market(close, 0.04);

    let build_revolving_deal = |ea: EarlyAmortizationSpec| {
        let mut pool = AssetPool::new("EA-RESTORE", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "L1",
            usd(10_000_000.0),
            0.05,
            mat,
            DayCount::Thirty360,
        ));
        pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: rev_end,
            is_active: true,
            criteria: ReinvestmentCriteria::default(),
            assumptions: Some(ReinvestmentAssumptions {
                spread_bp: 500.0,
                price_pct: 100.0,
                maturity_months: 36,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Thirty360,
            }),
            amortizing_tranches: Vec::new(),
        });
        let tranches = TrancheStructure::new(vec![
            fixed_tranche(
                "A",
                0.0,
                90.0,
                TrancheSeniority::Senior,
                9_000_000.0,
                0.06,
                mat,
            ),
            fixed_tranche(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                1_000_000.0,
                0.0,
                mat,
            ),
        ])
        .expect("tranches");
        let mut deal = StructuredCredit::new_standard(
            DealType::Abs,
            StandardDealParams {
                id: "EA-SEASONED".into(),
                pool,
                tranches,
                closing_date: close,
                maturity: mat,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: Some("nyse".into()),
            },
        )
        .expect("deal");
        deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20).expect("cpr");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("cdr");
        deal.waterfall_rules = Some(WaterfallRules {
            early_amortization: Some(ea),
            ..WaterfallRules::default()
        });
        deal
    };

    // Case 1: Restore 2 completed prior months of negative excess spread ->
    // 1st simulated month completes 3m trailing average below 0.0 -> triggers on period 2.
    let seeded_history = build_revolving_deal(EarlyAmortizationSpec {
        max_cumulative_loss: None,
        min_excess_spread_3m: Some(0.0),
        excess_spread_history: vec![
            ExcessSpreadObservation {
                months: 1.0,
                annualized_rate: -0.02,
            },
            ExcessSpreadObservation {
                months: 1.0,
                annualized_rate: -0.02,
            },
        ],
        early_amortization_date: None,
        early_amortization_reason: None,
    });
    let run_history = seeded_history
        .run_simulation(&market, close)
        .expect("seeded history simulation");
    assert_eq!(
        run_history.diagnostics.early_amortization_date,
        Some(date!(2024 - 03 - 01)),
        "two opening months + first simulated month complete the 3m window on period 2"
    );
    assert_eq!(
        run_history.diagnostics.early_amortization_reason.as_deref(),
        Some("excess_spread_3m")
    );

    // Case 2: Restore an already-latched opening breach date and reason ->
    // stops reinvestment immediately on period 1 and preserves date & reason.
    let restored_breach_date = date!(2023 - 11 - 15);
    let latched = build_revolving_deal(EarlyAmortizationSpec {
        max_cumulative_loss: None,
        min_excess_spread_3m: Some(0.0),
        excess_spread_history: Vec::new(),
        early_amortization_date: Some(restored_breach_date),
        early_amortization_reason: Some("prior_servicer_breach".into()),
    });
    let run_latched = latched
        .run_simulation(&market, close)
        .expect("latched breach simulation");
    assert_eq!(
        run_latched.diagnostics.early_amortization_date,
        Some(restored_breach_date)
    );
    assert_eq!(
        run_latched.diagnostics.early_amortization_reason.as_deref(),
        Some("prior_servicer_breach")
    );
    // Principal pays down senior immediately on period 1 (no reinvestment).
    assert!(
        run_latched.tranches["A"].principal_flows[0].0 == date!(2024 - 02 - 01)
            && run_latched.tranches["A"].principal_flows[0].1.amount() > 0.0,
        "latched opening early amortization must amortize senior on period 1"
    );

    // Case 3: Validation rejects breach reason without breach date.
    let invalid = build_revolving_deal(EarlyAmortizationSpec {
        max_cumulative_loss: None,
        min_excess_spread_3m: None,
        excess_spread_history: Vec::new(),
        early_amortization_date: None,
        early_amortization_reason: Some("orphan_reason".into()),
    });
    assert!(invalid.run_simulation(&market, close).is_err());
}

/// Record 19: Weekend-rolled period-1 payment dates (`2024-02-03` Saturday ->
/// `2024-02-05` Monday) must not double-count period-1 draws/amortizations on
/// top of period-2's `opening_balance` when computing ABF commitment fees.
#[test]
fn rec19_abf_weekend_roll_commitment_fee_does_not_double_count_period1_events() {
    let close = date!(2024 - 01 - 03);
    let rev_end = date!(2025 - 01 - 03);
    let mat = date!(2026 - 01 - 03);
    let mut pool = AssetPool::new("ABF-WKND", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(100_000_000.0),
        0.08,
        mat,
        DayCount::Act360,
    ));

    let facility = AssetBackedFacility::builder()
        .id(finstack_quant_core::types::InstrumentId::new("ABF-WKND"))
        .collateral(pool)
        .borrowing_base_rules(BorrowingBaseRules {
            advance_rates: vec![AdvanceRate {
                asset_class: "*".into(),
                rate: 0.90,
                eligibility: EligibilityRule::default(),
            }],
            concentration_limits: Vec::new(),
        })
        .commitment(usd(100_000_000.0))
        .drawn(usd(60_000_000.0))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .commitment_fee_bp(rust_decimal::Decimal::from(50))
        .closing_date(close)
        .revolving_end(rev_end)
        .maturity(mat)
        .frequency(Tenor::monthly())
        .quote_compounding(Compounding::MONTHLY)
        .calendar_id("nyse".into())
        .discount_curve_id("USD-OIS".into())
        .prepayment_spec(PrepaymentModelSpec::constant_cpr(0.0).expect("cpr"))
        .default_spec(DefaultModelSpec::constant_cdr(0.0).expect("cdr"))
        .recovery_spec(RecoveryModelSpec::constant(0.4, 0).expect("rec"))
        .reinvestment(ReinvestmentPeriod {
            end: rev_end,
            is_active: true,
            criteria: ReinvestmentCriteria::default(),
            amortizing_tranches: Vec::new(),
            assumptions: Some(ReinvestmentAssumptions {
                spread_bp: 400.0,
                price_pct: 100.0,
                maturity_months: 24,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
        })
        .draws(vec![DrawEvent {
            date: date!(2024 - 02 - 05), // Monday roll of Saturday 2024-02-03!
            amount: usd(10_000_000.0),
        }])
        .build()
        .expect("ABF with weekend-rolled period-1 draw");

    let proj = facility
        .project(&flat_market(close, 0.04), close)
        .expect("ABF projection");

    // Offline 60-digit Python Decimal references (Act/360, 50 bp):
    // Period 1 [2024-01-03, 2024-02-03) = 31d, undrawn 40M -> 17,222.2222222222
    // Period 2 [2024-02-03, 2024-03-03) = 29d, opening drawn 70M (undrawn 30M) -> 12,083.3333333333
    assert!(proj.commitment_fees.len() >= 2);
    assert!(
        (proj.commitment_fees[0].1.amount() - 17_222.22).abs() < 1e-2,
        "period 1 fee: {}",
        proj.commitment_fees[0].1
    );
    assert!(
        (proj.commitment_fees[1].1.amount() - 12_083.33).abs() < 1e-2,
        "period 2 fee must not double-count period-1 weekend-rolled draw: {}",
        proj.commitment_fees[1].1
    );

    // Without reinvestment, the 10M draw proceeds immediately pay down 10M on
    // Monday 2024-02-05, returning balance to 60M (undrawn 40M -> 16,111.11 in period 2),
    // proving period-1 weekend-rolled amortizations are also not double-counted.
    let mut no_reinv = facility;
    no_reinv.reinvestment = None;
    let proj_no_reinv = no_reinv
        .project(&flat_market(close, 0.04), close)
        .expect("ABF without reinvestment");
    assert!(
        (proj_no_reinv.commitment_fees[1].1.amount() - 16_111.11).abs() < 1e-2,
        "period 2 fee without reinvestment must not double-count amortization: {}",
        proj_no_reinv.commitment_fees[1].1
    );
}
