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
            maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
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

fn build_tranches(senior: f64, mezz: f64, equity: f64) -> TrancheStructure {
    TrancheStructure::from_balances(vec![
        Tranche::from_balance(
            "SR",
            TrancheSeniority::Senior,
            Money::new(senior, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        )
        .unwrap(),
        Tranche::from_balance(
            "MZ",
            TrancheSeniority::Mezzanine,
            Money::new(mezz, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(7, 2),
            },
            finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        )
        .unwrap(),
        Tranche::from_balance(
            "EQ",
            TrancheSeniority::Equity,
            Money::new(equity, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            finstack_quant_valuations_test_support::date::date(2030, 1, 1),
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
            maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
    clo.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
    clo.credit_model.recovery_spec =
        RecoveryModelSpec::constant(recovery, lag).expect("valid model");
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

    // The full USD 10m equity balance is written down at legal final discharge
    // (Record 14 item 5: discharge is dated at legal maturity, not after a
    // post-maturity recovery tail).
    let eq = &results["EQ"];
    let terminal = Date::from_calendar_date(2030, Month::January, 2).unwrap();
    let par = Money::from((10_000_000_i64, Currency::USD));
    assert_eq!(eq.writedown_flows, [(terminal, par)]);
    assert_eq!(eq.total_writedown, par);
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

    // The first two loss layers are exhausted before senior bears loss.
    assert_eq!(eq.total_writedown.amount(), 10_000_000.0);
    assert_eq!(mz.total_writedown.amount(), 20_000_000.0);
    // Quarterly projection with 25% CDR, 5% CPR, 10% recovery six months
    // later and principal covering senior coupon shortfalls.
    assert!((sr.total_writedown.amount() - 33_943_703.493_349_634).abs() < 1e-6);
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
    loan.balance = Money::from_decimal_str("9999999.999", Currency::USD).unwrap();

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
    clo.liquidation_price_pct = Some(100.0);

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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(6, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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

        // ACT/360 over 1,096 days on USD 800k at 6% and at the 5% cap.
        assert!((uncapped.total_interest.amount() - 146_133.333_333_333).abs() < 1e-6);
        assert!((capped.total_interest.amount() - 121_777.777_777_778).abs() < 1e-6);
    }

    #[test]
    fn no_rules_pays_full_coupon_and_principal() {
        let senior = deal(false)
            .tranche_cashflows("SR", &market(), closing())
            .expect("senior cashflows");
        assert!((senior.total_interest.amount() - 146_133.333_333_333).abs() < 1e-6);
        assert_eq!(senior.total_principal.amount(), 800_000.0);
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(58, 3),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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
        // ACT/360 over the same term at 5.8% and at the 5.5% net cap.
        assert!((gross.total_interest.amount() - 141_262.222_222_222).abs() < 1e-6);
        assert!((net.total_interest.amount() - 133_955.555_555_556).abs() < 1e-6);
    }
}

/// Excess-spread / spread-account capture, trigger-gated retention, and release.
mod excess_spread_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, FloatingRateSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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

    // Independently projected monthly 30/360 collateral interest and
    // ACT/360 note coupons at 2% CDR, with 40% same-period recovery.
    fn assert_equity_totals(
        equity: &finstack_quant_valuations_structured_credit::structured_credit::TrancheCashflows,
    ) {
        assert!((equity.total_interest.amount() - 112_853.830_883_688).abs() < 1e-6);
        assert!((equity.total_principal.amount() - 164_715.20).abs() < 1e-6);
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
        let first = Date::from_calendar_date(2024, Month::February, 1).unwrap();
        assert_eq!(base["EQ"].interest_flows[0].0, first);
        assert!((base["EQ"].interest_flows[0].1.amount() - 3_216.615_080_38).abs() < 1e-6);
        for (_, cash) in trapped["EQ"]
            .interest_flows
            .iter()
            .filter(|(date, _)| *date == first)
        {
            assert!(cash.amount().abs() < 1e-6);
        }
        assert!((trapped["SR"].total_principal.amount() - 800_000.0).abs() < 1e-6);
        assert_equity_totals(&base["EQ"]);
        assert_equity_totals(&trapped["EQ"]);
    }

    #[test]
    fn terminal_trap_releases_surplus_after_senior_is_repaid() {
        for trap_loss_decimal in [Some(0.01), None] {
            let equity = deal(Some(ExcessSpreadSpec {
                target_balance: Money::new(20_000.0, Currency::USD).unwrap(),
                trap_loss_decimal,
            }))
            .tranche_cashflows("EQ", &market(), closing())
            .expect("equity cashflows");
            assert_equity_totals(&equity);
        }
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
            forward_curve_id: Some(CurveId::new("SOFR-3M")),
            spread_bp: rust_decimal_macros::dec!(100),
            gearing: rust_decimal_macros::dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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

        // Offline monthly ACT/360 schedule using the supplied SOFR-3M
        // factors and 100 bp spread. The first shortfall is on June 2,
        // 2025. With reserves, the first deferral is on December 1, 2026
        // and all USD 180,000 of collateral interest reaches the senior.
        assert_eq!(
            sr_base.deferred_flows[0].0,
            Date::from_calendar_date(2025, Month::June, 2).unwrap()
        );
        assert_eq!(
            sr_with.deferred_flows[0].0,
            Date::from_calendar_date(2026, Month::December, 1).unwrap()
        );
        assert!((sr_base.total_interest.amount() - 156_138.185_903_151).abs() < 1e-6);
        assert!((sr_base.total_deferred.amount() - 96_171.834_375_365).abs() < 1e-6);
        assert!((sr_with.total_interest.amount() - 180_000.0).abs() < 1e-6);
        assert!((sr_with.total_deferred.amount() - 3_575.295_990_712).abs() < 1e-6);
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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
    // First pro-rata payment from a monthly 20% CPR schedule after eleven
    // sequential payments. The waterfall allocates in USD cents.
    fn assert_first_sub_payment(sc: &StructuredCredit, date: Date, amount: f64) {
        let sub = sc
            .tranche_cashflows("SUB", &market(), closing())
            .expect("sub cashflows");
        assert_eq!(sub.principal_flows[0].0, date);
        assert!((sub.principal_flows[0].1.amount() - amount).abs() < 1e-6);
    }

    fn first_step_payment() -> Date {
        Date::from_calendar_date(2025, Month::January, 2).unwrap()
    }

    fn final_payment() -> Date {
        Date::from_calendar_date(2029, Month::January, 2).unwrap()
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
        assert_first_sub_payment(&with_sd, first_step_payment(), 4_200.02);
        assert_first_sub_payment(&sequential, final_payment(), 200_000.0);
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
        assert_first_sub_payment(&passing, first_step_payment(), 4_296.06);
        assert_first_sub_payment(&breached, final_payment(), 200_000.0);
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
        assert_first_sub_payment(&passing, first_step_payment(), 4_200.02);
        assert_first_sub_payment(&blocked, final_payment(), 200_000.0);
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
        assert_first_sub_payment(&passing, first_step_payment(), 4_200.02);
        assert_first_sub_payment(&blocked, final_payment(), 200_000.0);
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
        assert_first_sub_payment(&one_unreachable, final_payment(), 200_000.0);
        assert_first_sub_payment(&sequential, final_payment(), 200_000.0);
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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
        let sub = sc
            .tranche_cashflows("SUB", &market(), closing())
            .expect("sub cashflows");
        // The January 2026 payment is NYSE-adjusted. USD 2,176.10 is the
        // subordinate pro-rata share of the released prepayments.
        assert_eq!(
            sub.principal_flows[0].0,
            Date::from_calendar_date(2026, Month::January, 2).unwrap()
        );
        assert!((sub.principal_flows[0].1.amount() - 2_176.10).abs() < 1e-6);
    }

    /// The step at month 24 applies to the 24th monthly payment, 29 January
    /// 2026, of a deal closed on 31 January 2024 and paying from 29 February.
    #[test]
    fn a_month_end_closing_keeps_the_shifting_interest_schedule() {
        let mut sc = deal(Some(ShiftingInterestSpec::new(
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
        sc.closing_date = Date::from_calendar_date(2024, Month::January, 31).unwrap();
        sc.first_payment_date = Date::from_calendar_date(2024, Month::February, 29).unwrap();
        let sub = sc
            .tranche_cashflows("SUB", &market(), sc.closing_date)
            .expect("sub cashflows");
        assert_eq!(
            sub.principal_flows[0].0,
            Date::from_calendar_date(2026, Month::January, 29).unwrap()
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
            arrears_interest: None,
            arrears_principal: None,
            advances: None,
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUB",
                70.0,
                90.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        if let Some(si) = shifting {
            sc.waterfall_rules = Some(WaterfallRules {
                shifting_interest: Some(si),
                ..Default::default()
            });
        }
        sc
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
        let sub = locked
            .tranche_cashflows("SUB", &market(), closing())
            .expect("sub cashflows");
        // USD 200k of the USD 900k rated stack on a 60-month 6% mortgage.
        assert_eq!(
            sub.principal_flows[0].0,
            Date::from_calendar_date(2024, Month::February, 1).unwrap()
        );
        assert!((sub.principal_flows[0].1.amount() - 3_185.07).abs() < 1e-6);
        assert!((sub.principal_flows[1].1.amount() - 3_207.79).abs() < 1e-6);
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUBA",
                60.0,
                80.0,
                TrancheSeniority::Mezzanine,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "SUBB",
                80.0,
                90.0,
                TrancheSeniority::Subordinated,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(6, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                90.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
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
        // First monthly prepayment at 20% CPR, 60% released pro rata
        // across the rated notes. Each subordinate receives its own share.
        let run = two_sub_deal()
            .run_simulation(&market(), closing())
            .expect("simulation");
        let first = Date::from_calendar_date(2024, Month::February, 1).unwrap();
        for (id, first_amount, principal) in
            [("SUBA", 2_456.46, 200_000.0), ("SUBB", 1_228.23, 100_000.0)]
        {
            let sub = &run.tranches[id];
            assert_eq!(sub.principal_flows[0].0, first);
            assert!((sub.principal_flows[0].1.amount() - first_amount).abs() < 1e-6);
            assert!((sub.total_principal.amount() - principal).abs() < 1e-6);
        }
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
            assumptions: Some(
                finstack_quant_valuations_structured_credit::structured_credit::ReinvestmentAssumptions {
                    spread_bp: 1000.0,
                    price_pct: 100.0,
                    maturity_months: 120,
                    forward_curve_id: None,
                    reset_lag_days: None,
                    all_in_floor_bp: None,
                    day_count: finstack_quant_core::dates::DayCount::Act360,
                },
            ),
            criteria: ReinvestmentCriteria::default(),
        });
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        if let Some(threshold) = early_am_threshold {
            sc.waterfall_rules = Some(WaterfallRules {
                afc: None,
                excess_spread: None,
                step_down: None,
                shifting_interest: None,
                early_amortization: Some(EarlyAmortizationSpec {
                    max_cumulative_loss: Some(threshold),
                    min_excess_spread_3m: None,
                    ..EarlyAmortizationSpec::default()
                }),
                controlled_accumulation: None,
                reserve: None,
                target_oc: None,
            });
        }
        sc
    }

    #[test]
    fn early_amortization_starts_paydown_before_revolving_end() {
        // Same CDR; only the early-am threshold differs. The low threshold is
        // breached by realized losses, ending the revolving period early so the
        // senior amortizes before year 2; the high threshold keeps the deal
        // revolving (senior held flat) until the scheduled revolving end.
        let breaching = deal(Some(0.02), 0.10);
        let revolving = deal(Some(0.50), 0.10);
        // Monthly roll-forward at 10% CDR and 20% CPR. Reinvestment
        // uses the preceding month's recovery plus current prepayments.
        for (sc, date, amount) in [
            (
                breaching,
                Date::from_calendar_date(2024, Month::May, 1).unwrap(),
                24_792.252_282_583,
            ),
            (
                revolving,
                Date::from_calendar_date(2028, Month::January, 3).unwrap(),
                19_686.988_341_619,
            ),
        ] {
            let senior = sc
                .tranche_cashflows("SR", &market(), closing())
                .expect("senior cashflows");
            assert_eq!(senior.principal_flows[0].0, date);
            assert!((senior.principal_flows[0].1.amount() - amount).abs() < 1e-6);
        }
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
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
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
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        if let Some(spec) = accumulation {
            sc.waterfall_rules = Some(WaterfallRules {
                controlled_accumulation: Some(spec),
                ..Default::default()
            });
        }
        sc
    }

    fn senior_principal_flows(sc: &StructuredCredit) -> Vec<(Date, Money)> {
        sc.run_simulation(&market(), closing())
            .expect("deal simulation")
            .tranches
            .remove("SR")
            .expect("SR results")
            .principal_flows
    }

    #[test]
    fn accumulation_holds_senior_flat_until_bullet() {
        // CDR 0. During accumulation the senior receives no principal (it is held
        // in the funding account), whereas the plain amortizing deal pays the
        // senior down from prepayments throughout.
        let accum = deal(Some(ControlledAccumulationSpec {
            start: closing(),
            bullet_date: bullet(),
            max_deposit_per_period: None,
        }));
        let controlled_flows = senior_principal_flows(&accum);
        let plain_flows = senior_principal_flows(&deal(None));
        // At 20% CPR on USD 1m the first month returns USD 18,423.47.
        // Three years of accumulated principal total USD 488,000.
        assert_eq!(
            plain_flows[0].0,
            Date::from_calendar_date(2024, Month::February, 1).unwrap()
        );
        assert!((plain_flows[0].1.amount() - 18_423.470_126_248).abs() < 1e-6);
        assert_eq!(
            controlled_flows[0].0,
            Date::from_calendar_date(2027, Month::January, 4).unwrap()
        );
        assert!((controlled_flows[0].1.amount() - 488_000.0).abs() < 1e-6);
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
            max_deposit_per_period: None,
        }));
        // The deal is heavily over-collateralized, so any OC breach during
        // accumulation is spurious.
        accum.coverage_triggers = vec![CoverageTestSpec::oc(
            accum.tranches.tranches[0].id.as_str(),
            1.02,
        )];

        let flows = senior_principal_flows(&accum);
        assert_eq!(
            flows[0].0,
            Date::from_calendar_date(2027, Month::January, 4).unwrap()
        );
        assert!((flows[0].1.amount() - 488_000.0).abs() < 1e-6);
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
                max_deposit_per_period: None,
            }));
            let rules = sc
                .waterfall_rules
                .as_mut()
                .expect("controlled accumulation");
            rules.early_amortization = Some(EarlyAmortizationSpec {
                max_cumulative_loss: Some(max_loss),
                min_excess_spread_3m: None,
                ..EarlyAmortizationSpec::default()
            });
            sc.credit_model.default_spec =
                DefaultModelSpec::constant_cdr(0.03).expect("valid model");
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
        let senior_principal_wal = |sc: &StructuredCredit| {
            let senior = sc
                .tranche_cashflows("SR", &market(), closing())
                .expect("senior cashflows");
            finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
                &senior,
                closing(),
            )
            .expect("senior WAL")
            .expect("positive repayments")
        };

        // ACT/365F from 2024-01-01. The independently projected schedule
        // releases USD 252,861.02 in May 2025 on breach, or USD 468,617.09
        // in January 2027 in the control. Both retire USD 800k by final.
        assert!((senior_principal_wal(&breaching) - 2.954_959_585_249_368).abs() < 1e-12);
        assert!((senior_principal_wal(&never_breaching) - 3.776_028_680_737_539_5).abs() < 1e-12);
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
            max_deposit_per_period: None,
        }));
        let flows = senior_principal_flows(&accum);
        let terminal = Date::from_calendar_date(2030, Month::January, 2).unwrap();
        assert_eq!(
            flows,
            [(terminal, Money::from((800_000_i64, Currency::USD)))]
        );
    }
}
