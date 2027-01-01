//! Integration tests for fully custom payment waterfalls.
//!
//! A deal may replace the synthesized sequential template with an arbitrary
//! [`Waterfall`] via the `waterfall` field (in Rust or JSON). These
//! tests pin the three contracts that make that safe:
//! - attaching the template itself is an exact identity;
//! - a genuinely different structure changes payment *timing* (config
//!   sensitivity — the input must move the output);
//! - malformed structures fail loudly at validation and at pricing time.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CreditRating, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::CoverageTestSpec;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, PaymentCalculation, PaymentType, PoolAsset, Recipient,
    RecipientType, StructuredCredit, Tranche, TrancheStructure, Waterfall, WaterfallTier,
};
use time::Month;

// Test Helpers

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::October, 5).unwrap()
}

fn closing_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

/// Five fixed-rate bullet loans, 150M total, no floating index required.
fn create_test_pool() -> AssetPool {
    let mut pool = AssetPool::new("TEST_POOL", DealType::Clo, Currency::USD);
    for i in 0..5 {
        pool.assets.push(PoolAsset {
            day_count: finstack_quant_core::dates::DayCount::Act360,
            id: InstrumentId::new(format!("LOAN_{i}")),
            asset_type: AssetType::FirstLienLoan {},
            balance: Money::new(30_000_000.0, Currency::USD).expect("valid money fixture"),
            rate: 0.08,
            spread_bp: None,
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity: maturity_date(),
            rating: Some(CreditRating::BB),
            industry: Some(format!("Industry_{}", i % 3)),
            obligor_id: Some(format!("OBLIGOR_{i}")),
            defaulted: false,
            recovery_amount: None,
            default_date: None,
            purchase_price: None,
            acquisition_date: Some(test_date()),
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

/// Senior / subordinated / equity stack tiling 0-100.
fn create_test_tranches() -> TrancheStructure {
    let equity = Tranche::new(
        "EQUITY",
        0.0,
        10.0,
        TrancheSeniority::Equity,
        Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(15, 2),
        },
        maturity_date(),
    )
    .expect("equity tranche");

    let sub = Tranche::new(
        "SUB_B",
        10.0,
        25.0,
        TrancheSeniority::Subordinated,
        Money::new(22_500_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(9, 2),
        },
        maturity_date(),
    )
    .expect("subordinated tranche");

    let senior = Tranche::new(
        "SENIOR_A",
        25.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(112_500_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        maturity_date(),
    )
    .expect("senior tranche");

    TrancheStructure::new(vec![equity, sub, senior]).expect("tranche structure")
}

fn create_test_market() -> MarketContext {
    let discount_curve = DiscountCurve::builder("USD_OIS")
        .base_date(test_date())
        .knots(vec![(0.0, 1.0), (0.25, 0.9875), (1.0, 0.95), (5.0, 0.78)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
}

fn create_test_deal() -> StructuredCredit {
    StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO_CUSTOM_WF".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse")
}

/// A by-class waterfall interleaves interest and principal tiers. Each tier
/// retains its account restriction; cross-account diversion requires a trigger.
fn by_class_waterfall() -> Waterfall {
    Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("a_interest", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("A_int", "SENIOR_A")),
        )
        .add_tier(
            WaterfallTier::new("a_principal", 2, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("A_prin", "SENIOR_A", None)),
        )
        .add_tier(
            WaterfallTier::new("b_interest", 3, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("B_int", "SUB_B")),
        )
        .add_tier(
            WaterfallTier::new("b_principal", 4, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("B_prin", "SUB_B", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 5, PaymentType::Residual).add_recipient(Recipient::new(
                "equity_distribution",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("by-class waterfall")
}

/// Template-shaped custom waterfall (all interest before principal) with a
/// configurable SUB_B interest definition: `None` = no interest claim at all.
fn sequential_waterfall_with(sub_b_interest: Option<PaymentCalculation>) -> Waterfall {
    let mut builder = Waterfall::new(Currency::USD).add_tier(
        WaterfallTier::new("a_interest", 1, PaymentType::Interest)
            .add_recipient(Recipient::tranche_interest("A_int", "SENIOR_A")),
    );
    if let Some(calc) = sub_b_interest {
        builder = builder.add_tier(
            WaterfallTier::new("b_interest", 2, PaymentType::Interest).add_recipient(
                Recipient::new("B_int", RecipientType::Tranche("SUB_B".to_string()), calc),
            ),
        );
    }
    builder
        .add_tier(
            WaterfallTier::new("principal", 3, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("A_prin", "SENIOR_A", None))
                .add_recipient(Recipient::tranche_principal("B_prin", "SUB_B", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(Recipient::new(
                "equity_distribution",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("sequential waterfall")
}

// Identity: custom waterfall equal to the template prices identically

#[test]
fn attaching_the_template_waterfall_is_an_exact_identity() {
    let base = create_test_deal();
    let custom = StructuredCredit {
        waterfall: Some(
            base.create_waterfall()
                .expect("valid create_waterfall fixture"),
        ),
        ..base.clone()
    };
    let market = create_test_market();

    for tranche_id in ["SENIOR_A", "SUB_B", "EQUITY"] {
        let a = (base)
            .tranche_cashflows(tranche_id, &market, test_date())
            .expect("base flows");
        let b = (custom)
            .tranche_cashflows(tranche_id, &market, test_date())
            .expect("custom flows");
        assert_eq!(
            a.cashflows, b.cashflows,
            "total flows must match for {tranche_id}"
        );
        assert_eq!(
            a.interest_flows, b.interest_flows,
            "interest flows must match for {tranche_id}"
        );
        assert_eq!(
            a.principal_flows, b.principal_flows,
            "principal flows must match for {tranche_id}"
        );
    }
}

// Config sensitivity: a different structure must move the output

#[test]
fn principal_tier_priority_does_not_transfer_subordinated_interest() {
    let template_deal = create_test_deal();
    let custom_deal = StructuredCredit {
        waterfall: Some(by_class_waterfall()),
        ..create_test_deal()
    };
    let market = create_test_market();
    let template_b = (template_deal)
        .tranche_cashflows("SUB_B", &market, test_date())
        .unwrap();
    let custom_b = (custom_deal)
        .tranche_cashflows("SUB_B", &market, test_date())
        .unwrap();
    // Interleaving senior principal ahead of junior interest does not authorize
    // an interest-to-principal transfer. The two accounts remain independent.
    assert_eq!(custom_b.interest_flows, template_b.interest_flows);
    assert_eq!(custom_b.principal_flows, template_b.principal_flows);
}

// Claim definition (F3): the waterfall spec defines what interest is OWED

#[test]
fn capped_interest_defines_the_claim_and_never_defers() {
    let market = create_test_market();
    let uncapped_deal = StructuredCredit {
        waterfall: Some(sequential_waterfall_with(Some(
            PaymentCalculation::TrancheInterest {
                tranche_id: "SUB_B".to_string(),
                rounding: None,
            },
        ))),
        ..create_test_deal()
    };
    let capped_deal = StructuredCredit {
        waterfall: Some(sequential_waterfall_with(Some(
            PaymentCalculation::CappedTrancheInterest {
                tranche_id: "SUB_B".to_string(),
                cap_rate: 0.04,
                rounding: None,
            },
        ))),
        ..create_test_deal()
    };

    let uncapped = (uncapped_deal)
        .tranche_cashflows("SUB_B", &market, test_date())
        .expect("uncapped flows");
    let capped = (capped_deal)
        .tranche_cashflows("SUB_B", &market, test_date())
        .expect("capped flows");

    // Independently accrued SUB_B amounts on USD 22.5m, Act/360
    // from October 1 to January 1 at 9% or the capped 4%.
    let first =
        |f: &finstack_quant_valuations_structured_credit::structured_credit::TrancheCashflows| {
            f.interest_flows
                .iter()
                .find(|(_, m)| m.amount() > 0.0)
                .map(|(d, m)| (*d, m.amount()))
                .expect("SUB_B receives interest")
        };
    let (d_u, i_u) = first(&uncapped);
    let (d_c, i_c) = first(&capped);
    assert_eq!(d_u, d_c, "cap must not change the payment date");
    assert!((i_u - 517_500.0).abs() < 1e-6);
    assert!((i_c - 230_000.0).abs() < 1e-6);

    // The capped-off coupon is NOT owed: it must not appear as a deferred
    // claim. (Before the spec-derived claim seam, Step 5 recorded the full
    // coupon as due and booked the capped-off portion as a phantom deferral.)
    assert!(
        capped.deferred_flows.iter().all(|(_, m)| m.amount() == 0.0),
        "capped-off interest must not defer, got {:?}",
        capped.deferred_flows
    );
}

#[test]
fn tranche_without_interest_recipient_owes_nothing() {
    let market = create_test_market();
    let deal = StructuredCredit {
        waterfall: Some(sequential_waterfall_with(None)),
        ..create_test_deal()
    };

    let flows = (deal)
        .tranche_cashflows("SUB_B", &market, test_date())
        .expect("SUB_B flows");

    assert!(
        flows.interest_flows.iter().all(|(_, m)| m.amount() == 0.0),
        "a tranche with no interest recipient must receive no interest"
    );
    assert!(
        flows.deferred_flows.iter().all(|(_, m)| m.amount() == 0.0),
        "a tranche with no interest claim must not accrue deferrals"
    );
    assert!(
        flows.cashflows.iter().any(|(_, m)| m.amount() > 0.0),
        "the principal-only tranche must still receive principal"
    );
}

#[test]
fn duplicate_interest_recipient_is_rejected() {
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("interest_1", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("B_int_1", "SUB_B")),
        )
        .add_tier(
            WaterfallTier::new("interest_2", 2, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("B_int_2", "SUB_B")),
        )
        .validated()
        .expect("build");

    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..create_test_deal()
    };
    let err = deal
        .validate_invariants()
        .expect_err("two interest recipients for one tranche must be rejected");
    assert!(
        err.to_string().contains("exactly one recipient"),
        "error should explain the claim ambiguity, got: {err}"
    );
}

// OAS rate path: allocation rides the same shifted coupon as recording

#[test]
fn executor_allocates_floating_interest_on_the_shifted_path() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        WaterfallContext, execute_waterfall,
    };

    let float_tranche = Tranche::new(
        "FLOAT",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
            index_id: "SOFR-3M".into(),
            forward_curve_id: Some(finstack_quant_core::types::CurveId::new(
                "SOFR-3M".to_string(),
            )),
            spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"),
            gearing: rust_decimal::Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }),
        maturity_date(),
    )
    .expect("floating tranche");
    let tranches = TrancheStructure::new(vec![float_tranche]).expect("structure");
    let pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    let forward_curve = ForwardCurve::builder("SOFR-3M")
        .base_date(test_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let market = MarketContext::new()
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:SOFR-3M",
                vec![(test_date(), 0.05)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );

    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("interest", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("F_int", "FLOAT")),
        )
        .validated()
        .expect("waterfall");

    // Future accrual period, so the coupon projects off the forward curve.
    let period_start = Date::from_calendar_date(2026, Month::January, 5).expect("date");
    let payment_date = Date::from_calendar_date(2026, Month::April, 6).expect("date");
    let run = |shift: f64| {
        let ctx = WaterfallContext {
            available_cash: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            interest_collections: Money::new(10_000_000.0, Currency::USD)
                .expect("valid money fixture"),
            principal_collections: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            payment_date,
            accrual_end: payment_date,
            period_start,
            valuation_date: test_date(),
            pool_balance: Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"),
            market: &market,
            tranche_balances: None,
            opening_tranche_balances: None,
            asset_balances: None,
            live_collateral: None,
            special_serviced: None,
            deferred_interest: None,
            reserve_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            restricted_cash: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            defaulted_collateral_value: Money::new(0.0, Currency::USD)
                .expect("valid money fixture"),
            recovery_proceeds: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            floating_rate_shift: shift,
            equity_history: None,
            prior_breach_states: None,
        };
        let dist = execute_waterfall(&waterfall, &tranches, &pool, ctx).expect("execute");
        dist.distributions()
            .expect("distributions")
            .get(&RecipientType::Tranche("FLOAT".to_string()))
            .expect("floating tranche coupon")
            .amount()
    };

    // USD 100m, Jan 5 to Apr 6. Independent 91-day projection from a
    // continuous 5% Act/365F curve, with 200 bp spread on Act/360 and
    // a further 200 bp added only on the shifted path.
    assert!((run(0.0) - 1_759_933.034_574_245).abs() < 1.0);
    assert!((run(0.02) - 2_265_488.590_129_800_6).abs() < 1.0);
}

// Validation: malformed structures fail loudly

#[test]
fn custom_waterfall_rejects_unknown_tranche_reference() {
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("interest", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("X_int", "CLASS_X")),
        )
        .validated()
        .expect("build");

    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..create_test_deal()
    };
    let err = deal
        .validate_invariants()
        .expect_err("unknown tranche reference must be rejected");
    assert!(
        err.to_string().contains("CLASS_X"),
        "error should name the unresolved tranche, got: {err}"
    );
}

#[test]
fn custom_waterfall_rejects_equity_tranche_paid_by_id() {
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("interest", 1, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("eq_int", "EQUITY")),
        )
        .validated()
        .expect("build");

    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..create_test_deal()
    };
    let err = deal
        .validate_invariants()
        .expect_err("equity paid by tranche id must be rejected");
    assert!(
        err.to_string().contains("RecipientType::Equity"),
        "error should direct the user to RecipientType::Equity, got: {err}"
    );
}

#[test]
fn custom_waterfall_conflicts_with_deal_level_fees() {
    let deal = create_test_deal()
        .with_standard_fees()
        .expect("starter fees");
    let deal = StructuredCredit {
        waterfall: Some(by_class_waterfall()),
        ..deal
    };
    let err = deal
        .validate_invariants()
        .expect_err("deal-level fees must conflict with a custom waterfall");
    assert!(
        err.to_string().contains("fees"),
        "error should explain the fees conflict, got: {err}"
    );
}

#[test]
fn fees_attached_after_custom_waterfall_fail_at_pricing_time() {
    // Fees added after the waterfall is attached are caught when the engine
    // re-validates, so every construction path is equally protected.
    let deal = StructuredCredit {
        waterfall: Some(by_class_waterfall()),
        ..create_test_deal()
    }
    .with_standard_fees()
    .expect("starter fees");
    let market = create_test_market();

    let err = (deal)
        .tranche_cashflows("SENIOR_A", &market, test_date())
        .expect_err("pricing must reject fees + custom waterfall");
    assert!(
        err.to_string().contains("fees"),
        "error should explain the fees conflict, got: {err}"
    );
}

#[test]
fn duplicate_coverage_trigger_across_waterfall_and_deal_is_rejected() {
    let mut waterfall = by_class_waterfall();
    waterfall.insert_coverage_test(CoverageTestSpec::oc("SENIOR_A", 1.2));

    let deal = StructuredCredit {
        coverage_triggers: vec![CoverageTestSpec::oc("SENIOR_A", 1.25)],
        ..create_test_deal()
    };

    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..deal
    };
    let err = deal
        .validate_invariants()
        .expect_err("duplicate test for one tranche and kind must be rejected");
    assert!(
        err.to_string().contains("duplicate"),
        "error should name the duplication, got: {err}"
    );
}

/// A coverage test cannot sit ahead of the coupon it protects.
#[test]
fn coverage_test_ahead_of_its_tranche_interest_is_rejected() {
    let waterfall = Waterfall::new(Currency::USD)
        .add_tier(WaterfallTier::coverage_tests(
            "early_test",
            1,
            vec![CoverageTestSpec::oc("SENIOR_A", 1.2)],
        ))
        .add_tier(
            WaterfallTier::new("a_interest", 2, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("A_int", "SENIOR_A")),
        )
        .add_tier(
            WaterfallTier::new("principal", 3, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("A_prin", "SENIOR_A", None))
                .add_recipient(Recipient::tranche_principal("B_prin", "SUB_B", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(Recipient::new(
                "equity_distribution",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("waterfall");
    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..create_test_deal()
    };
    let err = deal
        .validate_invariants()
        .expect_err("a test placed before its tranche's interest tier must be rejected");
    assert!(
        err.to_string().contains("sits before"),
        "error should explain the ordering, got: {err}"
    );
}

// Serde: the JSON path (Python/WASM bindings) carries the custom waterfall

#[test]
fn custom_waterfall_survives_json_round_trip_and_prices_identically() {
    let deal = StructuredCredit {
        waterfall: Some(by_class_waterfall()),
        ..create_test_deal()
    };
    let market = create_test_market();

    let json = serde_json::to_string(&deal).expect("serialize");
    assert!(
        json.contains("\"waterfall\""),
        "serialized deal must carry the custom waterfall"
    );
    let round_tripped: StructuredCredit = serde_json::from_str(&json).expect("deserialize");

    for tranche_id in ["SENIOR_A", "SUB_B", "EQUITY"] {
        let a = (deal)
            .tranche_cashflows(tranche_id, &market, test_date())
            .expect("original flows");
        let b = (round_tripped)
            .tranche_cashflows(tranche_id, &market, test_date())
            .expect("round-tripped flows");
        assert_eq!(
            a.cashflows, b.cashflows,
            "round-tripped deal must price identically for {tranche_id}"
        );
    }

    // A template deal must NOT serialize a waterfall field (identity default).
    let template_json = serde_json::to_string(&create_test_deal()).expect("serialize template");
    assert!(
        !template_json.contains("\"waterfall\":"),
        "template deals must omit the waterfall field"
    );
}
