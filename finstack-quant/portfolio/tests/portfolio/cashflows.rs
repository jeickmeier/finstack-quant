use crate::common::build_test_market_at;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::cashflows::{
    CashflowAggregationOptions, CashflowFxPolicy, PortfolioCashflows, aggregate_full_cashflows,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::commodity::commodity_swap::CommoditySwap;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex;
use finstack_quant_valuations::instruments::fixed_income::bond;
use finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::AgencyMbsPassthrough;
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::sync::Arc;
use time::macros::date;

fn fail_closed() -> CashflowAggregationOptions {
    CashflowAggregationOptions::default()
}

fn allow_partial() -> CashflowAggregationOptions {
    CashflowAggregationOptions {
        allow_partial: true,
    }
}

fn market_with_eurusd_fx(as_of: Date, eurusd: f64) -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, eurusd)])
        .expect("test FX quote should be valid");
    build_test_market_at(as_of)
        .insert(flat_discount("EUR", as_of, 1.0))
        .expect("insert market curve")
        .insert(flat_discount("USD", as_of, 1.0))
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None))
}

/// Explicit map to the curves the EUR/USD fixtures store under the ISO codes.
fn eur_usd_curve_map() -> HashMap<Currency, CurveId> {
    HashMap::from([
        (Currency::EUR, CurveId::new("EUR")),
        (Currency::USD, CurveId::new("USD")),
    ])
}

fn full_cashflow_ladder_fixture() -> PortfolioCashflows {
    let mut by_date: IndexMap<Date, IndexMap<Currency, IndexMap<CFKind, Money>>> = IndexMap::new();

    by_date.insert(
        date!(2025 - 03 - 15),
        IndexMap::from([
            (
                Currency::EUR,
                IndexMap::from([
                    (CFKind::Fixed, Money::from((100_i64, Currency::EUR))),
                    (CFKind::Notional, Money::from((200_i64, Currency::EUR))),
                ]),
            ),
            (
                Currency::USD,
                IndexMap::from([(CFKind::Fee, Money::from((-10_i64, Currency::USD)))]),
            ),
        ]),
    );

    by_date.insert(
        date!(2025 - 08 - 01),
        IndexMap::from([
            (
                Currency::USD,
                IndexMap::from([(CFKind::Fixed, Money::from((50_i64, Currency::USD)))]),
            ),
            (
                Currency::EUR,
                IndexMap::from([(CFKind::Fee, Money::from((-5_i64, Currency::EUR)))]),
            ),
        ]),
    );

    by_date.insert(
        date!(2026 - 02 - 01),
        IndexMap::from([(
            Currency::EUR,
            IndexMap::from([(CFKind::Fixed, Money::from((25_i64, Currency::EUR)))]),
        )]),
    );

    PortfolioCashflows {
        events: Vec::new(),
        by_position: IndexMap::new(),
        by_date,
        position_summaries: IndexMap::new(),
        issues: Vec::new(),
        fx_collapse_policy: CashflowFxPolicy::CipForward,
    }
}

// Check both the individual event and its date/currency/kind bucket.
// These are one-position portfolios. The fixture files retain eight
// decimals and the USD tolerance includes binary projection roundoff.
fn check_usd_flow(full: &PortfolioCashflows, position: &str, day: &str, kind: CFKind, amount: f64) {
    let event = full.by_position[position]
        .iter()
        .find(|e| e.date.to_string() == day && e.kind == kind)
        .unwrap_or_else(|| panic!("missing {position} {day} {kind}"));
    assert_eq!(event.amount.currency(), Currency::USD);
    assert!(
        (event.amount.amount() - amount).abs() < 1e-6,
        "{position} {day} {kind}: {:?} expected {amount}",
        event.amount
    );
    assert!((full.by_date[&event.date][&Currency::USD][&kind].amount() - amount).abs() < 1e-6);
}

fn check_bullet(full: &PortfolioCashflows, position: &str) {
    // Semiannual 30/360 coupons, USNY modified following, redemption at par.
    assert_eq!(full.events.len(), 6);
    check_usd_flow(full, position, "2025-01-01", CFKind::Notional, -1_000_000.);
    for date in ["2025-07-01", "2026-01-02", "2026-07-01", "2027-01-04"] {
        check_usd_flow(full, position, date, CFKind::Fixed, 25000.);
    }
    check_usd_flow(full, position, "2027-01-04", CFKind::Notional, 1_000_000.);
}

#[test]
fn aggregate_full_cashflows_bond_ladder_has_usd_flows_and_contractual_summary() {
    let as_of = date!(2025 - 01 - 01);
    let bond = bond::Bond::fixed(
        "BOND_001",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2027 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_001",
        "ENTITY_A",
        "BOND_001",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("test should succeed");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let full = aggregate_full_cashflows(&portfolio, &build_test_market_at(as_of), &fail_closed())
        .expect("cashflow aggregation");

    check_bullet(&full, "POS_001");
    assert_eq!(full.by_position.len(), 1);
    assert!(full.by_position.contains_key("POS_001"));
    assert_eq!(full.position_summaries.len(), 1);
    assert_eq!(
        full.position_summaries["POS_001"].representation,
        CashflowRepresentation::Contractual
    );
    assert!(full.issues.is_empty(), "expected no extraction issues");
    assert_eq!(full.fx_collapse_policy, CashflowFxPolicy::CipForward);
}

#[test]
fn aggregate_full_cashflows_surfaces_provider_failures_as_issues() {
    let as_of = date!(2025 - 01 - 01);
    let position = Position::new(
        "POS_SWAP",
        "ENTITY_A",
        "NG-SWAP-2025",
        Arc::new(CommoditySwap::example().expect("example")),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("WARNINGS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let err = aggregate_full_cashflows(&portfolio, &MarketContext::new(), &fail_closed())
        .expect_err("default aggregation must fail closed on extraction issues");
    assert!(
        err.to_string().contains("POS_SWAP"),
        "fail-closed error should name the failed position: {err}"
    );

    let full = aggregate_full_cashflows(&portfolio, &MarketContext::new(), &allow_partial())
        .expect("allow_partial should succeed with issues");

    assert!(full.events.is_empty(), "failed cashflows should be skipped");
    assert!(
        full.by_position.is_empty(),
        "failed position should not emit flows"
    );
    assert_eq!(full.issues.len(), 1, "expected one extraction issue");
    assert_eq!(full.issues[0].position_id.as_str(), "POS_SWAP");
    assert!(
        full.issues[0].message.contains("NG-SPOT-AVG"),
        "unexpected issue message: {}",
        full.issues[0].message
    );
}

#[test]
fn aggregate_full_cashflows_preserves_empty_placeholder_position_summaries() {
    let as_of = date!(2025 - 01 - 01);
    let position = Position::new(
        "POS_SWAPTION",
        "ENTITY_A",
        "SWAPTION_001",
        Arc::new(Swaption::example().expect("example")),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("PLACEHOLDER")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let full = aggregate_full_cashflows(&portfolio, &build_test_market_at(as_of), &fail_closed())
        .expect("placeholder aggregation");

    assert!(full.events.is_empty(), "empty placeholder emits no events");
    assert!(full.by_position["POS_SWAPTION"].is_empty());
    assert_eq!(
        full.position_summaries["POS_SWAPTION"].representation,
        CashflowRepresentation::Placeholder
    );
    assert_eq!(full.position_summaries["POS_SWAPTION"].event_count, 0);
    assert!(
        full.issues.is_empty(),
        "placeholder schedules should not raise issues"
    );
}

#[test]
fn aggregate_full_cashflows_includes_deferred_agency_provider() {
    let as_of = date!(2025 - 01 - 01);
    let position = Position::new(
        "POS_MBS",
        "ENTITY_A",
        "FN-MA1234",
        Arc::new(AgencyMbsPassthrough::example().expect("agency mbs example")),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("AGENCY")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let full = aggregate_full_cashflows(&portfolio, &build_test_market_at(as_of), &fail_closed())
        .expect("agency cashflow aggregation");

    // Independent QuantLib US settlement dates for FNMA on the 25th.
    // USD 950,000, WAM 348, level payment at WAC 4.5%, investor coupon
    // 4%, seasoned 100 PSA (6% CPR). Final legal maturity retires the pool.
    let payments: Vec<(String, f64, f64, Option<f64>)> =
        serde_json::from_str(include_str!("../fixtures/fnma_payments.json")).unwrap();
    assert_eq!(full.events.len(), 977);
    for (day, interest, scheduled, prepaid) in payments {
        check_usd_flow(&full, "POS_MBS", &day, CFKind::Fixed, interest);
        check_usd_flow(&full, "POS_MBS", &day, CFKind::Amortization, scheduled);
        if let Some(amount) = prepaid {
            check_usd_flow(&full, "POS_MBS", &day, CFKind::PrePayment, amount);
        }
    }
    assert!(
        full.issues.is_empty(),
        "agency provider should not raise issues"
    );
}

#[test]
fn aggregate_full_cashflows_includes_deferred_credit_composite_provider() {
    let as_of = date!(2025 - 01 - 01);
    let position = Position::new(
        "POS_CDX",
        "ENTITY_A",
        "CDX-IG-42",
        Arc::new(CdsIndex::example().expect("example")),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("CDX")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");
    let market = build_test_market_at(as_of)
        .insert(
            HazardCurve::builder("CDX.NA.IG.HAZARD")
                .base_date(as_of)
                .currency(Currency::USD)
                .recovery_rate(0.40)
                .knots([(5.0, 0.02)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard curve should build"),
        )
        .expect("insert market curve");

    let full = aggregate_full_cashflows(&portfolio, &market, &fail_closed())
        .expect("cdx cashflow aggregation");

    // QuantLib-adjusted quarterly CDX roll dates. ACT/360 60 bp on
    // USD 10m including the final day. Survival with 2% flat intensity,
    // half-period accrual on default and 60% loss at interval midpoint.
    let payments: Vec<(String, f64, String, f64)> =
        serde_json::from_str(include_str!("../fixtures/cdx_payments.json")).unwrap();
    assert_eq!(full.events.len(), 40);
    for (day, premium, midpoint, protection) in payments {
        check_usd_flow(&full, "POS_CDX", &day, CFKind::Fixed, premium);
        check_usd_flow(
            &full,
            "POS_CDX",
            &midpoint,
            CFKind::ProtectionPayment,
            protection,
        );
    }
    assert!(
        full.issues.is_empty(),
        "credit composite provider should not raise issues"
    );
}

#[test]
fn aggregate_full_cashflows_preserves_kinds_and_position_detail() {
    let as_of = date!(2025 - 01 - 01);
    let issue = as_of;
    let maturity = date!(2027 - 01 - 01);
    let bond = bond::Bond::fixed(
        "BOND_FULL",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("Bond::fixed should succeed with valid parameters");
    let position = Position::new(
        "POS_FULL",
        "ENTITY_A",
        "BOND_FULL",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("FULL")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let full = aggregate_full_cashflows(&portfolio, &build_test_market_at(as_of), &fail_closed())
        .expect("full cashflow aggregation");

    check_bullet(&full, "POS_FULL");
    assert!(full.issues.is_empty(), "expected no extraction issues");
    assert_eq!(
        full.by_position.len(),
        1,
        "expected one position drill-down"
    );
}

#[test]
fn aggregate_full_cashflows_records_unsupported_overnight_projection() {
    let as_of = crate::common::base_date();
    // The USD-OIS discount curve has no published overnight projection.
    let swap = crate::overnight_alias::swap("USD-OIS");
    let market = build_test_market_at(as_of)
        .insert(
            DiscountCurve::flat(
                "XCCY",
                as_of,
                0.03,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap();
    let position = Position::new(
        "POS_UNSUPPORTED",
        "ENTITY_A",
        "IRS-5Y-USD-STD",
        Arc::new(swap),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("UNSUPPORTED")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let err = aggregate_full_cashflows(&portfolio, &market, &fail_closed())
        .expect_err("default aggregation must fail closed on unsupported instruments");
    assert!(
        err.to_string().contains("POS_UNSUPPORTED"),
        "fail-closed error should name the failed position: {err}"
    );

    let full = aggregate_full_cashflows(&portfolio, &market, &allow_partial())
        .expect("allow_partial should produce issues, not fail the aggregation");

    assert!(
        full.events.is_empty(),
        "unsupported instrument should not emit events"
    );
    assert_eq!(full.issues.len(), 1, "expected one unsupported issue");
    assert_eq!(full.issues[0].position_id.as_str(), "POS_UNSUPPORTED");
    assert!(full.issues[0].message.contains("USD-OIS"));
}

#[test]
fn full_cashflows_collapse_to_base_by_date_kind_preserves_cfkind() {
    let as_of = date!(2025 - 01 - 01);
    let full = full_cashflow_ladder_fixture();
    let market = market_with_eurusd_fx(as_of, 1.20);

    let by_date_kind = full
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &eur_usd_curve_map())
        .expect("base currency conversion by kind");

    let march = by_date_kind
        .get(&date!(2025 - 03 - 15))
        .expect("march bucket should exist");
    assert_eq!(march[&CFKind::Fixed], Money::from((120_i64, Currency::USD)));
    assert_eq!(
        march[&CFKind::Notional],
        Money::from((240_i64, Currency::USD))
    );
    assert_eq!(march[&CFKind::Fee], Money::from((-10_i64, Currency::USD)));

    let august = by_date_kind
        .get(&date!(2025 - 08 - 01))
        .expect("august bucket should exist");
    assert_eq!(august[&CFKind::Fixed], Money::from((50_i64, Currency::USD)));
    assert_eq!(august[&CFKind::Fee], Money::from((-6_i64, Currency::USD)));
}

fn single_kind_flow(date: Date, money: Money, kind: CFKind) -> PortfolioCashflows {
    let mut by_date: IndexMap<Date, IndexMap<Currency, IndexMap<CFKind, Money>>> = IndexMap::new();
    by_date.insert(
        date,
        IndexMap::from([(money.currency(), IndexMap::from([(kind, money)]))]),
    );
    PortfolioCashflows {
        events: Vec::new(),
        by_position: IndexMap::new(),
        by_date,
        position_summaries: IndexMap::new(),
        issues: Vec::new(),
        fx_collapse_policy: CashflowFxPolicy::CipForward,
    }
}

fn flat_discount(id: &str, as_of: Date, df_1y: f64) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, df_1y)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("test discount curve should build")
}

fn market_with_cip_eurusd(as_of: Date, eurusd: f64, df_eur: f64, df_usd: f64) -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, eurusd)])
        .expect("test FX quote should be valid");
    MarketContext::new()
        .insert(flat_discount("EUR", as_of, df_eur))
        .expect("insert market curve")
        .insert(flat_discount("USD", as_of, df_usd))
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None))
}

#[test]
fn collapse_converts_1y_eur_flow_with_cip_forward() {
    let as_of = date!(2025 - 01 - 01);
    let payment = date!(2026 - 01 - 01);
    let full = single_kind_flow(payment, Money::from((1_i64, Currency::EUR)), CFKind::Fixed);
    let market = market_with_cip_eurusd(as_of, 1.10, 0.99, 0.95);

    let by_date_kind = full
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &eur_usd_curve_map())
        .expect("CIP collapse should succeed when both discount curves exist");

    // CIP forward: spot times the foreign/domestic discount-factor ratio.
    // IEEE 754 binary64 evaluation with the DF ratio rounded before the spot product.
    let expected = 1.1463157894736844;
    assert_eq!(
        by_date_kind[&payment][&CFKind::Fixed],
        Money::new(expected, Currency::USD).expect("valid money fixture")
    );
}

#[test]
fn collapse_uses_spot_for_payment_on_as_of() {
    let as_of = date!(2025 - 01 - 01);
    let full = single_kind_flow(as_of, Money::from((1_i64, Currency::EUR)), CFKind::Fixed);
    let market = market_with_cip_eurusd(as_of, 1.10, 0.99, 0.95);

    let by_date_kind = full
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &HashMap::new())
        .expect("same-date collapse should use spot and need no discount curve");

    assert_eq!(
        by_date_kind[&as_of][&CFKind::Fixed],
        Money::new(1.10, Currency::USD).expect("valid money fixture")
    );
}

#[test]
fn collapse_errors_when_eur_has_no_explicit_discount_curve() {
    let as_of = date!(2025 - 01 - 01);
    let payment = date!(2026 - 01 - 01);
    let full = single_kind_flow(payment, Money::from((1_i64, Currency::EUR)), CFKind::Fixed);
    // The market holds a curve under the bare code "EUR"; it must not be
    // inferred from the currency.
    let market = market_with_cip_eurusd(as_of, 1.10, 0.99, 0.95);
    let usd_only = HashMap::from([(Currency::USD, CurveId::new("USD"))]);

    let err = full
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &usd_only)
        .expect_err("future EUR flow must fail without an explicit EUR discount curve");
    let message = err.to_string();
    assert!(
        message.contains("EUR") && message.to_ascii_lowercase().contains("discount"),
        "unexpected missing-curve error: {message}"
    );
}

#[test]
fn collapse_uses_explicit_discount_curve_ids() {
    let as_of = date!(2025 - 01 - 01);
    let payment = date!(2026 - 01 - 01);
    let full = single_kind_flow(payment, Money::from((1_i64, Currency::EUR)), CFKind::Fixed);
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("test FX quote should be valid");
    let market = MarketContext::new()
        .insert(flat_discount("EUR-OIS", as_of, 0.99))
        .expect("insert market curve")
        .insert(flat_discount("USD-OIS", as_of, 0.95))
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None));
    let mut curves = HashMap::new();
    curves.insert(Currency::EUR, CurveId::new("EUR-OIS"));
    curves.insert(Currency::USD, CurveId::new("USD-OIS"));

    let by_date_kind = full
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &curves)
        .expect("explicit curve-id map should resolve CIP discounts");

    // CIP forward: spot times the foreign/domestic discount-factor ratio.
    let expected = 1.1463157894736844;
    assert_eq!(
        by_date_kind[&payment][&CFKind::Fixed],
        Money::new(expected, Currency::USD).expect("valid money fixture")
    );
}

#[test]
fn net_in_currency_by_date_uses_typed_ladder_order_and_sums_kinds() {
    let later = date!(2025 - 04 - 15);
    let earlier = date!(2025 - 01 - 15);
    let mut ladder = empty_test_ladder();
    ladder.by_date = IndexMap::from([
        (
            later,
            IndexMap::from([(
                Currency::USD,
                IndexMap::from([
                    (CFKind::Fixed, Money::from((100_i64, Currency::USD))),
                    (CFKind::Notional, Money::from((900_i64, Currency::USD))),
                ]),
            )]),
        ),
        (
            earlier,
            IndexMap::from([(
                Currency::USD,
                IndexMap::from([(CFKind::Notional, Money::from((-200_i64, Currency::USD)))]),
            )]),
        ),
    ]);
    assert_eq!(
        ladder
            .net_in_currency_by_date(Currency::USD)
            .expect("net ladder"),
        vec![(later, 1_000.0), (earlier, -200.0)],
    );
}

#[test]
fn net_in_currency_by_date_validates_every_currency_bucket() {
    let mut ladder = empty_test_ladder();
    ladder.by_date = IndexMap::from([(
        date!(2025 - 01 - 15),
        IndexMap::from([
            (
                Currency::USD,
                IndexMap::from([(CFKind::Fixed, Money::from((100_i64, Currency::USD)))]),
            ),
            (
                Currency::EUR,
                IndexMap::from([(CFKind::Fixed, Money::from((200_i64, Currency::GBP)))]),
            ),
        ]),
    )]);
    let error = ladder
        .net_in_currency_by_date(Currency::USD)
        .expect_err("currency mismatch");
    assert!(error.to_string().contains("has currency GBP, expected EUR"));
}

fn empty_test_ladder() -> PortfolioCashflows {
    PortfolioCashflows {
        events: Vec::new(),
        by_position: IndexMap::new(),
        by_date: IndexMap::new(),
        position_summaries: IndexMap::new(),
        issues: Vec::new(),
        fx_collapse_policy: CashflowFxPolicy::CipForward,
    }
}
