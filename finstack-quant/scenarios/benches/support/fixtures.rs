//! Shared fixtures for scenarios Criterion targets.
//!
//! Built once outside `b.iter`. Apply helpers clone the market (and optional
//! model / instruments) so fixture construction is not folded into engine cost.

#![allow(dead_code)]
#![allow(missing_docs)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DayCount, DayCountContextState, Tenor, VolatilityClock, build_periods,
};
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::MarketDataHierarchy;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve,
    PriceCurveKind, Seniority,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_models::credit::pool::CorrelationStructure;
use finstack_quant_scenarios::{
    ApplicationReport, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec,
};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;
use indexmap::IndexMap;
use std::sync::Arc;
use time::Month;
use time::macros::date;

pub const AS_OF: Date = date!(2025 - 01 - 01);
pub const USD_SOFR: &str = "USD_SOFR";
pub const EUR_ESTR: &str = "EUR_ESTR";
pub const USD_SOFR_3M: &str = "USD_SOFR_3M";
pub const USD_CPI: &str = "USD_CPI";
pub const WTI: &str = "WTI";
pub const VIX: &str = "VIX";
pub const SPX_VOL: &str = "SPX_VOL";
pub const CDX_IG_VOL: &str = "CDX_IG_VOL";
pub const CDX_IG: &str = "CDX_IG";
pub const CDX_IG_HAZARD: &str = "CDX_IG_HAZARD";
pub const CDX_HY_HAZARD: &str = "CDX_HY_HAZARD";

pub fn calibrate_hazard(
    base_date: Date,
    discount: &DiscountCurve,
    curve_id: &str,
    recovery_rate: f64,
    spreads: &[(&str, f64)],
) -> HazardCurve {
    use finstack_quant_calibration::api::{
        engine,
        market_datum::MarketDatum,
        prior_market::PriorMarketObject,
        schema::{
            CalibrationEnvelope, CalibrationPlan, CalibrationSchema, CalibrationStep,
            HazardCurveParams, StepParams,
        },
    };
    use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
    use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};

    let mut quotes = Vec::with_capacity(spreads.len());
    let mut quote_ids = Vec::with_capacity(spreads.len());
    for (tenor_str, spread_bp) in spreads {
        let id = QuoteId::new(format!("{curve_id}-{tenor_str}"));
        quote_ids.push(id.clone());
        quotes.push(MarketDatum::from(MarketQuote::Cds(
            CdsQuote::CdsParSpread {
                id,
                entity: curve_id.to_string(),
                pillar: Pillar::Tenor(Tenor::parse(tenor_str).expect("valid tenor")),
                spread_bp: *spread_bp,
                recovery_rate,
                convention: CdsConventionKey {
                    currency: Currency::USD,
                    doc_clause: CdsDocClause::IsdaNa,
                },
            },
        )));
    }
    let mut quote_sets = finstack_quant_core::FxHashMap::default();
    quote_sets.insert("credit".to_string(), quote_ids);
    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: format!("{curve_id}-cal"),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            steps: vec![CalibrationStep {
                id: curve_id.to_string(),
                quote_set: "credit".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: CurveId::new(curve_id),
                    entity: curve_id.to_string(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date,
                    discount_curve_id: discount.id().clone(),
                    recovery_rate,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            }],
            settings: CalibrationConfig::default(),
        },
        market_data: quotes,
        prior_market: vec![PriorMarketObject::DiscountCurve(discount.clone())],
    };
    let calibrated = engine::calibrate(&envelope).expect("hazard calibration");
    MarketContext::try_from(calibrated.result.final_market)
        .expect("calibrated market")
        .get_hazard(curve_id)
        .expect("calibrated hazard")
        .as_ref()
        .clone()
}

pub fn spec(id: &str, operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: id.into(),
        name: None,
        description: None,
        operations,
        priority: 0,
        resolution_mode: Default::default(),
    }
}

fn discount_knots() -> [(f64, f64); 8] {
    [
        (0.0, 1.0),
        (0.25, 0.99),
        (0.5, 0.98),
        (1.0, 0.96),
        (2.0, 0.92),
        (5.0, 0.82),
        (10.0, 0.65),
        (30.0, 0.35),
    ]
}

pub fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .knots(discount_knots())
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

pub fn lean_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve(USD_SOFR))
        .expect("insert market curve")
}

fn vol_surface(id: &str, quotes: [[f64; 3]; 3]) -> VolSurface {
    let clock =
        VolatilityClock::new(AS_OF, DayCount::Act365F, DayCountContextState::default()).unwrap();
    // ACT/365F for 3M, 6M and 1Y from January 1 2025.
    let expiries = [0.2465753424657534, 0.4958904109589041, 1.0];
    VolSurface::builder(id)
        .expiries(&expiries)
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(clock)
        .row(&quotes[0])
        .row(&quotes[1])
        .row(&quotes[2])
        .build()
        .unwrap()
}

/// Full book-style market covering every adapter family the engine can shock.
pub fn full_market() -> MarketContext {
    let fx_provider = Arc::new({
        let p = SimpleFxProvider::new();
        p.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("valid rate");
        p.set_quotes(&[(Currency::GBP, Currency::USD, 1.25)])
            .expect("valid rate");
        p.set_quotes(&[(Currency::JPY, Currency::USD, 0.0067)])
            .expect("valid rate");
        p
    });

    let usd_disc = discount_curve(USD_SOFR);
    let hazard_ig = calibrate_hazard(
        AS_OF,
        &usd_disc,
        CDX_IG_HAZARD,
        0.40,
        &[("1Y", 60.0), ("3Y", 90.0), ("5Y", 120.0), ("10Y", 150.0)],
    );

    let hazard_hy = calibrate_hazard(
        AS_OF,
        &usd_disc,
        CDX_HY_HAZARD,
        0.30,
        &[("1Y", 350.0), ("3Y", 420.0), ("5Y", 490.0), ("10Y", 560.0)],
    );

    let forward = ForwardCurve::from_zero_rates(
        USD_SOFR_3M,
        AS_OF,
        &[(1.0, 0.038), (2.0, 0.036), (5.0, 0.035)],
        Compounding::Continuous,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let inflation = InflationCurve::builder(USD_CPI)
        .base_date(AS_OF)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, 102.0), (5.0, 110.0), (10.0, 122.0)])
        .interp(InterpStyle::Linear)
        .build()
        .unwrap();

    let commodity = PriceCurve::builder(WTI)
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(AS_OF)
        .knots([(0.0, 70.0), (1.0, 72.0), (2.0, 74.0), (5.0, 78.0)])
        .build()
        .unwrap();

    let vol_index = PriceCurve::builder(VIX)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(AS_OF)
        .knots([(0.0, 18.0), (0.25, 19.0), (1.0, 20.0), (2.0, 21.0)])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(discount_curve(USD_SOFR))
        .expect("insert market curve")
        .insert(discount_curve(EUR_ESTR))
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert(commodity)
        .expect("insert market curve")
        .insert(vol_index)
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(fx_provider, None))
        .insert_surface(vol_surface(
            SPX_VOL,
            [[0.25, 0.20, 0.22], [0.24, 0.19, 0.21], [0.23, 0.18, 0.20]],
        ))
        .insert_surface(vol_surface(
            CDX_IG_VOL,
            [[0.35, 0.30, 0.32], [0.34, 0.29, 0.31], [0.33, 0.28, 0.30]],
        ))
        .insert(
            BaseCorrelationCurve::builder(CDX_IG)
                .knots(vec![(3.0, 0.30), (7.0, 0.50), (10.0, 0.60)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert(hazard_ig)
        .expect("insert market curve")
        .insert(hazard_hy)
        .expect("insert market curve")
        .insert_price(
            "SPY",
            MarketScalar::price(Money::new(450.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "QQQ",
            MarketScalar::price(Money::new(380.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EWU",
            MarketScalar::price(Money::new(32.0, Currency::USD).expect("valid money fixture")),
        )
}

/// Hierarchy `{root}/USD/{id}` with one `target(id)` per leaf, loaded through serde.
fn single_branch_hierarchy(
    root: &str,
    ids: &[String],
    target: fn(CurveId) -> MarketDataTarget,
) -> MarketDataHierarchy {
    let leaves: Vec<serde_json::Value> = ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "name": id,
                "node": { "targets": [target(CurveId::from(id.as_str()))] },
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "roots": [{
            "name": root,
            "node": { "children": [{ "name": "USD", "node": { "children": leaves } }] },
        }]
    }))
    .expect("valid bench hierarchy")
}

/// `n` hazard curves under `Credit/USD/*`, plus one shared discount curve.
pub fn hierarchy_hazard_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_HAZARD_{i}")).collect();
    let hierarchy = single_branch_hierarchy("Credit", &ids, MarketDataTarget::HazardCurve);

    let usd_disc = discount_curve(USD_SOFR);
    let mut market = MarketContext::new()
        .insert(usd_disc.clone())
        .expect("insert market curve");
    let quotes = [
        (60., 120.),
        (61., 121.),
        (62., 122.),
        (63., 123.),
        (64., 124.),
        (65., 125.),
        (66., 126.),
        (67., 127.),
    ];
    assert!(n_curves <= quotes.len());
    for (id, (one_year, five_year)) in ids.iter().zip(quotes) {
        market
            .insert_mut(calibrate_hazard(
                AS_OF,
                &usd_disc,
                id.as_str(),
                0.40,
                &[("1Y", one_year), ("5Y", five_year)],
            ))
            .expect("insert market curve");
    }
    market.set_hierarchy(hierarchy);
    market
}

/// `n` discount curves under `Rates/USD/*`, plus the same ids in the market.
pub fn hierarchy_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_DISC_{i}")).collect();
    let hierarchy = single_branch_hierarchy("Rates", &ids, MarketDataTarget::DiscountCurve);

    let mut market = MarketContext::new();
    for id in &ids {
        market
            .insert_mut(discount_curve(id))
            .expect("insert market curve");
    }
    market.set_hierarchy(hierarchy);
    market
}

pub fn financial_model() -> FinancialModelSpec {
    let period_plan = build_periods("2025Q1..2026Q4", None).unwrap();
    let periods = period_plan.into_periods();
    let mut model = FinancialModelSpec::new(
        "test_model",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );

    let revenue_values = periods
        .iter()
        .zip([
            1_000_000., 1_050_000., 1_100_000., 1_150_000., 1_200_000., 1_250_000., 1_300_000.,
            1_350_000.,
        ])
        .map(|(period, amount)| (period.id, AmountOrScalar::Scalar(amount)))
        .collect();
    model.nodes.insert(
        "Revenue".into(),
        NodeSpec::new("Revenue", NodeType::Value).with_values(revenue_values),
    );

    let cogs_values = periods
        .iter()
        .zip([
            600_000., 624_000., 648_000., 672_000., 696_000., 720_000., 744_000., 768_000.,
        ])
        .map(|(period, amount)| (period.id, AmountOrScalar::Scalar(amount)))
        .collect();
    model.nodes.insert(
        "COGS".into(),
        NodeSpec::new("COGS", NodeType::Value).with_values(cogs_values),
    );

    let mut rate_values = IndexMap::new();
    for period in &periods {
        rate_values.insert(period.id, AmountOrScalar::Scalar(0.045));
    }
    model.nodes.insert(
        "InterestRate".into(),
        NodeSpec::new("InterestRate", NodeType::Value).with_values(rate_values),
    );

    model
}

pub fn sample_bond(id: &str, maturity_year_offset: i32) -> Bond {
    let maturity =
        Date::from_calendar_date(2025 + maturity_year_offset, Month::January, 1).unwrap();
    let mut bond = Bond::fixed(
        id,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        AS_OF,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        USD_SOFR,
    )
    .unwrap();
    bond.attributes
        .meta
        .insert("sector".to_string(), "financials".to_string());
    bond
}

pub fn sample_bonds(n: usize) -> Vec<Bond> {
    (0..n)
        .map(|i| sample_bond(&format!("BENCH-BOND-{i}"), 1 + (i % 10) as i32))
        .collect()
}

pub fn boxed_bonds(bonds: &[Bond]) -> Vec<Box<dyn Instrument>> {
    bonds
        .iter()
        .cloned()
        .map(|bond| Box::new(bond) as Box<dyn Instrument>)
        .collect()
}

pub fn structured_credit_with_corr() -> StructuredCredit {
    let mut deal = StructuredCredit::example().expect("example");
    deal.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.20, -0.15).expect("valid correlation"));
    deal
}

pub fn compose_specs(count: usize) -> Vec<ScenarioSpec> {
    // Repeat ten valid market scenarios at each scale. Extending a
    // linear percentage sequence to 200 exceeded a complete equity loss.
    [
        (10., -2.),
        (20., -4.),
        (30., -6.),
        (40., -8.),
        (50., -10.),
        (60., -12.),
        (70., -14.),
        (80., -16.),
        (90., -18.),
        (100., -20.),
    ]
    .into_iter()
    .cycle()
    .take(count)
    .enumerate()
    .map(|(i, (bp, pct))| ScenarioSpec {
        id: format!("scenario_{i}"),
        name: Some(format!("Test Scenario {i}")),
        description: Some(format!("Benchmark scenario number {i}")),
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: finstack_quant_scenarios::CurveKind::Discount,
                curve_id: USD_SOFR.into(),
                discount_curve_id: None,
                bp,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct,
            },
        ],
        priority: (i % 3) as i32,
        resolution_mode: Default::default(),
    })
    .collect()
}

// Keep the exact production outputs available for checks outside Criterion timing.
pub struct Applied {
    pub report: ApplicationReport,
    pub market: MarketContext,
    pub model: Option<FinancialModelSpec>,
    pub instruments: Option<Vec<Box<dyn Instrument>>>,
}

pub fn apply(
    engine: &ScenarioEngine,
    scenario: &ScenarioSpec,
    mut market: MarketContext,
    mut model: Option<FinancialModelSpec>,
    mut instruments: Option<Vec<Box<dyn Instrument>>>,
) -> Applied {
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: model.as_mut(),
        instruments: instruments.as_mut(),
        calendar: None,
        as_of: AS_OF,
    };
    let report = engine.apply(scenario, &mut ctx).expect("apply");
    Applied {
        report,
        market,
        model,
        instruments,
    }
}

impl Applied {
    pub fn check_report(&self, requested: usize, expanded: usize, applied: usize) {
        let report = &self.report;
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(report.user_operations, requested);
        assert_eq!(report.expanded_operations, expanded);
        assert_eq!(report.operations_applied, applied);
    }

    pub fn check_spread(&self, count: usize, bp: f64) {
        let indices = &self.report.changes.changed_instrument_indices;
        let instruments = self.instruments.as_ref().expect("inventory");
        assert_eq!(indices.len(), count);
        assert_eq!(instruments.len(), count);
        for (index, instrument) in instruments.iter().enumerate() {
            assert_eq!(indices[index], index);
            assert_eq!(
                instrument
                    .get_scenario_pricing_overrides()
                    .expect("bond")
                    .scenario_spread_shock_bp,
                Some(bp)
            );
        }
    }
}

// Spreads in bp. Tolerance covers decimal to binary quote conversion.
pub fn check_quotes(market: &MarketContext, id: &str, expected: &[f64]) {
    let hazard = market.get_hazard(id).expect("hazard");
    let recipe = hazard.hazard_calibration().expect("replay recipe");
    let inputs = recipe.spread_risk_inputs();
    assert_eq!(inputs.len(), expected.len());
    for (input, target) in inputs.iter().zip(expected) {
        let actual = input.quote["spread_bp"].as_f64().expect("par quote");
        assert!((actual - target).abs() < 1e-9, "{id} {actual} vs {target}");
    }
}

// Independent continuous-zero shifts of quoted discount knots, rounded
// to 15 significant figures. Only allow floating-point roundoff.
pub fn check_discount(market: &MarketContext, id: &str, t: f64, expected: f64) {
    let actual = market
        .get_discount(id)
        .expect("discount")
        .df(t)
        .expect("factor");
    assert!(
        (actual - expected).abs() < 1e-12,
        "{id} {actual} vs {expected}"
    );
}

pub fn apply_with_mixed_instruments(
    engine: &ScenarioEngine,
    scenario: &ScenarioSpec,
    market: &MarketContext,
    bonds: &[Bond],
    structured: &StructuredCredit,
) -> ApplicationReport {
    let mut market = market.clone();
    let mut instruments = boxed_bonds(bonds);
    instruments.push(Box::new(structured.clone()));
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: AS_OF,
    };
    engine.apply(scenario, &mut ctx).expect("apply")
}
