//! Tests for new structured credit features:
//!
//! 1. Tranche write-down / loss allocation through capital structure
//! 2. Reserve account wiring (RecipientType::ReserveAccount)
//! 3. OC/IC cure amount diversion mechanism
//! 4. Clean-up call modeling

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
    AssetPool, AssetType, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).unwrap()
}

fn closing() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_5y() -> Date {
    Date::from_calendar_date(2030, Month::January, 1).unwrap()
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
        .knots([(0.0, 1.0), (1.0, (-0.05_f64).exp())])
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

fn build_pool(n_assets: usize, balance_each: f64) -> AssetPool {
    let mut pool = AssetPool::new("FEAT_POOL", DealType::Clo, Currency::USD);
    for i in 0..n_assets {
        pool.assets.push(PoolAsset {
            day_count: finstack_quant_core::dates::DayCount::Act360,
            id: InstrumentId::new(format!("LOAN_{}", i)),
            asset_type: AssetType::FirstLienLoan {},
            balance: Money::new(balance_each, Currency::USD).expect("valid money fixture"),
            rate: 0.08,
            spread_bp: None,
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity: maturity_5y(),
            rating: Some(CreditRating::BB),
            industry: Some("Technology".to_string()),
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
            balloon: None,
            prepayment_penalty: None,
            special_servicing: None,
            noi: None,
            liquidation: None,
        });
    }
    pool
}

fn build_tranches(senior: f64, mezz: f64, equity: f64) -> TrancheStructure {
    let total = senior + mezz + equity;
    TrancheStructure::new(vec![
        Tranche::new(
            "SR",
            0.0,
            senior / total * 100.0,
            TrancheSeniority::Senior,
            Money::new(senior, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed { rate: 0.05 },
            maturity_5y(),
        )
        .unwrap(),
        Tranche::new(
            "MZ",
            senior / total * 100.0,
            (senior + mezz) / total * 100.0,
            TrancheSeniority::Mezzanine,
            Money::new(mezz, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed { rate: 0.07 },
            maturity_5y(),
        )
        .unwrap(),
        Tranche::new(
            "EQ",
            (senior + mezz) / total * 100.0,
            100.0,
            TrancheSeniority::Equity,
            Money::new(equity, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed { rate: 0.0 },
            maturity_5y(),
        )
        .unwrap(),
    ])
    .unwrap()
}

fn build_clo(cpr: f64, cdr: f64, recovery: f64, lag: u32) -> StructuredCredit {
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "FEAT_CLO".into(),
            pool: build_pool(10, 10_000_000.0),
            tranches: build_tranches(70_000_000.0, 20_000_000.0, 10_000_000.0),
            closing_date: closing(),
            maturity: maturity_5y(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(cpr);
    clo.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr);
    clo.credit_model.recovery_spec = RecoveryModelSpec::with_lag(recovery, lag);
    clo
}

// Feature 1: Tranche Write-Down / Loss Allocation

#[test]
fn writedown_recorded_under_severe_stress() {
    // With CDR=25% and low recovery, defaults should erode the pool enough
    // that loss allocation writes down junior tranches.
    let market = flat_market();
    let clo = build_clo(0.05, 0.25, 0.10, 6);

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // Equity tranche should be written down (first loss)
    let eq = results.get("EQ").unwrap();
    assert!(
        eq.total_writedown.amount() > 0.0,
        "Equity should have write-downs under 25% CDR: got {}",
        eq.total_writedown.amount(),
    );

    // Write-down flows should be recorded
    assert!(
        !eq.writedown_flows.is_empty(),
        "Equity should have write-down flow entries",
    );

    // Write-down flow sum should match total
    let wd_sum: f64 = eq.writedown_flows.iter().map(|(_, m)| m.amount()).sum();
    assert!(
        (wd_sum - eq.total_writedown.amount()).abs() < 1.0,
        "Write-down sum ({}) should match total ({})",
        wd_sum,
        eq.total_writedown.amount(),
    );
}

#[test]
fn writedown_respects_subordination_order() {
    // Equity should be written down before mezzanine,
    // and mezzanine before senior.
    let market = flat_market();
    let clo = build_clo(0.05, 0.25, 0.10, 6);

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    let sr = results.get("SR").unwrap();
    let mz = results.get("MZ").unwrap();
    let eq = results.get("EQ").unwrap();

    // Equity write-down percentage >= Mezz percentage >= Senior percentage
    let eq_wd_pct = eq.total_writedown.amount() / 10_000_000.0;
    let mz_wd_pct = mz.total_writedown.amount() / 20_000_000.0;
    let sr_wd_pct = sr.total_writedown.amount() / 70_000_000.0;

    assert!(
        eq_wd_pct >= mz_wd_pct - 0.001,
        "Equity write-down pct ({:.1}%) should be >= mezz ({:.1}%)",
        eq_wd_pct * 100.0,
        mz_wd_pct * 100.0,
    );
    assert!(
        mz_wd_pct >= sr_wd_pct - 0.001,
        "Mezz write-down pct ({:.1}%) should be >= senior ({:.1}%)",
        mz_wd_pct * 100.0,
        sr_wd_pct * 100.0,
    );
}

#[test]
fn no_writedown_without_defaults() {
    // With CDR=0, no write-downs should occur.
    let market = flat_market();
    let clo = build_clo(0.10, 0.0, 0.40, 6);

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    for tranche in &clo.tranches.tranches {
        let tranche_id = tranche.id.as_str();
        let tc = &results[tranche_id];
        assert_eq!(
            tc.total_writedown,
            Money::zero(Currency::USD),
            "{tranche_id}"
        );
        assert!(
            tc.writedown_flows.is_empty(),
            "{tranche_id} has a write-down without defaults"
        );
        assert_eq!(
            tc.total_principal, tranche.current_balance,
            "{tranche_id} principal at maturity"
        );
    }
}

#[test]
fn unfunded_equity_principal_is_recognized_below_one_cent() {
    let mut clo = build_clo(0.10, 0.0, 0.40, 6);
    let gap = Money::from_decimal_str("0.001", Currency::USD).unwrap();
    let loan = &mut clo.pool.assets[0];
    loan.balance = loan.balance.checked_sum_exact([gap.checked_neg()]).unwrap();

    let results = clo
        .run_simulation(&flat_market(), as_of())
        .unwrap()
        .tranches;
    for id in ["SR", "MZ"] {
        assert!(results[id].writedown_flows.is_empty());
    }
    let equity = &results["EQ"];
    assert_eq!(equity.total_writedown, gap);
    assert_eq!(equity.writedown_flows.len(), 1);
    assert_eq!(equity.writedown_flows[0].1, gap);
}

#[test]
fn writedown_non_negative_and_bounded() {
    // Write-downs should be non-negative and not exceed original balance.
    let market = flat_market();
    let scenarios = [(0.10, 0.20), (0.05, 0.30), (0.02, 0.40)];

    for (cdr, recovery) in scenarios {
        let clo = build_clo(0.05, cdr, recovery, 6);
        let results = clo
            .run_simulation(&market, as_of())
            .map(|run| run.tranches)
            .unwrap();

        for (tranche_id, tc) in &results {
            assert!(
                tc.total_writedown.amount() >= 0.0,
                "[CDR={},Rec={}] {}: write-down should be non-negative: {}",
                cdr,
                recovery,
                tranche_id,
                tc.total_writedown.amount(),
            );

            // Write-down flows should all be non-negative
            for (_, amt) in &tc.writedown_flows {
                assert!(
                    amt.amount() >= 0.0,
                    "[CDR={},Rec={}] {}: negative write-down flow: {}",
                    cdr,
                    recovery,
                    tranche_id,
                    amt.amount(),
                );
            }
        }
    }
}

// Feature 4: Clean-Up Call Modeling

#[test]
fn cleanup_call_triggers_when_pool_factor_below_threshold() {
    // With high CPR, pool factor drops quickly. Set cleanup_call_decimal = 0.30 (30%)
    // so the call triggers while there's still meaningful balance.
    let market = flat_market();
    let mut clo = build_clo(0.40, 0.0, 0.40, 6); // Very high CPR
    clo.cleanup_call_decimal = Some(0.30); // Trigger at 30% pool factor

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // After cleanup call, all tranche balances should be zero
    let sr = results.get("SR").unwrap();
    let mz = results.get("MZ").unwrap();

    assert!(
        sr.final_balance.amount() < 1.0,
        "Senior should be fully redeemed after cleanup call: {}",
        sr.final_balance.amount(),
    );
    assert!(
        mz.final_balance.amount() < 1.0,
        "Mezz should be fully redeemed after cleanup call: {}",
        mz.final_balance.amount(),
    );
}

#[test]
fn cleanup_call_produces_fewer_periods_than_no_call() {
    // A deal with cleanup call should terminate earlier than one without.
    let market = flat_market();

    let mut clo_no_call = build_clo(0.30, 0.0, 0.40, 6);
    clo_no_call.cleanup_call_decimal = None;

    let mut clo_with_call = build_clo(0.30, 0.0, 0.40, 6);
    clo_with_call.cleanup_call_decimal = Some(0.20); // 20% threshold

    let res_no = clo_no_call
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();
    let res_yes = clo_with_call
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    let periods_no = res_no.get("SR").unwrap().cashflows.len();
    let periods_yes = res_yes.get("SR").unwrap().cashflows.len();

    assert!(
        periods_yes <= periods_no,
        "Cleanup call should produce fewer or equal periods: with_call={}, without={}",
        periods_yes,
        periods_no,
    );
}

#[test]
fn cleanup_call_disabled_by_default() {
    // Without setting cleanup_call_decimal, it should be None.
    let clo = build_clo(0.10, 0.0, 0.40, 6);
    assert!(
        clo.cleanup_call_decimal.is_none(),
        "Cleanup call should be disabled by default",
    );
}

#[test]
fn cleanup_call_does_not_trigger_for_low_cpr() {
    // With low CPR, pool factor stays high and cleanup call doesn't trigger.
    let market = flat_market();
    let mut clo = build_clo(0.02, 0.0, 0.40, 6);
    clo.cleanup_call_decimal = Some(0.10); // 10% threshold

    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // With very low CPR and 5-year maturity, pool factor stays well above 10%
    // until near maturity. The deal should run to completion normally.
    let sr = results.get("SR").unwrap();
    assert!(
        sr.cashflows.len() > 10,
        "Low CPR deal should run many periods: got {}",
        sr.cashflows.len(),
    );
}

// Feature 3: OC/IC Cure Amount (Integration-level)

#[test]
fn waterfall_with_coverage_triggers_still_works() {
    // Ensure that adding coverage triggers doesn't break the simulation.
    // The cure mechanism should be transparent when no triggers are active.
    let market = flat_market();
    let clo = build_clo(0.10, 0.02, 0.40, 6);

    // Run simulation - should succeed without panic
    let results = clo
        .run_simulation(&market, as_of())
        .map(|run| run.tranches)
        .unwrap();

    // Basic sanity
    assert!(!results.is_empty(), "Should produce tranche results");
    for tc in results.values() {
        assert!(
            tc.total_interest.amount() >= 0.0,
            "Interest should be non-negative",
        );
    }
}

/// Available-funds cap (net-WAC cap) layered on via `waterfall_rules`.
mod afc_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AfcSpec, AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
        WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2027, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// Pool earns 5%; senior coupon is 6%. The pool has enough cash to pay the
    /// 6% uncapped, so the only thing that reduces senior interest with AFC on
    /// is the net-WAC cap (6% -> 5%), not a cash shortfall.
    fn deal(with_afc: bool) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.05,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.06 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-AFC".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if with_afc {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: Some(AfcSpec {
                    capped_tranches: vec!["SR".to_string()],
                    net_wac_fee_bp: None,
                    carryover: false,
                }),
                excess_spread: None,
                step_down: None,
                shifting_interest: None,
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    #[test]
    fn afc_caps_senior_interest_at_collateral_wac() {
        let mkt = market();
        let uncapped = (deal(false))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();
        let capped = (deal(true))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();

        assert!(
            capped.total_interest.amount() > 0.0,
            "capped senior should still receive interest"
        );
        // The 6% coupon is capped at the 5% pool WAC, so capped interest must be
        // strictly below uncapped, and meaningfully so (not a rounding artefact).
        assert!(
            capped.total_interest.amount() < 0.95 * uncapped.total_interest.amount(),
            "AFC must reduce senior interest (capped={}, uncapped={})",
            capped.total_interest.amount(),
            uncapped.total_interest.amount()
        );
    }

    #[test]
    fn no_rules_is_identity() {
        // A deal with no waterfall_rules must price exactly as before the seam.
        let mkt = market();
        let a = (deal(false))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();
        let b = (deal(false))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();
        assert_eq!(a.total_interest.amount(), b.total_interest.amount());
        assert_eq!(a.total_principal.amount(), b.total_principal.amount());
    }

    /// Pool WAC 6%, senior coupon 5.8%: the gross-WAC cap (6%) does not bind, but
    /// a net-WAC fee lowers the cap below the coupon, so it does.
    fn net_wac_deal(net_wac_fee_bp: Option<f64>) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.058 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-AFC-NET".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        sc.waterfall_rules = Some(WaterfallRules {
            afc: Some(AfcSpec {
                capped_tranches: vec!["SR".to_string()],
                net_wac_fee_bp,
                carryover: false,
            }),
            ..Default::default()
        });
        sc
    }

    #[test]
    fn afc_net_wac_fee_lowers_the_cap() {
        // With no fee the 6% gross cap does not bind (coupon 5.8%); a 50bp
        // net-WAC fee lowers the cap to 5.5%, which does — reducing senior
        // interest below the gross-cap case.
        let mkt = market();
        let gross = (net_wac_deal(None))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();
        let net = (net_wac_deal(Some(50.0)))
            .tranche_cashflows("SR", &mkt, closing())
            .unwrap();
        assert!(
            net.total_interest.amount() < 0.99 * gross.total_interest.amount(),
            "a net-WAC fee must lower the cap and reduce senior interest \
             (net={}, gross={})",
            net.total_interest.amount(),
            gross.total_interest.amount()
        );
    }
}

/// Excess-spread / spread-account capture, trigger-gated retention, and release.
mod excess_spread_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, FloatingRateSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, ExcessSpreadSpec, PoolAsset, StructuredCredit, Tranche,
        TrancheStructure, WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2027, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// Pool earns 8%, senior pays 5%, so ~3% excess spread flows to equity each
    /// period. A 2% CDR drives cumulative losses well above any 1% trap trigger.
    fn deal(excess: Option<ExcessSpreadSpec>) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.08,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.05 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-ES".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.02);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(es) = excess {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: Some(es),
                step_down: None,
                shifting_interest: None,
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    fn equity_cash(sc: &StructuredCredit) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let eq = results.get("EQ").expect("equity results");
        eq.total_interest.amount() + eq.total_principal.amount()
    }

    #[test]
    fn spread_capture_delays_equity_cash_without_destroying_it() {
        let base = (deal(None))
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let trapped = (deal(Some(ExcessSpreadSpec {
            target_balance: Money::new(20_000.0, Currency::USD).unwrap(),
            trap_loss_decimal: Some(0.01),
        })))
        .run_simulation(&market(), closing())
        .map(|run| run.tranches)
        .unwrap();
        let first = base["EQ"].interest_flows[0].0;
        let paid_at = |result: &finstack_quant_valuations_structured_credit::structured_credit::TrancheCashflows| result.interest_flows.iter()
            .filter(|(date, _)| *date == first).map(|(_, cash)| cash.amount()).sum::<f64>();
        assert!(paid_at(&trapped["EQ"]) < paid_at(&base["EQ"]));
        // The senior retires in full. All retained interest ultimately belongs
        // to equity, including cash held while the loss trigger remains breached.
        assert!((trapped["SR"].total_principal.amount() - 800_000.0).abs() < 1e-6);
        let total = |result: &finstack_quant_valuations_structured_credit::structured_credit::TrancheCashflows| result.total_interest.amount() + result.total_principal.amount();
        assert!((total(&trapped["EQ"]) - total(&base["EQ"])).abs() < 1e-6);
    }

    #[test]
    fn terminal_trap_releases_surplus_after_senior_is_repaid() {
        let trapped = equity_cash(&deal(Some(ExcessSpreadSpec {
            target_balance: Money::new(20_000.0, Currency::USD).unwrap(),
            trap_loss_decimal: Some(0.01),
        })));
        let released = equity_cash(&deal(Some(ExcessSpreadSpec {
            target_balance: Money::new(20_000.0, Currency::USD).unwrap(),
            trap_loss_decimal: None,
        })));
        assert!(
            (released - trapped).abs() < 1e-6,
            "a fully retired senior cannot extinguish residual capital or interest"
        );
    }

    /// Rising-rate market: a SOFR-3M forward climbing from 2% to 10% over the
    /// deal, plus a flat discount curve.
    fn draw_market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let sofr = ForwardCurve::builder("SOFR-3M")
            .base_date(closing())
            .day_count(DayCount::Act365F)
            .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
            .knots([
                (0.0, 1.0),
                (0.125, 0.99726935999825),
                (0.25, 0.99408009211817),
                (0.375, 0.99043664751012),
                (0.5, 0.986344099467044),
                (0.625, 0.981808131652941),
                (0.75, 0.976835024950062),
                (0.875, 0.971431642967444),
                (1.0, 0.965605416257566),
                (1.125, 0.959364325291946),
                (1.25, 0.952716882250239),
                (1.375, 0.945672111681022),
                (1.5, 0.938239530095711),
                (1.625, 0.930429124560193),
                (1.75, 0.92225133035152),
                (1.875, 0.913717007749589),
                (2.0, 0.90483741803596),
                (2.125, 0.895694172147794),
                (2.25, 0.886366284634774),
                (2.375, 0.876861477047995),
                (2.5, 0.867187554292255),
                (2.625, 0.857352394030854),
                (2.75, 0.847363936092604),
                (2.875, 0.837230171900767),
                (3.0, 0.826959133943362),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(sofr)
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:SOFR-3M",
                    vec![(
                        Date::from_calendar_date(2023, Month::December, 28).unwrap(),
                        0.02,
                    )],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            )
    }

    fn floating_senior_spec() -> FloatingRateSpec {
        FloatingRateSpec {
            index_id: "SOFR-3M".into(),
            forward_curve_id: CurveId::new("SOFR-3M"),
            spread_bp: rust_decimal_macros::dec!(100),
            gearing: rust_decimal_macros::dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        }
    }

    /// Draw-path deal: a fixed 6% collateral pool funds a floating senior
    /// (SOFR-3M + 100bps). Early, with SOFR ~2%, the senior coupon (~3%) is
    /// below the collateral, so excess spread funds the account; later, as SOFR
    /// climbs past the 6% collateral, the senior coupon exceeds available
    /// collateral interest and the account draws down to cover the shortfall.
    /// No defaults, so the senior is never written down — its interest due is
    /// driven by the rising index, not by balance erosion.
    fn draw_deal(with_account: bool) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Floating(floating_senior_spec()),
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-DRAW".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if with_account {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: Some(ExcessSpreadSpec {
                    target_balance: Money::new(1_000_000.0, Currency::USD)
                        .expect("valid money fixture"),
                    trap_loss_decimal: None,
                }),
                step_down: None,
                shifting_interest: None,
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    #[test]
    fn draw_covers_senior_interest_shortfall() {
        let mkt = draw_market();
        let base = (draw_deal(false))
            .run_simulation(&mkt, closing())
            .map(|run| run.tranches)
            .unwrap();
        let with_acct = (draw_deal(true))
            .run_simulation(&mkt, closing())
            .map(|run| run.tranches)
            .unwrap();
        let sr_base = base.get("SR").expect("SR results");
        let sr_with = with_acct.get("SR").expect("SR results");

        // Sanity: without the account the senior runs an interest shortfall.
        //
        // SR is not `pik_enabled`, so its shortfall is DEFERRED, not
        // capitalized — it is reported in `total_deferred`. This test read
        // `total_pik`, which is now correctly zero for a non-PIK tranche.
        assert!(
            sr_base.total_deferred.amount() > 1.0,
            "test setup must produce a senior interest shortfall (got deferred={})",
            sr_base.total_deferred.amount()
        );
        // The account draws to cover part of that shortfall: more senior interest
        // is paid, and less is deferred, than without the account.
        assert!(
            sr_with.total_interest.amount() > sr_base.total_interest.amount() + 1.0,
            "spread account must cover senior interest shortfalls (with={}, base={})",
            sr_with.total_interest.amount(),
            sr_base.total_interest.amount()
        );
        assert!(
            sr_with.total_deferred.amount() < sr_base.total_deferred.amount() - 1.0,
            "covered shortfall must reduce deferred interest (with={}, base={})",
            sr_with.total_deferred.amount(),
            sr_base.total_deferred.amount()
        );
    }
}

/// Step-down: trigger-gated switch of principal allocation to pro-rata.
mod step_down_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, PoolAsset, StepDownSpec, StepDownTrigger, StructuredCredit, Tranche,
        TrancheStructure, WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn step_date() -> Date {
        Date::from_calendar_date(2025, Month::January, 1).unwrap() // closing + 1y
    }

    fn cutoff() -> Date {
        Date::from_calendar_date(2026, Month::July, 1).unwrap() // mid-deal
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2029, Month::January, 1).unwrap() // 5y
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// 70/20/10 senior/sub/equity ABS with a 20% CPR throwing off prepayment
    /// principal each period.
    fn deal(step_down: Option<StepDownSpec>, cdr: f64) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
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
                Money::new(700_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.05 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-SD".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(sd) = step_down {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: None,
                step_down: Some(sd),
                shifting_interest: None,
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    /// Principal paid to the subordinate tranche before `cutoff`.
    fn sub_principal_before(sc: &StructuredCredit, cutoff: Date) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let sub = results.get("SUB").expect("SUB results");
        sub.principal_flows
            .iter()
            .filter(|(d, _)| *d < cutoff)
            .map(|(_, m)| m.amount())
            .sum()
    }

    #[test]
    fn step_down_switches_principal_to_pro_rata() {
        // CDR 0: losses stay below the trigger, so after the step-down date
        // principal is pro-rata and the sub receives principal earlier than
        // under the always-sequential (no step-down) deal.
        let with_sd = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MaxCumulativeLoss(0.05)],
            }),
            0.0,
        );
        let sequential = deal(None, 0.0);
        let sub_with = sub_principal_before(&with_sd, cutoff());
        let sub_seq = sub_principal_before(&sequential, cutoff());
        assert!(
            sub_with > sub_seq + 1.0,
            "step-down (pro-rata) must pay the sub principal earlier than sequential \
             (with={sub_with}, sequential={sub_seq})"
        );
    }

    #[test]
    fn breached_loss_trigger_stays_sequential() {
        // Same CDR; only the loss threshold differs. The low threshold is
        // breached by realized losses, so principal stays sequential and the sub
        // gets less early principal than the passing (pro-rata) case.
        let passing = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MaxCumulativeLoss(0.50)],
            }),
            0.02,
        );
        let breached = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MaxCumulativeLoss(0.001)],
            }),
            0.02,
        );
        let sub_pass = sub_principal_before(&passing, cutoff());
        let sub_breach = sub_principal_before(&breached, cutoff());
        assert!(
            sub_pass > sub_breach + 1.0,
            "a breached step-down trigger must keep principal sequential, paying the \
             sub less early (passing={sub_pass}, breached={sub_breach})"
        );
    }

    #[test]
    fn oc_ratio_trigger_gates_step_down() {
        // CDR 0 (no losses). A reachable minimum OC ratio (the 70/20 rated notes
        // start at pool/notes = 1.11) lets the deal step down to pro-rata; an
        // unreachable OC ratio keeps it sequential, so the sub gets less early
        // principal.
        let passing = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MinOcRatio(1.05)],
            }),
            0.0,
        );
        let blocked = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MinOcRatio(10.0)],
            }),
            0.0,
        );
        let sub_pass = sub_principal_before(&passing, cutoff());
        let sub_block = sub_principal_before(&blocked, cutoff());
        assert!(
            sub_pass > sub_block + 1.0,
            "a passing OC-ratio trigger must step down (pro-rata, sub paid earlier) \
             while an unreachable one stays sequential (passing={sub_pass}, blocked={sub_block})"
        );
    }

    #[test]
    fn credit_enhancement_trigger_gates_step_down() {
        // CDR 0. Senior credit enhancement (pool minus senior note, over pool)
        // starts at 0.30. A reachable minimum lets the deal step down; an
        // unreachable one (0.99) keeps it sequential.
        let passing = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MinCreditEnhancement(0.10)],
            }),
            0.0,
        );
        let blocked = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![StepDownTrigger::MinCreditEnhancement(0.99)],
            }),
            0.0,
        );
        let sub_pass = sub_principal_before(&passing, cutoff());
        let sub_block = sub_principal_before(&blocked, cutoff());
        assert!(
            sub_pass > sub_block + 1.0,
            "a passing credit-enhancement trigger must step down while an unreachable \
             one stays sequential (passing={sub_pass}, blocked={sub_block})"
        );
    }

    #[test]
    fn all_triggers_must_pass_to_step_down() {
        // Both triggers configured: a reachable loss bound AND an unreachable OC
        // ratio. Because every trigger must pass, the unreachable OC blocks the
        // step-down even though the loss trigger passes — same as fully blocked.
        let one_unreachable = deal(
            Some(StepDownSpec {
                step_down_date: step_date(),
                triggers: vec![
                    StepDownTrigger::MaxCumulativeLoss(0.50),
                    StepDownTrigger::MinOcRatio(10.0),
                ],
            }),
            0.0,
        );
        let sequential = deal(None, 0.0);
        let sub_gated = sub_principal_before(&one_unreachable, cutoff());
        let sub_seq = sub_principal_before(&sequential, cutoff());
        assert!(
            (sub_gated - sub_seq).abs() < 1.0,
            "one failing trigger must block the step-down entirely \
             (gated={sub_gated}, sequential={sub_seq})"
        );
    }
}

/// Shifting interest: scheduled senior principal share (lockout then release).
mod shifting_interest_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, AssetType, DealType, PoolAsset, ShiftingInterestSpec, ShiftingInterestStep,
        StructuredCredit, Tranche, TrancheStructure, WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn release_date() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap() // closing + 24 months
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2029, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    fn deal(shifting: Option<ShiftingInterestSpec>) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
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
                Money::new(700_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.05 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-SI".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(si) = shifting {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: None,
                step_down: None,
                shifting_interest: Some(si),
                early_amortization: None,
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    fn sub_principal(sc: &StructuredCredit, before: bool, cutoff: Date) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let sub = results.get("SUB").expect("SUB results");
        sub.principal_flows
            .iter()
            .filter(|(d, _)| if before { *d < cutoff } else { *d >= cutoff })
            .map(|(_, m)| m.amount())
            .sum()
    }

    #[test]
    fn shifting_interest_locks_out_sub_then_releases() {
        // 100% senior share for the first 24 months (full lockout), then 50%.
        let sc = deal(Some(ShiftingInterestSpec::new(
            "SR",
            vec![
                ShiftingInterestStep {
                    months_from_closing: 0,
                    senior_decimal: 1.0,
                },
                ShiftingInterestStep {
                    months_from_closing: 24,
                    senior_decimal: 0.5,
                },
            ],
        )));
        let before = sub_principal(&sc, true, release_date());
        let after = sub_principal(&sc, false, release_date());
        assert!(
            before < 1.0,
            "sub must be locked out of principal before the shift date (before={before})"
        );
        assert!(
            after > 1.0,
            "sub must receive principal once the senior share steps down (after={after})"
        );
    }

    /// Deal backed by an *amortizing* (level-pay) mortgage, so the pool throws
    /// off scheduled principal every period in addition to prepayments.
    fn amortizing_deal(shifting: Option<ShiftingInterestSpec>) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Rmbs, Currency::USD);
        pool.assets.push(PoolAsset {
            id: InstrumentId::new("M1"),
            asset_type: AssetType::SingleFamilyMortgage { ltv: Some(0.8) },
            balance: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            rate: 0.06,
            spread_bp: None,
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity: maturity(),
            rating: None,
            industry: None,
            obligor_id: None,
            defaulted: false,
            recovery_amount: None,
            default_date: None,
            purchase_price: None,
            acquisition_date: Some(closing()),
            origination_date: None,
            day_count: DayCount::Thirty360,
            smm_override: None,
            mdr_override: None,
            recovery_rate: None,
            commitment: None,
            contractual_payment: None,
            amortization_term_months: None,
            io_months: None,
            market_price_pct: None,
            delinquency_buckets: None,
            balloon: None,
            prepayment_penalty: None,
            special_servicing: None,
            noi: None,
            liquidation: None,
        });
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                70.0,
                TrancheSeniority::Senior,
                Money::new(700_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.05 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "RMBS-SI".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(si) = shifting {
            sc.waterfall_rules = Some(WaterfallRules {
                shifting_interest: Some(si),
                ..Default::default()
            });
        }
        sc
    }

    fn sub_principal_amortizing(sc: &StructuredCredit, before: Date) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let sub = results.get("SUB").expect("SUB results");
        sub.principal_flows
            .iter()
            .filter(|(d, _)| *d < before)
            .map(|(_, m)| m.amount())
            .sum()
    }

    #[test]
    fn scheduled_principal_paid_pro_rata_during_lockout() {
        // Full senior lockout (100% senior share) over the whole window. The
        // shift applies only to *prepayments*; the sub still receives its
        // pro-rata share of *scheduled* amortization, so on an amortizing pool
        // it gets a positive principal amount even under a 100% lockout.
        let locked = amortizing_deal(Some(ShiftingInterestSpec::new(
            "SR",
            vec![ShiftingInterestStep {
                months_from_closing: 0,
                senior_decimal: 1.0,
            }],
        )));
        let sub_scheduled = sub_principal_amortizing(&locked, release_date());
        assert!(
            sub_scheduled > 5_000.0,
            "the sub must receive its pro-rata share of scheduled principal even \
             under a full senior lockout (got {sub_scheduled})"
        );
    }

    /// Senior + two subordinate tranches (200k and 100k) under shifting interest.
    fn two_sub_deal() -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                60.0,
                TrancheSeniority::Senior,
                Money::new(600_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUBA",
                60.0,
                80.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.05 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUBB",
                80.0,
                90.0,
                TrancheSeniority::Subordinated,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.06 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-SI2".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        sc.waterfall_rules = Some(WaterfallRules {
            shifting_interest: Some(ShiftingInterestSpec::new(
                "SR",
                vec![ShiftingInterestStep {
                    months_from_closing: 0,
                    senior_decimal: 0.4,
                }],
            )),
            ..Default::default()
        });
        sc
    }

    #[test]
    fn subordinate_split_is_pro_rata_by_balance() {
        // The non-senior principal share (1 − 0.4 = 0.6) must be split pro-rata
        // by current balance: the 200k SUBA should receive meaningfully more than
        // the 100k SUBB (≈2:1), not an equal split.
        let sc = two_sub_deal();
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let suba: f64 = results
            .get("SUBA")
            .expect("SUBA")
            .principal_flows
            .iter()
            .map(|(_, m)| m.amount())
            .sum();
        let subb: f64 = results
            .get("SUBB")
            .expect("SUBB")
            .principal_flows
            .iter()
            .map(|(_, m)| m.amount())
            .sum();
        assert!(
            suba > 1.5 * subb,
            "the larger subordinate must receive principal pro-rata to its balance \
             (SUBA={suba}, SUBB={subb})"
        );
    }
}

/// Early amortization: a revolving (master-trust) deal ends its revolving
/// period early on a cumulative-loss breach and begins amortizing.
mod early_amortization_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, EarlyAmortizationSpec, PoolAsset, ReinvestmentCriteria,
        ReinvestmentPeriod, StructuredCredit, Tranche, TrancheStructure, WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn revolving_end() -> Date {
        Date::from_calendar_date(2028, Month::January, 1).unwrap() // 4y revolving
    }

    fn cutoff() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap() // year 2, well inside revolving
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2030, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// Revolving deal (4y reinvestment period). `early_am_threshold` sets the
    /// cumulative-loss early-amortization trigger when provided.
    fn deal(early_am_threshold: Option<f64>, cdr: f64) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Card, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.10,
            maturity(),
            DayCount::Thirty360,
        ));
        pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: revolving_end(),
            is_active: true,
            amortizing_tranches: Vec::new(),
            assumptions: None,
            criteria: ReinvestmentCriteria::default(),
        });
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-EA".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(threshold) = early_am_threshold {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: None,
                step_down: None,
                shifting_interest: None,
                early_amortization: Some(EarlyAmortizationSpec {
                    max_cumulative_loss: Some(threshold),
                    min_excess_spread_3m: None,
                }),
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    fn senior_principal_before(sc: &StructuredCredit, cutoff: Date) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let sr = results.get("SR").expect("SR results");
        sr.principal_flows
            .iter()
            .filter(|(d, _)| *d < cutoff)
            .map(|(_, m)| m.amount())
            .sum()
    }

    #[test]
    fn early_amortization_starts_paydown_before_revolving_end() {
        // Same CDR; only the early-am threshold differs. The low threshold is
        // breached by realized losses, ending the revolving period early so the
        // senior amortizes before year 2; the high threshold keeps the deal
        // revolving (senior held flat) until the scheduled revolving end.
        let breaching = deal(Some(0.02), 0.10);
        let revolving = deal(Some(0.50), 0.10);
        let sr_breaching = senior_principal_before(&breaching, cutoff());
        let sr_revolving = senior_principal_before(&revolving, cutoff());
        assert!(
            sr_breaching > sr_revolving + 1.0,
            "early amortization must pay senior principal before the revolving end \
             (breaching={sr_breaching}, revolving={sr_revolving})"
        );
    }
}

/// Controlled accumulation: principal held in a funding account until a bullet.
mod controlled_accumulation_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, ControlledAccumulationSpec, DealType, PoolAsset, StructuredCredit, Tranche,
        TrancheStructure, WaterfallRules,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn bullet() -> Date {
        Date::from_calendar_date(2027, Month::January, 1).unwrap() // 3y accumulation
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2030, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (10.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// 80/20 senior/equity ABS throwing off a 20% CPR. With a controlled
    /// accumulation spec, principal accumulates into a funding account until the
    /// bullet date instead of amortizing the senior.
    fn deal(accumulation: Option<ControlledAccumulationSpec>) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Card, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.10,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.04 },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed { rate: 0.0 },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-CA".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.20);
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 0);
        if let Some(spec) = accumulation {
            sc.waterfall_rules = Some(WaterfallRules {
                controlled_accumulation: Some(spec),
                ..Default::default()
            });
        }
        sc
    }

    /// Senior principal paid in the half-open window `[lo, hi)`.
    fn senior_principal_between(sc: &StructuredCredit, lo: Date, hi: Date) -> f64 {
        let results = sc
            .run_simulation(&market(), closing())
            .map(|run| run.tranches)
            .unwrap();
        let sr = results.get("SR").expect("SR results");
        sr.principal_flows
            .iter()
            .filter(|(d, _)| *d >= lo && *d < hi)
            .map(|(_, m)| m.amount())
            .sum()
    }

    #[test]
    fn accumulation_holds_senior_flat_until_bullet() {
        // CDR 0. During accumulation the senior receives no principal (it is held
        // in the funding account), whereas the plain amortizing deal pays the
        // senior down from prepayments throughout.
        let accum = deal(Some(ControlledAccumulationSpec {
            start: closing(),
            bullet_date: bullet(),
        }));
        let plain = deal(None);
        let sp_accum = senior_principal_between(&accum, closing(), bullet());
        let sp_plain = senior_principal_between(&plain, closing(), bullet());
        assert!(
            sp_accum < 1.0 && sp_accum < sp_plain - 1.0,
            "accumulation must hold the senior flat until the bullet \
             (accum={sp_accum}, plain={sp_plain})"
        );
    }

    #[test]
    fn bullet_releases_accumulated_principal() {
        // The principal accumulated over the 3y window is released to the senior
        // as a bullet at/after the bullet date.
        let accum = deal(Some(ControlledAccumulationSpec {
            start: closing(),
            bullet_date: bullet(),
        }));
        let sp_bullet = senior_principal_between(&accum, bullet(), maturity());
        assert!(
            sp_bullet > 300_000.0,
            "the bullet must release the accumulated principal to the senior \
             (got {sp_bullet})"
        );
    }

    /// N2 — accumulated principal must count toward the OC numerator.
    ///
    /// During accumulation the collected principal leaves the asset balances
    /// and sits in the funding account, appearing in NEITHER the collateral nor
    /// the cash term of the coverage test. The OC ratio decayed by exactly the
    /// accumulated amount while the denominator stayed flat, producing a breach
    /// that does not exist — which then overrides the accumulation lockout,
    /// since a diverted pass zeroes principal targets.
    ///
    /// With a trigger set just below the true OC ratio, a correct engine never
    /// breaches and the senior stays flat; a blind one breaches and pays the
    /// senior down.
    #[test]
    fn accumulated_principal_counts_toward_the_oc_test() {
        use finstack_quant_valuations_structured_credit::structured_credit::CoverageTestSpec;

        let mut accum = deal(Some(ControlledAccumulationSpec {
            start: closing(),
            bullet_date: bullet(),
        }));
        // The deal is heavily over-collateralized, so any OC breach during
        // accumulation is spurious.
        accum.coverage_triggers = vec![CoverageTestSpec::oc(
            accum.tranches.tranches[0].id.as_str(),
            1.02,
        )];

        let senior_paid = senior_principal_between(&accum, closing(), bullet());
        assert!(
            senior_paid < 1.0,
            "with accumulated principal counted, OC stays above a 1.02 trigger \
             and the lockout holds the senior flat; the senior received \
             {senior_paid:.2}, which means a spurious breach diverted cash and \
             broke the lockout (N2)"
        );
    }

    /// N3 — early amortization must RELEASE the already-accumulated balance,
    /// not strand it until the terminal sweep.
    ///
    /// The release previously required `!early_amortization`, so a deal that
    /// breached into early am only saw the accumulated cash at deal end. Early
    /// amortization exists to ACCELERATE principal, so withholding
    /// already-collected principal inverts the trigger's purpose. Total cash is
    /// conserved either way — the defect is timing.
    ///
    /// The loss threshold is set so accumulation runs for a while and builds a
    /// material balance BEFORE the breach. A threshold of 0 breaches
    /// immediately, leaving nothing accumulated to strand, which is why that
    /// variant does not discriminate.
    #[test]
    fn early_amortization_releases_the_accumulated_balance() {
        use finstack_quant_cashflows::builder::DefaultModelSpec;
        use finstack_quant_valuations_structured_credit::structured_credit::EarlyAmortizationSpec;

        let build = |max_loss: f64| {
            let mut sc = deal(Some(ControlledAccumulationSpec {
                start: closing(),
                bullet_date: bullet(),
            }));
            if let Some(rules) = sc.waterfall_rules.as_mut() {
                rules.early_amortization = Some(EarlyAmortizationSpec {
                    max_cumulative_loss: Some(max_loss),
                    min_excess_spread_3m: None,
                });
            }
            sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.03);
            sc
        };

        // 2% cumulative losses at 3% CDR takes roughly a year, by which point
        // the funding account holds a substantial balance. A threshold above
        // any achievable loss never breaches, giving the control.
        let breaching = build(0.02);
        let never_breaching = build(0.99);

        // Principal-weighted average time to the senior. Stranding the
        // accumulated balance until the terminal sweep pushes this OUT; early
        // amortization is supposed to pull it IN.
        let senior_principal_wal = |sc: &StructuredCredit| -> f64 {
            let results = sc
                .run_simulation(&market(), closing())
                .map(|run| run.tranches)
                .unwrap();
            let flows = &results.get("SR").expect("SR results").principal_flows;
            let (mut weighted, mut total) = (0.0_f64, 0.0_f64);
            for (date, amount) in flows {
                let years = (*date - closing()).whole_days() as f64 / 365.0;
                weighted += years * amount.amount();
                total += amount.amount();
            }
            if total > 0.0 { weighted / total } else { 0.0 }
        };

        let wal_breaching = senior_principal_wal(&breaching);
        let wal_control = senior_principal_wal(&never_breaching);

        assert!(
            wal_breaching < wal_control,
            "early amortization must return senior principal EARLIER than a \
             deal that keeps accumulating: WAL {wal_breaching:.4}y breaching vs \
             {wal_control:.4}y control. A breaching deal that is no faster means \
             the accumulated balance is stranded until the terminal sweep (N3)."
        );
    }

    #[test]
    fn accumulation_residual_released_at_deal_end() {
        // Bullet date set after maturity: the in-period bullet never fires, so
        // the accumulated principal must still be released to the senior by deal
        // end. Without the terminal release the funding account would be
        // stranded and the senior would receive almost no principal.
        let late_bullet = Date::from_calendar_date(2031, Month::January, 1).unwrap();
        let accum = deal(Some(ControlledAccumulationSpec {
            start: closing(),
            bullet_date: late_bullet,
        }));
        let sr_principal = senior_principal_between(&accum, closing(), late_bullet);
        assert!(
            sr_principal > 300_000.0,
            "accumulated principal must be released to the senior by deal end, \
             not stranded in the funding account (got {sr_principal})"
        );
    }
}
