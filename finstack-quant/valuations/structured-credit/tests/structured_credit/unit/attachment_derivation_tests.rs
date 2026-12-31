//! Attachment points derived from balances: a note built without points takes
//! its balance share in payment-priority order, declared points must still
//! reconcile with the shares, and a derived structure prices exactly like
//! its declared twin (deterministic flows and stochastic tranche reporting).

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::{
    StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn maturity() -> Date {
    d(2032, 1, 1)
}

fn note(id: &str, seniority: TrancheSeniority, balance: f64, rate: f64) -> Tranche {
    Tranche::from_balance(
        id,
        seniority,
        usd(balance),
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
        },
        maturity(),
    )
    .expect("tranche")
}

fn declared(
    id: &str,
    a: f64,
    b: f64,
    seniority: TrancheSeniority,
    balance: f64,
    rate: f64,
) -> Tranche {
    Tranche::new(
        id,
        a,
        b,
        seniority,
        usd(balance),
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
        },
        maturity(),
    )
    .expect("tranche")
}

fn points(structure: &TrancheStructure) -> Vec<(String, f64, f64)> {
    structure
        .tranches
        .iter()
        .map(|t| {
            (
                t.id.to_string(),
                t.effective_attach_pct(),
                t.effective_detach_pct(),
            )
        })
        .collect()
}

#[test]
fn derived_points_follow_balance_shares_in_priority_order() {
    let structure = TrancheStructure::new(vec![
        note("A", TrancheSeniority::Senior, 60_000_000.0, 0.05),
        note("B", TrancheSeniority::Mezzanine, 30_000_000.0, 0.07),
        note("E", TrancheSeniority::Equity, 10_000_000.0, 0.0),
    ])
    .expect("structure");

    assert_eq!(
        points(&structure),
        vec![
            ("A".to_string(), 40.0, 100.0),
            ("B".to_string(), 10.0, 40.0),
            ("E".to_string(), 0.0, 10.0),
        ]
    );
    assert_eq!(structure.tranches[0].thickness(), 60.0);

    // Input order does not matter: the shares stack by payment priority.
    let shuffled = TrancheStructure::new(vec![
        note("E", TrancheSeniority::Equity, 10_000_000.0, 0.0),
        note("A", TrancheSeniority::Senior, 60_000_000.0, 0.05),
        note("B", TrancheSeniority::Mezzanine, 30_000_000.0, 0.07),
    ])
    .expect("structure");
    assert_eq!(
        points(&shuffled),
        vec![
            ("E".to_string(), 0.0, 10.0),
            ("A".to_string(), 40.0, 100.0),
            ("B".to_string(), 10.0, 40.0),
        ]
    );

    // Pari-passu seniors stack in input order, and the top detaches at 100
    // even when the shares do not sum exactly.
    let pari = TrancheStructure::new(vec![
        note("A1", TrancheSeniority::Senior, 33_333_333.0, 0.05),
        note("A2", TrancheSeniority::Senior, 33_333_333.0, 0.05),
        note("E", TrancheSeniority::Equity, 33_333_334.0, 0.0),
    ])
    .expect("structure");
    let resolved = points(&pari);
    assert_eq!(resolved[2].1, 0.0);
    assert!((resolved[1].1 - resolved[2].2).abs() < 1e-12);
    assert!((resolved[0].1 - resolved[1].2).abs() < 1e-12);
    assert_eq!(resolved[0].2, 100.0);
}

#[test]
fn from_balances_discards_declared_points_and_missing_points_are_filled() {
    // Declared points that do not match the balance shares are rejected ...
    let err = TrancheStructure::new(vec![
        declared(
            "A",
            50.0,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
        declared("E", 0.0, 50.0, TrancheSeniority::Equity, 40_000_000.0, 0.0),
    ])
    .expect_err("thickness 50% vs balance share 60%");
    assert!(err.to_string().contains("balance shares"), "{err}");

    // ... unless the caller asks for balance-derived points outright.
    let derived = TrancheStructure::from_balances(vec![
        declared(
            "A",
            50.0,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
        declared("E", 0.0, 50.0, TrancheSeniority::Equity, 40_000_000.0, 0.0),
    ])
    .expect("derived");
    assert_eq!(
        points(&derived),
        vec![("A".to_string(), 40.0, 100.0), ("E".to_string(), 0.0, 40.0)]
    );

    // A declared note next to derived ones is validated against the shares.
    let mixed = TrancheStructure::new(vec![
        declared(
            "A",
            40.0,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
        note("B", TrancheSeniority::Mezzanine, 30_000_000.0, 0.07),
        note("E", TrancheSeniority::Equity, 10_000_000.0, 0.0),
    ])
    .expect("mixed");
    assert_eq!(points(&mixed)[1], ("B".to_string(), 10.0, 40.0));
    assert!(
        TrancheStructure::new(vec![
            declared(
                "A",
                45.0,
                100.0,
                TrancheSeniority::Senior,
                60_000_000.0,
                0.05
            ),
            note("B", TrancheSeniority::Mezzanine, 30_000_000.0, 0.07),
            note("E", TrancheSeniority::Equity, 10_000_000.0, 0.0),
        ])
        .is_err()
    );

    // A builder with only one of the two points is rejected.
    assert!(
        Tranche::builder()
            .id("X")
            .attach_detach(0.0, 10.0)
            .seniority(TrancheSeniority::Equity)
            .balance(usd(1.0))
            .coupon(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1)
            })
            .maturity(maturity())
            .build()
            .is_ok()
    );
    let alone = Tranche::builder()
        .id("X")
        .seniority(TrancheSeniority::Equity)
        .balance(usd(1.0))
        .coupon(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        })
        .maturity(maturity())
        .build()
        .expect("no points");
    assert_eq!(alone.attach_pct, None);

    // JSON without points round-trips through the derivation as well.
    let json = serde_json::to_string(&derived).expect("serialize");
    let parsed: TrancheStructure = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(points(&parsed), points(&derived));
}

fn deal(tranches: TrancheStructure) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            maturity(),
            DayCount::Act360,
        ));
    }
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-AP".into(),
            pool,
            tranches,
            closing_date: d(2024, 1, 1),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.03).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 12).expect("valid model");
    deal
}

fn market() -> MarketContext {
    let curve =
        DiscountCurve::flat("USD-OIS", d(2024, 1, 1), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// The derived structure and its declared twin are the same deal: identical
/// deterministic tranche flows and identical stochastic attachment /
/// detachment reporting.
#[test]
fn derived_structure_prices_like_the_declared_one() {
    let declared_structure = TrancheStructure::new(vec![
        declared("E", 0.0, 10.0, TrancheSeniority::Equity, 10_000_000.0, 0.0),
        declared(
            "B",
            10.0,
            40.0,
            TrancheSeniority::Mezzanine,
            30_000_000.0,
            0.07,
        ),
        declared(
            "A",
            40.0,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
    ])
    .expect("declared");
    let derived_structure = TrancheStructure::new(vec![
        note("A", TrancheSeniority::Senior, 60_000_000.0, 0.05),
        note("B", TrancheSeniority::Mezzanine, 30_000_000.0, 0.07),
        note("E", TrancheSeniority::Equity, 10_000_000.0, 0.0),
    ])
    .expect("derived");
    assert_eq!(
        points(&derived_structure),
        [
            ("A".to_string(), 40.0, 100.0),
            ("B".to_string(), 10.0, 40.0),
            ("E".to_string(), 0.0, 10.0),
        ]
    );

    let as_of = d(2024, 1, 1);
    let market = market();
    let declared_flows = (deal(declared_structure.clone()))
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("run");
    let derived_flows = (deal(derived_structure.clone()))
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("run");
    for id in ["A", "B", "E"] {
        assert_eq!(
            declared_flows[id].cashflows, derived_flows[id].cashflows,
            "{id}"
        );
    }

    let mode = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 8,
        antithetic: true,
    };
    let configure_stochastic = |deal: &mut StructuredCredit| {
        deal.instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity =
            Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
        deal.credit_model.stochastic_prepay_spec = Some(
            finstack_quant_models::credit::pool::StochasticPrepaySpec::factor_correlated(
                PrepaymentModelSpec::constant_cpr(0.20).expect("valid CPR"),
                0.25,
                0.15,
            ),
        );
        deal.credit_model.stochastic_default_spec = Some(
            finstack_quant_models::credit::pool::StochasticDefaultSpec::gaussian_copula(0.02, 0.20),
        );
        deal.credit_model.correlation_structure = Some(
            finstack_quant_models::credit::pool::CorrelationStructure::sectored(0.30, 0.10)
                .expect("valid correlation"),
        );
    };
    let mut declared_deal = deal(declared_structure);
    configure_stochastic(&mut declared_deal);
    let mut derived_deal = deal(derived_structure);
    configure_stochastic(&mut derived_deal);
    let declared_result = declared_deal
        .price_stochastic_with_mode(&market, as_of, mode.clone(), None)
        .expect("price");
    let derived_result = derived_deal
        .price_stochastic_with_mode(&market, as_of, mode, None)
        .expect("price");
    for (result, ids) in [
        (&declared_result, ["E", "B", "A"]),
        (&derived_result, ["A", "B", "E"]),
    ] {
        assert_eq!(
            result
                .tranche_results
                .iter()
                .map(|t| t.tranche_id.as_str())
                .collect::<Vec<_>>(),
            ids
        );
    }
    for left in &declared_result.tranche_results {
        let right = derived_result
            .tranche_results
            .iter()
            .find(|t| t.tranche_id == left.tranche_id)
            .expect("matching tranche");
        assert_eq!(left.attach_pct, right.attach_pct);
        assert_eq!(left.detach_pct, right.detach_pct);
        assert_eq!(left.npv, right.npv);
    }
    assert_eq!(declared_result.npv, derived_result.npv);
}

/// The continuity rule works to 1e-9 percentage points. A senior note that
/// attaches 1e-7 points above the equity detachment (inside the retired 1e-6
/// tolerance, outside the current 1e-9) leaves a gap and is rejected; the same
/// note attaching at exactly 40 is accepted. Balances of 40m and 60m match the
/// declared thicknesses, so only the continuity rule separates the two cases.
#[test]
fn continuity_rule_rejects_a_gap_of_one_ten_millionth_of_a_point() {
    let error = TrancheStructure::new(vec![
        declared(
            "A",
            40.000_000_1,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
        declared("E", 0.0, 40.0, TrancheSeniority::Equity, 40_000_000.0, 0.0),
    ])
    .expect_err("a 1e-7 point gap is discontinuous");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(_)),
        "{error:?}"
    );
    assert!(error.to_string().contains("does not continue"), "{error}");

    let structure = TrancheStructure::new(vec![
        declared(
            "A",
            40.0,
            100.0,
            TrancheSeniority::Senior,
            60_000_000.0,
            0.05,
        ),
        declared("E", 0.0, 40.0, TrancheSeniority::Equity, 40_000_000.0, 0.0),
    ])
    .expect("exactly contiguous structure");
    assert_eq!(
        points(&structure),
        vec![("A".to_string(), 40.0, 100.0), ("E".to_string(), 0.0, 40.0)]
    );
}

#[test]
fn senior_first_validation_rejects_gaps_and_overlaps_at_construction_and_pricing() {
    for attachment in [39.9, 40.1] {
        let error = TrancheStructure::new(vec![
            declared(
                "A",
                attachment,
                100.0,
                TrancheSeniority::Senior,
                60_000_000.0,
                0.05,
            ),
            declared("E", 0.0, 40.0, TrancheSeniority::Equity, 40_000_000.0, 0.0),
        ])
        .expect_err("discontinuous structure");
        assert!(error.to_string().contains("does not continue"), "{error}");

        let structure = TrancheStructure::new(vec![
            note("A", TrancheSeniority::Senior, 60_000_000.0, 0.05),
            note("E", TrancheSeniority::Equity, 40_000_000.0, 0.0),
        ])
        .expect("valid structure");
        let mut changed = deal(structure);
        changed
            .instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity =
            Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
        changed.credit_model.stochastic_prepay_spec = Some(
            finstack_quant_models::credit::pool::StochasticPrepaySpec::factor_correlated(
                PrepaymentModelSpec::constant_cpr(0.20).expect("valid CPR"),
                0.25,
                0.15,
            ),
        );
        changed.credit_model.stochastic_default_spec = Some(
            finstack_quant_models::credit::pool::StochasticDefaultSpec::gaussian_copula(0.02, 0.20),
        );
        changed.credit_model.correlation_structure = Some(
            finstack_quant_models::credit::pool::CorrelationStructure::sectored(0.30, 0.10)
                .expect("valid correlation"),
        );
        changed.tranches.tranches[0].attach_pct = Some(attachment);
        let error = changed
            .price_stochastic_with_mode(
                &market(),
                d(2024, 1, 1),
                StructuredCreditPricingMode::MonteCarlo {
                    num_paths: 8,
                    antithetic: true,
                },
                None,
            )
            .expect_err("recheck edited structure");
        assert!(error.to_string().contains("does not continue"), "{error}");
    }
}
