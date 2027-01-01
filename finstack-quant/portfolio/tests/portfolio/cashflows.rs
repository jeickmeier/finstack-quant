use crate::common::build_test_market_at;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::cashflows::{
    CashflowAggregationOptions, CashflowFxPolicy, PortfolioCashflows, aggregate_full_cashflows,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::commodity::commodity_swap::CommoditySwap;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexSettlement,
};
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::AgencyMbsPassthrough;
use finstack_quant_valuations::instruments::pricing::variance_observations::{
    VariancePayment, VariancePublication,
};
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
    let bond = {
    let __issue = as_of;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND_001".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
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

    let full = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of),
        portfolio.as_of,
        true,
        &fail_closed(),
    )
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

    // The same information date can select the delayed final redemption
    // inclusively, or exclude both final payments without dropping the holding.
    let payment = date!(2027 - 01 - 04);
    let inclusive = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of),
        payment,
        true,
        &fail_closed(),
    )
    .expect("last coupon and par");
    assert_eq!(inclusive.events.len(), 2);
    check_usd_flow(&inclusive, "POS_001", "2027-01-04", CFKind::Fixed, 25_000.);
    check_usd_flow(
        &inclusive,
        "POS_001",
        "2027-01-04",
        CFKind::Notional,
        1_000_000.,
    );
    let exclusive = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of),
        payment,
        false,
        &fail_closed(),
    )
    .expect("empty payment window");
    assert!(exclusive.events.is_empty());
    assert!(exclusive.by_position["POS_001"].is_empty());
    let summary = &exclusive.position_summaries["POS_001"];
    assert_eq!(summary.event_count, 0);
    assert_eq!(summary.representation, CashflowRepresentation::Contractual);
    assert!(exclusive.issues.is_empty());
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

    let err = aggregate_full_cashflows(
        &portfolio,
        &MarketContext::new(),
        portfolio.as_of,
        true,
        &fail_closed(),
    )
    .expect_err("default aggregation must fail closed on extraction issues");
    assert!(
        err.to_string().contains("POS_SWAP"),
        "fail-closed error should name the failed position: {err}"
    );

    let full = aggregate_full_cashflows(
        &portfolio,
        &MarketContext::new(),
        portfolio.as_of,
        true,
        &allow_partial(),
    )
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
fn aggregate_full_cashflows_reports_unsupported_contingent_payoffs() {
    let as_of = date!(2025 - 01 - 01);
    let swaption = Swaption::example().expect("example");
    let instrument_id = swaption.id.as_str().to_owned();
    let position = Position::new(
        "POS_SWAPTION",
        "ENTITY_A",
        instrument_id,
        Arc::new(swaption),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");
    let portfolio = Portfolio::builder("CONTINGENT")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed");

    let market = build_test_market_at(as_of);
    let err = aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &fail_closed())
        .expect_err("a contingent payoff has no complete settlement schedule");
    assert!(err.to_string().contains("POS_SWAPTION"));
    let full =
        aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &allow_partial())
            .expect("partial report");
    assert!(full.events.is_empty());
    assert!(full.by_position.is_empty());
    assert!(full.position_summaries.is_empty());
    assert_eq!(full.issues.len(), 1);
    assert_eq!(full.issues[0].position_id.as_str(), "POS_SWAPTION");
}

#[test]
fn aggregate_full_cashflows_includes_deferred_agency_provider() {
    let as_of = date!(2025 - 01 - 01);
    let mut mbs = AgencyMbsPassthrough::example().expect("agency mbs example");
    mbs.maturity = date!(2052 - 01 - 31);
    mbs.last_paid_accrual_end = Some(date!(2024 - 11 - 30));
    mbs.factor_vintage = None;
    mbs.terminal_principal_rule = Some(
        finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::TerminalPrincipalRule {
            final_accrual_month_end: date!(2052 - 01 - 31),
            payment_date: date!(2052 - 02 - 26),
        },
    );
    let position = Position::new(
        "POS_MBS",
        "ENTITY_A",
        "FN-MA1234",
        Arc::new(mbs),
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

    let full = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of),
        portfolio.as_of,
        true,
        &fail_closed(),
    )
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
        Arc::new(CdsIndex {
            settlement: Some(CdsIndexSettlement {
                as_of,
                events: vec![],
                earned: vec![],
            }),
            ..CdsIndex::example().expect("example")
        }),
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

    let full = aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &fail_closed())
        .expect("cdx cashflow aggregation");

    // CREDIT-14. QuantLib-adjusted quarterly dates, 60 bp ACT/360 on
    // USD 10m including final maturity. Offline 60-digit Decimal evaluation
    // of flat 2% ACT/365F survival to the final accrual close and the
    // first covered day of each period. Daily defaults pay 60% LGD plus
    // a separate linear accrued coupon with the CDSW half-day bias.
    let payments: Vec<(String, f64, String, f64, f64)> =
        serde_json::from_str(include_str!("../fixtures/cdx_payments.json")).unwrap();
    // 20 coupons and two cash components on each of 1,814 covered days.
    assert_eq!(full.events.len(), 3648);
    for (day, premium, first_day, protection, accrued) in payments {
        check_usd_flow(&full, "POS_CDX", &day, CFKind::Fixed, premium);
        check_usd_flow(
            &full,
            "POS_CDX",
            &first_day,
            CFKind::ProtectionPayment,
            protection,
        );
        check_usd_flow(
            &full,
            "POS_CDX",
            &first_day,
            CFKind::AccruedOnDefault,
            accrued,
        );
    }
    assert!(
        full.issues.is_empty(),
        "credit composite provider should not raise issues"
    );
}

#[test]
fn aggregate_full_cashflows_carries_a_fixed_unpaid_variance_settlement() {
    let as_of = date!(2025 - 01 - 01);
    let publication = VariancePublication::released(as_of);
    let swap = VarianceSwap::builder()
        .id("VARSWAP".into())
        .underlying_ticker("AAPL".to_string())
        .spot_id("AAPL".into())
        .vol_surface_id("EQUITY-VOL".into())
        .notional(Money::from((100_000_i64, Currency::USD)))
        .strike_variance(0.0625)
        .start_date(date!(2024 - 12 - 30))
        .maturity(date!(2024 - 12 - 31))
        .settlement_date(date!(2025 - 01 - 02))
        .payment(VariancePayment::Unpaid)
        .publication(publication.clone())
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(PayReceive::Receive)
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .attributes(Default::default())
        .build()
        .expect("fixed variance swap");
    let closes = ScalarTimeSeries::new(
        "AAPL",
        vec![
            (date!(2024 - 12 - 30), 149.98),
            (date!(2024 - 12 - 31), 149.99),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("closes")
    .with_authority(publication.authority())
    .expect("official closes");
    let position = Position::new(
        "POS_VAR",
        "ENTITY_A",
        "VARSWAP",
        Arc::new(swap),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("VARIANCE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("portfolio");

    let full = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of).insert_series(closes),
        as_of,
        true,
        &fail_closed(),
    )
    .expect("variance cash ladder");

    // 100,000 * (252 * ln(149.99 / 149.98)^2 - 0.0625) in 60-digit decimals.
    assert_eq!(full.events.len(), 1);
    check_usd_flow(
        &full,
        "POS_VAR",
        "2025-01-02",
        CFKind::DerivativeSettlement,
        -6_249.887_977_596_557,
    );
    assert!(full.issues.is_empty());
}

#[test]
fn aggregate_full_cashflows_preserves_kinds_and_position_detail() {
    let as_of = date!(2025 - 01 - 01);
    let issue = as_of;
    let maturity = date!(2027 - 01 - 01);
    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND_FULL".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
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

    let full = aggregate_full_cashflows(
        &portfolio,
        &build_test_market_at(as_of),
        portfolio.as_of,
        true,
        &fail_closed(),
    )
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

    let err = aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &fail_closed())
        .expect_err("default aggregation must fail closed on unsupported instruments");
    assert!(
        err.to_string().contains("POS_UNSUPPORTED"),
        "fail-closed error should name the failed position: {err}"
    );

    let full =
        aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &allow_partial())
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

#[test]
fn collapse_to_base_by_date_kind_rejects_mismatched_bucket_currency() {
    let as_of = date!(2025 - 01 - 01);
    let market = market_with_eurusd_fx(as_of, 1.10);
    let curves = eur_usd_curve_map();

    // Case 1: EUR bucket carrying GBP money.
    let mut gbp_in_eur = empty_test_ladder();
    gbp_in_eur.by_date = IndexMap::from([(
        date!(2025 - 01 - 15),
        IndexMap::from([(
            Currency::EUR,
            IndexMap::from([(CFKind::Fixed, Money::from((200_i64, Currency::GBP)))]),
        )]),
    )]);
    let err = gbp_in_eur
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &curves)
        .expect_err("EUR bucket holding GBP money must fail");
    assert!(
        matches!(&err, finstack_quant_portfolio::Error::InvalidInput(msg) if msg.contains("has currency GBP, expected EUR")),
        "unexpected error: {err:?}"
    );

    // Case 2: EUR bucket carrying USD money collapsing to USD (must not short-circuit FX).
    let mut usd_in_eur = empty_test_ladder();
    usd_in_eur.by_date = IndexMap::from([(
        date!(2025 - 01 - 15),
        IndexMap::from([(
            Currency::EUR,
            IndexMap::from([(CFKind::Fixed, Money::from((100_i64, Currency::USD)))]),
        )]),
    )]);
    let err = usd_in_eur
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &curves)
        .expect_err("EUR bucket holding USD money must fail even when base is USD");
    assert!(
        matches!(&err, finstack_quant_portfolio::Error::InvalidInput(msg) if msg.contains("has currency USD, expected EUR")),
        "unexpected error: {err:?}"
    );
}

#[test]
fn aggregate_full_cashflows_keeps_scale_value_failures_fatal_when_allow_partial_is_true() {
    let as_of = date!(2025 - 01 - 01);
    let market = build_test_market_at(as_of);

    let make_bond = || {
        {
    let __issue = as_of;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND_001".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond")
    };

    // Case 1: Scaling overflow (-1e6 * 1e24 = -1e30 > Decimal::MAX) must remain fatal.
    let overflow_pos = Position::new(
        "POS_OVERFLOW",
        "ENTITY_A",
        "BOND_001",
        Arc::new(make_bond()),
        1e24,
        PositionUnit::Units,
    )
    .expect("position");
    let overflow_portfolio = Portfolio::builder("OVERFLOW")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(overflow_pos)
        .build()
        .expect("portfolio");
    let overflow_err = aggregate_full_cashflows(
        &overflow_portfolio,
        &market,
        overflow_portfolio.as_of,
        true,
        &allow_partial(),
    )
    .expect_err("scaling overflow must remain fatal even under allow_partial");
    assert!(
        matches!(
            overflow_err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::ConversionOverflow
            ))
        ),
        "expected ConversionOverflow, got {overflow_err:?}"
    );

    // Case 2: Notional(Some(EUR)) on a USD bond must remain fatal under allow_partial.
    let mismatch_pos = Position::new(
        "POS_MISMATCH",
        "ENTITY_A",
        "BOND_001",
        Arc::new(make_bond()),
        1.0,
        PositionUnit::Notional(Some(Currency::EUR)),
    )
    .expect("position");
    let mismatch_portfolio = Portfolio::builder("MISMATCH")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(mismatch_pos)
        .build()
        .expect("portfolio");
    let mismatch_err = aggregate_full_cashflows(
        &mismatch_portfolio,
        &market,
        mismatch_portfolio.as_of,
        true,
        &allow_partial(),
    )
    .expect_err("Notional currency mismatch must remain fatal even under allow_partial");
    assert!(
        matches!(
            mismatch_err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::EUR,
                actual: Currency::USD
            })
        ),
        "expected CurrencyMismatch, got {mismatch_err:?}"
    );
}

#[test]
fn aggregate_full_cashflows_allow_partial_keeps_schedule_issues_but_aborts_on_overflow() {
    let as_of = date!(2025 - 01 - 01);
    let market = build_test_market_at(as_of);

    let make_bond = || {
        {
    let __issue = as_of;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND_001".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond")
    };
    let swap_position = Position::new(
        "POS_SWAP",
        "ENTITY_A",
        "NG-SWAP-2025",
        Arc::new(CommoditySwap::example().expect("swap example")),
        1.0,
        PositionUnit::Units,
    )
    .expect("swap position");

    // Valid bond + failing schedule swap under allow_partial succeeds with 1 issue.
    let partial_ok_portfolio = Portfolio::builder("PARTIAL_OK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(
            Position::new(
                "POS_BOND",
                "ENTITY_A",
                "BOND_001",
                Arc::new(make_bond()),
                1.0,
                PositionUnit::Units,
            )
            .expect("bond position"),
        )
        .position(swap_position.clone())
        .build()
        .expect("portfolio");
    let full = aggregate_full_cashflows(
        &partial_ok_portfolio,
        &market,
        partial_ok_portfolio.as_of,
        true,
        &allow_partial(),
    )
    .expect("schedule failure is recoverable under allow_partial");
    assert_eq!(full.events.len(), 6);
    assert_eq!(full.issues.len(), 1);
    assert_eq!(full.issues[0].position_id.as_str(), "POS_SWAP");

    // Failing schedule swap + overflowing bond under allow_partial still aborts fatally.
    let partial_overflow_portfolio = Portfolio::builder("PARTIAL_OVERFLOW")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(swap_position)
        .position(
            Position::new(
                "POS_OVERFLOW",
                "ENTITY_A",
                "BOND_001",
                Arc::new(make_bond()),
                1e24,
                PositionUnit::Units,
            )
            .expect("overflow bond position"),
        )
        .build()
        .expect("portfolio");
    let err = aggregate_full_cashflows(
        &partial_overflow_portfolio,
        &market,
        partial_overflow_portfolio.as_of,
        true,
        &allow_partial(),
    )
    .expect_err("scaling overflow alongside a schedule failure must abort fatally");
    assert!(
        matches!(
            err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::ConversionOverflow
            ))
        ),
        "expected ConversionOverflow, got {err:?}"
    );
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

fn decimal_money(text: &str, ccy: Currency) -> Money {
    Money::from_decimal_str(text, ccy).expect("valid decimal money fixture")
}

#[test]
fn collapse_to_base_by_date_kind_is_order_invariant_and_handles_offsetting_overflow() {
    let as_of = date!(2025 - 01 - 01);
    let future = date!(2026 - 01 - 01);
    let unit_provider = Arc::new(SimpleFxProvider::new());
    unit_provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.0),
            (Currency::GBP, Currency::USD, 1.0),
        ])
        .expect("unit FX quotes");
    let unit_provider: Arc<dyn finstack_quant_core::money::fx::FxProvider> = unit_provider;
    let spot_market =
        MarketContext::new().insert_fx(FxMatrix::new(Arc::clone(&unit_provider), None));
    let no_curves = HashMap::new();

    let cip_flat_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 1.0))
        .expect("USD curve")
        .insert(flat_discount("EUR-OIS", as_of, 1.0))
        .expect("EUR curve")
        .insert(flat_discount("GBP-OIS", as_of, 1.0))
        .expect("GBP curve")
        .insert_fx(FxMatrix::new(unit_provider, None));
    let cip_curves = HashMap::from([
        (Currency::USD, CurveId::new("USD-OIS")),
        (Currency::EUR, CurveId::new("EUR-OIS")),
        (Currency::GBP, CurveId::new("GBP-OIS")),
    ]);

    let ladder_for = |payment_date: Date, entries: &[(Currency, Money)]| {
        let mut ladder = empty_test_ladder();
        let mut per_currency = IndexMap::new();
        for &(ccy, amount) in entries {
            per_currency.insert(ccy, IndexMap::from([(CFKind::Fixed, amount)]));
        }
        ladder.by_date.insert(payment_date, per_currency);
        ladder
    };

    for (payment_date, market, curves) in [
        (as_of, &spot_market, &no_curves),
        (future, &cip_flat_market, &cip_curves),
    ] {
        // $0.01-scale order invariance: 1e26 + 0.004 + 0.004 rounds once half-even to .01.
        let cent_expected = decimal_money("100000000000000000000000000.01", Currency::USD);
        let cent_fwd = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("100000000000000000000000000", Currency::USD),
                ),
                (Currency::EUR, decimal_money("0.004", Currency::EUR)),
                (Currency::GBP, decimal_money("0.004", Currency::GBP)),
            ],
        );
        let cent_rev = ladder_for(
            payment_date,
            &[
                (Currency::GBP, decimal_money("0.004", Currency::GBP)),
                (Currency::EUR, decimal_money("0.004", Currency::EUR)),
                (
                    Currency::USD,
                    decimal_money("100000000000000000000000000", Currency::USD),
                ),
            ],
        );
        for ladder in [&cent_fwd, &cent_rev] {
            let collapsed = ladder
                .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
                .expect("cent-scale collapse should succeed");
            assert_eq!(
                collapsed[&payment_date][&CFKind::Fixed],
                cent_expected,
                "payment_date={payment_date}"
            );
        }

        // Sub-minor-unit order invariance with foreign sub-minor terms:
        // 0.000...4 USD + 6.000...2 EUR + 6.000...2 GBP -> 12.000...1 USD.
        // Any f64 round-trip on foreign spot or forward FX truncates EUR/GBP to 6
        // and collapses the sum to 12.000...0 USD instead.
        let sub_minor_expected = decimal_money("12.000000000000000000000000001", Currency::USD);
        let sub_minor_fwd = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("0.0000000000000000000000000004", Currency::USD),
                ),
                (
                    Currency::EUR,
                    decimal_money("6.0000000000000000000000000002", Currency::EUR),
                ),
                (
                    Currency::GBP,
                    decimal_money("6.0000000000000000000000000002", Currency::GBP),
                ),
            ],
        );
        let sub_minor_rev = ladder_for(
            payment_date,
            &[
                (
                    Currency::GBP,
                    decimal_money("6.0000000000000000000000000002", Currency::GBP),
                ),
                (
                    Currency::EUR,
                    decimal_money("6.0000000000000000000000000002", Currency::EUR),
                ),
                (
                    Currency::USD,
                    decimal_money("0.0000000000000000000000000004", Currency::USD),
                ),
            ],
        );
        for ladder in [&sub_minor_fwd, &sub_minor_rev] {
            let collapsed = ladder
                .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
                .expect("sub-minor collapse should succeed");
            assert_eq!(
                collapsed[&payment_date][&CFKind::Fixed],
                sub_minor_expected,
                "payment_date={payment_date}"
            );
        }

        // Exact hedge cancellation beyond 53-bit f64 precision:
        // [1000000000000000.01 USD, -1000000000000000.01 EUR] @ 1.0 -> exact 0 USD.
        let hedge_fwd = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("1000000000000000.01", Currency::USD),
                ),
                (
                    Currency::EUR,
                    decimal_money("-1000000000000000.01", Currency::EUR),
                ),
            ],
        );
        let hedge_rev = ladder_for(
            payment_date,
            &[
                (
                    Currency::EUR,
                    decimal_money("-1000000000000000.01", Currency::EUR),
                ),
                (
                    Currency::USD,
                    decimal_money("1000000000000000.01", Currency::USD),
                ),
            ],
        );
        for ladder in [&hedge_fwd, &hedge_rev] {
            let collapsed = ladder
                .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
                .expect("exact hedge cancellation should succeed");
            assert_eq!(
                collapsed[&payment_date][&CFKind::Fixed],
                Money::zero(Currency::USD),
                "payment_date={payment_date}"
            );
        }

        // Offsetting large amounts across currencies: [1e28, 0.01, -1e28] -> 0.01 USD.
        let one_cent = decimal_money("0.01", Currency::USD);
        let offset_fwd = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("10000000000000000000000000000", Currency::USD),
                ),
                (Currency::EUR, decimal_money("0.01", Currency::EUR)),
                (
                    Currency::GBP,
                    decimal_money("-10000000000000000000000000000", Currency::GBP),
                ),
            ],
        );
        let offset_alt = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("10000000000000000000000000000", Currency::USD),
                ),
                (
                    Currency::GBP,
                    decimal_money("-10000000000000000000000000000", Currency::GBP),
                ),
                (Currency::EUR, decimal_money("0.01", Currency::EUR)),
            ],
        );
        for ladder in [&offset_fwd, &offset_alt] {
            let collapsed = ladder
                .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
                .expect("offsetting collapse should succeed");
            assert_eq!(
                collapsed[&payment_date][&CFKind::Fixed],
                one_cent,
                "payment_date={payment_date}"
            );
        }

        // Transient Decimal::MAX exceedance: [5e28, 5e28, -5e28] -> 5e28 USD.
        let transient = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("50000000000000000000000000000", Currency::USD),
                ),
                (
                    Currency::EUR,
                    decimal_money("50000000000000000000000000000", Currency::EUR),
                ),
                (
                    Currency::GBP,
                    decimal_money("-50000000000000000000000000000", Currency::GBP),
                ),
            ],
        );
        let transient_collapsed = transient
            .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
            .expect("transient collapse exceedance should cancel");
        assert_eq!(
            transient_collapsed[&payment_date][&CFKind::Fixed],
            decimal_money("50000000000000000000000000000", Currency::USD),
            "payment_date={payment_date}"
        );

        // Unhedged [1e28, 0.01] must reject with ConversionOverflow.
        let unhedged = ladder_for(
            payment_date,
            &[
                (
                    Currency::USD,
                    decimal_money("10000000000000000000000000000", Currency::USD),
                ),
                (Currency::EUR, decimal_money("0.01", Currency::EUR)),
            ],
        );
        let overflow_err = unhedged
            .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
            .expect_err("unhedged 1e28 + 0.01 must fail");
        assert!(
            matches!(
                overflow_err,
                finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::ConversionOverflow
                ))
            ),
            "payment_date={payment_date}: expected ConversionOverflow, got {overflow_err:?}"
        );
    }

    // Nonzero decimal underflow (1e-28 EUR @ 0.1 = 1e-29 USD) must fail closed
    // identically on both payment_date == as_of and payment_date > as_of.
    let tenth_provider = Arc::new(SimpleFxProvider::new());
    tenth_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 0.1)])
        .expect("0.1 FX quote");
    let tenth_provider: Arc<dyn finstack_quant_core::money::fx::FxProvider> = tenth_provider;
    let tenth_spot_market =
        MarketContext::new().insert_fx(FxMatrix::new(Arc::clone(&tenth_provider), None));
    let tenth_cip_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 1.0))
        .expect("USD curve")
        .insert(flat_discount("EUR-OIS", as_of, 1.0))
        .expect("EUR curve")
        .insert_fx(FxMatrix::new(tenth_provider, None));
    let eur_usd_ois = HashMap::from([
        (Currency::USD, CurveId::new("USD-OIS")),
        (Currency::EUR, CurveId::new("EUR-OIS")),
    ]);
    for (payment_date, market, curves) in [
        (as_of, &tenth_spot_market, &no_curves),
        (future, &tenth_cip_market, &eur_usd_ois),
    ] {
        let tiny_ladder = ladder_for(
            payment_date,
            &[(
                Currency::EUR,
                decimal_money("0.0000000000000000000000000001", Currency::EUR),
            )],
        );
        let underflow_err = tiny_ladder
            .collapse_to_base_by_date_kind(market, Currency::USD, as_of, curves)
            .expect_err("1e-28 EUR at FX 0.1 must fail with DecimalUnderflow");
        assert!(
            matches!(
                underflow_err,
                finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::DecimalUnderflow
                ))
            ),
            "payment_date={payment_date}: expected DecimalUnderflow, got {underflow_err:?}"
        );
    }

    // Non-unit CIP forward rate (1.25 * (0.96 / 0.80) = 1.5) cancelling 21-digit
    // EUR cashflow against offsetting USD cashflow: 1e18.01 * 1.5 - 1.5e18 = 0.015 USD.
    let cip_15_provider = Arc::new(SimpleFxProvider::new());
    cip_15_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
        .expect("1.25 FX quote");
    let cip_15_market = MarketContext::new()
        .insert(flat_discount("EUR-OIS", as_of, 0.96))
        .expect("EUR curve")
        .insert(flat_discount("USD-OIS", as_of, 0.80))
        .expect("USD curve")
        .insert_fx(FxMatrix::new(cip_15_provider, None));
    let cip_15_fwd = ladder_for(
        future,
        &[
            (
                Currency::EUR,
                decimal_money("1000000000000000000.01", Currency::EUR),
            ),
            (
                Currency::USD,
                decimal_money("-1500000000000000000", Currency::USD),
            ),
        ],
    );
    let cip_15_rev = ladder_for(
        future,
        &[
            (
                Currency::USD,
                decimal_money("-1500000000000000000", Currency::USD),
            ),
            (
                Currency::EUR,
                decimal_money("1000000000000000000.01", Currency::EUR),
            ),
        ],
    );
    let expected_cip_15 = decimal_money("0.015", Currency::USD);
    for ladder in [&cip_15_fwd, &cip_15_rev] {
        let collapsed = ladder
            .collapse_to_base_by_date_kind(&cip_15_market, Currency::USD, as_of, &eur_usd_ois)
            .expect("non-unit CIP forward multi-term collapse should succeed");
        assert_eq!(collapsed[&future][&CFKind::Fixed], expected_cip_15);
    }

    // Bucket-currency validation still runs before final reduction.
    let mut corrupted = ladder_for(
        as_of,
        &[
            (
                Currency::USD,
                decimal_money("10000000000000000000000000000", Currency::USD),
            ),
            (Currency::EUR, decimal_money("0.01", Currency::EUR)),
        ],
    );
    corrupted.by_date[&as_of].insert(
        Currency::GBP,
        IndexMap::from([(CFKind::Fixed, Money::from((5_i64, Currency::JPY)))]),
    );
    let corrupt_err = corrupted
        .collapse_to_base_by_date_kind(&spot_market, Currency::USD, as_of, &no_curves)
        .expect_err("corrupted bucket currency must fail before reduction");
    assert!(
        matches!(&corrupt_err, finstack_quant_portfolio::Error::InvalidInput(msg) if msg.contains("has currency JPY, expected GBP")),
        "unexpected error: {corrupt_err:?}"
    );
}

#[test]
fn net_in_currency_by_date_is_order_invariant_and_rejects_unhedged_overflow() {
    let pay_date = date!(2025 - 06 - 15);
    let ladder_for = |entries: &[(CFKind, &str)]| {
        let mut ladder = empty_test_ladder();
        let per_kind: IndexMap<CFKind, Money> = entries
            .iter()
            .map(|&(kind, amount)| (kind, decimal_money(amount, Currency::USD)))
            .collect();
        ladder
            .by_date
            .insert(pay_date, IndexMap::from([(Currency::USD, per_kind)]));
        ladder
    };

    // Offsetting [1e28, 0.01, -1e28] -> exact 0.01 in both orders.
    let offset_fwd = ladder_for(&[
        (CFKind::Fixed, "10000000000000000000000000000"),
        (CFKind::Fee, "0.01"),
        (CFKind::Notional, "-10000000000000000000000000000"),
    ]);
    let offset_rev = ladder_for(&[
        (CFKind::Notional, "-10000000000000000000000000000"),
        (CFKind::Fee, "0.01"),
        (CFKind::Fixed, "10000000000000000000000000000"),
    ]);
    for ladder in [&offset_fwd, &offset_rev] {
        assert_eq!(
            ladder
                .net_in_currency_by_date(Currency::USD)
                .expect("offsetting net should succeed"),
            vec![(pay_date, 0.01)]
        );
    }

    // Multi-scale offsetting [1e28, 1e16, 0.01, -1e28, -1e16] -> exact 0.01 in both orders
    // (a single f64 Neumaier accumulator returns 0.010009765625 instead of 0.01).
    let multiscale_fwd = ladder_for(&[
        (CFKind::Fixed, "10000000000000000000000000000"),
        (CFKind::Fee, "10000000000000000"),
        (CFKind::Notional, "0.01"),
        (CFKind::Amortization, "-10000000000000000000000000000"),
        (CFKind::PrePayment, "-10000000000000000"),
    ]);
    let multiscale_rev = ladder_for(&[
        (CFKind::PrePayment, "-10000000000000000"),
        (CFKind::Amortization, "-10000000000000000000000000000"),
        (CFKind::Notional, "0.01"),
        (CFKind::Fee, "10000000000000000"),
        (CFKind::Fixed, "10000000000000000000000000000"),
    ]);
    for ladder in [&multiscale_fwd, &multiscale_rev] {
        assert_eq!(
            ladder
                .net_in_currency_by_date(Currency::USD)
                .expect("multi-scale offsetting net should preserve 0.01"),
            vec![(pay_date, 0.01)]
        );
    }

    // Cent-scale order invariance (both representable in f64 at 1e13 and large 1e26).
    let cent_1e13_fwd = ladder_for(&[
        (CFKind::Fixed, "10000000000000"),
        (CFKind::Fee, "0.004"),
        (CFKind::Notional, "0.004"),
    ]);
    let cent_1e13_rev = ladder_for(&[
        (CFKind::Notional, "0.004"),
        (CFKind::Fee, "0.004"),
        (CFKind::Fixed, "10000000000000"),
    ]);
    for ladder in [&cent_1e13_fwd, &cent_1e13_rev] {
        assert_eq!(
            ladder
                .net_in_currency_by_date(Currency::USD)
                .expect("1e13 cent-scale net"),
            vec![(pay_date, 10_000_000_000_000.008)]
        );
    }

    let cent_1e26_fwd = ladder_for(&[
        (CFKind::Fixed, "100000000000000000000000000"),
        (CFKind::Fee, "0.004"),
        (CFKind::Notional, "0.004"),
    ]);
    let cent_1e26_rev = ladder_for(&[
        (CFKind::Notional, "0.004"),
        (CFKind::Fee, "0.004"),
        (CFKind::Fixed, "100000000000000000000000000"),
    ]);
    for ladder in [&cent_1e26_fwd, &cent_1e26_rev] {
        assert_eq!(
            ladder
                .net_in_currency_by_date(Currency::USD)
                .expect("1e26 cent-scale net"),
            vec![(pay_date, 1e26)]
        );
    }

    // Transient Decimal::MAX exceedance: [5e28, 5e28, -5e28] -> 5e28.
    let transient = ladder_for(&[
        (CFKind::Fixed, "50000000000000000000000000000"),
        (CFKind::Fee, "50000000000000000000000000000"),
        (CFKind::Notional, "-50000000000000000000000000000"),
    ]);
    assert_eq!(
        transient
            .net_in_currency_by_date(Currency::USD)
            .expect("transient exceedance should cancel"),
        vec![(pay_date, 5e28)]
    );

    // Unhedged [1e28, 0.01] must reject with ConversionOverflow instead of silently losing 0.01.
    let unhedged = ladder_for(&[
        (CFKind::Fixed, "10000000000000000000000000000"),
        (CFKind::Fee, "0.01"),
    ]);
    let err = unhedged
        .net_in_currency_by_date(Currency::USD)
        .expect_err("unhedged 1e28 + 0.01 must overflow");
    assert!(
        matches!(
            err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::ConversionOverflow
            ))
        ),
        "expected ConversionOverflow, got {err:?}"
    );
}

#[test]
fn aggregate_full_cashflows_by_date_is_order_invariant_and_handles_offsetting_overflow() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let maturity_paid = date!(2027 - 01 - 04);
    let market = build_test_market_at(as_of);

    let zero_coupon_position = |pos_id: &str, bond_id: &str, notional: &str, qty: f64| {
        let inst = {
    let __issue = as_of;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.0).expect("zero rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((bond_id).into())
            .notional(decimal_money(notional, Currency::USD))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("zero-coupon bond");
        Position::new(
            pos_id,
            "ENTITY_A",
            bond_id,
            Arc::new(inst),
            qty,
            PositionUnit::Units,
        )
        .expect("position")
    };

    let build_portfolio = |id: &str, specs: &[(&str, &str, &str, f64)]| {
        let mut builder = Portfolio::builder(id)
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"));
        for &(pos_id, bond_id, notional, qty) in specs {
            builder = builder.position(zero_coupon_position(pos_id, bond_id, notional, qty));
        }
        builder.build().expect("portfolio")
    };

    // $0.01-scale order invariance across 3 positions: [1e26, 0.004, 0.004] -> .01.
    let cent_specs_fwd = [
        ("P0", "B0", "100000000000000000000000000", 1.0),
        ("P1", "B1", "0.004", 1.0),
        ("P2", "B2", "0.004", 1.0),
    ];
    let cent_specs_rev = [cent_specs_fwd[2], cent_specs_fwd[1], cent_specs_fwd[0]];
    for specs in [&cent_specs_fwd, &cent_specs_rev] {
        let portfolio = build_portfolio("CENT_CF", specs);
        let ladder =
            aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &fail_closed())
                .expect("cent-scale cashflow aggregation");
        assert_eq!(
            ladder.by_date[&as_of][&Currency::USD][&CFKind::Notional],
            decimal_money("-100000000000000000000000000.01", Currency::USD)
        );
        assert_eq!(
            ladder.by_date[&maturity_paid][&Currency::USD][&CFKind::Notional],
            decimal_money("100000000000000000000000000.01", Currency::USD)
        );
    }

    // Offsetting large positions: [1e28, 0.01, -1e28] -> +/-0.01 USD regardless of order.
    let offset_fwd = [
        ("P_POS", "B_POS", "10000000000000000000000000000", 1.0),
        ("P_CENT", "B_CENT", "0.01", 1.0),
        ("P_NEG", "B_NEG", "10000000000000000000000000000", -1.0),
    ];
    let offset_alt = [offset_fwd[0], offset_fwd[2], offset_fwd[1]];
    for specs in [&offset_fwd, &offset_alt] {
        let portfolio = build_portfolio("OFFSET_CF", specs);
        let ladder =
            aggregate_full_cashflows(&portfolio, &market, portfolio.as_of, true, &fail_closed())
                .expect("offsetting cashflow aggregation");
        assert_eq!(
            ladder.by_date[&as_of][&Currency::USD][&CFKind::Notional],
            decimal_money("-0.01", Currency::USD)
        );
        assert_eq!(
            ladder.by_date[&maturity_paid][&Currency::USD][&CFKind::Notional],
            decimal_money("0.01", Currency::USD)
        );
    }

    // Transient Decimal::MAX exceedance: [5e28, 5e28, -5e28] -> +/-5e28 USD.
    let transient = build_portfolio(
        "TRANSIENT_CF",
        &[
            ("P0", "B0", "50000000000000000000000000000", 1.0),
            ("P1", "B1", "50000000000000000000000000000", 1.0),
            ("P2", "B2", "50000000000000000000000000000", -1.0),
        ],
    );
    let transient_ladder =
        aggregate_full_cashflows(&transient, &market, transient.as_of, true, &fail_closed())
            .expect("transient cashflow exceedance should cancel");
    assert_eq!(
        transient_ladder.by_date[&as_of][&Currency::USD][&CFKind::Notional],
        decimal_money("-50000000000000000000000000000", Currency::USD)
    );
    assert_eq!(
        transient_ladder.by_date[&maturity_paid][&Currency::USD][&CFKind::Notional],
        decimal_money("50000000000000000000000000000", Currency::USD)
    );

    // Unhedged [1e28, 0.01] must reject with ConversionOverflow.
    let unhedged = build_portfolio(
        "UNHEDGED_CF",
        &[
            ("P_POS", "B_POS", "10000000000000000000000000000", 1.0),
            ("P_CENT", "B_CENT", "0.01", 1.0),
        ],
    );
    let err = aggregate_full_cashflows(&unhedged, &market, unhedged.as_of, true, &fail_closed())
        .expect_err("unhedged 1e28 + 0.01 cashflows must overflow");
    assert!(
        matches!(
            err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::ConversionOverflow
            ))
        ),
        "expected ConversionOverflow, got {err:?}"
    );
}
