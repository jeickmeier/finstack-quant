//! Bonds, scenarios and the scenario run shared by the scenarios benches.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve, Seniority};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{
    ApplicationReport, CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec,
};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use time::Month;
use time::macros::date;

pub const AS_OF: Date = date!(2025 - 01 - 01);
pub const USD_SOFR: &str = "USD_SOFR";

/// Bootstrap a hazard curve from par CDS spreads in bp. The curve keeps its quotes,
/// which a par CDS shock replays.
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    }
}

pub fn sample_bond(id: &str, maturity_year_offset: i32, quoted_z_spread: Option<f64>) -> Bond {
    let maturity = Date::from_calendar_date(2025 + maturity_year_offset, Month::January, 1)
        .expect("valid bond fixture");
    let mut bond = Bond::builder()
        .id(id.into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(USD_SOFR.into())
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("valid bond fixture")
        .with_stub(StubKind::ShortFront)
        .expect("valid stub");
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = quoted_z_spread;
    bond.attributes
        .meta
        .insert("sector".to_string(), "financials".to_string());
    bond
}

pub fn compose_specs(count: usize) -> Vec<ScenarioSpec> {
    // Ten scenarios in a cycle, so that no equity shock exceeds a total loss.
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
                curve_kind: CurveKind::Discount,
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    })
    .collect()
}

/// What a scenario changes. Every iteration works on a copy.
pub struct Inputs {
    pub market: MarketContext,
    pub model: Option<FinancialModelSpec>,
    pub bonds: Option<Vec<Bond>>,
}

impl Inputs {
    pub fn market(market: MarketContext) -> Self {
        Self {
            market,
            model: None,
            bonds: None,
        }
    }
}

/// Apply one scenario to copies of its inputs.
pub fn apply(
    engine: &ScenarioEngine,
    scenario: &ScenarioSpec,
    inputs: &Inputs,
) -> ApplicationReport {
    let mut market = inputs.market.clone();
    let mut model = inputs.model.clone();
    let mut instruments = inputs.bonds.as_ref().map(|bonds| {
        bonds
            .iter()
            .map(|bond| Box::new(bond.clone()) as Box<dyn Instrument>)
            .collect::<Vec<_>>()
    });
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: model.as_mut(),
        instruments: instruments.as_mut(),
        calendar: None,
        as_of: AS_OF,
    };
    engine.apply(scenario, &mut ctx).expect("apply")
}
